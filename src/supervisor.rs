//! O transporte mantém stdio. Cada supervisor e seu worker usam a mesma cópia por hash.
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
const REJECTED_BUILD: &str = "Build incompatível ou inválido. Supervisor anterior mantido.";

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
    relay: bool,
    transport_pid: u32,
    swaps: u64,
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
    fn candidate(&self) -> (PathBuf, Option<fs::Metadata>) {
        let metadata = |p: &Path| {
            fs::symlink_metadata(p)
                .ok()
                .filter(|m| m.is_file() && !fs_support::is_link(m))
        };
        let launcher = metadata(&self.launcher);
        let target = self.workspace.join("target");
        let release = target.join("release");
        let build = release.join("vectra-dev-mcp.exe");
        if build != self.launcher
            && [&target, &release].iter().all(|p| {
                fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !fs_support::is_link(&m))
            })
            && let Some(candidate) = metadata(&build)
            && let Ok(stamp) = candidate.modified()
            && launcher
                .as_ref()
                .and_then(|m| m.modified().ok())
                .is_none_or(|t| stamp >= t)
        {
            return (build, Some(candidate));
        }
        (self.launcher.clone(), launcher)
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
            let name = entry.file_name();
            let Some(hash) = name.to_str() else {
                continue;
            };
            if hash == keep_hash || hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit())
            {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir()
                && !fs_support::is_link(&meta)
                && let Ok(worker) = fs::symlink_metadata(path.join("vectra-worker.exe"))
                && worker.is_file()
                && !fs_support::is_link(&worker)
                && let Ok(stamp) = worker.modified()
            {
                dirs.push((stamp, path));
            }
        }
        dirs.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (_, path) in dirs.into_iter().skip(2) {
            // Não remova arquivos alheios nem estágios de outro transporte.
            if fs::remove_file(path.join("vectra-worker.exe")).is_ok() {
                let _ = fs::remove_dir(path);
            }
        }
    }
    fn stage(hash: &str, bytes: &[u8]) -> Result<PathBuf, String> {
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
        let directory = root.join(hash);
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
                file.write_all(bytes)
                    .and_then(|_| file.sync_all())
                    .map_err(|e| e.to_string())?;
                drop(file);
                if let Err(error) = fs_support::replace_file(&temp, &worker)
                    && Self::fingerprint(&worker).map(|v| v.0).ok().as_deref() != Some(hash)
                {
                    return Err(error.to_string());
                }
                Ok(())
            })();
            let _ = fs::remove_file(&temp);
            staged?;
        }
        Self::prune_runtime_copies(&root, hash);
        Ok(worker)
    }

    fn spawn(&self, worker: &Path) -> Result<(Backend, Value, Value), String> {
        let mut command = process::command(worker);
        if !self.relay && self.transport_pid != 0 {
            // Informação de exibição, nunca uma autorização.
            command.env("VECTRA_MCP_SUPERVISOR_UPDATES", self.swaps.to_string());
        }
        let role = if self.relay {
            "--mcp-supervisor"
        } else {
            "--mcp-worker"
        };
        command
            .args([role, "--workspace"])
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
        if handshake["protocolVersion"].as_str()
            != self.initialize.as_ref().and_then(mcp::initialize_protocol)
            || !handshake["serverInfo"]["version"].is_string()
        {
            return Err("O build não confirmou o protocolo MCP negociado.".into());
        }
        send(
            backend.input.as_mut().unwrap(),
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        )?;
        let new_tools = backend.rpc("tools/list", json!({}))?;
        if !new_tools["tools"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
        {
            return Err("Catálogo MCP do novo build inválido.".into());
        }
        Ok((backend, handshake, new_tools))
    }

    fn start(&mut self) -> Result<bool, String> {
        if self.relay {
            let (candidate, _) = self.candidate();
            return self.swap(&candidate, None).or_else(|err| {
                if candidate == self.launcher {
                    return Err(err);
                }
                let rejected = self.failed_hash.clone();
                let launcher = self.launcher.clone();
                let changed = self.swap(&launcher, None)?;
                self.reject(rejected);
                self.error = Some(err);
                Ok(changed)
            });
        }
        // Uma compilação durante a sessão não pode misturar versões.
        let pinned = std::env::current_exe().map_err(|e| e.to_string())?;
        let (backend, handshake, new_tools) = self.spawn(&pinned)?;
        self.backend_version = handshake["serverInfo"]["version"]
            .as_str()
            .map(str::to_owned);
        let tools_changed = new_tools != self.tools;
        self.tools = new_tools;
        self.backend = Some(backend);
        // Reiniciar o worker não resolve uma rejeição da ponte por hash.
        self.error = self.failed_hash.as_ref().map(|_| REJECTED_BUILD.to_owned());
        self.log("Interface MCP iniciada e cliente restaurado.");
        Ok(tools_changed)
    }

    // Testa o candidato antes de pedir o encerramento do processo anterior.
    // A fila externa continua limitada e nenhum pedido de cliente é reenviado.
    fn swap(&mut self, source: &Path, expected: Option<&str>) -> Result<bool, String> {
        let (hash, bytes, stamp) = Self::fingerprint(source)?;
        if expected.is_some_and(|wanted| wanted != hash) {
            return Err("Build mudou durante a leitura.".into());
        }
        self.failed_hash = Some(hash.clone());
        let path = Self::stage(&hash, &bytes)?;
        drop(bytes);
        let (mut next, _, catalog) = self.spawn(&path)?;
        let swaps = self.swaps + u64::from(self.backend.is_some());
        let ack = next.rpc(
            "vectra/attach",
            json!({
                "transport_pid":std::process::id(),"supervisor_updates":swaps,
                "source":source,"sha256":hash,"launcher":self.launcher,"stamp":stamp
            }),
        )?;
        if ack["supervisor_pid"] != next.child.id() {
            return Err("O novo supervisor não confirmou sua identidade.".into());
        }
        self.failed_hash = None;
        if let Some(old) = &mut self.backend {
            let retired = old.rpc("vectra/retire", json!({}))?;
            if retired["ready"] != true {
                return Err("Recarga adiada por uma sessão ou operação ativa.".into());
            }
            // O supervisor validado começa sem UI. Restaura apenas o estado técnico.
            self.failed_hash = Some(hash.clone());
            if next.rpc("vectra/resume", retired)?["ready"] != true {
                return Err("Novo supervisor não confirmou a transição.".into());
            }
        }
        let changed = self.tools != catalog;
        self.backend = Some(next);
        self.tools = catalog;
        self.swaps = swaps;
        self.loaded_stamp = stamp;
        self.loaded_hash = hash;
        self.loaded_path = source.to_owned();
        self.failed_hash = None;
        self.error = None;
        Ok(changed)
    }
    fn reject(&mut self, hash: Option<String>) {
        self.failed_hash = hash;
        if let Some(old) = &mut self.backend {
            let _ = old.rpc("vectra/rejected", json!({"sha256":self.failed_hash}));
        }
    }

    // A sondagem é somente leitura. O ACK final do worker revalida o estado
    // e impede que uma sessão seja iniciada entre a confirmação e a saída.
    fn idle(&mut self) -> bool {
        let Some(backend) = &mut self.backend else {
            return true;
        };
        if self.relay {
            backend
                .rpc("vectra/ready", json!({}))
                .is_ok_and(|v| v["ready"] == true)
        } else {
            backend
                .rpc(
                    "tools/call",
                    json!({"name":"vectra_dev_diagnostics","arguments":{}}),
                )
                .is_ok_and(|v| v["structuredContent"]["mcp"]["reload_ready"] == true)
        }
    }

    // Só o pipe do transporte pode chegar aqui. IDs externos são remapeados.
    fn control(&mut self, method: &str, params: &Value, empty: bool) -> Value {
        match method {
            "vectra/attach" if self.transport_pid == 0 && self.backend.is_none() => {
                let (Some(pid), Some(source), Some(launcher), Some(hash), Ok(stamp)) = (
                    params["transport_pid"]
                        .as_u64()
                        .and_then(|id| u32::try_from(id).ok()),
                    params["source"].as_str(),
                    params["launcher"].as_str(),
                    params["sha256"].as_str(),
                    serde_json::from_value::<SystemTime>(params["stamp"].clone()),
                ) else {
                    return json!({"ready":false});
                };
                self.transport_pid = pid;
                self.swaps = params["supervisor_updates"].as_u64().unwrap_or_default();
                self.launcher = launcher.into();
                self.loaded_path = source.into();
                self.loaded_hash = hash.into();
                self.loaded_stamp = stamp;
                json!({"supervisor_pid":std::process::id()})
            }
            "vectra/ready" => json!({"ready":empty && self.idle()}),
            "vectra/retire" if empty => {
                let had_backend = self.backend.is_some();
                json!({"ready":self.stop_worker().is_ok(),"reloads":self.reloads+1,"had_backend":had_backend})
            }
            "vectra/resume" if self.transport_pid != 0 && self.backend.is_none() => {
                self.reloads = params["reloads"].as_u64().unwrap_or_default();
                if params["had_backend"] == true && self.start().is_err() {
                    return json!({"ready":false});
                }
                self.log("Supervisor atualizado na mesma conexão. Nenhuma operação repetida.");
                json!({"ready":true})
            }
            "vectra/rejected" => {
                self.failed_hash = params["sha256"].as_str().map(str::to_owned);
                self.error = Some(REJECTED_BUILD.into());
                self.log("Atualização recusada. Aguardando outro build.");
                json!({})
            }
            _ => json!({"ready":false}),
        }
    }
    fn newer_build(&mut self, candidate: &Path, metadata: Option<fs::Metadata>) -> Option<String> {
        let metadata = metadata?;
        let stamp = metadata.modified().ok()?;
        if stamp <= self.loaded_stamp {
            return None;
        }
        let unchanged = self.observed.as_ref().is_some_and(|(path, len, time, _)| {
            path == candidate && *len == metadata.len() && *time == stamp
        });
        if !unchanged {
            let hash = Self::fingerprint(candidate).ok()?.0;
            self.observed = Some((candidate.to_owned(), metadata.len(), stamp, hash));
        }
        self.observed
            .as_ref()
            .map(|(_, _, _, hash)| hash)
            .filter(|&hash| hash != &self.loaded_hash && Some(hash) != self.failed_hash.as_ref())
            .cloned()
    }
    fn stop_worker(&mut self) -> Result<(), String> {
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
        Ok(())
    }
    fn reload(&mut self) -> Result<(), String> {
        if self.backend.is_none() {
            self.log("Interface fechada; o próximo pedido usará o build mais recente.");
            return Ok(());
        }
        self.stop_worker()?;
        let _ = self.start()?;
        self.reloads += 1;
        self.log("Build recarregado sem encerrar o transporte da IA.");
        Ok(())
    }
    fn snapshot(&mut self) -> Value {
        let (candidate, metadata) = self.candidate();
        let update = self.newer_build(&candidate, metadata).is_some();
        json!({
            "transport_pid":self.transport_pid,"supervisor_updates":self.swaps,
            "supervisor_version":env!("CARGO_PKG_VERSION"),"supervisor_pid":std::process::id(),
            "backend_pid":self.backend.as_ref().map(|b|b.child.id()),"backend_version":self.backend_version,
            "update_available":update,"loaded_build":self.loaded_path,"sha256":self.loaded_hash,
            "candidate":candidate,"reloads":self.reloads,"last_error":self.error,
            "startup":"Catálogo, ping e runtime não abrem janela. O worker começa oculto.",
            "auto_update":"Supervisor e worker usam o mesmo build local. Verificação a cada 2 s, troca quando livre, sem reabrir a janela.",
            "workspace":self.workspace
        })
    }
}

