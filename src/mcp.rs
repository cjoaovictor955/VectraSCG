//! MCP stdio local. JSON-RPC limitado, execução serial e consentimento fora do protocolo.
use crate::{
    automation::{Action, Outcome},
    commands,
    developer::{self, Workspace},
    device::{Data, Launcher, Query, Setting},
    files::Destination,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{self, BufRead, Read, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

const PROTOCOL: &str = "2025-11-25";

pub(crate) fn valid_request(request: &Value) -> bool {
    request.is_object()
        && request["jsonrpc"] == "2.0"
        && request["method"].as_str().is_some_and(|m| !m.is_empty())
        && !request.as_object().unwrap().contains_key("result")
        && !request.as_object().unwrap().contains_key("error")
        && request
            .get("id")
            .is_none_or(|id| id.is_string() || id.is_i64() || id.is_u64())
}
pub(crate) fn initialize_protocol(params: &Value) -> Option<&str> {
    let version = params["protocolVersion"].as_str()?;
    params["clientInfo"]["name"].as_str()?;
    params["clientInfo"]["version"].as_str()?;
    params["capabilities"].as_object()?;
    Some(
        if [PROTOCOL, "2025-06-18", "2025-03-26", "2024-11-05"].contains(&version) {
            version
        } else {
            PROTOCOL
        },
    )
}
fn request_repaint(target: &Arc<Mutex<Option<eframe::egui::Context>>>) {
    let ctx = target.lock().unwrap().clone();
    if let Some(ctx) = ctx {
        ctx.request_repaint();
    }
}
const MAX_LINE: u64 = 8 * 1024 * 1024;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewPage {
    Mirror,
    Connections,
    Commands,
    Gestures,
    Broken,
    Privacy,
    Settings,
    Files,
    Device,
    Mcp,
    History,
    Ai,
    AiChat,
    Quick,
}
impl PreviewPage {
    pub const ALL: [Self; 14] = [
        Self::Mirror,
        Self::Connections,
        Self::Commands,
        Self::Gestures,
        Self::Broken,
        Self::Privacy,
        Self::Settings,
        Self::Files,
        Self::Device,
        Self::Mcp,
        Self::History,
        Self::Ai,
        Self::AiChat,
        Self::Quick,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mirror => "mirror",
            Self::Connections => "connections",
            Self::Commands => "commands",
            Self::Gestures => "gestures",
            Self::Broken => "broken",
            Self::Privacy => "privacy",
            Self::Settings => "settings",
            Self::Files => "files",
            Self::Device => "device",
            Self::Mcp => "mcp",
            Self::History => "history",
            Self::Ai => "ai",
            Self::AiChat => "ai_chat",
            Self::Quick => "quick",
        }
    }
    fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.as_str() == name)
    }
}
pub(crate) fn valid_preview_design(id: &str) -> bool {
    matches!(id, "auto" | "gallery") || crate::phones::DESIGNS.iter().any(|design| design.id == id)
}
pub struct PreviewOptions {
    pub page: PreviewPage,
    pub compact: Option<bool>,
    pub design: Option<String>,
    pub viewport: Option<[u32; 2]>,
    pub landscape: Option<bool>,
}

pub enum Operation {
    Runtime,
    Diagnostics,
    Reload,
    Dev(developer::Action),
    CaptureUi,
    Ui(PreviewOptions),
    Status,
    Devices,
    RequestSession(String),
    End(u64),
    Transfers(u64),
    CancelTransfers(u64),
    Remote { session: u64, action: Action },
}
impl Operation {
    pub fn needs_window(&self) -> bool {
        matches!(
            self,
            Self::Ui(_) | Self::CaptureUi | Self::RequestSession(_)
        )
    }
}
pub struct Call {
    pub operation: Operation,
    pub cancelled: Arc<AtomicBool>,
    pub reply: mpsc::Sender<Result<Value, String>>,
}
pub struct Endpoint {
    pub supervisor_updates: Option<u64>,
    pub workspace: PathBuf,
    pub calls: mpsc::Receiver<Call>,
    pub alive: Arc<AtomicBool>,
    pub connection: Arc<Mutex<ConnectionInfo>>,
    pub repaint: Arc<Mutex<Option<eframe::egui::Context>>>,
}

