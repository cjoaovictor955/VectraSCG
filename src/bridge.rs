use crate::{
    automation::{self, Action, Outcome, Permissions},
    commands::DeviceCommand,
    device::{self, Data, Query},
    files::{Destination, FileQueue, Store},
    input::{self, InputMode},
    network::{self, NetworkAction, NetworkKind, NetworkOutcome},
    process,
    video::{Codec, FrameSample, MAX_BITRATE_MBPS},
};
use std::{
    collections::{HashMap, VecDeque},
    env,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, ExitStatus, Stdio},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceState {
    Ready,
    Unauthorized,
    Offline,
    Other(String),
}

impl DeviceState {
    pub fn label(&self) -> &str {
        match self {
            Self::Ready => "Pronto para autorizar sessão",
            Self::Unauthorized => "Autorize no celular",
            Self::Offline => "Conexão indisponível",
            Self::Other(state) => state,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Transport {
    Usb,
    Network(NetworkKind),
}

impl Transport {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Usb => "USB",
            Self::Network(kind) => kind.label(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub serial: String,
    pub model: String,
    pub product: String,
    pub state: DeviceState,
    pub transport: Transport,
}

pub fn parse_devices(output: &str) -> Vec<Device> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let serial = fields.next()?;
            if line.starts_with("List ")
                || serial.starts_with('*')
                || serial.starts_with("emulator-")
            {
                return None;
            }
            let state = match fields.next()? {
                "device" => DeviceState::Ready,
                "unauthorized" => DeviceState::Unauthorized,
                "offline" => DeviceState::Offline,
                state => DeviceState::Other(state.to_owned()),
            };
            let fields: Vec<_> = fields.collect();
            let model = fields
                .iter()
                .find_map(|s| s.strip_prefix("model:"))
                .unwrap_or(serial)
                .replace('_', " ");
            let product_tok = fields.iter().find_map(|s| s.strip_prefix("product:"));
            let device_tok = fields.iter().find_map(|s| s.strip_prefix("device:"));
            let product = match (product_tok, device_tok) {
                (Some(p), Some(d)) if !p.eq_ignore_ascii_case(d) => format!("{p} {d}"),
                (Some(p), _) => p.to_owned(),
                (None, Some(d)) => d.to_owned(),
                (None, None) => String::new(),
            }
            .replace('_', " ");
            Some(Device {
                serial: serial.to_owned(),
                model,
                product,
                state,
                transport: if fields.iter().any(|s| s.starts_with("usb:"))
                    || !network::is_network_serial(serial)
                {
                    Transport::Usb
                } else {
                    Transport::Network(NetworkKind::Other)
                },
            })
        })
        .collect()
}

#[derive(Clone, Debug, Default)]
pub struct Tools {
    pub adb: Option<PathBuf>,
    pub scrcpy: Option<PathBuf>,
}

impl Tools {
    pub fn discover() -> Self {
        let mut dirs = Vec::new();
        if let Some(dir) = env::var_os("VECTRA_TOOL_DIR") {
            let dir = PathBuf::from(dir);
            return Self::from_directory(&dir).unwrap_or_default();
        }
        if let Ok(exe) = env::current_exe()
            && let Some(parent) = exe.parent()
        {
            dirs.push(parent.join("tools/scrcpy"));
            dirs.push(parent.join("tools"));
        }
        // Desenvolvimento: caminho ancorado no manifest apenas quando compilado em dev
        // ou quando o próprio executável está dentro do checkout do projeto.
        let dev_manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let allow_manifest = cfg!(debug_assertions)
            || env::current_exe()
                .ok()
                .and_then(|p| p.canonicalize().ok())
                .zip(dev_manifest.canonicalize().ok())
                .is_some_and(|(exe, root)| exe.starts_with(root));
        if allow_manifest {
            dirs.push(dev_manifest.join("tools/scrcpy"));
        }
        if let Some(path) = env::var_os("PATH") {
            dirs.extend(env::split_paths(&path).filter(|p| p.is_absolute()));
        }
        for dir in dirs {
            if dir
                .join(format!("adb{}", env::consts::EXE_SUFFIX))
                .is_file()
                || dir.join("vectra-tools-version.txt").exists()
                || dir
                    .join(format!("scrcpy{}", env::consts::EXE_SUFFIX))
                    .is_file()
            {
                return Self::from_directory(&dir).unwrap_or_default();
            }
        }
        Self::default()
    }

    pub(crate) fn from_directory(dir: &Path) -> Option<Self> {
        if !dir.is_absolute() || (cfg!(windows) && !crate::tool_integrity::verified(dir)) {
            return None;
        }
        let find = |name: &str| {
            let file = dir.join(format!("{name}{}", env::consts::EXE_SUFFIX));
            file.is_file().then(|| file.canonicalize().ok()).flatten()
        };
        Some(Self {
            adb: Some(find("adb")?),
            scrcpy: Some(find("scrcpy")?),
        })
    }