pub fn run() -> Result<(), String> {
    let workspace = developer::from_args()?;
    let (wake, awakened) = mpsc::sync_channel(1);
    let mut runtime = Runtime {
        relay: std::env::args_os().nth(1).as_deref()
            != Some(std::ffi::OsStr::new("--mcp-supervisor")),
        transport_pid: 0,
        swaps: 0,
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
        if runtime.relay
            && ready
            && runtime.backend.is_some()
            && pending.ids.is_empty()
            && checked.elapsed() >= BUILD_INTERVAL
        {
            checked = Instant::now();
            let (candidate, metadata) = runtime.candidate();
            if !runtime.loaded_hash.is_empty()
                && let Some(hash) = runtime.newer_build(&candidate, metadata)
                && runtime.idle()
            {
                // A sondagem pode demorar. Revalide a origem e o hash antes da troca.
                let (source, _) = runtime.candidate();
                if let Err(error) = runtime.swap(&source, Some(&hash)) {
                    if runtime.failed_hash.as_ref() == Some(&hash) {
                        runtime.reject(Some(hash));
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
                if runtime.backend.is_some() && (runtime.relay || !pending.ids.is_empty()) {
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
        if !runtime.relay && method.starts_with("vectra/") && is_internal_id(&message) {
            let value = runtime.control(method, &message["params"], pending.ids.is_empty());
            send(&mut output, &result(id.unwrap(), value))?;
            continue;
        }
        if !runtime.relay && method == "tools/list" {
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
        if !runtime.relay
            && method == "tools/call"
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
        if method != "tools/call" && !(runtime.relay && method == "tools/list") {
            send(
                &mut output,
                &json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Método MCP não disponível"}}),
            )?;
            continue;
        }
        if !runtime.relay
            && runtime.backend.is_none()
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
    fn internal_rpc_ids_are_filtered() {
        assert!(is_internal_id(
            &json!({"jsonrpc":"2.0","id":"vectra-internal-1","result":{}})
        ));
        assert!(!is_internal_id(
            &json!({"jsonrpc":"2.0","id":1,"result":{}})
        ));
    }

    #[test]
    fn pruning_keeps_current_and_two_newest_workers_without_deleting_other_files() {
        let fixture = crate::test_support::Fixture::new();
        let runtime_dir = fixture.dir.join("runtime");
        fs::create_dir(&runtime_dir).unwrap();
        let hash = |index| format!("{index:064x}");
        let worker = |index| runtime_dir.join(hash(index)).join("vectra-worker.exe");
        for index in 0..5 {
            let dir = runtime_dir.join(hash(index));
            fs::create_dir(&dir).unwrap();
            let file = fs::File::create(worker(index)).unwrap();
            file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + index))
                .unwrap();
        }
        let marker = runtime_dir.join(hash(1)).join("preserve.txt");
        fs::write(&marker, "preservado").unwrap();
        let other = runtime_dir.join("external");
        fs::create_dir(&other).unwrap();
        fs::write(other.join("vectra-worker.exe"), "outro").unwrap();

        Runtime::prune_runtime_copies(&runtime_dir, &hash(0));
        assert!(worker(0).is_file());
        assert!(!worker(1).exists());
        assert!(!runtime_dir.join(hash(2)).exists());
        assert!(worker(3).is_file());
        assert!(worker(4).is_file());
        assert_eq!(fs::read_to_string(marker).unwrap(), "preservado");
        assert_eq!(
            fs::read_to_string(other.join("vectra-worker.exe")).unwrap(),
            "outro"
        );
    }
}
