//! Transporte estável: somente o processo de UI é substituído entre builds locais.
use crate::{developer, fs_support, mcp, process};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

const BUILD_INTERVAL: Duration = Duration::from_secs(2);

fn read_lines(
    reader: impl Read,
    tx: SyncSender<Value>,
    limit: u64,
    wake: SyncSender<()>,
    report_oversize: bool,
) {
    let mut reader = BufReader::new(reader);
    loop {
        let mut bytes = Vec::new();
        match reader
            .by_ref()
            .take(limit + 1)
            .read_until(b'\n', &mut bytes)
        {
            Ok(0) | Err(_) => break,
            Ok(_) if bytes.len() as u64 > limit => {
                if report_oversize {
                    let _ = tx.send(json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Mensagem MCP excede 8 MiB."}}));
                    let _ = wake.try_send(());
                }
                break;
            }
            Ok(_) => {
                let value = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"JSON inválido"}}));
                if tx.send(value).is_err() {
                    break;
                }
                let _ = wake.try_send(());
            }
        }
    }
    // Publique o fechamento do canal antes do sinal de EOF.
    drop(tx);
    let _ = wake.try_send(());
}
fn is_internal_id(message: &Value) -> bool {
    message
        .get("id")
        .and_then(Value::as_str)
        .is_some_and(|s| s.starts_with("vectra-internal-"))
}
fn send(writer: &mut impl Write, value: &Value) -> Result<(), String> {
    serde_json::to_writer(&mut *writer, value).map_err(|e| e.to_string())?;
    writer
        .write_all(b"\n")
        .and_then(|_| writer.flush())
        .map_err(|e| e.to_string())
}
fn result(id: Value, value: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":value})
}
fn failure(id: Value, message: &str) -> Value {
    result(
        id,
        json!({"isError":true,"content":[{"type":"text","text":message}]}),
    )
}

#[derive(Default)]
struct Pending {
    // IDs numéricos no pipe separam qualquer ID do cliente das RPCs internas.
    ids: HashMap<u64, Value>,
    next: u64,
}

impl Pending {
    fn worker_id(&self, client_id: &Value) -> Option<u64> {
        self.ids
            .iter()
            .find_map(|(&wire, original)| (original == client_id).then_some(wire))
    }

    fn register(&mut self, message: &mut Value) {
        self.next += 1;
        let id = std::mem::replace(&mut message["id"], Value::from(self.next));
        self.ids.insert(self.next, id);
    }

    fn translate_cancel(&self, message: &mut Value) -> bool {
        let Some(wire) = self.worker_id(&message["params"]["requestId"]) else {
            return false;
        };
        message["params"]["requestId"] = Value::from(wire);
        true
    }

    fn forward(&mut self, mut message: Value, output: &mut impl Write) -> Result<(), String> {
        if is_internal_id(&message) {
            return Ok(());
        }
        if let Some(wire) = message["id"].as_u64() {
            let Some(original) = self.ids.remove(&wire) else {
                return Ok(());
            };
            message["id"] = original;
        }
        send(output, &message)
    }

    fn wait_timeout(&self, since_check: Duration) -> Duration {
        if self.ids.is_empty() {
            BUILD_INTERVAL.saturating_sub(since_check)
        } else {
            // Detecta saída do filho mesmo se um descendente ainda tiver o pipe.
            Duration::from_millis(20)
        }
    }
}