    pub fn ready(&self) -> bool {
        self.adb.is_some() && self.scrcpy.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Minimal,
    Compact,
    Light,
    Medium,
    Balanced,
    Fine,
    Sharp,
}

impl Quality {
    pub fn video_budget_mb(self, rate: Option<u8>, duration: Duration) -> f32 {
        f32::from(rate.unwrap_or_else(|| self.settings().1)) * duration.as_secs_f32() / 8.0
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Minimal => "Mínimo · até 480 px",
            Self::Compact => "Compacto · até 640 px",
            Self::Light => "Leve · até 720 px",
            Self::Medium => "Médio · até 960 px",
            Self::Balanced => "Equilibrado · até 1080 px",
            Self::Fine => "Fino · até 1280 px",
            Self::Sharp => "Nítido · até 1440 px",
        }
    }
    pub fn settings(self) -> (u16, u8) {
        match self {
            Self::Minimal => (480, 1),
            Self::Compact => (640, 2),
            Self::Light => (720, 2),
            Self::Medium => (960, 4),
            Self::Balanced => (1080, 8),
            Self::Fine => (1280, 12),
            Self::Sharp => (1440, 16),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoSize {
    pub width: u16,
    pub height: u16,
}

impl VideoSize {
    pub(crate) fn from_diagnostic(line: &str) -> Option<Self> {
        let dimensions = line.trim().strip_prefix("INFO: Texture: ")?;
        let (width, height) = dimensions.split_once('x')?;
        let size = Self {
            width: width.parse().ok()?,
            height: height.parse().ok()?,
        };
        (size.width > 0 && size.height > 0).then_some(size)
    }

    pub fn aspect(self) -> f32 {
        f32::from(self.width) / f32::from(self.height)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionOptions {
    pub mcp: Permissions,
    pub read_only: bool,
    pub clipboard: bool,
    pub audio: bool,
    pub quality: Quality,
    pub codec: Codec,
    pub bitrate_mbps: Option<u8>,
    pub show_fps: bool,
    pub input_mode: InputMode,
    pub frame_rate: FrameRate,
    pub video_buffer: VideoBuffer,
    pub stay_awake: bool,
    pub screen_off: bool,
    pub no_power_on: bool,
    pub session_limit: Option<Duration>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameRate {
    Fps5,
    Fps10,
    Fps15,
    Fps20,
    Fps24,
    Fps30,
    Fps45,
    Fps48,
    #[default]
    Fps60,
    Fps90,
    Fps120,
}

#[derive(Clone, Copy, Debug)]
pub enum VideoPreset {
    Minimum,
    Reading,
    Economy,
    Navigation,
    Balanced,
    HighMotion,
    Detail,
    VariableNetwork,
}
impl VideoPreset {
    pub const ALL: [Self; 8] = [
        Self::Minimum,
        Self::Reading,
        Self::Economy,
        Self::Navigation,
        Self::Balanced,
        Self::HighMotion,
        Self::Detail,
        Self::VariableNetwork,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Minimum => "Mínimo",
            Self::Reading => "Leitura",
            Self::Economy => "Econômico",
            Self::Navigation => "Navegação",
            Self::Balanced => "Equilibrado",
            Self::HighMotion => "Alta fluidez",
            Self::Detail => "Mais detalhe",
            Self::VariableNetwork => "Rede variável",
        }
    }
    fn values(self) -> (Quality, FrameRate, VideoBuffer) {
        match self {
            Self::Minimum => (Quality::Minimal, FrameRate::Fps15, VideoBuffer::Immediate),
            Self::Reading => (Quality::Light, FrameRate::Fps5, VideoBuffer::Immediate),
            Self::Economy => (Quality::Light, FrameRate::Fps30, VideoBuffer::Immediate),
            Self::Navigation => (Quality::Medium, FrameRate::Fps24, VideoBuffer::Immediate),
            Self::Balanced => (Quality::Balanced, FrameRate::Fps60, VideoBuffer::Immediate),
            Self::HighMotion => (Quality::Fine, FrameRate::Fps90, VideoBuffer::Immediate),
            Self::Detail => (Quality::Sharp, FrameRate::Fps60, VideoBuffer::Immediate),
            Self::VariableNetwork => (Quality::Light, FrameRate::Fps30, VideoBuffer::Smooth100),
        }
    }

    pub fn matches(self, options: &SessionOptions) -> bool {
        options.bitrate_mbps.is_none()
            && (options.quality, options.frame_rate, options.video_buffer) == self.values()
    }

    pub fn apply(self, options: &mut SessionOptions) {
        options.bitrate_mbps = None;
        (options.quality, options.frame_rate, options.video_buffer) = self.values();
    }
}
impl FrameRate {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fps5 => "5 FPS · leitura",
            Self::Fps10 => "10 FPS",
            Self::Fps15 => "15 FPS · mínimo",
            Self::Fps20 => "20 FPS",
            Self::Fps24 => "24 FPS · navegação",
            Self::Fps30 => "30 FPS · econômico",
            Self::Fps45 => "45 FPS",
            Self::Fps48 => "48 FPS",
            Self::Fps60 => "60 FPS · equilibrado",
            Self::Fps90 => "90 FPS",
            Self::Fps120 => "120 FPS",
        }
    }
    pub fn fps(self) -> u8 {
        match self {
            Self::Fps5 => 5,
            Self::Fps10 => 10,
            Self::Fps15 => 15,
            Self::Fps20 => 20,
            Self::Fps24 => 24,
            Self::Fps30 => 30,
            Self::Fps45 => 45,
            Self::Fps48 => 48,
            Self::Fps60 => 60,
            Self::Fps90 => 90,
            Self::Fps120 => 120,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoBuffer {
    #[default]
    Immediate,
    Smooth50,
    Smooth100,
}
impl VideoBuffer {
    pub fn label(self) -> &'static str {
        match self {
            Self::Immediate => "Resposta rápida · 0 ms",
            Self::Smooth50 => "Rede variável · 50 ms",
            Self::Smooth100 => "Mais estabilidade · 100 ms",
        }
    }
    fn argument(self) -> &'static str {
        match self {
            Self::Immediate => "--video-buffer=0",
            Self::Smooth50 => "--video-buffer=50",
            Self::Smooth100 => "--video-buffer=100",
        }
    }
}

impl SessionOptions {
    pub fn target_mbps(&self) -> u8 {
        self.bitrate_mbps
            .unwrap_or_else(|| self.quality.settings().1)
    }

    pub fn bitrate(&self) -> String {
        format!("{}M", self.target_mbps())
    }

    pub fn prepare_pc_only(&mut self) {
        if self.read_only {
            return;
        }
        VideoPreset::Minimum.apply(self);
        self.codec = Codec::H264;
        self.audio = false;
        self.stay_awake = false;
        self.screen_off = true;
        self.no_power_on = true;
    }

    pub fn pc_only_prepared(&self) -> bool {
        !self.read_only
            && self.screen_off
            && self.no_power_on
            && !self.stay_awake
            && !self.audio
            && self.codec == Codec::H264
            && VideoPreset::Minimum.matches(self)
    }

    pub fn video_budget_mb(&self, duration: Duration) -> f32 {
        self.quality.video_budget_mb(self.bitrate_mbps, duration)
    }
}

impl Default for SessionOptions {
    fn default() -> Self {
        Self {
            read_only: false,
            mcp: Permissions::default(),
            clipboard: false,
            audio: false,
            quality: Quality::Balanced,
            codec: Codec::default(),
            bitrate_mbps: None,
            show_fps: false,
            input_mode: InputMode::default(),
            frame_rate: FrameRate::default(),
            video_buffer: VideoBuffer::default(),
            stay_awake: false,
            screen_off: false,
            no_power_on: false,
            session_limit: None,
        }
    }
}

enum Request {
    Remote {
        request: automation::Request,
        generation: u64,
    },
    Query {
        query: Query,
        generation: u64,
    },
    Upload {
        paths: Vec<PathBuf>,
        destination: Destination,
        generation: u64,
    },
    #[cfg(test)]
    Barrier(mpsc::Sender<()>),
    Refresh,
    InstallTools,
    Network(NetworkAction),
    Connect {
        device: Device,
        options: SessionOptions,
        generation: u64,
    },
    Input {
        command: DeviceCommand,
        generation: u64,
    },
    Disconnect {
        generation: u64,
    },
    Shutdown,
}

#[derive(Debug)]
pub enum Event {
    Queried {
        generation: u64,
        result: Result<Data, String>,
    },
    Transfers {
        generation: u64,
        store: Arc<Store>,
    },
    Devices(Vec<Device>, Tools),
    ToolsInstalled(Result<Tools, String>),
    Started {
        mcp: Permissions,
        deadline: Option<Instant>,
        pid: u32,
        title: String,
        device: Device,
        read_only: bool,
        generation: u64,
        input_mode: InputMode,
        transfers: Option<Arc<Store>>,
    },
    Stopped {
        generation: u64,
        reason: String,
    },
    SessionError {
        generation: u64,
        reason: String,
    },
    Notice {
        generation: u64,
        message: String,
    },
    CommandError {
        generation: u64,
        message: String,
    },
    FrameRateSample {
        generation: u64,
        sample: FrameSample,
    },
    VideoSize {
        generation: u64,
        size: VideoSize,
    },
    Error(String),
    InputPermissionDenied {
        generation: u64,
    },
    NetworkFinished(Result<NetworkOutcome, String>),
}

impl Event {
    pub fn generation(&self) -> Option<u64> {
        match self {
            Self::Started { generation, .. }
            | Self::Queried { generation, .. }
            | Self::Transfers { generation, .. }
            | Self::Stopped { generation, .. }
            | Self::SessionError { generation, .. }
            | Self::Notice { generation, .. }
            | Self::CommandError { generation, .. }
            | Self::FrameRateSample { generation, .. }
            | Self::VideoSize { generation, .. }
            | Self::InputPermissionDenied { generation } => Some(*generation),
            _ => None,
        }
    }
}

pub struct Bridge {
    admission: Arc<Mutex<()>>,
    tx: SyncSender<Request>,
    pub events: Receiver<Event>,
    generation: Arc<AtomicU64>,
    disconnected: Arc<AtomicU64>,
    shutdown: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

#[derive(Clone)]
struct EventSender {
    tx: mpsc::Sender<Event>,
    repaint: Option<eframe::egui::Context>,
}
impl EventSender {
    fn send(&self, event: Event) -> Result<(), ()> {
        // O emissor só precisa distinguir receptor fechado; não devolve o evento grande.
        let result = self.tx.send(event).map_err(|_| ());
        if result.is_ok()
            && let Some(ctx) = &self.repaint
        {
            ctx.request_repaint();
        }
        result
    }
}

impl Bridge {
    #[cfg(test)]
    pub fn new() -> Self {
        Self::with_tools(Tools::discover())
    }

    pub fn background() -> Self {
        Self::spawn(None, None)
    }
    pub fn with_context(ctx: eframe::egui::Context) -> Self {
        Self::spawn(None, Some(ctx))
    }

    #[cfg(test)]
    pub(crate) fn with_tools(tools: Tools) -> Self {
        Self::with_tools_and_context(tools, None)
    }

    #[cfg(test)]
    fn with_tools_and_context(tools: Tools, repaint: Option<eframe::egui::Context>) -> Self {
        Self::spawn(Some(tools), repaint)
    }

    fn spawn(tools: Option<Tools>, repaint: Option<eframe::egui::Context>) -> Self {
        let (tx, rx) = mpsc::sync_channel(32);
        let (events_tx, events) = mpsc::channel();
        let generation = Arc::new(AtomicU64::new(0));
        let token = generation.clone();
        let disconnected = Arc::new(AtomicU64::new(0));
        let worker_disconnected = disconnected.clone();
        let shutdown = Arc::new(AtomicBool::new(false));
        let worker_shutdown = shutdown.clone();
        let admission = Arc::new(Mutex::new(()));
        let worker_admission = admission.clone();
        let worker = thread::spawn(move || {
            worker(
                rx,
                EventSender {
                    tx: events_tx,
                    repaint,
                },
                token,
                worker_disconnected,
                worker_shutdown,
                tools.unwrap_or_else(Tools::discover),
                worker_admission,
            )
        });
        Self {
            admission,
            tx,
            events,
            generation,
            disconnected,
            shutdown,
            worker: Some(worker),
        }
    }

    fn send(&self, request: Request) -> Result<(), String> {
        self.tx
            .try_send(request)
            .map_err(|_| "A fila de operações está ocupada. Aguarde e tente novamente.".to_owned())
    }

    pub fn refresh(&self) -> Result<(), String> {
        self.send(Request::Refresh)
    }

    pub fn install_tools(&self) -> Result<(), String> {
        self.send(Request::InstallTools)
    }

    pub fn network(&self, action: NetworkAction) -> Result<(), String> {
        self.send(Request::Network(action))
    }

    pub fn is_current(&self, generation: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == generation
    }
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }
    pub fn remote(&self, request: automation::Request) -> Result<(), String> {
        self.send(Request::Remote {
            request,
            generation: self.generation(),
        })
    }
    pub fn connect(&self, device: Device, options: SessionOptions) -> Result<(), String> {
        // Publica a geração somente se o pedido couber na fila. O worker usa a
        // mesma trava curta para não consumir Connect antes dessa publicação.
        let _guard = self.admission.try_lock().map_err(|_| {
            "Outra transição de sessão está em andamento. Tente novamente.".to_owned()
        })?;
        let generation = self.generation.load(Ordering::SeqCst) + 1;
        self.send(Request::Connect {
            device,
            options,
            generation,
        })?;
        self.generation.store(generation, Ordering::SeqCst);
        Ok(())
    }
    pub fn input(&self, command: DeviceCommand) -> Result<(), String> {
        self.send(Request::Input {
            command,
            generation: self.generation.load(Ordering::SeqCst),
        })
    }
    pub fn query(&self, query: Query) -> Result<(), String> {
        self.send(Request::Query {
            query,
            generation: self.generation.load(Ordering::SeqCst),
        })
    }
    pub fn upload(&self, paths: Vec<PathBuf>, destination: Destination) -> Result<(), String> {
        self.send(Request::Upload {
            paths,
            destination,
            generation: self.generation.load(Ordering::SeqCst),
        })
    }
    pub fn disconnect(&self) {
        // Invalida comandos enfileirados imediatamente, mesmo durante uma chamada ADB.
        let _guard = self.admission.lock().unwrap_or_else(|e| e.into_inner());
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.disconnected.store(generation, Ordering::SeqCst);
        let _ = self.tx.try_send(Request::Disconnect { generation });
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.disconnect();
        let _ = self.tx.try_send(Request::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Default)]
struct VideoUpdates {
    size: Option<VideoSize>,
    sample: Option<FrameSample>,
}

struct Session {
    codec: Codec,
    mcp: Permissions,
    deadline: Option<Instant>,
    files: Option<FileQueue>,
    child: Child,
    device: Device,
    read_only: bool,
    generation: u64,
    diagnostic: Arc<Mutex<VecDeque<String>>>,
    diagnostic_done: Arc<(Mutex<usize>, Condvar)>,
    input_mode: InputMode,
    input_denied: Arc<AtomicBool>,
    input_warning_sent: bool,
    video: Arc<Mutex<VideoUpdates>>,
}

impl Session {
    fn expired(&self) -> bool {
        self.deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
    }
    fn wait_diagnostics(&self, timeout: Duration) {
        let (lock, cvar) = &*self.diagnostic_done;
        if let Ok(guard) = lock.lock() {
            let _ = cvar.wait_timeout_while(guard, timeout, |remaining| *remaining > 0);
        }
    }

    fn collect_exit_reason(&self, status: ExitStatus) -> Result<String, String> {
        if status.success() {
            return Ok("Espelhamento encerrado.".into());
        }
        // Dreno curto evita corrida quando scrcpy falha logo ao abrir sem prender se um neto herdar o pipe.
        self.wait_diagnostics(Duration::from_millis(150));
        let detail = self
            .diagnostic
            .lock()
            .map(|l| l.iter().cloned().collect::<Vec<_>>().join("\n"))
            .unwrap_or_default();
        let mut message = format!("Espelhamento interrompido ({status}).");
        if self.codec != Codec::H264 {
            message.push_str(&format!(" Se o aparelho não aceitar {}, escolha H.264 em Configuração e autorize uma nova sessão.", self.codec.label()));
        }
        if !detail.is_empty() {
            message.push('\n');
            message.push_str(&detail);
        }
        Err(message)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.files = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct DiagnosticReaderGuard(Arc<(Mutex<usize>, Condvar)>);

impl Drop for DiagnosticReaderGuard {
    fn drop(&mut self) {
        if let Ok(mut remaining) = self.0.0.lock() {
            *remaining = remaining.saturating_sub(1);
            if *remaining == 0 {
                self.0.1.notify_all();
            }
        }
    }
}

fn collect_diagnostic(
    stream: impl Read + Send + 'static,
    log: Arc<Mutex<VecDeque<String>>>,
    input_denied: Arc<AtomicBool>,
    video: Arc<Mutex<VideoUpdates>>,
    done: Arc<(Mutex<usize>, Condvar)>,
) {
    if let Ok(mut remaining) = done.0.lock() {
        *remaining += 1;
    }
    thread::spawn(move || {
        let _guard = DiagnosticReaderGuard(done);
        // read_until com take limita linhas de processos externos sem crescimento ilimitado.
        let mut reader = BufReader::new(stream);
        loop {
            let mut bytes = Vec::new();
            match reader.by_ref().take(4096).read_until(b'\n', &mut bytes) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&bytes);
                    if let Some(sample) = FrameSample::parse(&line) {
                        if let Ok(mut pending) = video.lock() {
                            pending.sample = Some(sample);
                        }
                        // O contador periódico não deve expulsar erros do histórico limitado.
                        continue;
                    }
                    if let Some(size) = VideoSize::from_diagnostic(&line)
                        && let Ok(mut pending) = video.lock()
                    {
                        pending.size = Some(size);
                    }
                    if input::is_permission_denied(&line) {
                        input_denied.store(true, Ordering::SeqCst);
                    }
                    if let Ok(mut lines) = log.lock() {
                        if lines.len() == 12 {
                            lines.pop_front();
                        }
                        lines.push_back(line.trim().to_owned());
                    }
                }
            }
        }
    });
}

fn is_verified_usb_transport(serial: &str, devpath: &str) -> bool {
    if network::is_network_serial(serial) || serial.starts_with("emulator-") {
        return false;
    }
    let devpath = devpath.trim();
    // No Windows, AdbWinApi registra USB com devpath NULL, fazendo get-devpath retornar "unknown".
    devpath.starts_with("usb:") || (cfg!(windows) && devpath == "unknown")
}

#[cfg(test)]
fn start(
    tools: &Tools,
    device: Device,
    options: SessionOptions,
    generation: u64,
) -> Result<(Session, String), String> {
    start_cancelable(tools, device, options, generation, &|| false)
}

fn start_cancelable(
    tools: &Tools,
    device: Device,
    mut options: SessionOptions,
    generation: u64,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Session, String), String> {
    if options
        .bitrate_mbps
        .is_some_and(|rate| !(1..=MAX_BITRATE_MBPS).contains(&rate))
    {
        return Err("Selecione uma taxa de vídeo entre 1 e 32 Mb/s.".into());
    }
    if !options.mcp.enabled {
        options.mcp = Permissions::default();
    }
    if options.read_only {
        options.mcp.files = false;
        options.clipboard = false;
    }
    if options
        .session_limit
        .is_some_and(|limit| limit.is_zero() || limit > Duration::from_secs(86400))
    {
        return Err("O temporizador deve ficar entre 1 segundo e 24 horas.".into());
    }
    let adb = tools
        .adb
        .as_ref()
        .ok_or("ADB não encontrado. Prepare as ferramentas de conexão.")?;
    let scrcpy = tools
        .scrcpy
        .as_ref()
        .ok_or("scrcpy não encontrado. Prepare as ferramentas de conexão.")?;
    #[cfg(all(windows, not(test)))]
    if !scrcpy.parent().is_some_and(crate::tool_integrity::verified) {
        return Err(
            "Integridade das ferramentas alterada. Restaure o pacote oficial antes de conectar."
                .into(),
        );
    }
    let transport = process::run_cancelable(
        adb,
        &["-s", &device.serial, "get-devpath"],
        Duration::from_secs(5),
        cancelled,
    )?;
    let matches_transport = match device.transport {
        Transport::Usb => is_verified_usb_transport(&device.serial, &transport),
        Transport::Network(_) => !transport.trim().starts_with("usb:"),
    };
    if !matches_transport {
        return Err(
            "O transporte do aparelho mudou. Atualize os dispositivos e autorize novamente.".into(),
        );
    }
    if process::run_cancelable(
        adb,
        &["-s", &device.serial, "get-state"],
        Duration::from_secs(5),
        cancelled,
    )? != "device"
    {
        return Err("O Android ainda não está pronto e autorizado para esta conexão.".into());
    }
    let title = format!("VectraSCG-mirror-{}-{generation}", std::process::id());
    let (size, _) = options.quality.settings();
    let bitrate = options.bitrate();
    let mut cmd = process::command(scrcpy);
    cmd.args([
        "--serial",
        &device.serial,
        "--window-title",
        &title,
        "--window-width=420",
        "--window-height=800",
        "--max-size",
        &size.to_string(),
        "--video-bit-rate",
        &bitrate,
        options.codec.argument(),
        &format!("--max-fps={}", options.frame_rate.fps()),
        options.video_buffer.argument(),
        "--no-window-aspect-ratio-lock",
    ]);
    if options.show_fps {
        cmd.arg("--print-fps");
    }
    #[cfg(windows)]
    cmd.args([
        // O host egui usa OpenGL; evita misturar sua janela com o renderer D3D11.
        "--render-driver=opengl",
        "--window-borderless",
        "--window-x=-30000",
        "--window-y=-30000",
    ]);
    if options.read_only {
        cmd.arg("--no-control");
    } else {
        if options.stay_awake {
            cmd.arg("--stay-awake");
        }
        if options.screen_off {
            cmd.arg("--turn-screen-off");
        }
        if options.input_mode == InputMode::Hid {
            input::prepare_hid_cancelable(adb, &device.serial, cancelled)?;
        }
        cmd.args(options.input_mode.scrcpy_arguments());
    }
    if !options.clipboard {
        cmd.arg("--no-clipboard-autosync");
    }
    if !options.audio {
        cmd.arg("--no-audio");
    }
    if options.no_power_on || options.read_only {
        cmd.arg("--no-power-on");
    }
    // A mesma instalação ADB é utilizada pelos controles e pelo scrcpy.
    cmd.env("ADB", adb)
        .env("SDL_WINDOW_ACTIVATE_WHEN_SHOWN", "0")
        .env_remove("ANDROID_SERIAL")
        .env_remove("ADB_SERVER_SOCKET")
        .env_remove("ANDROID_ADB_SERVER_PORT");
    if let Some(parent) = scrcpy.parent() {
        cmd.current_dir(parent);
    }
    if cancelled() {
        return Err("Conexão cancelada antes de iniciar o espelhamento.".into());
    }
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Não foi possível abrir o espelhamento: {e}"))?;
    let diag = attach_diagnostics(&mut child);
    Ok((
        Session {
            codec: options.codec,
            mcp: options.mcp,
            deadline: options.session_limit.map(|limit| Instant::now() + limit),
            files: None,
            child,
            device,
            read_only: options.read_only,
            generation,
            diagnostic: diag.log,
            diagnostic_done: diag.done,
            input_mode: options.input_mode,
            input_denied: diag.input_denied,
            input_warning_sent: false,
            video: diag.video,
        },
        title,
    ))
}

struct DiagnosticHandles {
    log: Arc<Mutex<VecDeque<String>>>,
    done: Arc<(Mutex<usize>, Condvar)>,
    input_denied: Arc<AtomicBool>,
    video: Arc<Mutex<VideoUpdates>>,
}

fn attach_diagnostics(child: &mut Child) -> DiagnosticHandles {
    let log = Arc::new(Mutex::new(VecDeque::new()));
    let done = Arc::new((Mutex::new(0), Condvar::new()));
    let input_denied = Arc::new(AtomicBool::new(false));
    let video = Arc::new(Mutex::new(VideoUpdates::default()));
    if let Some(stdout) = child.stdout.take() {
        collect_diagnostic(
            stdout,
            log.clone(),
            input_denied.clone(),
            video.clone(),
            done.clone(),
        );
    }
    if let Some(stderr) = child.stderr.take() {
        collect_diagnostic(
            stderr,
            log.clone(),
            input_denied.clone(),
            video.clone(),
            done.clone(),
        );
    }
    DiagnosticHandles {
        log,
        done,
        input_denied,
        video,
    }
}

#[cfg(test)]
fn network_action(
    tools: &Tools,
    action: NetworkAction,
    known: &mut HashMap<String, NetworkKind>,
) -> Result<NetworkOutcome, String> {
    network_action_cancelable(tools, action, known, &|| false)
}

fn network_action_cancelable(
    tools: &Tools,
    action: NetworkAction,
    known: &mut HashMap<String, NetworkKind>,
    cancelled: &dyn Fn() -> bool,
) -> Result<NetworkOutcome, String> {
    let adb = tools
        .adb
        .as_ref()
        .ok_or("ADB não encontrado. Prepare as ferramentas de conexão.")?;
    let run =
        |args: &[&str]| process::run_cancelable(adb, args, Duration::from_secs(12), cancelled);
    match action {
        NetworkAction::Pair { endpoint, code } => {
            let address = endpoint.to_string();
            // O segredo vai pelo pipe stdin, nunca pela linha de comando do processo.
            let input = format!("{}\n", code.as_str());
            let response = process::run_with_input_cancelable(
                adb,
                &["pair", &address],
                Duration::from_secs(15),
                input.as_bytes(),
                cancelled,
            )
            .map_err(|error| error.replace(code.as_str(), "[código omitido]"))?;
            if network::check_pair_response(&response, &endpoint).is_err() {
                return Err(format!(
                    "Pareamento não confirmado: {}",
                    response.replace(code.as_str(), "[código omitido]")
                ));
            }
            Ok(NetworkOutcome { message: "Pareamento aceito pelo Android. Agora informe o IP e a porta de conexão, que podem ser diferentes da porta de pareamento. A sessão de controle ainda precisa da sua autorização.".into(), select: None })
        }
        NetworkAction::Connect { endpoint, kind } => {
            let address = endpoint.to_string();
            let response = run(&["connect", &address])?;
            network::check_connect_response(&response, &endpoint)?;
            known.insert(network::canonical_serial(&address), kind);
            Ok(NetworkOutcome {
                message: format!(
                    "Transporte de rede conectado: {address}. Selecione o aparelho e autorize a sessão. O rótulo {} é escolhido pelo usuário; a rota física é definida pelo Windows.",
                    kind.label()
                ),
                select: Some(address),
            })
        }
        NetworkAction::Disconnect { serial } => {
            if !network::is_network_serial(&serial) {
                return Err("Selecione um transporte de rede para desconectar.".into());
            }
            let response = run(&["disconnect", &serial])?;
            network::check_disconnect_response(&response, &serial)?;
            known.remove(&network::canonical_serial(&serial));
            Ok(NetworkOutcome { message: "Transporte ADB selecionado desconectado. Isso não esquece o pareamento nem desativa a depuração no Android; descoberta ADB pode conectar transportes conhecidos novamente, mas não inicia sessão no VectraSCG.".into(), select: None })
        }
        NetworkAction::EnableTcp { usb_serial } => {
            let path = run(&["-s", &usb_serial, "get-devpath"])?;
            if !is_verified_usb_transport(&usb_serial, &path) {
                return Err("Para ativar o modo de compatibilidade, selecione um Android autorizado por USB.".into());
            }
            if run(&["-s", &usb_serial, "get-state"])? != "device" {
                return Err("Autorize o aparelho USB antes de ativar ADB TCP/IP.".into());
            }
            let response = run(&["-s", &usb_serial, "tcpip", "5555"])?;
            if !response.contains("restarting in TCP mode port: 5555")
                && !response.contains("restarting in TCP mode port:5555")
            {
                return Err(format!("Ativação TCP/IP não confirmada: {response}"));
            }
            Ok(NetworkOutcome { message: "Modo ADB TCP/IP ativado no celular, porta 5555. A conexão USB pode reiniciar. Conecte usando o IP do celular na rede escolhida. Esse modo não garante TLS e pode permanecer ativo até reiniciar o aparelho ou usar Desativar ADB TCP/IP.".into(), select: None })
        }
        NetworkAction::DisableTcp { serial } => {
            let response = run(&["-s", &serial, "usb"])?;
            if !response.contains("restarting in USB mode") {
                return Err(format!("Retorno ao modo USB não confirmado: {response}"));
            }
            Ok(NetworkOutcome { message: "Solicitado e confirmado o retorno do ADB legado ao modo USB. A conexão de rede pode cair. Depuração sem fio moderna e pareamentos devem ser desligados/esquecidos separadamente no Android.".into(), select: None })
        }
    }
}

fn stop_session(
    session: &mut Option<Session>,
    tx: &EventSender,
    token: &AtomicU64,
    admission: &Mutex<()>,
    reason: Result<String, String>,
) {
    if let Some(active) = session.take() {
        let generation = active.generation;
        drop(active);
        let _guard = admission.lock().unwrap_or_else(|e| e.into_inner());
        // Uma falha antiga não pode invalidar uma autorização solicitada durante o I/O.
        if token
            .compare_exchange(
                generation,
                generation + 1,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok()
        {
            let generation = generation + 1;
            let event = match reason {
                Ok(reason) => Event::Stopped { generation, reason },
                Err(reason) => Event::SessionError { generation, reason },
            };
            let _ = tx.send(event);
        }
    }
}

fn confirm_connection(
    adb: &Path,
    active: &Session,
    devices: &[Device],
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    match devices.iter().find(|d| d.serial == active.device.serial).map(|d| &d.state) {
        Some(DeviceState::Ready) => return Ok(()),
        Some(DeviceState::Unauthorized) => return Err("O Android não autoriza mais esta conexão. Autorize no aparelho antes de iniciar outra sessão.".into()),
        _ => {}
    }
    // A descoberta é apenas um snapshot. Confirma o transporte exato, sem trocar
    // de aparelho nem reconectar, antes de interromper um vídeo ainda saudável.
    match process::run_cancelable(
        adb,
        &["-s", &active.device.serial, "get-state"],
        Duration::from_secs(2),
        cancelled,
    ) {
        Ok(state) if state == "device" => Ok(()),
        _ => Err("Conexão perdida: o transporte ADB selecionado não está pronto e autorizado. Reconecte e autorize uma nova sessão.".into()),
    }
}

fn execute_input(
    adb: &Path,
    active: &Session,
    command: &DeviceCommand,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    if active.read_only {
        return Err("Somente visualizar bloqueia entrada e abertura de aplicativos.".into());
    }
    if active.input_mode == InputMode::Hid && !command.opens_activity() {
        return input::send_hid_key(adb, &active.device.serial, command, cancelled);
    }
    let owned = command.arguments();
    let mut args = vec!["-s", &active.device.serial];
    args.extend(owned.iter().map(String::as_str));
    // O Android só termina o comando quando o gesto acaba. Reserve também
    // o tempo de transporte, mantendo o cancelamento da sessão ativo.
    let timeout = Duration::from_secs(5)
        + match command {
            DeviceCommand::Swipe { duration, .. } => {
                Duration::from_millis(u64::from((*duration).min(5000)))
            }
            _ => Duration::ZERO,
        };
    process::run_cancelable(adb, &args, timeout, cancelled).and_then(|output| {
        if command.opens_activity() {
            device::check_activity_result(&output)
        } else {
            Ok(())
        }
    })
}

fn execute_remote(
    adb: &Path,
    active: &Session,
    action: Action,
    cancelled: &dyn Fn() -> bool,
) -> Result<Outcome, String> {
    if !active.mcp.enabled {
        return Err("Acesso MCP não foi autorizado pelo operador nesta sessão.".into());
    }
    if cancelled() {
        return Err("Operação MCP cancelada ou sessão encerrada.".into());
    }
    if process::run_cancelable(
        adb,
        &["-s", &active.device.serial, "get-state"],
        Duration::from_secs(3),
        cancelled,
    )? != "device"
    {
        return Err("O transporte Android não está autorizado e pronto.".into());
    }
    match action {
        Action::Command(command) => {
            execute_input(adb, active, &command, cancelled).map(|_| Outcome::Done)
        }
        Action::Query(query) => {
            device::query(adb, &active.device.serial, query, cancelled).map(Outcome::Data)
        }
        Action::Screenshot if active.mcp.screen => {
            process::capture_png(adb, &active.device.serial, cancelled).map(Outcome::Image)
        }
        Action::Upload(paths, destination) if active.mcp.files && !active.read_only => {
            active
                .files
                .as_ref()
                .ok_or("Fila de cópias indisponível.")?
                .enqueue(paths, destination)?;
            Ok(Outcome::Done)
        }
        Action::Screenshot => {
            Err("Captura do Android via MCP não foi autorizada pelo operador.".into())
        }
        Action::Upload(..) => {
            Err("Transferências MCP exigem controle e permissão de arquivos.".into())
        }
    }
}

fn worker(
    rx: Receiver<Request>,
    tx: EventSender,
    token: Arc<AtomicU64>,
    disconnected: Arc<AtomicU64>,
    shutdown: Arc<AtomicBool>,
    mut tools: Tools,
    admission: Arc<Mutex<()>>,
) {
    let mut networks = HashMap::new();
    let mut session: Option<Session> = None;
    let mut last_scan: Option<Instant> = None;
    let mut last_devices: Option<Vec<Device>> = None;
    let mut scan_failed = false;
    loop {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }
        if session.as_ref().is_some_and(Session::expired) {
            stop_session(&mut session, &tx, &token, &admission, Ok("Temporizador concluído: sessão encerrada. A confiança ADB do Android não foi revogada.".into()));
        }
        if session
            .as_ref()
            .is_some_and(|s| s.generation != token.load(Ordering::SeqCst))
        {
            let active_gen = session.as_ref().map(|s| s.generation).unwrap_or(0);
            session = None;
            let stop_gen = disconnected.load(Ordering::SeqCst).max(active_gen);
            let _ = tx.send(Event::Stopped {
                generation: stop_gen,
                reason: "Sessão encerrada no VectraSCG. A autorização do Android não foi alterada."
                    .into(),
            });
        }
        let request = match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(request) => Some(request),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => None,
        };
        match request {
            Some(Request::Remote {
                request,
                generation,
            }) => {
                let result = if let Some(active) = session.as_ref().filter(|s| {
                    s.generation == generation
                        && generation == token.load(Ordering::SeqCst)
                        && !s.expired()
                }) {
                    if let Some(adb) = &tools.adb {
                        execute_remote(adb, active, request.action, &|| {
                            request.cancelled.load(Ordering::SeqCst)
                                || token.load(Ordering::SeqCst) != generation
                                || shutdown.load(Ordering::SeqCst)
                                || active.expired()
                        })
                    } else {
                        Err("ADB indisponível.".into())
                    }
                } else {
                    Err("Sessão MCP ausente, expirada ou substituída.".into())
                };
                (request.reply)(result);
            }
            #[cfg(test)]
            Some(Request::Barrier(done)) => {
                let _ = done.send(());
            }
            Some(Request::Shutdown) => break,
            Some(Request::Disconnect { generation }) => {
                if session.as_ref().is_some_and(|s| s.generation < generation) {
                    session = None;
                    let _ = tx.send(Event::Stopped {
                        generation,
                        reason: "Sessão encerrada no VectraSCG. A autorização do Android não foi alterada.".into(),
                    });
                }
            }
            Some(Request::Refresh) => {
                if session.is_none() {
                    tools = Tools::discover();
                }
                last_scan = None;
                last_devices = None;
            }
            Some(Request::InstallTools) => {
                let result = if session.is_some() || tools.ready() {
                    Err("As ferramentas já estão em uso ou disponíveis.".into())
                } else {
                    crate::tool_install::install(&|| shutdown.load(Ordering::SeqCst))
                };
                if let Ok(installed) = &result {
                    tools = installed.clone();
                    last_scan = None;
                    last_devices = None;
                }
                let _ = tx.send(Event::ToolsInstalled(result));
            }
            Some(Request::Network(action)) => {
                let cancelled = || shutdown.load(Ordering::SeqCst);
                let outcome = if session.is_some() {
                    Err("Encerre a sessão antes de alterar conexões ou pareamentos.".into())
                } else {
                    network_action_cancelable(&tools, action, &mut networks, &cancelled)
                };
                if shutdown.load(Ordering::SeqCst) {
                    break;
                }
                let _ = tx.send(Event::NetworkFinished(outcome));
                last_scan = None;
                last_devices = None;
            }
            Some(Request::Connect {
                device,
                options,
                generation,
            }) => {
                let accepted = {
                    let _guard = admission.lock().unwrap_or_else(|e| e.into_inner());
                    generation == token.load(Ordering::SeqCst) && !shutdown.load(Ordering::SeqCst)
                };
                if !accepted {
                    continue;
                }
                session = None;
                match start_cancelable(&tools, device, options, generation, &|| {
                    token.load(Ordering::SeqCst) != generation || shutdown.load(Ordering::SeqCst)
                }) {
                    Ok((mut next, title))
                        if generation == token.load(Ordering::SeqCst)
                            && !shutdown.load(Ordering::SeqCst) =>
                    {
                        let mut transfers = None;
                        if !next.read_only
                            && let Some(adb) = &tools.adb
                        {
                            let events = tx.clone();
                            let queue = FileQueue::new(
                                adb.clone(),
                                next.device.serial.clone(),
                                generation,
                                next.deadline,
                                token.clone(),
                                Arc::new(move |store| {
                                    let _ = events.send(Event::Transfers { generation, store });
                                }),
                            );
                            transfers = Some(Arc::clone(&queue.store));
                            next.files = Some(queue);
                        }
                        let _ = tx.send(Event::Started {
                            mcp: next.mcp,
                            deadline: next.deadline,
                            pid: next.child.id(),
                            title,
                            device: next.device.clone(),
                            read_only: next.read_only,
                            generation,
                            input_mode: next.input_mode,
                            transfers,
                        });
                        session = Some(next);
                    }
                    Ok(_) => {}
                    Err(error) if !shutdown.load(Ordering::SeqCst) => {
                        let _ = tx.send(Event::SessionError {
                            generation,
                            reason: error,
                        });
                    }
                    Err(_) => {}
                }
            }
            Some(Request::Upload {
                paths,
                destination,
                generation,
            }) => {
                let result = session
                    .as_ref()
                    .filter(|active| {
                        active.generation == generation
                            && generation == token.load(Ordering::SeqCst)
                            && !active.read_only
                            && !active.expired()
                    })
                    .and_then(|active| active.files.as_ref())
                    .ok_or_else(|| {
                        "Uma sessão de controle autorizada é necessária para enviar arquivos."
                            .to_owned()
                    })
                    .and_then(|files| files.enqueue(paths, destination));
                if let Err(message) = result {
                    let _ = tx.send(Event::CommandError {
                        generation,
                        message,
                    });
                }
            }
            Some(Request::Query { query, generation }) => {
                let result = if let Some(active) = session.as_ref().filter(|s| {
                    s.generation == generation
                        && generation == token.load(Ordering::SeqCst)
                        && !s.expired()
                }) {
                    if let Some(adb) = &tools.adb {
                        device::query(adb, &active.device.serial, query, &|| {
                            token.load(Ordering::SeqCst) != generation || active.expired()
                        })
                    } else {
                        Err("ADB indisponível.".into())
                    }
                } else {
                    Err("Autorize uma sessão antes de consultar o Android.".into())
                };
                let _ = tx.send(Event::Queried { generation, result });
            }
            Some(Request::Input {
                command,
                generation,
            }) => {
                if let Some(active) = &session
                    && !active.read_only
                    && !active.expired()
                    && generation == active.generation
                    && generation == token.load(Ordering::SeqCst)
                    && let Some(adb) = &tools.adb
                {
                    let result = execute_input(adb, active, &command, &|| {
                        token.load(Ordering::SeqCst) != generation || active.expired()
                    });
                    match result {
                        Ok(_) => {
                            let _ = tx.send(Event::Notice {
                                generation,
                                message: "Comando enviado. Confira o resultado no aparelho.".into(),
                            });
                        }
                        Err(error) => {
                            if input::is_permission_denied(&error) {
                                let _ = tx.send(Event::InputPermissionDenied { generation });
                            } else {
                                let _ = tx.send(Event::CommandError {
                                    generation,
                                    message: input::friendly_error(&error),
                                });
                            }
                        }
                    }
                }
            }
            None => {}
        }
        if let Some(active) = &mut session
            && active.input_denied.load(Ordering::SeqCst)
            && !active.input_warning_sent
        {
            active.input_warning_sent = true;
            let _ = tx.send(Event::InputPermissionDenied {
                generation: active.generation,
            });
        }
        if let Some(active) = &session
            && let Ok(mut pending) = active.video.lock()
        {
            let updates = std::mem::take(&mut *pending);
            drop(pending);
            let generation = active.generation;
            if let Some(size) = updates.size {
                let _ = tx.send(Event::VideoSize { generation, size });
            }
            if let Some(sample) = updates.sample {
                let _ = tx.send(Event::FrameRateSample { generation, sample });
            }
        }
        let stopped = session
            .as_mut()
            .and_then(|active| match active.child.try_wait() {
                Ok(Some(status)) => Some(active.collect_exit_reason(status)),
                Err(error) => Some(Err(format!(
                    "Não foi possível acompanhar o espelhamento: {error}"
                ))),
                Ok(None) => None,
            });
        if let Some(reason) = stopped {
            stop_session(&mut session, &tx, &token, &admission, reason);
        }
        if last_scan.is_none_or(|at| at.elapsed() >= Duration::from_secs(3)) {
            last_scan = Some(Instant::now());
            if let Some(adb) = &tools.adb {
                let cancelled = || shutdown.load(Ordering::SeqCst);
                match process::run_cancelable(
                    adb,
                    &["devices", "-l"],
                    Duration::from_secs(5),
                    &cancelled,
                ) {
                    Ok(output) => {
                        scan_failed = false;
                        let mut devices = parse_devices(&output);
                        for device in &mut devices {
                            if let Some(kind) =
                                networks.get(&network::canonical_serial(&device.serial))
                            {
                                device.transport = Transport::Network(*kind);
                            }
                        }
                        if let Some(active) = &session {
                            match confirm_connection(adb, active, &devices, &cancelled) {
                                Ok(()) => {
                                    if let Some(device) = devices
                                        .iter_mut()
                                        .find(|d| d.serial == active.device.serial)
                                    {
                                        device.state = DeviceState::Ready;
                                    } else {
                                        devices.push(active.device.clone());
                                    }
                                }
                                Err(reason) if !shutdown.load(Ordering::SeqCst) => {
                                    stop_session(&mut session, &tx, &token, &admission, Ok(reason))
                                }
                                Err(_) => break,
                            }
                        }
                        if last_devices.as_ref() != Some(&devices) {
                            last_devices = Some(devices.clone());
                            let _ = tx.send(Event::Devices(devices, tools.clone()));
                        }
                    }
                    Err(_) if shutdown.load(Ordering::SeqCst) => break,
                    Err(error) => {
                        if let Some(active) = &session
                            && let Err(reason) = confirm_connection(adb, active, &[], &cancelled)
                        {
                            if shutdown.load(Ordering::SeqCst) {
                                break;
                            }
                            stop_session(&mut session, &tx, &token, &admission, Ok(reason));
                        }
                        if session.is_none() && last_devices.as_ref().is_none_or(|d| !d.is_empty())
                        {
                            last_devices = Some(Vec::new());
                            let _ = tx.send(Event::Devices(Vec::new(), tools.clone()));
                        }
                        if !scan_failed {
                            let _ = tx.send(Event::Error(format!(
                                "Não foi possível atualizar a lista de aparelhos: {error}"
                            )));
                        }
                        scan_failed = true;
                    }
                }
            } else if last_devices.is_none() {
                last_devices = Some(Vec::new());
                let _ = tx.send(Event::Devices(Vec::new(), tools.clone()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_permissions_are_enforced_by_worker_and_read_only_cannot_control() {
        let fixture = crate::test_support::Fixture::new();
        let (mut session, _) = start(
            &fixture.tools(),
            fixture.device(),
            SessionOptions {
                read_only: true,
                ..Default::default()
            },
            1,
        )
        .unwrap();
        let adb = fixture.tools().adb.unwrap();
        assert!(execute_remote(&adb, &session, Action::Query(Query::Overview), &|| false).is_err());
        session.mcp.enabled = true;
        assert!(matches!(
            execute_remote(&adb, &session, Action::Query(Query::Overview), &|| false),
            Ok(Outcome::Data(_))
        ));
        assert!(
            execute_remote(
                &adb,
                &session,
                Action::Command(DeviceCommand::Key(crate::commands::Key::Back)),
                &|| false
            )
            .is_err()
        );
        assert!(!fixture.dir.join("hid.log").exists());
        assert!(execute_remote(&adb, &session, Action::Screenshot, &|| false).is_err());
        session.mcp.screen = true;
        let png = crate::image_io::encode_rgba(&eframe::egui::ColorImage::new(
            [2, 1],
            vec![
                eframe::egui::Color32::from_rgb(0, 255, 128),
                eframe::egui::Color32::WHITE,
            ],
        ))
        .unwrap();
        std::fs::write(fixture.dir.join("screenshot.png"), &png).unwrap();
        assert!(
            matches!(execute_remote(&adb,&session,Action::Screenshot,&||false),Ok(Outcome::Image(bytes)) if bytes==png)
        );
        assert!(
            execute_remote(
                &adb,
                &session,
                Action::Upload(vec![fixture.dir.join("test.txt")], Destination::Downloads),
                &|| false
            )
            .is_err()
        );
        assert!(!fixture.dir.join("push.log").exists());
    }

    #[test]
    fn full_request_queue_does_not_revoke_the_current_generation() {
        let fixture = crate::test_support::Fixture::new();
        let (tx, rx) = mpsc::sync_channel(1);
        let (_events_tx, events) = mpsc::channel();
        let bridge = Bridge {
            tx,
            events,
            generation: Arc::new(AtomicU64::new(7)),
            disconnected: Arc::new(AtomicU64::new(0)),
            shutdown: Arc::new(AtomicBool::new(false)),
            admission: Arc::new(Mutex::new(())),
            worker: None,
        };
        bridge.refresh().unwrap();
        assert!(
            bridge
                .connect(fixture.device(), SessionOptions::default())
                .is_err()
        );
        assert!(bridge.is_current(7));
        assert!(matches!(rx.recv().unwrap(), Request::Refresh));
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        assert!(bridge.is_current(8));
        assert!(matches!(
            rx.recv().unwrap(),
            Request::Connect { generation: 8, .. }
        ));
        drop(rx);
    }

    #[test]
    fn disconnect_during_transport_preflight_never_starts_scrcpy() {
        let fixture = crate::test_support::Fixture::new();
        std::fs::write(fixture.dir.join("slow-transport"), "").unwrap();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !fixture.dir.join("transport-waiting").exists() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        let started = Instant::now();
        bridge.disconnect();
        let (done, received) = mpsc::channel();
        bridge.send(Request::Barrier(done)).unwrap();
        received.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(!fixture.dir.join("scrcpy-args.txt").exists());
        assert!(!fixture.dir.join("hid.log").exists());
    }

    #[test]
    fn disconnect_cancels_in_flight_hid_without_waiting_for_its_timeout() {
        let fixture = crate::test_support::Fixture::new();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        std::fs::write(fixture.dir.join("slow-hid"), "").unwrap();
        bridge
            .input(DeviceCommand::Key(crate::commands::Key::Home))
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !fixture.dir.join("hid-running").exists() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        bridge.disconnect();
        let (done, received) = mpsc::channel();
        bridge.send(Request::Barrier(done)).unwrap();
        received.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(!fixture.dir.join("hid.log").exists());
    }

    #[test]
    fn overview_and_apps_require_session_and_read_only_cannot_launch_them() {
        for read_only in [true, false] {
            let fixture = crate::test_support::Fixture::new();
            let bridge = Bridge::with_tools(fixture.tools());
            bridge.query(Query::Overview).unwrap();
            assert!(matches!(
                wait_for(&bridge, |e| matches!(e, Event::Queried { .. })),
                Event::Queried { result: Err(_), .. }
            ));
            bridge
                .connect(
                    fixture.device(),
                    SessionOptions {
                        read_only,
                        ..Default::default()
                    },
                )
                .unwrap();
            wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
            bridge.query(Query::Overview).unwrap();
            let Event::Queried {
                result: Ok(Data::Overview(info)),
                ..
            } = wait_for(&bridge, |e| matches!(e, Event::Queried { .. }))
            else {
                panic!("Informações esperadas")
            };
            assert_eq!(info.battery, Some(72.0));
            assert_eq!(info.model, "Teste");
            assert_eq!(info.display_size, Some([1080, 2400]));
            assert_eq!(info.storage, Some((60000 * 1024, 100000 * 1024)));
            bridge.query(Query::Apps).unwrap();
            let Event::Queried {
                result: Ok(Data::Apps(apps)),
                ..
            } = wait_for(&bridge, |e| matches!(e, Event::Queried { .. }))
            else {
                panic!("Aplicativos esperados")
            };
            assert_eq!(apps.len(), 2);
            bridge
                .input(DeviceCommand::Launch(apps[1].clone()))
                .unwrap();
            bridge
                .input(DeviceCommand::Settings(crate::device::Setting::Display))
                .unwrap();
            let (done, received) = mpsc::channel();
            bridge.send(Request::Barrier(done)).unwrap();
            received.recv_timeout(Duration::from_secs(3)).unwrap();
            assert_eq!(fixture.dir.join("launch.log").exists(), !read_only);
            if !read_only {
                std::fs::write(fixture.dir.join("launch-fail"), "").unwrap();
                bridge
                    .input(DeviceCommand::Launch(apps[0].clone()))
                    .unwrap();
                wait_for(
                    &bridge,
                    |e| matches!(e, Event::CommandError { message, .. } if message.contains("recusou a abertura")),
                );
                assert!(bridge.is_current(1));
            }
        }
    }

    #[test]
    fn session_timer_ends_video_without_revoking_android_trust() {
        let fixture = crate::test_support::Fixture::new();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(
                fixture.device(),
                SessionOptions {
                    read_only: true,
                    session_limit: Some(Duration::from_secs(1)),
                    ..Default::default()
                },
            )
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        assert!(
            matches!(wait_for(&bridge, |e| matches!(e, Event::Stopped { .. })), Event::Stopped { reason, .. } if reason.contains("Temporizador concluído") && reason.contains("não foi revogada"))
        );
        assert!(!bridge.is_current(1));
    }

    #[test]
    fn disconnect_cancels_a_slow_device_query() {
        let fixture = crate::test_support::Fixture::new();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(
                fixture.device(),
                SessionOptions {
                    read_only: true,
                    ..Default::default()
                },
            )
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        std::fs::write(fixture.dir.join("query-slow"), "").unwrap();
        bridge.query(Query::Overview).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !fixture.dir.join("query-running").exists() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        let started = Instant::now();
        bridge.disconnect();
        wait_for(&bridge, |e| matches!(e, Event::Stopped { .. }));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn video_presets_preserve_privacy_and_power_flags_are_blocked_in_read_only() {
        let mut options = SessionOptions {
            read_only: true,
            audio: false,
            clipboard: false,
            stay_awake: true,
            screen_off: true,
            ..Default::default()
        };
        for preset in VideoPreset::ALL {
            preset.apply(&mut options);
            assert!(
                options.read_only
                    && !options.audio
                    && !options.clipboard
                    && options.stay_awake
                    && options.screen_off
            );
        }
        for read_only in [true, false] {
            let fixture = crate::test_support::Fixture::new();
            options.read_only = read_only;
            let (session, _) =
                start(&fixture.tools(), fixture.device(), options.clone(), 1).unwrap();
            let deadline = Instant::now() + Duration::from_secs(2);
            while !fixture.dir.join("scrcpy-args.txt").exists() {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(5));
            }
            let args = std::fs::read_to_string(fixture.dir.join("scrcpy-args.txt")).unwrap();
            assert_eq!(args.contains("--stay-awake"), !read_only);
            assert_eq!(args.contains("--turn-screen-off"), !read_only);
            assert_eq!(args.contains("--no-power-on"), read_only);
            drop(session);
        }
    }

    #[test]
    fn worker_requests_repaint_when_new_state_arrives() {
        let fixture = crate::test_support::Fixture::new();
        let ctx = eframe::egui::Context::default();
        let (wake, observed) = mpsc::channel();
        ctx.set_request_repaint_callback(move |_| {
            let _ = wake.send(());
        });
        let bridge = Bridge::with_tools_and_context(fixture.tools(), Some(ctx));
        wait_for(&bridge, |e| matches!(e, Event::Devices(_, _)));
        observed
            .recv_timeout(Duration::from_secs(1))
            .expect("O estado deve acordar a interface sem aguardar polling");
    }

    #[test]
    fn frame_rate_and_buffer_are_applied_without_changing_input_permissions() {
        let fixture = crate::test_support::Fixture::new();
        let (session, _) = start(
            &fixture.tools(),
            fixture.device(),
            SessionOptions {
                frame_rate: FrameRate::Fps120,
                video_buffer: VideoBuffer::Smooth50,
                ..Default::default()
            },
            1,
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while !fixture.dir.join("scrcpy-args.txt").exists() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        let args = std::fs::read_to_string(fixture.dir.join("scrcpy-args.txt")).unwrap();
        assert!(!args.contains("--print-fps"));
        assert!(args.contains("--video-codec=h264") && args.contains("--video-bit-rate|8M"));
        assert!(args.contains("--max-fps=120") && args.contains("--video-buffer=50"));
        assert!(args.contains("--mouse=uhid") && args.contains("--shortcut-mod=lalt"));
        assert!(args.contains("--no-clipboard-autosync"));
        drop(session);
    }

    #[test]
    fn keyboard_settings_work_in_hid_mode_but_read_only_cannot_open_them() {
        for read_only in [false, true] {
            let fixture = crate::test_support::Fixture::new();
            let bridge = Bridge::with_tools(fixture.tools());
            bridge
                .connect(
                    fixture.device(),
                    SessionOptions {
                        read_only,
                        ..Default::default()
                    },
                )
                .unwrap();
            wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
            bridge.input(DeviceCommand::KeyboardSettings).unwrap();
            let (done, received) = mpsc::channel();
            bridge.send(Request::Barrier(done)).unwrap();
            received.recv_timeout(Duration::from_secs(3)).unwrap();
            assert_eq!(
                fixture.dir.join("keyboard-settings.log").exists(),
                !read_only
            );
            assert!(!fixture.dir.join("input.log").exists());
        }
    }

    #[test]
    #[ignore = "Requer VECTRA_HARDWARE_SERIAL autorizado; abre vídeo somente leitura fora da tela e verifica a resolução recebida pelo worker"]
    fn real_read_only_session_reports_video_size() {
        let serial = std::env::var("VECTRA_HARDWARE_SERIAL")
            .expect("Selecione explicitamente o Android autorizado");
        let bridge = Bridge::new();
        let listed = wait_for(
            &bridge,
            |e| matches!(e, Event::Devices(devices, _) if devices.iter().any(|d| d.serial == serial && d.state == DeviceState::Ready)),
        );
        let Event::Devices(devices, _) = listed else {
            unreachable!()
        };
        let device = devices.into_iter().find(|d| d.serial == serial).unwrap();
        bridge
            .connect(
                device,
                SessionOptions {
                    read_only: true,
                    ..Default::default()
                },
            )
            .unwrap();
        wait_for(&bridge, |e| {
            matches!(
                e,
                Event::Started {
                    read_only: true,
                    ..
                }
            )
        });
        let Event::VideoSize { size, generation } =
            wait_for(&bridge, |e| matches!(e, Event::VideoSize { .. }))
        else {
            unreachable!()
        };
        assert!(bridge.is_current(generation));
        eprintln!(
            "Worker real confirmou vídeo somente leitura {} × {}.",
            size.width, size.height
        );
        bridge.disconnect();
        wait_for(&bridge, |e| matches!(e, Event::Stopped { .. }));
    }

    #[test]
    fn video_dimensions_reject_invalid_output_and_follow_rotation() {
        let portrait = VideoSize::from_diagnostic("INFO: Texture: 496x1080\r\n").unwrap();
        assert!(portrait.aspect() < 1.0);
        let landscape = VideoSize::from_diagnostic("INFO: Texture: 1080x496").unwrap();
        assert!(landscape.aspect() > 1.0);
        for line in [
            "INFO: Texture: 0x1080",
            "INFO: Texture: 496x0",
            "INFO: Texture: 999999x1080",
            "INFO: Texture: 496x1080 trailing",
            "[server] INFO: Texture: 20x20",
        ] {
            assert!(VideoSize::from_diagnostic(line).is_none(), "{line}");
        }
    }

    #[test]
    fn cancelled_start_failure_cannot_affect_the_next_session() {
        let fixture = crate::test_support::Fixture::new();
        std::fs::write(fixture.dir.join("slow-state-once"), "").unwrap();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !fixture.dir.join("state-waiting").exists() {
            assert!(
                Instant::now() < deadline,
                "Preflight não alcançou get-state: arquivos={:?}, eventos={:?}",
                std::fs::read_dir(&fixture.dir)
                    .unwrap()
                    .map(|entry| entry.unwrap().file_name())
                    .collect::<Vec<_>>(),
                bridge.events.try_iter().collect::<Vec<_>>()
            );
            thread::sleep(Duration::from_millis(5));
        }
        bridge.disconnect();
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        let error = wait_for(&bridge, |e| matches!(e, Event::SessionError { .. }));
        assert!(
            !bridge.is_current(error.generation().unwrap()),
            "Falhas antigas devem ser ignoradas pela interface"
        );
        let started = wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        assert!(bridge.is_current(started.generation().unwrap()));
        bridge
            .input(DeviceCommand::Key(crate::commands::Key::Back))
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Notice { .. }));
    }

    #[test]
    fn discovery_failure_does_not_end_a_directly_confirmed_session() {
        let fixture = crate::test_support::Fixture::new();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        for marker in ["scan-empty", "scan-fail"] {
            let _ = std::fs::remove_file(fixture.dir.join("get-state.log"));
            std::fs::write(fixture.dir.join(marker), "").unwrap();
            bridge.refresh().unwrap();
            let (done, received) = mpsc::channel();
            bridge.send(Request::Barrier(done)).unwrap();
            received.recv_timeout(Duration::from_secs(4)).unwrap();
            assert!(
                std::fs::read_to_string(fixture.dir.join("get-state.log"))
                    .unwrap()
                    .contains("VECTRA-TEST")
            );
            assert!(bridge.is_current(1));
            assert!(
                !bridge
                    .events
                    .try_iter()
                    .any(|e| matches!(e, Event::Stopped { .. } | Event::SessionError { .. }))
            );
            bridge
                .input(DeviceCommand::Key(crate::commands::Key::Home))
                .unwrap();
            wait_for(&bridge, |e| matches!(e, Event::Notice { .. }));
            std::fs::remove_file(fixture.dir.join(marker)).unwrap();
        }
    }

    #[test]
    fn explicit_unauthorized_state_ends_control_and_invalidates_commands() {
        let fixture = crate::test_support::Fixture::new();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        std::fs::write(fixture.dir.join("unauthorized"), "").unwrap();
        bridge.refresh().unwrap();
        let stopped = wait_for(&bridge, |e| matches!(e, Event::Stopped { .. }));
        assert!(
            matches!(stopped, Event::Stopped { reason, .. } if reason.contains("não autoriza mais"))
        );
        assert!(!bridge.is_current(1));
        bridge
            .input(DeviceCommand::Key(crate::commands::Key::Home))
            .unwrap();
        let source = fixture.dir.join("revoked-session.txt");
        std::fs::write(&source, "não enviar").unwrap();
        bridge.upload(vec![source], Destination::Downloads).unwrap();
        wait_for(
            &bridge,
            |e| matches!(e, Event::CommandError { message, .. } if message.contains("sessão de controle")),
        );
        let (done, received) = mpsc::channel();
        bridge.send(Request::Barrier(done)).unwrap();
        received.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(!fixture.dir.join("hid.log").exists());
    }

    #[test]
    fn frame_counter_and_codec_reach_scrcpy_in_read_only_mode() {
        let fixture = crate::test_support::Fixture::new();
        let bridge = Bridge::with_tools(fixture.tools());
        let options = SessionOptions {
            codec: Codec::H265,
            bitrate_mbps: Some(4),
            show_fps: true,
            read_only: true,
            ..Default::default()
        };
        bridge.connect(fixture.device(), options).unwrap();
        let event = wait_for(&bridge, |e| matches!(e, Event::FrameRateSample { .. }));
        assert!(bridge.is_current(event.generation().unwrap()));
        let Event::FrameRateSample { sample, .. } = event else {
            unreachable!()
        };
        assert_eq!((sample.fps, sample.skipped), (49, 2));
        let args = std::fs::read_to_string(fixture.dir.join("scrcpy-args.txt")).unwrap();
        assert!(args.contains("--video-codec=h265"));
        assert!(args.contains("--video-bit-rate|4M"));
        assert!(args.contains("--no-control"));
        assert!(args.contains("--no-power-on"));
        assert!(!args.contains("--mouse="));
    }

    #[test]
    fn low_resource_options_reach_scrcpy_without_changing_consent() {
        for pc_only in [false, true] {
            let fixture = crate::test_support::Fixture::new();
            let mut options = SessionOptions {
                read_only: !pc_only,
                audio: true,
                stay_awake: true,
                bitrate_mbps: Some(16),
                codec: Codec::H265,
                session_limit: Some(Duration::from_secs(120)),
                ..Default::default()
            };
            if !pc_only {
                VideoPreset::Reading.apply(&mut options);
            }
            let before = options.clone();
            options.prepare_pc_only();
            if pc_only {
                assert!(VideoPreset::Minimum.matches(&options));
                assert_eq!(options.video_budget_mb(Duration::from_secs(120)), 15.0);
            } else {
                assert_eq!(options, before);
            }
            assert_eq!(options.session_limit, before.session_limit);
            assert_eq!(options.mcp, before.mcp);
            assert_eq!(options.clipboard, before.clipboard);
            let bridge = Bridge::with_tools(fixture.tools());
            bridge.connect(fixture.device(), options).unwrap();
            wait_for(&bridge, |event| matches!(event, Event::VideoSize { .. }));
            let args = std::fs::read_to_string(fixture.dir.join("scrcpy-args.txt")).unwrap();
            assert_eq!(args.contains("--no-control"), !pc_only);
            assert_eq!(args.contains("--turn-screen-off"), pc_only);
            assert_eq!(args.contains("--no-audio"), pc_only);
            assert!(args.contains("--no-power-on"));
            assert!(!args.contains("--stay-awake"));
            if pc_only {
                assert!(args.contains("--max-size|480"));
                assert!(args.contains("--max-fps=15"));
                assert!(args.contains("--video-bit-rate|1M"));
                assert!(args.contains("--video-codec=h264"));
            } else {
                assert!(args.contains("--max-size|720"));
                assert!(args.contains("--max-fps=5"));
                assert!(args.contains("--video-bit-rate|2M"));
            }
        }
    }

    #[test]
    fn intermediate_video_settings_reach_scrcpy_independently_in_view_only() {
        let fixture = crate::test_support::Fixture::new();
        let options = SessionOptions {
            quality: Quality::Compact,
            frame_rate: FrameRate::Fps45,
            bitrate_mbps: Some(3),
            read_only: true,
            ..Default::default()
        };
        let bridge = Bridge::with_tools(fixture.tools());
        bridge.connect(fixture.device(), options).unwrap();
        wait_for(&bridge, |event| matches!(event, Event::VideoSize { .. }));
        let args = std::fs::read_to_string(fixture.dir.join("scrcpy-args.txt")).unwrap();
        assert!(args.contains("--max-size|640"));
        assert!(args.contains("--video-bit-rate|3M"));
        assert!(args.contains("--max-fps=45"));
        assert!(args.contains("--no-control"));
        assert!(args.contains("--no-power-on"));
    }

    #[test]
    fn navigation_and_high_motion_presets_keep_the_session_limits_and_codec() {
        let mut options = SessionOptions {
            codec: Codec::H265,
            session_limit: Some(Duration::from_secs(120)),
            ..Default::default()
        };
        for (preset, size, fps, mb) in [
            (VideoPreset::Navigation, 960, 24, 60.0),
            (VideoPreset::HighMotion, 1280, 90, 180.0),
        ] {
            options.bitrate_mbps = Some(3);
            preset.apply(&mut options);
            assert!(preset.matches(&options));
            assert_eq!(options.quality.settings().0, size);
            assert_eq!(options.frame_rate.fps(), fps);
            assert_eq!(options.video_buffer, VideoBuffer::Immediate);
            assert_eq!(options.codec, Codec::H265);
            assert_eq!(options.session_limit, Some(Duration::from_secs(120)));
            assert_eq!(options.video_budget_mb(Duration::from_secs(120)), mb);
        }
    }

    #[test]
    fn presets_reset_manual_bitrate_and_keep_the_selected_codec_and_counter() {
        let mut options = SessionOptions {
            codec: Codec::Av1,
            bitrate_mbps: Some(24),
            show_fps: true,
            ..Default::default()
        };
        assert!(!VideoPreset::Balanced.matches(&options));
        VideoPreset::Economy.apply(&mut options);
        assert!(VideoPreset::Economy.matches(&options));
        assert_eq!(options.bitrate(), "2M");
        assert_eq!(options.codec, Codec::Av1);
        assert!(options.show_fps);
    }

    #[test]
    fn invalid_bitrate_is_rejected_before_starting_scrcpy() {
        let fixture = crate::test_support::Fixture::new();
        for rate in [0, 33] {
            let options = SessionOptions {
                bitrate_mbps: Some(rate),
                ..Default::default()
            };
            assert!(start(&fixture.tools(), fixture.device(), options, 1).is_err());
        }
        assert!(!fixture.dir.join("scrcpy-args.txt").exists());
    }

    #[test]
    fn video_size_changes_reach_the_current_session() {
        let fixture = crate::test_support::Fixture::new();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        let portrait = wait_for(&bridge, |e| matches!(e, Event::VideoSize { .. }));
        assert!(
            matches!(portrait, Event::VideoSize { size, .. } if size == VideoSize { width: 496, height: 1080 })
        );
        std::fs::write(fixture.dir.join("frame-size.txt"), "1080x496").unwrap();
        let landscape = wait_for(
            &bridge,
            |e| matches!(e, Event::VideoSize { size, .. } if size.width == 1080),
        );
        assert!(bridge.is_current(landscape.generation().unwrap()));
    }

    #[test]
    fn parses_usb_and_network_states_without_emulators() {
        let devices = parse_devices(
            "List of devices attached\nABC device usb:1 product:shiba_beta model:Pixel_8 device:shiba transport_id:1\nDEF unauthorized usb:2\nGHI offline\n192.168.0.1:5555 device product:kalama model:Network device:kalama\nemulator-5554 device\n* daemon started successfully\n",
        );
        assert_eq!(devices.len(), 4);
        assert_eq!(devices[0].model, "Pixel 8");
        assert_eq!(devices[0].product, "shiba beta shiba");
        assert_eq!(devices[1].state, DeviceState::Unauthorized);
        assert_eq!(devices[2].state, DeviceState::Offline);
        assert_eq!(devices[3].transport, Transport::Network(NetworkKind::Other));
        assert_eq!(devices[3].product, "kalama");
    }
    #[test]
    fn quality_presets_have_expected_limits() {
        assert_eq!(Quality::Balanced.settings(), (1080, 8));
    }

    fn wait_for(bridge: &Bridge, predicate: impl Fn(&Event) -> bool) -> Event {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let event = bridge
                .events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("O worker não respondeu no prazo do teste");
            if predicate(&event) {
                return event;
            }
        }
    }

    #[test]
    fn sdk_accepts_full_swipe_duration_plus_transport_overhead() {
        let fixture = crate::test_support::Fixture::new();
        let tools = fixture.tools();
        let (mut session, _) = start(
            &tools,
            fixture.device(),
            SessionOptions {
                input_mode: InputMode::Touch,
                ..Default::default()
            },
            1,
        )
        .unwrap();
        let adb = tools.adb.unwrap();
        std::fs::write(fixture.dir.join("timed-swipe"), "").unwrap();
        let gesture = DeviceCommand::Swipe {
            from: (539, 1199),
            to: (539, 1199),
            duration: 5000,
        };
        execute_input(&adb, &session, &gesture, &|| false).unwrap();
        session.read_only = true;
        assert!(execute_input(&adb, &session, &gesture, &|| false).is_err());
        let log = std::fs::read_to_string(fixture.dir.join("input.log")).unwrap();
        assert_eq!(log.lines().count(), 1);
        assert!(
            log.trim_end()
                .ends_with("input|swipe|539|1199|539|1199|5000")
        );
    }

    #[test]
    fn usb_session_controls_and_disconnect_invalidate_pending_input() {
        let fixture = crate::test_support::Fixture::new();
        let bridge = Bridge::with_tools(fixture.tools());
        wait_for(&bridge, |e| matches!(e, Event::Devices(_, _)));
        bridge
            .connect(
                fixture.device(),
                SessionOptions {
                    input_mode: InputMode::Touch,
                    ..Default::default()
                },
            )
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        bridge
            .input(DeviceCommand::Key(crate::commands::Key::Home))
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Notice { .. }));
        let log = std::fs::read_to_string(fixture.dir.join("input.log")).unwrap();
        assert!(log.contains("keyevent|3"));
        bridge.disconnect();
        bridge
            .input(DeviceCommand::Key(crate::commands::Key::Power))
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Stopped { .. }));
        drop(bridge);
        let log = std::fs::read_to_string(fixture.dir.join("input.log")).unwrap();
        assert!(
            !log.contains("keyevent|26"),
            "Sessão encerrada não deve enviar novos comandos"
        );
    }

    #[test]
    fn read_only_blocks_commands_in_worker_and_scrcpy() {
        let fixture = crate::test_support::Fixture::new();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(
                fixture.device(),
                SessionOptions {
                    read_only: true,
                    ..Default::default()
                },
            )
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        let source = fixture.dir.join("read-only.txt");
        std::fs::write(&source, "não enviar").unwrap();
        bridge.upload(vec![source], Destination::Downloads).unwrap();
        wait_for(
            &bridge,
            |e| matches!(e, Event::CommandError { message, .. } if message.contains("sessão de controle")),
        );
        bridge
            .input(DeviceCommand::Key(crate::commands::Key::Home))
            .unwrap();
        let (done, received) = mpsc::channel();
        bridge.send(Request::Barrier(done)).unwrap();
        received.recv_timeout(Duration::from_secs(3)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !fixture.dir.join("scrcpy-args.txt").exists() {
            assert!(Instant::now() < deadline, "O processo de teste não iniciou");
            thread::sleep(Duration::from_millis(5));
        }
        // Comprova o bloqueio antes de invalidar a geração ao encerrar.
        drop(bridge);
        assert!(!fixture.dir.join("input.log").exists());
        assert!(!fixture.dir.join("push.log").exists());
        let args = std::fs::read_to_string(fixture.dir.join("scrcpy-args.txt")).unwrap();
        assert!(args.contains("--no-control"));
        assert!(args.contains("--no-clipboard-autosync"));
        assert!(args.contains("--no-audio"));
    }

    #[test]
    fn refuses_network_transport_even_when_it_has_a_usb_like_serial() {
        let fixture = crate::test_support::Fixture::new();
        std::fs::write(fixture.dir.join("transport.txt"), "local").unwrap();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        let event = wait_for(&bridge, |e| matches!(e, Event::SessionError { .. }));
        assert!(
            matches!(event, Event::SessionError { reason: message, .. } if message.contains("transporte do aparelho mudou"))
        );
        drop(bridge);
        assert!(!fixture.dir.join("scrcpy-args.txt").exists());
    }

    #[test]
    fn physical_disconnect_ends_session_without_automatic_reconnection() {
        let fixture = crate::test_support::Fixture::new();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        std::fs::write(fixture.dir.join("disconnected"), "").unwrap();
        let event = wait_for(&bridge, |e| matches!(e, Event::Stopped { .. }));
        assert!(
            matches!(event, Event::Stopped { reason: message, .. } if message.contains("Conexão perdida"))
        );
        assert!(!bridge.is_current(1));
        drop(bridge);
    }

    #[test]
    fn pair_uses_stdin_and_redacts_code_on_failure() {
        use crate::network::{Endpoint, PairingCode};
        let fixture = crate::test_support::Fixture::new();
        let mut known = HashMap::new();
        let pair = || NetworkAction::Pair {
            endpoint: Endpoint::parse("192.168.1.20:37123").unwrap(),
            code: PairingCode::parse("012345".into()).unwrap(),
        };
        let result = network_action(&fixture.tools(), pair(), &mut known).unwrap();
        assert!(result.message.contains("Pareamento aceito"));
        let args = std::fs::read_to_string(fixture.dir.join("pair-args.txt")).unwrap();
        assert_eq!(args, "pair|192.168.1.20:37123");
        assert!(!args.contains("012345"));
        std::fs::write(fixture.dir.join("pair-fail"), "").unwrap();
        let error = network_action(&fixture.tools(), pair(), &mut known).unwrap_err();
        assert!(error.contains("[código omitido]"));
        assert!(!error.contains("012345"));
    }

    #[test]
    fn wrong_pairing_or_disconnect_destination_never_changes_known_transport_state() {
        let fixture = crate::test_support::Fixture::new();
        let endpoint = crate::network::Endpoint::parse("192.168.1.20:5555").unwrap();
        let mut known = HashMap::new();
        known.insert(endpoint.to_string(), NetworkKind::Wifi);
        std::fs::write(
            fixture.dir.join("pair-response.txt"),
            "Successfully paired to 192.168.1.21:5555 [guid=012345]",
        )
        .unwrap();
        let error = network_action(
            &fixture.tools(),
            NetworkAction::Pair {
                endpoint: endpoint.clone(),
                code: crate::network::PairingCode::parse("012345".into()).unwrap(),
            },
            &mut known,
        )
        .unwrap_err();
        assert!(!error.contains("012345"));
        std::fs::write(
            fixture.dir.join("disconnect-response.txt"),
            "disconnected 192.168.1.21:5555",
        )
        .unwrap();
        assert!(
            network_action(
                &fixture.tools(),
                NetworkAction::Disconnect {
                    serial: endpoint.to_string()
                },
                &mut known
            )
            .is_err()
        );
        assert_eq!(known.get(&endpoint.to_string()), Some(&NetworkKind::Wifi));
    }
    #[test]
    fn network_connect_failure_with_zero_exit_is_not_success() {
        let fixture = crate::test_support::Fixture::new();
        std::fs::write(fixture.dir.join("connect-fail"), "").unwrap();
        let mut known = HashMap::new();
        let result = network_action(
            &fixture.tools(),
            NetworkAction::Connect {
                endpoint: crate::network::Endpoint::parse("192.168.1.20:5555").unwrap(),
                kind: NetworkKind::Wifi,
            },
            &mut known,
        );
        assert!(result.is_err());
        assert!(known.is_empty());
    }

    #[test]
    fn wifi_and_pan_connections_require_separate_session_consent_and_end_on_network_loss() {
        for kind in [NetworkKind::Wifi, NetworkKind::BluetoothPan] {
            let fixture = crate::test_support::Fixture::new();
            let bridge = Bridge::with_tools(fixture.tools());
            let address = "192.168.44.1:5555";
            bridge
                .network(NetworkAction::Connect {
                    endpoint: crate::network::Endpoint::parse(address).unwrap(),
                    kind,
                })
                .unwrap();
            wait_for(&bridge, |e| matches!(e, Event::NetworkFinished(Ok(_))));
            assert!(
                !fixture.dir.join("scrcpy-args.txt").exists(),
                "Conectar transporte não autoriza espelhamento"
            );
            let devices = wait_for(
                &bridge,
                |e| matches!(e, Event::Devices(devices, _) if devices.iter().any(|d| d.serial == address)),
            );
            let Event::Devices(devices, _) = devices else {
                unreachable!()
            };
            let device = devices.into_iter().find(|d| d.serial == address).unwrap();
            assert_eq!(device.transport, Transport::Network(kind));
            bridge
                .connect(
                    device,
                    SessionOptions {
                        input_mode: InputMode::Touch,
                        ..Default::default()
                    },
                )
                .unwrap();
            wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
            bridge
                .input(DeviceCommand::Key(crate::commands::Key::Home))
                .unwrap();
            wait_for(&bridge, |e| matches!(e, Event::Notice { .. }));
            assert!(
                std::fs::read_to_string(fixture.dir.join("input.log"))
                    .unwrap()
                    .contains(address)
            );
            std::fs::write(fixture.dir.join("network-offline"), "").unwrap();
            wait_for(
                &bridge,
                |e| matches!(e, Event::Stopped { reason: message, .. } if message.contains("Conexão perdida")),
            );
            assert!(!bridge.is_current(1));
            drop(bridge);
        }
    }

    #[test]
    fn tcp_compatibility_requires_usb_and_can_be_disabled() {
        let fixture = crate::test_support::Fixture::new();
        let mut known = HashMap::new();
        let error = network_action(
            &fixture.tools(),
            NetworkAction::EnableTcp {
                usb_serial: "192.168.1.20:5555".into(),
            },
            &mut known,
        )
        .unwrap_err();
        assert!(error.contains("por USB"));
        assert!(!fixture.dir.join("tcp-enabled").exists());
        network_action(
            &fixture.tools(),
            NetworkAction::EnableTcp {
                usb_serial: fixture.device().serial,
            },
            &mut known,
        )
        .unwrap();
        assert!(fixture.dir.join("tcp-enabled").exists());
        network_action(
            &fixture.tools(),
            NetworkAction::DisableTcp {
                serial: fixture.device().serial,
            },
            &mut known,
        )
        .unwrap();
        assert!(fixture.dir.join("tcp-disabled").exists());
    }

    #[test]
    fn network_disconnect_targets_only_selected_device_and_preserves_usb() {
        let fixture = crate::test_support::Fixture::new();
        let mut known = HashMap::new();
        let address = "192.168.1.20:5555";
        network_action(
            &fixture.tools(),
            NetworkAction::Connect {
                endpoint: crate::network::Endpoint::parse(address).unwrap(),
                kind: NetworkKind::Wifi,
            },
            &mut known,
        )
        .unwrap();
        assert!(known.contains_key(address));
        assert!(
            network_action(
                &fixture.tools(),
                NetworkAction::Disconnect {
                    serial: fixture.device().serial
                },
                &mut known
            )
            .is_err()
        );
        network_action(
            &fixture.tools(),
            NetworkAction::Disconnect {
                serial: address.into(),
            },
            &mut known,
        )
        .unwrap();
        assert!(known.is_empty());
        assert!(!fixture.dir.join("network-serial.txt").exists());
    }

    #[test]
    fn hid_navigation_uses_native_hid_and_avoids_blocked_keyevent_api() {
        let fixture = crate::test_support::Fixture::new();
        std::fs::write(fixture.dir.join("sdk-denied"), "").unwrap();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        bridge
            .input(DeviceCommand::Key(crate::commands::Key::Back))
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Notice { .. }));
        let script = std::fs::read_to_string(fixture.dir.join("hid.log")).unwrap();
        assert!(script.contains("\"report\":[36, 2]"));
        assert!(!fixture.dir.join("input.log").exists());
        let deadline = Instant::now() + Duration::from_secs(2);
        while !fixture.dir.join("scrcpy-args.txt").exists() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        let args = std::fs::read_to_string(fixture.dir.join("scrcpy-args.txt")).unwrap();
        assert!(args.contains("--mouse=uhid") && args.contains("--keyboard=uhid"));
        assert!(args.contains("--mouse-bind=++++:++++"));
        drop(bridge);
    }

    #[test]
    fn inject_events_denial_is_reported_without_ending_video_session() {
        let fixture = crate::test_support::Fixture::new();
        std::fs::write(fixture.dir.join("sdk-denied"), "").unwrap();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(
                fixture.device(),
                SessionOptions {
                    input_mode: InputMode::Touch,
                    ..Default::default()
                },
            )
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        bridge
            .input(DeviceCommand::Key(crate::commands::Key::Back))
            .unwrap();
        wait_for(&bridge, |e| {
            matches!(e, Event::InputPermissionDenied { .. })
        });
        assert!(
            bridge.is_current(1),
            "Negar entrada não revoga a sessão de vídeo"
        );
        let (done, received) = mpsc::channel();
        bridge.send(Request::Barrier(done)).unwrap();
        received.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(
            !bridge
                .events
                .try_iter()
                .any(|e| matches!(e, Event::Stopped { .. } | Event::SessionError { .. }))
        );
        drop(bridge);
    }

    #[test]
    fn unavailable_hid_is_reported_before_starting_control() {
        let fixture = crate::test_support::Fixture::new();
        std::fs::write(fixture.dir.join("hid-denied"), "").unwrap();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        let result = wait_for(&bridge, |e| matches!(e, Event::SessionError { .. }));
        assert!(
            matches!(result, Event::SessionError { reason: message, .. } if message.contains("não disponibilizou UHID"))
        );
        assert!(!fixture.dir.join("scrcpy-args.txt").exists());
        drop(bridge);
    }

    #[cfg(windows)]
    #[test]
    fn windows_usb_unknown_devpath_is_accepted_and_network_serial_rejected() {
        assert!(is_verified_usb_transport("Pixel-USB-1", "unknown"));
        assert!(is_verified_usb_transport("Pixel-USB-1", "usb:1-2"));
        assert!(!is_verified_usb_transport("Pixel-USB-1", "local"));
        assert!(!is_verified_usb_transport("192.168.1.20:5555", "unknown"));
        assert!(!is_verified_usb_transport(
            "adb-ABC-xyz._adb-tls-connect._tcp",
            "unknown"
        ));
        assert!(!is_verified_usb_transport("emulator-5554", "unknown"));

        let fixture = crate::test_support::Fixture::new();
        std::fs::write(fixture.dir.join("transport.txt"), "unknown").unwrap();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        let event = wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        assert!(matches!(event, Event::Started { .. }));
        drop(bridge);
    }

    #[cfg(windows)]
    #[test]
    fn enable_tcp_accepts_aosp_space_format_and_windows_usb_unknown_devpath() {
        let fixture = crate::test_support::Fixture::new();
        std::fs::write(fixture.dir.join("transport.txt"), "unknown").unwrap();
        let mut known = HashMap::new();
        let err = network_action(
            &fixture.tools(),
            NetworkAction::EnableTcp {
                usb_serial: "192.168.1.20:5555".into(),
            },
            &mut known,
        )
        .unwrap_err();
        assert!(err.contains("por USB"));
        network_action(
            &fixture.tools(),
            NetworkAction::EnableTcp {
                usb_serial: fixture.device().serial,
            },
            &mut known,
        )
        .unwrap();
        assert!(fixture.dir.join("tcp-enabled").exists());
    }

    #[cfg(windows)]
    #[test]
    fn early_crash_diagnostics_are_flushed_and_open_pipes_time_out() {
        let fixture = crate::test_support::Fixture::new();
        let cmd_path = env::var_os("ComSpec")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("cmd.exe"));
        for _ in 0..5 {
            let mut cmd = process::command(&cmd_path);
            cmd.args(["/c", "echo ERROR: falha-imediata-scrcpy 1>&2 & exit /b 7"]);
            let mut child = cmd
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let diag = attach_diagnostics(&mut child);
            let status = child.wait().unwrap();
            let session = Session {
                codec: Codec::default(),
                mcp: Permissions::default(),
                deadline: None,
                files: None,
                child,
                device: fixture.device(),
                read_only: false,
                generation: 1,
                diagnostic: diag.log,
                diagnostic_done: diag.done,
                input_mode: InputMode::Hid,
                input_denied: diag.input_denied,
                input_warning_sent: false,
                video: diag.video,
            };
            let err = session.collect_exit_reason(status).unwrap_err();
            assert!(
                err.contains("ERROR: falha-imediata-scrcpy"),
                "Esperava detalhe de diagnóstico na saída antecipada, obteve: {err}"
            );
        }

        // Simula descendente herdando um pipe sem fechar: espera precisa vencer no prazo curto.
        let mut cmd = process::command(&cmd_path);
        cmd.args(["/c", "exit /b 9"]);
        let mut child = cmd.spawn().unwrap();
        let status = child.wait().unwrap();
        let session = Session {
            codec: Codec::default(),
            mcp: Permissions::default(),
            deadline: None,
            files: None,
            child,
            device: fixture.device(),
            read_only: false,
            generation: 1,
            diagnostic: Arc::new(Mutex::new(VecDeque::new())),
            diagnostic_done: Arc::new((Mutex::new(1), Condvar::new())),
            input_mode: InputMode::Hid,
            input_denied: Arc::new(AtomicBool::new(false)),
            input_warning_sent: false,
            video: Arc::new(Mutex::new(VideoUpdates::default())),
        };
        let started = Instant::now();
        let err = session.collect_exit_reason(status).unwrap_err();
        assert!(started.elapsed() < Duration::from_millis(600));
        assert!(err.contains("Espelhamento interrompido"));
    }