#[derive(Clone, Default)]
pub struct ConnectionInfo {
    pub client: Option<ClientInfo>,
    pub protocol: Option<String>,
    pub ready: bool,
}
#[derive(Clone)]
pub struct ClientInfo {
    pub name: String,
    pub title: Option<String>,
    pub version: String,
}
impl ClientInfo {
    fn from_initialize(info: &Value) -> Self {
        // Identidade declarada pelo cliente, nunca instruções nem identidade autenticada.
        let clean = |value: &Value| -> String {
            value
                .as_str()
                .unwrap_or_default()
                .chars()
                .filter(|c| {
                    !c.is_control()
                        && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                })
                .take(120)
                .collect::<String>()
                .trim()
                .to_owned()
        };
        let title = clean(&info["title"]);
        Self {
            name: clean(&info["name"]),
            title: (!title.is_empty()).then_some(title),
            version: clean(&info["version"]),
        }
    }
    pub fn label(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.name)
    }
}
pub fn start(ctx: Option<eframe::egui::Context>, workspace: Arc<Workspace>) -> Endpoint {
    let root = workspace.root().to_path_buf();
    let (tx, calls) = mpsc::sync_channel(16);
    let alive = Arc::new(AtomicBool::new(true));
    let running = alive.clone();
    let connection = Arc::new(Mutex::new(ConnectionInfo::default()));
    let shared = connection.clone();
    let repaint = Arc::new(Mutex::new(ctx));
    let ctx = repaint.clone();
    thread::spawn(move || {
        serve(
            io::stdin().lock(),
            io::stdout(),
            tx,
            ctx,
            running,
            workspace,
            shared,
        );
    });
    Endpoint {
        supervisor_updates: std::env::var("VECTRA_MCP_SUPERVISOR_UPDATES")
            .ok()
            .and_then(|v| v.parse().ok()),
        calls,
        alive,
        workspace: root,
        connection,
        repaint,
    }
}