struct Backend {
    child: Child,
    input: Option<ChildStdin>,
    output: Receiver<Value>,
}
impl Backend {
    fn rpc(&mut self, method: &str, params: Value) -> Result<Value, String> {
        static NEXT_INTERNAL_ID: AtomicU64 = AtomicU64::new(1);
        // Internos são emitidos somente sem pedidos externos em voo.
        let id = format!(
            "vectra-internal-{}",
            NEXT_INTERNAL_ID.fetch_add(1, Ordering::Relaxed)
        );
        send(
            self.input.as_mut().ok_or("Interface encerrada")?,
            &json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}),
        )?;
        let deadline = Instant::now() + Duration::from_secs(22);
        loop {
            let value = match self
                .output
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                Ok(value) => value,
                Err(_) => {
                    if let Some(input) = self.input.as_mut() {
                        let _ = send(
                            input,
                            &json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":id}}),
                        );
                    }
                    return Err("A interface MCP não respondeu no prazo.".to_owned());
                }
            };
            if value["id"] == id {
                if let Some(error) = value.get("error") {
                    return Err(error.to_string());
                }
                return Ok(value["result"].clone());
            }
        }
    }
    fn finish(&mut self) -> Result<(), String> {
        self.input.take();
        let deadline = Instant::now() + Duration::from_secs(8);
        while self.child.try_wait().map_err(|e| e.to_string())?.is_none() {
            if Instant::now() >= deadline {
                return Err("A interface anterior ainda está encerrando.".into());
            }
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }
}
impl Drop for Backend {
    fn drop(&mut self) {
        if self.finish().is_err() {
            // Exclusivamente o filho deste transporte, nunca ADB compartilhado.
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

struct Runtime {
    workspace: PathBuf,
    launcher: PathBuf,
    backend: Option<Backend>,
    initialize: Option<Value>,
    loaded_hash: String,
    loaded_path: PathBuf,
    error: Option<String>,
    logs: VecDeque<String>,
    reloads: u64,
    backend_version: Option<String>,
    loaded_stamp: SystemTime,
    tools: Value,
    observed: Option<(PathBuf, u64, SystemTime, String)>,
    failed_hash: Option<String>,
    wake: SyncSender<()>,
}
impl Runtime {
    fn log(&mut self, message: &str) {
        if self.logs.back().is_some_and(|last| last == message) {
            return;
        }
        if self.logs.len() == 32 {
            self.logs.pop_front();
        }
        self.logs.push_back(message.chars().take(500).collect());
    }
    fn candidate(&self) -> PathBuf {
        let build = self.workspace.join("target/release/vectra-dev-mcp.exe");
        let stamp = |p: &Path| {
            fs::symlink_metadata(p)
                .ok()
                .filter(|m| m.is_file() && !fs_support::is_link(m))
                .and_then(|m| m.modified().ok())
        };
        let safe = [
            self.workspace.join("target"),
            self.workspace.join("target/release"),
            build.clone(),
        ]
        .iter()
        .all(|p| fs::symlink_metadata(p).is_ok_and(|m| !fs_support::is_link(&m)));
        if safe && stamp(&build).is_some() && stamp(&build) >= stamp(&self.launcher) {
            build
        } else {
            self.launcher.clone()
        }
    }
    fn fingerprint(path: &Path) -> Result<(String, Vec<u8>, SystemTime), String> {
        let metadata = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        if !metadata.is_file()
            || fs_support::is_link(&metadata)
            || metadata.len() > 64 * 1024 * 1024
        {
            return Err("Build MCP inválido, link ou maior que 64 MiB.".into());
        }
        let stamp = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let mut bytes = Vec::new();
        fs::File::open(path)
            .map_err(|e| e.to_string())?
            .take(64 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > 64 * 1024 * 1024 {
            return Err("Build cresceu além do limite durante a leitura.".into());
        }
        Ok((format!("{:x}", Sha256::digest(&bytes)), bytes, stamp))
    }
    fn prune_runtime_copies(root: &Path, keep_hash: &str) {
        let Ok(entries) = fs::read_dir(root) else {
            return;
        };
        let mut dirs = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy() == keep_hash {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir() && !fs_support::is_link(&meta) {
                let stamp = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                dirs.push((stamp, path));
            }
        }
        dirs.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (_, path) in dirs.into_iter().skip(2) {
            let _ = fs::remove_dir_all(path);
        }
    }
    fn start(&mut self) -> Result<bool, String> {
        let candidate = self.candidate();
        let (hash, bytes, stamp) = Self::fingerprint(&candidate)?;
        let root = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("VectraSCG/runtime");
        if let Some(app_dir) = root.parent()
            && let Ok(meta) = fs::symlink_metadata(app_dir)
            && fs_support::is_link(&meta)
        {
            return Err("Pasta VectraSCG não pode ser link.".into());
        }
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        if fs_support::is_link(&fs::symlink_metadata(&root).map_err(|e| e.to_string())?) {
            return Err("Pasta runtime não pode ser link.".into());
        }
        let directory = root.join(&hash);
        fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        if fs_support::is_link(&fs::symlink_metadata(&directory).map_err(|e| e.to_string())?) {
            return Err("Pasta do build não pode ser link.".into());
        }
        let worker = directory.join("vectra-worker.exe");
        if worker.exists() {
            if Self::fingerprint(&worker)?.0 != hash {
                return Err("Cópia runtime divergente; original preservado.".into());
            }
        } else {
            let temp = directory.join(format!(
                "stage-{}-{}.tmp",
                std::process::id(),
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            ));
            let staged = (|| -> Result<(), String> {
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&temp)
                    .map_err(|e| e.to_string())?;
                file.write_all(&bytes)
                    .and_then(|_| file.sync_all())
                    .map_err(|e| e.to_string())?;
                drop(file);
                if let Err(error) = fs_support::replace_file(&temp, &worker)
                    && Self::fingerprint(&worker).map(|v| v.0).ok().as_ref() != Some(&hash)
                {
                    return Err(error.to_string());
                }
                Ok(())
            })();
            let _ = fs::remove_file(&temp);
            staged?;
        }
        let mut command = process::command(&worker);
        command
            .args(["--mcp-worker", "--workspace"])
            .arg(&self.workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if std::env::var_os("VECTRA_TOOL_DIR").is_none() {
            let next_to_exe = self.launcher.parent().map(|p| p.join("tools/scrcpy"));
            let workspace_tools = self.workspace.join("tools/scrcpy");
            if let Some(tools) = next_to_exe
                .filter(|p| p.is_dir())
                .or_else(|| workspace_tools.is_dir().then_some(workspace_tools))
            {
                command.env("VECTRA_TOOL_DIR", tools);
            }
        }
        let mut child = command.spawn().map_err(|e| e.to_string())?;
        let input = child.stdin.take();
        let stdout = child.stdout.take().ok_or("Pipe de saída ausente")?;
        let stderr = child.stderr.take().ok_or("Pipe de diagnóstico ausente")?;
        // Drena sem guardar conteúdo Android em histórico do supervisor.
        thread::spawn(move || {
            let _ = io::copy(&mut BufReader::new(stderr), &mut io::sink());
        });
        let (tx, output) = mpsc::sync_channel(32);
        let wake = self.wake.clone();
        thread::spawn(move || read_lines(stdout, tx, 96 * 1024 * 1024, wake, false));
        let mut backend = Backend {
            child,
            input,
            output,
        };
        let handshake = backend.rpc(
            "initialize",
            self.initialize.clone().ok_or("Inicialização MCP ausente")?,
        )?;
        self.backend_version = handshake["serverInfo"]["version"]
            .as_str()
            .map(str::to_owned);
        send(
            backend.input.as_mut().unwrap(),
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        )?;
        let new_tools = backend.rpc("tools/list", json!({}))?;
        let tools_changed = new_tools != self.tools;
        self.tools = new_tools;
        self.loaded_stamp = stamp;
        self.backend = Some(backend);
        self.loaded_hash = hash.clone();
        self.loaded_path = candidate;
        self.error = None;
        Self::prune_runtime_copies(&root, &hash);
        self.log("Interface MCP iniciada e cliente restaurado.");
        Ok(tools_changed)
    }
    fn newer_build(&mut self) -> Option<String> {
        let candidate = self.candidate();
        let metadata = fs::symlink_metadata(&candidate).ok()?;
        if !metadata.is_file() || fs_support::is_link(&metadata) {
            return None;
        }
        let stamp = metadata.modified().ok()?;
        if stamp <= self.loaded_stamp {
            return None;
        }
        let unchanged = self.observed.as_ref().is_some_and(|(path, len, time, _)| {
            path == &candidate && *len == metadata.len() && *time == stamp
        });
        if !unchanged {
            let hash = Self::fingerprint(&candidate).ok()?.0;
            self.observed = Some((candidate, metadata.len(), stamp, hash));
        }
        self.observed
            .as_ref()
            .map(|(_, _, _, hash)| hash.clone())
            .filter(|hash| hash != &self.loaded_hash && Some(hash) != self.failed_hash.as_ref())
    }
    fn reload(&mut self) -> Result<(), String> {
        if self.backend.is_none() {
            self.log("Interface fechada; o próximo pedido usará o build mais recente.");
            return Ok(());
        }
        if let Some(backend) = &mut self.backend {
            if backend.input.is_none() {
                backend.finish()?;
            } else {
                let ack = backend.rpc(
                    "tools/call",
                    json!({"name":"vectra_dev_reload","arguments":{}}),
                )?;
                if ack["structuredContent"]["reload_ready"] != true {
                    return Err(
                        "Recarga adiada: sessão, consentimento ou operação em andamento.".into(),
                    );
                }
                backend.finish()?;
            }
        }
        self.backend = None;
        self.backend_version = None;
        let _ = self.start()?;
        self.reloads += 1;
        self.log("Build recarregado sem encerrar o transporte da IA.");
        Ok(())
    }
    fn snapshot(&self) -> Value {
        json!({"backend_version":self.backend_version,"update_available":self.observed.as_ref().is_some_and(|(_,_,stamp,hash)| *stamp > self.loaded_stamp && hash != &self.loaded_hash),"supervisor_version":env!("CARGO_PKG_VERSION"),"supervisor_pid":std::process::id(),"backend_pid":self.backend.as_ref().map(|b|b.child.id()),"loaded_build":self.loaded_path,"sha256":self.loaded_hash,"candidate":self.candidate(),"reloads":self.reloads,"last_error":self.error,"startup":"sob demanda; catálogo/ping/runtime não iniciam interface; worker começa oculto","auto_update":"build local verificado a cada 2 s com worker ativo; não reabre interface encerrada; recarga sem pedidos e sem sessão/consentimento Android","workspace":self.workspace})
    }
}

pub fn run() -> Result<(), String> {
    let workspace = developer::from_args()?;
    let (wake, awakened) = mpsc::sync_channel(1);
    let mut runtime = Runtime {
        workspace: workspace.root().to_owned(),
        launcher: std::env::current_exe().map_err(|e| e.to_string())?,
        backend: None,
        initialize: None,
        loaded_hash: String::new(),
        loaded_path: PathBuf::new(),
        error: None,
        logs: VecDeque::new(),
        reloads: 0,
        backend_version: None,
        loaded_stamp: SystemTime::UNIX_EPOCH,
        tools: json!({"tools":mcp::tools()}),
        observed: None,
        failed_hash: None,
        wake: wake.clone(),
    };
    let (tx, input) = mpsc::sync_channel(16);
    thread::spawn(move || read_lines(io::stdin(), tx, 8 * 1024 * 1024, wake, true));
    let mut output = io::stdout();
    let mut ready = false;
    let mut pending = Pending::default();
    let mut checked = Instant::now();
    loop {
        let mut backend_dead = false;
        if let Some(backend) = &mut runtime.backend {
            let mut output_closed = false;
            loop {
                match backend.output.try_recv() {
                    Ok(message) => pending.forward(message, &mut output)?,
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        output_closed = true;
                        break;
                    }
                }
            }
            let exited = backend
                .child
                .try_wait()
                .map_err(|e| e.to_string())?
                .is_some();
            if output_closed || exited {
                if !output_closed {
                    let drain_deadline = Instant::now() + Duration::from_millis(250);
                    while let Some(remaining) =
                        drain_deadline.checked_duration_since(Instant::now())
                    {
                        if remaining.is_zero() {
                            break;
                        }
                        match backend
                            .output
                            .recv_timeout(remaining.min(Duration::from_millis(20)))
                        {
                            Ok(message) => pending.forward(message, &mut output)?,
                            Err(mpsc::RecvTimeoutError::Timeout) => {}
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    }
                }
                backend_dead = true;
            }
        }
        if backend_dead {
            runtime.backend = None;
            runtime.backend_version = None;
            runtime.log("Interface encerrada; transporte disponível. Consultas de conexão não reabrem a janela.");
            for (_, id) in pending.ids.drain() {
                send(
                    &mut output,
                    &failure(
                        id,
                        "Interface encerrou durante a operação; resultado desconhecido. O pedido não foi repetido.",
                    ),
                )?;
            }
        }
        if ready
            && runtime.backend.is_some()
            && pending.ids.is_empty()
            && checked.elapsed() >= BUILD_INTERVAL
        {
            checked = Instant::now();
            if !runtime.loaded_hash.is_empty()
                && let Some(hash) = runtime.newer_build()
            {
                if let Err(error) = runtime.reload() {
                    if runtime.backend.is_none() {
                        runtime.failed_hash = Some(hash);
                    }
                    runtime.error = Some(error);
                } else {
                    send(
                        &mut output,
                        &json!({"jsonrpc":"2.0","method":"notifications/tools/list_changed"}),
                    )?;
                }
            }
        }
        let mut message = match input.try_recv() {
            Ok(message) => message,
            Err(mpsc::TryRecvError::Empty) => {
                // Pipes acordam o supervisor imediatamente. O prazo só acompanha
                // término do filho/build; não impõe atraso a respostas prontas.
                if runtime.backend.is_some() {
                    let _ = awakened.recv_timeout(pending.wait_timeout(checked.elapsed()));
                } else {
                    let _ = awakened.recv();
                }
                continue;
            }
            Err(mpsc::TryRecvError::Disconnected) => break,
        };
        if message.get("jsonrpc") == Some(&json!("2.0"))
            && message.get("error").is_some_and(|e| e["code"] == -32700)
            && message.get("method").is_none()
        {
            send(&mut output, &message)?;
            continue;
        }
        if !mcp::valid_request(&message) {
            send(
                &mut output,
                &json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Requisição JSON-RPC inválida."}}),
            )?;
            continue;
        }
        let id = message.get("id").cloned();
        if id
            .as_ref()
            .is_some_and(|id| pending.worker_id(id).is_some())
        {
            send(
                &mut output,
                &json!({"jsonrpc":"2.0","id":id,"error":{"code":-32600,"message":"ID de requisição já em andamento."}}),
            )?;
            continue;
        }
        let method = message["method"].as_str().unwrap_or_default();
        if id.is_none() && !method.starts_with("notifications/") {
            continue;
        }
        if method == "ping" {
            if let Some(id) = id {
                send(&mut output, &result(id, json!({})))?;
            }
            continue;
        }
        if method == "initialize" && runtime.initialize.is_none() {
            let version = mcp::initialize_protocol(&message["params"]);
            if version.is_none() {
                send(
                    &mut output,
                    &json!({"jsonrpc":"2.0","id":id,"error":{"code":-32602,"message":"initialize inválido"}}),
                )?;
                continue;
            }
            runtime.initialize = Some(message["params"].clone());
            send(
                &mut output,
                &result(
                    id.unwrap(),
                    json!({"protocolVersion":version.unwrap(),"capabilities":{"tools":{"listChanged":true}},"serverInfo":{"name":"vectrascg-dev","version":env!("CARGO_PKG_VERSION")},"instructions":"MCP inicia em segundo plano. Catálogo e ping não abrem interface. Preview/captura ou consentimento abrem a janela sob demanda. Supervisor mantém stdio durante recargas seguras. Use vectra_dev_runtime, vectra_dev_reload e vectra_dev_lifecycle para diagnóstico. Autorização Android continua manual."}),
                ),
            )?;
            continue;
        }
        if method == "notifications/initialized" && id.is_none() && runtime.initialize.is_some() {
            ready = true;
            continue;
        }
        if !ready {
            if let Some(id) = id {
                send(
                    &mut output,
                    &json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":"Conclua initialize e notifications/initialized"}}),
                )?;
            }
            continue;
        }
        if method == "tools/list" {
            // Clientes consultam o catálogo ao abrir/reconectar. Isso não pede uma janela.
            send(
                &mut output,
                &result(id.unwrap_or(Value::Null), runtime.tools.clone()),
            )?;
            continue;
        }
        let name = message["params"]["name"].as_str().unwrap_or_default();
        let empty_args = json!({});
        let arguments = message["params"].get("arguments").unwrap_or(&empty_args);
        if method == "tools/call"
            && matches!(
                name,
                "vectra_dev_runtime" | "vectra_dev_reload" | "vectra_dev_lifecycle"
            )
        {
            let Some(id) = id else { continue };
            if !arguments.as_object().is_some_and(|args| args.is_empty()) {
                send(
                    &mut output,
                    &failure(id, "arguments deve ser objeto vazio."),
                )?;
                continue;
            }
            let value = match name {
                "vectra_dev_lifecycle" => Ok(json!({"events":runtime.logs})),
                "vectra_dev_reload" if !pending.ids.is_empty() => {
                    Err("Aguarde os pedidos em andamento; nenhum será repetido.".into())
                }
                "vectra_dev_reload" => match runtime.reload() {
                    Ok(()) => {
                        send(
                            &mut output,
                            &json!({"jsonrpc":"2.0","method":"notifications/tools/list_changed"}),
                        )?;
                        Ok(runtime.snapshot())
                    }
                    Err(error) => {
                        runtime.error = Some(error.clone());
                        Err(error)
                    }
                },
                _ => Ok(runtime.snapshot()),
            };
            send(
                &mut output,
                &match value {
                    Ok(value) => result(id, mcp::text_result(value)),
                    Err(error) => failure(id, &error),
                },
            )?;
            continue;
        }
        let Some(id) = id else {
            if method.starts_with("notifications/")
                && (method != "notifications/cancelled" || pending.translate_cancel(&mut message))
                && let Some(backend) = &mut runtime.backend
                && let Some(input) = backend.input.as_mut()
                && let Err(error) = send(input, &message)
            {
                for (_, pending_id) in pending.ids.drain() {
                    send(
                        &mut output,
                        &failure(
                            pending_id,
                            &format!(
                                "Falha no transporte da interface; operação não repetida: {error}"
                            ),
                        ),
                    )?;
                }
                runtime.backend = None;
                runtime.backend_version = None;
            }
            continue;
        };
        if method != "tools/call" {
            send(
                &mut output,
                &json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Método MCP não disponível"}}),
            )?;
            continue;
        }
        if runtime.backend.is_none()
            && let Err(error) = mcp::operation(name, arguments)
        {
            send(&mut output, &failure(id, &error))?;
            continue;
        }
        let mut tools_changed = false;
        if runtime.backend.is_none() {
            match runtime.start() {
                Ok(changed) => tools_changed = changed,
                Err(error) => {
                    runtime.error = Some(error.clone());
                    runtime.log("Falha ao iniciar interface; diagnóstico disponível, próximo pedido pode tentar novamente.");
                    send(&mut output, &failure(id, &error))?;
                    continue;
                }
            }
        }
        if tools_changed {
            send(
                &mut output,
                &json!({"jsonrpc":"2.0","method":"notifications/tools/list_changed"}),
            )?;
        }
        if pending.ids.len() >= 16 {
            send(&mut output, &failure(id, "Fila MCP ocupada."))?;
            continue;
        }
        pending.register(&mut message);
        let transport = runtime
            .backend
            .as_mut()
            .and_then(|b| b.input.as_mut())
            .ok_or_else(|| "Interface encerrando; tente novamente após a saída.".to_owned())
            .and_then(|input| send(input, &message));
        if let Err(error) = transport {
            for (_, id) in pending.ids.drain() {
                send(
                    &mut output,
                    &failure(
                        id,
                        &format!(
                            "Falha no transporte da interface; operação não repetida: {error}"
                        ),
                    ),
                )?;
            }
            runtime.backend = None;
            runtime.backend_version = None;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn client_id_with_internal_prefix_receives_its_response_and_releases_the_queue() {
        let mut pending = Pending::default();
        let mut message = json!({"jsonrpc":"2.0","id":"vectra-internal-1","method":"tools/call"});
        let mut output = Vec::new();
        pending.register(&mut message);
        let response = result(message["id"].clone(), json!({"ok":true}));
        pending.forward(response, &mut output).unwrap();
        assert!(pending.ids.is_empty());
        let received: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(received["id"], "vectra-internal-1");
        assert_eq!(received["result"]["ok"], true);
    }

    #[test]
    fn cancellations_and_late_replies_do_not_cross_request_ids() {
        let mut pending = Pending::default();
        let mut first = json!({"id":"1"});
        let mut second = json!({"id":1});
        pending.register(&mut first);
        pending.register(&mut second);
        assert_ne!(first["id"], second["id"]);
        let mut cancel = json!({"method":"notifications/cancelled","params":{"requestId":1}});
        assert!(pending.translate_cancel(&mut cancel));
        assert_eq!(cancel["params"]["requestId"], second["id"]);

        let mut output = Vec::new();
        let response = result(second["id"].clone(), json!({}));
        pending.forward(response.clone(), &mut output).unwrap();
        let received: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(received["id"], 1);
        output.clear();
        cancel["params"]["requestId"] = json!(1);
        assert!(!pending.translate_cancel(&mut cancel));
        pending.forward(response, &mut output).unwrap();
        pending
            .forward(result(json!("vectra-internal-9"), json!({})), &mut output)
            .unwrap();
        assert!(output.is_empty());
        pending
            .forward(result(first["id"].clone(), json!({})), &mut output)
            .unwrap();
        let received: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(received["id"], "1");
        assert!(pending.ids.is_empty());
    }

    #[test]
    fn idle_backend_waits_for_build_deadline_and_busy_backend_checks_child_exit() {
        let mut pending = Pending::default();
        assert_eq!(
            pending.wait_timeout(Duration::from_millis(250)),
            Duration::from_millis(1750)
        );
        assert_eq!(pending.wait_timeout(Duration::from_secs(3)), Duration::ZERO);
        pending.register(&mut json!({"id":1}));
        assert_eq!(
            pending.wait_timeout(Duration::from_secs(3)),
            Duration::from_millis(20)
        );
    }

    #[test]
    fn reader_limits_messages_and_preserves_protocol_values() {
        let (tx, rx) = mpsc::sync_channel(2);
        let (wake, awakened) = mpsc::sync_channel(1);
        read_lines(&b"{\"id\":1}\n{\"id\":2}\n"[..], tx, 32, wake.clone(), true);
        assert!(awakened.try_recv().is_ok());
        assert_eq!(rx.recv().unwrap()["id"], 1);
        assert_eq!(rx.recv().unwrap()["id"], 2);
        let (tx, rx) = mpsc::sync_channel(1);
        read_lines(&b"xxxxxxxxxxxxxxxx\n"[..], tx, 8, wake, true);
        assert!(awakened.try_recv().is_ok());
        let oversize = rx.recv().unwrap();
        assert_eq!(oversize["error"]["code"], -32700);
        assert!(rx.recv().is_err());
    }
    #[test]
    fn internal_rpc_ids_are_filtered_and_old_runtime_copies_pruned() {
        assert!(is_internal_id(
            &json!({"jsonrpc":"2.0","id":"vectra-internal-1","result":{}})
        ));
        assert!(!is_internal_id(
            &json!({"jsonrpc":"2.0","id":1,"result":{}})
        ));
        let fixture = crate::test_support::Fixture::new();
        let runtime_dir = fixture.dir.join("runtime");
        fs::create_dir(&runtime_dir).unwrap();
        for name in ["old1", "old2", "old3", "keep"] {
            let dir = runtime_dir.join(name);
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("marker.txt"), name).unwrap();
            std::thread::sleep(Duration::from_millis(15));
        }
        Runtime::prune_runtime_copies(&runtime_dir, "keep");
        assert!(runtime_dir.join("keep").is_dir());
        let remaining = fs::read_dir(&runtime_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name() != "keep")
            .count();
        assert_eq!(remaining, 2);
    }
}