    #[test]
    fn start_normalizes_mcp_and_clipboard_and_publishes_initial_transfer_store() {
        let fixture = crate::test_support::Fixture::new();
        let (read_only_session, _) = start(
            &fixture.tools(),
            fixture.device(),
            SessionOptions {
                read_only: true,
                clipboard: true,
                mcp: Permissions {
                    enabled: false,
                    screen: true,
                    files: true,
                },
                ..Default::default()
            },
            1,
        )
        .unwrap();
        assert!(!read_only_session.mcp.enabled);
        assert!(!read_only_session.mcp.screen);
        assert!(!read_only_session.mcp.files);
        let deadline = Instant::now() + Duration::from_secs(3);
        while !fixture.dir.join("scrcpy-args.txt").exists() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        let scrcpy_args = std::fs::read_to_string(fixture.dir.join("scrcpy-args.txt")).unwrap();
        assert!(scrcpy_args.contains("--no-clipboard-autosync"));
        drop(read_only_session);

        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        let Event::Started { transfers, .. } =
            wait_for(&bridge, |e| matches!(e, Event::Started { .. }))
        else {
            unreachable!();
        };
        assert!(transfers.is_some());
        bridge.disconnect();
        let _ = wait_for(&bridge, |e| matches!(e, Event::Stopped { .. }));
    }

    #[test]
    fn disconnect_followed_by_connect_does_not_poison_new_generation_and_drop_cancels_network() {
        let fixture = crate::test_support::Fixture::new();
        let bridge = Bridge::with_tools(fixture.tools());
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        wait_for(&bridge, |e| matches!(e, Event::Started { .. }));
        bridge.disconnect();
        bridge
            .connect(fixture.device(), SessionOptions::default())
            .unwrap();
        let new_gen = bridge.generation();
        let started = wait_for(
            &bridge,
            |e| matches!(e, Event::Started { generation, .. } if *generation == new_gen),
        );
        assert!(matches!(started, Event::Started { generation, .. } if generation == new_gen));
        for stale in bridge.events.try_iter() {
            assert!(!matches!(
                stale,
                Event::Stopped { generation, .. } if generation == new_gen
            ));
        }
        bridge
            .network(NetworkAction::Connect {
                endpoint: crate::network::Endpoint::parse("192.168.1.20:5555").unwrap(),
                kind: NetworkKind::Wifi,
            })
            .unwrap();
        let drop_start = Instant::now();
        drop(bridge);
        assert!(drop_start.elapsed() < Duration::from_secs(3));
    }
}