fn schema(properties: Value, required: &[&str]) -> Value {
    json!({"type":"object","properties":properties,"required":required,"additionalProperties":false})
}
pub fn tools() -> &'static [Value] {
    static CATALOG: OnceLock<Vec<Value>> = OnceLock::new();
    CATALOG.get_or_init(build_tools).as_slice()
}
fn build_tools() -> Vec<Value> {
    let session = json!({"type":"integer","minimum":0,"description":"session_id retornado por vectra_status; invalida ao encerrar/trocar sessão"});
    let mut list = Vec::new();
    let mut add = |name, description, properties, required: &[&str], read_only: bool| {
        list.push(json!({"name":name,"description":description,"inputSchema":schema(properties,required),"annotations":{"readOnlyHint":read_only,"destructiveHint":!read_only,"openWorldHint":true}}))
    };
    for (name, description, read_only) in [
        (
            "vectra_dev_runtime",
            "Transporte, supervisor, interface, hash do build, trocas automáticas e atualização pendente.",
            true,
        ),
        (
            "vectra_dev_reload",
            "Reinicia a interface ativa no build do supervisor, sem perder stdio. A troca de build é automática quando livre.",
            false,
        ),
        (
            "vectra_dev_lifecycle",
            "Últimos eventos limitados do supervisor; não contém telas, comandos digitados ou stderr Android.",
            true,
        ),
    ] {
        add(name, description, json!({}), &[], read_only);
    }
    add(
        "vectra_dev_diagnostics",
        "Resumo técnico sem identificadores, caminhos, logs brutos ou conteúdo Android.",
        json!({}),
        &[],
        true,
    );
    add(
        "vectra_dev_search",
        "Busca literal em um arquivo permitido do workspace, até 2 MiB. Até 50 linhas com número e SHA-256; sem regex.",
        json!({"path":{"type":"string"},"query":{"type":"string","minLength":1,"maxLength":256},"case_sensitive":{"type":"boolean"}}),
        &["path", "query"],
        true,
    );
    add(
        "vectra_dev_tree",
        "DESENVOLVEDOR: árvore ordenada de caminhos relativos. Omita path para a raiz. Continue com offset igual a next_offset. Reduza max_depth ou escolha uma subpasta acima de 5.000 entradas.",
        json!({
            "path":{"type":"string","maxLength":32768,"default":""},
            "max_depth":{"type":"integer","minimum":1,"maximum":8,"default":3},
            "offset":{"type":"integer","minimum":0,"maximum":5000,"default":0},
            "limit":{"type":"integer","minimum":1,"maximum":500,"default":100}
        }),
        &[],
        true,
    );
    add(
        "vectra_dev_read_range",
        "DESENVOLVEDOR: lê linhas completas de arquivo UTF-8 de até 2 MiB, a partir de 1, até 64 KiB por página. Continue com start_line igual a next_line e expected_sha256 igual ao sha256 do arquivo.",
        json!({
            "path":{"type":"string","minLength":1,"maxLength":32768},
            "start_line":{"type":"integer","minimum":1,"maximum":2097152,"default":1},
            "limit":{"type":"integer","minimum":1,"maximum":500,"default":100},
            "expected_sha256":{"type":"string","pattern":"^[0-9a-f]{64}$"}
        }),
        &["path"],
        true,
    );
    add(
        "vectra_dev_files",
        "DESENVOLVEDOR: lista um diretório relativo do workspace explícito; omite caches, segredos e links.",
        json!({"path":{"type":"string"}}),
        &["path"],
        true,
    );
    add(
        "vectra_dev_read",
        "DESENVOLVEDOR: lê arquivo UTF-8 de até 2 MiB e retorna SHA-256 para edição precisa.",
        json!({"path":{"type":"string","minLength":1}}),
        &["path"],
        true,
    );
    add(
        "vectra_dev_write",
        "DESENVOLVEDOR: substitui/cria código no workspace. Exige sha256 da leitura anterior ou 'missing' para arquivo novo; escrita temporária e substituição. Pode mudar todo o código do produto. Não modifica a instância já compilada.",
        json!({"path":{"type":"string","minLength":1},"content":{"type":"string","maxLength":2097152},"expected_sha256":{"type":"string"}}),
        &["path", "content", "expected_sha256"],
        false,
    );
    add(
        "vectra_dev_cargo",
        "DESENVOLVEDOR: executa Cargo check/test/clippy/build/fmt no workspace. fmt altera fontes. Build scripts e testes executam código com as permissões do desenvolvedor; use cliente confiável. Não executa testes físicos ignorados.",
        json!({"command":{"type":"string","enum":["check","test","clippy","build","fmt"]},"release":{"type":"boolean"}}),
        &["command"],
        false,
    );
    add(
        "vectra_dev_ui",
        "DESENVOLVEDOR: abre a janela de preview sob demanda e seleciona página, modo compacto e chassi. Não concede acesso Android nem aceita confirmação de sessão.",
        json!({"page":{"type":"string","enum":PreviewPage::ALL.map(PreviewPage::as_str)},"compact":{"type":"boolean"},"design":{"type":"string"},"landscape":{"type":"boolean"},"viewport":{"type":"object","properties":{"width":{"type":"integer","minimum":240,"maximum":3840},"height":{"type":"integer","minimum":180,"maximum":2160}},"required":["width","height"],"additionalProperties":false}}),
        &["page"],
        false,
    );
    add(
        "vectra_dev_capture",
        "DESENVOLVEDOR: abre o preview sob demanda e retorna PNG do framebuffer egui da própria interface, sem capturar monitor Windows. Não inclui janela SDL sobreposta do Android, menus nativos ou diálogos do Windows. Não salva imagem.",
        json!({}),
        &[],
        true,
    );
    add(
        "vectra_status",
        "Estado do VectraSCG, permissões MCP e sessão atual. Não autoriza acesso.",
        json!({}),
        &[],
        true,
    );
    add(
        "vectra_devices",
        "Retorna o último snapshot ADB e solicita atualização assíncrona. Consulte novamente após a descoberta.",
        json!({}),
        &[],
        true,
    );
    add(
        "vectra_request_session",
        "Solicita consentimento humano na janela VectraSCG-MCP para um serial exato da lista. Não inicia nem aprova o controle.",
        json!({"serial":{"type":"string","minLength":1,"maxLength":256}}),
        &["serial"],
        false,
    );
    add(
        "vectra_end_session",
        "Encerra a sessão local e invalida comandos; não revoga confiança ADB.",
        json!({"session_id":session}),
        &["session_id"],
        false,
    );
    add(
        "vectra_command",
        "Lista permitida com voltar, inicio, recentes, mídia, teclado, cima, baixo, esquerda, direita, tab, esc, enter, apagar (backspace) e delete. Toque, arraste e texto ASCII exigem SDK. Êxito confirma só o envio.",
        json!({"session_id":session,"command":{"type":"string","minLength":1,"maxLength":1200}}),
        &["session_id", "command"],
        false,
    );
    for (name, description) in [
        (
            "vectra_overview",
            "Consulta bateria, memória, armazenamento e versão Android.",
        ),
        (
            "vectra_apps",
            "Lista atividades do lançador do usuário atual; não lê conteúdo dos apps.",
        ),
    ] {
        add(
            name,
            description,
            json!({"session_id":session}),
            &["session_id"],
            true,
        );
    }
    add(
        "vectra_open_app",
        "Abre uma atividade por componente validado (pacote/classe). Exige controle autorizado.",
        json!({"session_id":session,"component":{"type":"string","maxLength":1025}}),
        &["session_id", "component"],
        false,
    );
    add(
        "vectra_settings",
        "Abre uma tela fixa de configurações. Não altera preferências nem concede permissões.",
        json!({"session_id":session,"page":{"type":"string","enum":["general","wifi","bluetooth","display","sound","battery","storage","apps","accessibility","about","keyboard"]}}),
        &["session_id", "page"],
        false,
    );
    add(
        "vectra_screen",
        "Captura PNG do Android autorizado e envia ao cliente MCP. Requer permissão de imagem separada; não captura monitor Windows, não grava arquivo. Telas protegidas podem sair pretas.",
        json!({"session_id":session}),
        &["session_id"],
        true,
    );
    add(
        "vectra_upload",
        "Enfileira cópias de caminhos absolutos do PC ao Android. Exige permissão MCP de arquivos e controle; APK é apenas copiado. Retorno confirma fila, acompanhe em vectra_transfers.",
        json!({"session_id":session,"paths":{"type":"array","minItems":1,"maxItems":512,"items":{"type":"string","maxLength":32768}},"destination":{"type":"string","enum":["downloads","pictures","documents"]}}),
        &["session_id", "paths", "destination"],
        false,
    );
    add(
        "vectra_transfers",
        "Consulta progresso da fila. Não lê conteúdo dos arquivos.",
        json!({"session_id":session}),
        &["session_id"],
        true,
    );
    add(
        "vectra_cancel_transfers",
        "Cancela a fila gerenciada. Cópias concluídas ou parciais podem permanecer no Android.",
        json!({"session_id":session}),
        &["session_id"],
        false,
    );
    list
}

pub(crate) fn operation(name: &str, args: &Value) -> Result<Operation, String> {
    let definition = tools()
        .iter()
        .find(|t| t["name"] == name)
        .ok_or("Ferramenta MCP desconhecida.")?;
    let object = args.as_object().ok_or("arguments deve ser objeto.")?;
    let properties = definition["inputSchema"]["properties"].as_object().unwrap();
    if object.keys().any(|key| !properties.contains_key(key)) {
        return Err("Argumento MCP desconhecido.".into());
    }
    let text = |key: &str, max| {
        args[key]
            .as_str()
            .filter(|v| !v.is_empty() && v.len() <= max)
            .ok_or_else(|| format!("Argumento {key} inválido."))
    };
    let session = || {
        args["session_id"]
            .as_u64()
            .ok_or("session_id inválido.".to_owned())
    };
    let page_number = |key: &str| {
        let spec = &properties[key];
        let value = args.get(key).unwrap_or(&spec["default"]).as_u64();
        match (value, spec["minimum"].as_u64(), spec["maximum"].as_u64()) {
            (Some(n), Some(min), Some(max)) if (min..=max).contains(&n) => {
                usize::try_from(n).map_err(|_| format!("Argumento {key} fora dos limites."))
            }
            _ => Err(format!("Argumento {key} inválido.")),
        }
    };
    Ok(match name {
        "vectra_dev_runtime" | "vectra_dev_lifecycle" => Operation::Runtime,
        "vectra_dev_reload" => Operation::Reload,
        "vectra_dev_diagnostics" => Operation::Diagnostics,
        "vectra_dev_search" => Operation::Dev(developer::Action::Search {
            path: text("path", 32768)?.into(),
            query: text("query", 256)?.into(),
            case_sensitive: match args.get("case_sensitive") {
                None => false,
                Some(value) => value.as_bool().ok_or("case_sensitive deve ser booleano.")?,
            },
        }),
        "vectra_dev_tree" => Operation::Dev(developer::Action::Tree {
            path: match args.get("path") {
                None => String::new(),
                Some(value) => value
                    .as_str()
                    .filter(|p| p.len() <= 32768)
                    .ok_or("path inválido.")?
                    .into(),
            },
            max_depth: page_number("max_depth")?,
            offset: page_number("offset")?,
            limit: page_number("limit")?,
        }),
        "vectra_dev_read_range" => Operation::Dev(developer::Action::ReadRange {
            path: text("path", 32768)?.into(),
            start_line: page_number("start_line")?,
            limit: page_number("limit")?,
            expected: match args.get("expected_sha256") {
                None => None,
                Some(value) => Some(
                    value
                        .as_str()
                        .filter(|s| {
                            s.len() == 64 && s.bytes().all(|b| matches!(b,b'0'..=b'9'|b'a'..=b'f'))
                        })
                        .ok_or("expected_sha256 inválido.")?
                        .into(),
                ),
            },
        }),
        "vectra_dev_files" => Operation::Dev(developer::Action::Files(
            args["path"]
                .as_str()
                .filter(|p| p.len() <= 32768)
                .ok_or("path inválido.")?
                .into(),
        )),
        "vectra_dev_read" => Operation::Dev(developer::Action::Read(text("path", 32768)?.into())),
        "vectra_dev_write" => Operation::Dev(developer::Action::Write {
            path: text("path", 32768)?.into(),
            content: args["content"]
                .as_str()
                .filter(|s| s.len() <= 2 * 1024 * 1024)
                .ok_or("content inválido.")?
                .into(),
            expected: text("expected_sha256", 64)?.into(),
        }),
        "vectra_dev_cargo" => {
            let command = text("command", 16)?;
            if !["check", "test", "clippy", "build", "fmt"].contains(&command) {
                return Err("Comando Cargo não permitido.".into());
            }
            if args.get("release").is_some_and(|v| !v.is_boolean()) {
                return Err("release deve ser booleano.".into());
            }
            Operation::Dev(developer::Action::Cargo {
                command: command.into(),
                release: args["release"].as_bool().unwrap_or(false),
            })
        }
        "vectra_dev_capture" => Operation::CaptureUi,
        "vectra_dev_ui" => {
            let page = PreviewPage::parse(text("page", 20)?).ok_or("Página desconhecida.")?;
            if args.get("compact").is_some_and(|v| !v.is_boolean())
                || args.get("design").is_some_and(|v| !v.is_string())
            {
                return Err("compact/design inválidos.".into());
            }
            if args["design"]
                .as_str()
                .is_some_and(|id| !valid_preview_design(id))
            {
                return Err("ID de chassi desconhecido.".into());
            }
            if matches!(page, PreviewPage::Quick | PreviewPage::Gestures)
                && (args["compact"] == true || args["design"] == "gallery")
            {
                return Err("Esta página exige o painel completo e a galeria fechada.".into());
            }
            let viewport = if let Some(viewport) = args.get("viewport") {
                let object = viewport.as_object().ok_or("viewport deve ser objeto.")?;
                if object.len() != 2
                    || !object.contains_key("width")
                    || !object.contains_key("height")
                {
                    return Err("viewport exige somente width e height.".into());
                }
                let width = viewport["width"]
                    .as_u64()
                    .filter(|v| (240..=3840).contains(v))
                    .ok_or("Largura de preview inválida.")?;
                let height = viewport["height"]
                    .as_u64()
                    .filter(|v| (180..=2160).contains(v))
                    .ok_or("Altura de preview inválida.")?;
                Some([width as u32, height as u32])
            } else {
                None
            };
            if args.get("landscape").is_some_and(|v| !v.is_boolean()) {
                return Err("landscape deve ser booleano.".into());
            }
            Operation::Ui(PreviewOptions {
                page,
                compact: args["compact"].as_bool(),
                design: args["design"].as_str().map(str::to_owned),
                viewport,
                landscape: args["landscape"].as_bool(),
            })
        }
        "vectra_status" => Operation::Status,
        "vectra_devices" => Operation::Devices,
        "vectra_request_session" => Operation::RequestSession(text("serial", 256)?.into()),
        "vectra_end_session" => Operation::End(session()?),
        "vectra_transfers" => Operation::Transfers(session()?),
        "vectra_cancel_transfers" => Operation::CancelTransfers(session()?),
        _ => Operation::Remote {
            session: session()?,
            action: match name {
                "vectra_command" => Action::Command(commands::parse(text("command", 1200)?)?),
                "vectra_overview" => Action::Query(Query::Overview),
                "vectra_apps" => Action::Query(Query::Apps),
                "vectra_screen" => Action::Screenshot,
                "vectra_open_app" => Action::Command(commands::DeviceCommand::Launch(
                    Launcher::parse(text("component", 1025)?).ok_or("Componente inválido.")?,
                )),
                "vectra_settings" => {
                    let page = text("page", 32)?;
                    let command = if page == "keyboard" {
                        commands::DeviceCommand::KeyboardSettings
                    } else {
                        let index = [
                            "general",
                            "wifi",
                            "bluetooth",
                            "display",
                            "sound",
                            "battery",
                            "storage",
                            "apps",
                            "accessibility",
                            "about",
                        ]
                        .iter()
                        .position(|v| *v == page)
                        .ok_or("Tela de configuração desconhecida.")?;
                        commands::DeviceCommand::Settings(Setting::ALL[index])
                    };
                    Action::Command(command)
                }
                "vectra_upload" => {
                    let paths = args["paths"]
                        .as_array()
                        .filter(|p| !p.is_empty() && p.len() <= 512)
                        .ok_or("Selecione 1 a 512 caminhos.")?;
                    let paths = paths
                        .iter()
                        .map(|path| {
                            path.as_str()
                                .filter(|p| p.len() <= 32768)
                                .map(PathBuf::from)
                                .filter(|p| p.is_absolute())
                                .ok_or("Caminho absoluto inválido.")
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    let target = match text("destination", 32)? {
                        "downloads" => Destination::Downloads,
                        "pictures" => Destination::Pictures,
                        "documents" => Destination::Documents,
                        _ => return Err("Destino inválido.".into()),
                    };
                    Action::Upload(paths, target)
                }
                _ => return Err("Ferramenta desconhecida.".into()),
            },
        },
    })
}

pub fn text_result(value: Value) -> Value {
    json!({"content":[{"type":"text","text":value.to_string()}],"structuredContent":value,"isError":false})
}
pub fn outcome_result(outcome: Outcome) -> Value {
    match outcome {
        Outcome::Done => text_result(
            json!({"sent":true,"message":"Operação aceita; confirme o resultado no Android ou na fila de transferências."}),
        ),
        Outcome::Image(bytes) => {
            json!({"content":[{"type":"image","mimeType":"image/png","data":STANDARD.encode(bytes)}],"isError":false})
        }
        Outcome::Data(Data::Apps(apps)) => text_result(
            json!({"apps":apps.iter().map(|app| json!({"package":app.package(),"component":app.component()})).collect::<Vec<_>>()}),
        ),
        Outcome::Data(Data::Overview(info)) => text_result(
            json!({"manufacturer":info.manufacturer,"model":info.model,"android":info.android,"api":info.api,"display_size_natural_px":info.display_size,"battery_percent":info.battery,"battery_celsius":info.temperature,"charging":info.charging,"ram_available_total_bytes":info.ram,"storage_available_total_bytes":info.storage,"warnings":info.warnings}),
        ),
    }
}
fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
fn response(id: Value, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":result})
}
fn tool_error(message: String) -> Value {
    json!({"content":[{"type":"text","text":message}],"isError":true})
}
fn write_message(writer: &Mutex<impl Write>, message: &Value) -> io::Result<()> {
    let mut writer = writer
        .lock()
        .map_err(|_| io::Error::other("stdout indisponível"))?;
    serde_json::to_writer(&mut *writer, message)?;
    writer.write_all(b"\n")?;
    writer.flush()
}

type Pending = Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>;
fn serve(
    reader: impl BufRead,
    writer: impl Write + Send + 'static,
    ui: mpsc::SyncSender<Call>,
    ctx: Arc<Mutex<Option<eframe::egui::Context>>>,
    alive: Arc<AtomicBool>,
    workspace: Arc<Workspace>,
    connection: Arc<Mutex<ConnectionInfo>>,
) {
    let writer = Arc::new(Mutex::new(writer));
    let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
    let (jobs, queue) = mpsc::sync_channel::<(Value, String, Operation, Arc<AtomicBool>)>(16);
    let (out, registry, running) = (writer.clone(), pending.clone(), alive.clone());
    let ui_ctx = ctx.clone();
    thread::spawn(move || {
        while let Ok((id, key, operation, cancelled)) = queue.recv() {
            let result = if !running.load(Ordering::SeqCst) || cancelled.load(Ordering::SeqCst) {
                Err("Operação cancelada.".into())
            } else if let Operation::Dev(action) = operation {
                workspace.execute(action, &|| {
                    cancelled.load(Ordering::SeqCst) || !running.load(Ordering::SeqCst)
                })
            } else {
                let (reply, answer) = mpsc::channel();
                match ui.try_send(Call {
                    operation,
                    cancelled: cancelled.clone(),
                    reply,
                }) {
                    Ok(()) => {
                        request_repaint(&ui_ctx);
                        answer.recv_timeout(Duration::from_secs(20)).unwrap_or_else(|_| {
                            cancelled.store(true, Ordering::SeqCst);
                            request_repaint(&ui_ctx);
                            Err("Tempo limite MCP excedido; operação cancelada. Ações já enviadas podem terminar.".into())
                        })
                    }
                    Err(_) => Err("Interface MCP ocupada ou encerrada.".into()),
                }
            };
            let value = response(id, result.unwrap_or_else(tool_error));
            registry.lock().unwrap().remove(&key);
            if write_message(&out, &value).is_err() {
                running.store(false, Ordering::SeqCst);
                request_repaint(&ui_ctx);
                break;
            }
        }
    });
    let mut initialized = false;
    let mut ready = false;
    let mut reader = reader;
    loop {
        let mut line = Vec::new();
        match reader
            .by_ref()
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)
        {
            Ok(0) | Err(_) => break,
            _ => {}
        }
        if line.len() as u64 > MAX_LINE {
            let _ = write_message(
                &writer,
                &error(Value::Null, -32700, "Mensagem MCP excede 8 MiB."),
            );
            break;
        }
        let request: Value = match serde_json::from_slice(&line) {
            Ok(value) => value,
            Err(_) => {
                if write_message(&writer, &error(Value::Null, -32700, "JSON inválido.")).is_err() {
                    break;
                }
                continue;
            }
        };
        let id = request.get("id").cloned();
        let method = request["method"].as_str();
        if !valid_request(&request) {
            if write_message(
                &writer,
                &error(Value::Null, -32600, "Requisição JSON-RPC inválida."),
            )
            .is_err()
            {
                break;
            }
            continue;
        }
        let method = method.unwrap();
        if id.is_none() {
            if method == "notifications/initialized" && initialized {
                ready = true;
                connection.lock().unwrap().ready = true;
                request_repaint(&ctx);
            }
            if method == "notifications/cancelled" {
                let key = request["params"]["requestId"].to_string();
                if let Some(flag) = pending.lock().unwrap().get(&key) {
                    flag.store(true, Ordering::SeqCst);
                    request_repaint(&ctx);
                }
            }
            continue;
        }
        let id = id.unwrap();
        let message = match method {
            "ping" => response(id, json!({})),
            "initialize" if !initialized => {
                let params = &request["params"];
                if let Some(version) = initialize_protocol(params) {
                    initialized = true;
                    *connection.lock().unwrap() = ConnectionInfo {
                        client: Some(ClientInfo::from_initialize(&params["clientInfo"])),
                        protocol: Some(version.to_owned()),
                        ready: false,
                    };
                    request_repaint(&ctx);
                    response(
                        id,
                        json!({"protocolVersion":version,"capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"vectrascg-dev","version":env!("CARGO_PKG_VERSION")},"instructions":"Exclusivo para desenvolvimento local com cliente confiável e workspace explícito. Leia fontes e SHA-256 antes de editar; Cargo executa código do projeto com os privilégios do desenvolvedor. Recompile e reinicie para visualizar alterações de código. Preview captura somente o framebuffer egui, não o monitor nem o vídeo Android. Solicitar sessão Android não concede acesso: autorização manual na janela é obrigatória e não pode ser aprovada pelo MCP. Use session_id atual e respeite somente visualizar; imagens Android e arquivos exigem permissões próprias."}),
                    )
                } else {
                    error(id, -32602, "Parâmetros de initialize inválidos.")
                }
            }
            _ if !ready => error(
                id,
                -32000,
                "Conclua initialize e notifications/initialized primeiro.",
            ),
            "tools/list" => response(id, json!({"tools":tools()})),
            "tools/call" => {
                let args = request["params"]
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                match operation(request["params"]["name"].as_str().unwrap_or(""), &args) {
                    Err(message) => error(id, -32602, &message),
                    Ok(operation) => {
                        let key = id.to_string();
                        let flag = Arc::new(AtomicBool::new(false));
                        let mut pending = pending.lock().unwrap();
                        if pending.contains_key(&key) {
                            error(id, -32600, "ID de requisição já em andamento.")
                        } else if pending.len() >= 16 {
                            response(
                                id,
                                tool_error("Fila MCP cheia. Aguarde operações anteriores.".into()),
                            )
                        } else {
                            pending.insert(key.clone(), flag.clone());
                            if jobs
                                .try_send((id.clone(), key.clone(), operation, flag))
                                .is_ok()
                            {
                                continue;
                            }
                            pending.remove(&key);
                            response(id, tool_error("Executor MCP indisponível.".into()))
                        }
                    }
                }
            }
            _ => error(id, -32601, "Método MCP não suportado."),
        };
        if write_message(&writer, &message).is_err() {
            break;
        }
    }
    alive.store(false, Ordering::SeqCst);
    for flag in pending.lock().unwrap().values() {
        flag.store(true, Ordering::SeqCst);
    }
    request_repaint(&ctx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn client_identity_is_bounded_display_data_without_model_guesses() {
        let info = ClientInfo::from_initialize(
            &json!({"name":"codex\n\u{202e}","title":"  Cliente de teste  ","version":"1\t","model":"not-a-standard-field"}),
        );
        assert_eq!(info.name, "codex");
        assert_eq!(info.label(), "Cliente de teste");
        assert_eq!(info.version, "1");
        let long = ClientInfo::from_initialize(&json!({"name":"x".repeat(200),"version":"1"}));
        assert_eq!(long.name.len(), 120);
        assert_eq!(long.label(), long.name);
    }
    struct Input {
        rx: mpsc::Receiver<Vec<u8>>,
        current: Cursor<Vec<u8>>,
    }
    impl BufRead for Input {
        fn fill_buf(&mut self) -> io::Result<&[u8]> {
            if self.current.position() as usize >= self.current.get_ref().len() {
                self.current = Cursor::new(self.rx.recv().unwrap_or_default());
            }
            self.current.fill_buf()
        }
        fn consume(&mut self, n: usize) {
            self.current.consume(n);
        }
    }
    impl Read for Input {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let bytes = self.fill_buf()?;
            let n = bytes.len().min(buffer.len());
            buffer[..n].copy_from_slice(&bytes[..n]);
            self.consume(n);
            Ok(n)
        }
    }
    struct Output {
        tx: mpsc::Sender<Value>,
        bytes: Vec<u8>,
    }
    impl Write for Output {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.bytes.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            let value = serde_json::from_slice(&self.bytes)?;
            self.bytes.clear();
            self.tx
                .send(value)
                .map_err(|_| io::Error::other("client closed"))
        }
    }
    #[test]
    fn envelope_and_protocol_validation_agree_before_starting_a_backend() {
        assert!(valid_request(
            &json!({"jsonrpc":"2.0","id":0,"method":"ping"})
        ));
        assert!(valid_request(
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        ));
        for request in [
            json!({"id":1,"method":"ping"}),
            json!({"jsonrpc":"2.0","id":null,"method":"ping"}),
            json!({"jsonrpc":"2.0","id":true,"method":"ping"}),
            json!({"jsonrpc":"2.0","method":""}),
            json!({"jsonrpc":"2.0","method":"ping","error":{}}),
            json!([]),
        ] {
            assert!(!valid_request(&request));
        }
        let mut params = json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}});
        assert_eq!(initialize_protocol(&params), Some("2025-06-18"));
        params["protocolVersion"] = json!("unknown");
        assert_eq!(initialize_protocol(&params), Some(PROTOCOL));
        params["clientInfo"]["version"] = Value::Null;
        assert!(initialize_protocol(&params).is_none());
    }
    #[test]
    fn absent_repaint_target_is_safe_and_can_be_attached_later() {
        let target = Arc::new(Mutex::new(None));
        for _ in 0..100 {
            request_repaint(&target);
        }
        assert!(target.lock().unwrap().is_none());
        let ctx = eframe::egui::Context::default();
        let (tx, rx) = mpsc::channel();
        ctx.set_request_repaint_callback(move |_| {
            let _ = tx.send(());
        });
        *target.lock().unwrap() = Some(ctx);
        request_repaint(&target);
        assert!(rx.recv_timeout(Duration::from_secs(1)).is_ok());
    }
    #[test]
    fn handshake_tools_cancellation_and_eof_follow_stdio_contract() {
        let (_fixture, workspace) = crate::developer::tests::fixture_workspace();
        let (input, rx) = mpsc::channel();
        let (output, responses) = mpsc::channel();
        let (ui, calls) = mpsc::sync_channel(16);
        let alive = Arc::new(AtomicBool::new(true));
        let running = alive.clone();
        let connection = Arc::new(Mutex::new(ConnectionInfo::default()));
        let shared = connection.clone();
        let server = thread::spawn(move || {
            serve(
                Input {
                    rx,
                    current: Cursor::new(Vec::new()),
                },
                Output {
                    tx: output,
                    bytes: Vec::new(),
                },
                ui,
                Arc::new(Mutex::new(Some(eframe::egui::Context::default()))),
                running,
                workspace,
                shared,
            )
        });
        let send = |value: Value| input.send((value.to_string() + "\n").into_bytes()).unwrap();
        let receive = || responses.recv_timeout(Duration::from_secs(3)).unwrap();
        send(json!({"jsonrpc":"2.0","id":0,"method":"tools/list"}));
        assert!(receive().get("error").is_some());
        send(
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":PROTOCOL,"clientInfo":{"name":"test","version":"1"},"capabilities":{}}}),
        );
        assert_eq!(receive()["result"]["protocolVersion"], PROTOCOL);
        assert_eq!(
            connection.lock().unwrap().client.as_ref().unwrap().name,
            "test"
        );
        assert!(!connection.lock().unwrap().ready);
        send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
        assert!(
            receive()["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["name"] == "vectra_dev_write")
        );
        assert!(connection.lock().unwrap().ready);
        send(
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"vectra_command","arguments":{"session_id":1,"command":"shell reboot"}}}),
        );
        assert_eq!(receive()["error"]["code"], -32602);
        send(
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"vectra_status","arguments":{}}}),
        );
        let call = calls.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(matches!(call.operation, Operation::Status));
        call.reply
            .send(Ok(text_result(json!({"authorized":false}))))
            .unwrap();
        assert_eq!(
            receive()["result"]["structuredContent"]["authorized"],
            false
        );
        send(
            json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"vectra_screen","arguments":{"session_id":1}}}),
        );
        let call = calls.recv_timeout(Duration::from_secs(3)).unwrap();
        send(json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":5}}));
        let limit = std::time::Instant::now() + Duration::from_secs(2);
        while !call.cancelled.load(Ordering::SeqCst) {
            assert!(std::time::Instant::now() < limit);
            thread::sleep(Duration::from_millis(5));
        }
        call.reply.send(Err("cancelled".into())).unwrap();
        assert_eq!(receive()["result"]["isError"], true);
        drop(input);
        server.join().unwrap();
        assert!(!alive.load(Ordering::SeqCst));
    }
    #[test]
    fn workspace_pages_validate_bounds_and_keep_read_only_contracts() {
        for (name, args) in [
            ("vectra_dev_tree", json!({})),
            ("vectra_dev_read_range", json!({"path":"src/main.rs"})),
        ] {
            let definition = tools().iter().find(|t| t["name"] == name).unwrap();
            assert_eq!(definition["annotations"]["readOnlyHint"], true);
            assert!(matches!(operation(name, &args), Ok(Operation::Dev(_))));
            for limit in [
                json!(0),
                json!(501),
                json!(null),
                json!(-1),
                json!("1"),
                json!(1.5),
            ] {
                let mut invalid = args.clone();
                invalid["limit"] = limit;
                assert!(operation(name, &invalid).is_err());
            }
        }
        for args in [
            json!({"path":null}),
            json!({"max_depth":0}),
            json!({"max_depth":9}),
            json!({"offset":-1}),
            json!({"offset":5001}),
        ] {
            assert!(operation("vectra_dev_tree", &args).is_err());
        }
        for args in [
            json!({}),
            json!({"path":""}),
            json!({"path":"a","start_line":0}),
            json!({"path":"a","expected_sha256":"missing"}),
        ] {
            assert!(operation("vectra_dev_read_range", &args).is_err());
        }
    }
    #[test]
    fn tools_validate_inputs_before_reaching_ui_or_adb() {
        assert!(operation("vectra_status", &json!({"grant":true})).is_err());
        for args in [
            json!({"page":"mirror","viewport":{"width":0,"height":880}}),
            json!({"page":"mirror","viewport":{"width":1320,"height":880,"extra":1}}),
            json!({"page":"mirror","landscape":"yes"}),
        ] {
            assert!(operation("vectra_dev_ui", &args).is_err());
        }
        assert!(matches!(
            operation(
                "vectra_dev_ui",
                &json!({"page":"mirror","landscape":true,"viewport":{"width":1080,"height":740}})
            )
            .unwrap(),
            Operation::Ui(PreviewOptions {
                viewport: Some([1080, 740]),
                landscape: Some(true),
                ..
            })
        ));
        assert!(operation("vectra_dev_cargo", &json!({"command":"install"})).is_err());
        assert!(
            operation(
                "vectra_open_app",
                &json!({"session_id":1,"component":"com.example/$(reboot)"})
            )
            .is_err()
        );
        assert!(
            operation(
                "vectra_upload",
                &json!({"session_id":1,"paths":["relative.txt"],"destination":"downloads"})
            )
            .is_err()
        );
        assert!(
            operation(
                "vectra_request_session",
                &json!({"serial":"device","mcp_enabled":true})
            )
            .is_err()
        );
        assert!(
            operation(
                "vectra_command",
                &json!({"session_id":-1,"command":"voltar"})
            )
            .is_err()
        );
    }
}
