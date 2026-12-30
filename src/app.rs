mod ai_panel;
mod connections_panel;
mod device_panel;
mod launcher_list;
mod mcp_control;
mod mcp_panel;
#[cfg(test)]
mod performance_tests;
mod precision;
mod rendering;
mod settings_panel;
mod support_panel;
mod transfer_panel;
use launcher_list::LauncherList;
use rendering::*;
use support_panel::TransferFilter;

use crate::{
    bridge::{
        Bridge, Device, DeviceState, Event, FrameRate, Quality, SessionOptions, Tools, Transport,
        VideoBuffer, VideoPreset, VideoSize,
    },
    commands::{self, DeviceCommand, Key},
    device::{Data, Overview, Query, Setting},
    files::{self, Destination, Status, Store},
    input::{InputMode, PERMISSION_HELP},
    native::{EscapeHotkey, MirrorWindow},
    network::{Endpoint, NetworkAction, NetworkKind, PairingCode},
    phones::{self, Brand, CameraLayout, PhoneDesign},
    video::{Codec, FrameHistory},
    view::View,
};
use eframe::egui::{
    self, Align, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

const BG: Color32 = Color32::from_rgb(10, 12, 16);
const PANEL: Color32 = Color32::from_rgb(16, 19, 25);
const CARD: Color32 = Color32::from_rgb(22, 26, 34);
const ELEVATED: Color32 = Color32::from_rgb(28, 33, 43);
const SURFACE: Color32 = Color32::from_rgb(33, 39, 51);
const LINE: Color32 = Color32::from_rgb(44, 52, 67);
const LINE_SOFT: Color32 = Color32::from_rgb(36, 43, 55);
const TEXT: Color32 = Color32::from_rgb(240, 243, 248);
const MUTED: Color32 = Color32::from_rgb(155, 167, 186);
const MINT: Color32 = Color32::from_rgb(72, 214, 168);
const CYAN: Color32 = Color32::from_rgb(92, 184, 245);
const AMBER: Color32 = Color32::from_rgb(242, 182, 82);
const RED: Color32 = Color32::from_rgb(239, 102, 102);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    Mirror,
    Connections,
    Commands,
    Broken,
    Privacy,
    Settings,
    Files,
    Device,
}

impl Page {
    const fn nav_icon(self) -> NavIcon {
        match self {
            Self::Mirror => NavIcon::Mirror,
            Self::Device => NavIcon::Device,
            Self::Files => NavIcon::Files,
            Self::Connections => NavIcon::Connections,
            Self::Commands => NavIcon::Commands,
            Self::Settings => NavIcon::Settings,
            Self::Broken => NavIcon::Broken,
            Self::Privacy => NavIcon::Privacy,
        }
    }
}

struct Active {
    deadline: Option<Instant>,
    device: Device,
    read_only: bool,
    since: Instant,
    input_mode: InputMode,
}
struct PendingWindow {
    pid: u32,
    title: String,
    since: Instant,
}
struct Log {
    time: String,
    text: String,
    error: bool,
}

enum ToolSetup {
    Checking,
    Idle,
    Installing,
    Failed(String),
}

impl ToolSetup {
    fn pending(&self) -> bool {
        matches!(self, Self::Checking | Self::Installing)
    }
}

pub struct VectraApp {
    mcp: Option<crate::mcp::Endpoint>,
    mcp_preview: Option<(u64, crate::mcp::Call)>,
    mcp_preview_id: u64,
    mcp_reloading: bool,
    mcp_initial_call: Option<crate::mcp::Call>,
    show_mcp: bool,
    ai: ai_panel::AiState,
    mcp_setup: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    mcp_setup_report: Option<String>,
    mcp_setup_probe: Option<std::sync::mpsc::Receiver<Result<crate::setup::Setup, String>>>,
    mcp_setup_info: Option<Result<crate::setup::Setup, String>>,
    remote_permissions: crate::automation::Permissions,
    bridge: Bridge,
    tools: Tools,
    tool_setup: ToolSetup,
    devices: Vec<Device>,
    selected: Option<String>,
    active: Option<Active>,
    pending_window: Option<PendingWindow>,
    mirror: Option<MirrorWindow>,
    mouse_escape: Option<EscapeHotkey>,
    busy: bool,
    page: Page,
    options: SessionOptions,
    consent: bool,
    consent_owner: bool,
    consent_limits: bool,
    consent_device: Option<Device>,
    command: String,
    command_error: Option<String>,
    precision: precision::Pad,
    gestures_open: bool,
    shortcuts: precision::Shortcuts,
    logs: VecDeque<Log>,
    notice: Option<(String, bool)>,
    landscape: bool,
    show_activity: bool,
    quick_search: Option<support_panel::QuickSearch>,
    history_filter: String,
    history_errors: bool,
    transfer_filter: TransferFilter,
    started: Instant,
    scan_requested: Option<Instant>,
    network_busy: bool,
    pair_endpoint: String,
    pair_code: String,
    network_endpoint: String,
    network_kind: NetworkKind,
    recent_networks: crate::network::RecentNetworks,
    tcp_consent: bool,
    pending_network_selection: Option<(String, Instant)>,
    input_denied: bool,
    video_size: Option<VideoSize>,
    frames: FrameHistory,
    view: View,
    transfer_store: Option<Arc<Store>>,
    destination: Destination,
    file_path: String,
    pick_files: bool,
    pin_applied: Option<bool>,
    overview: Option<(Overview, Instant)>,
    launchers: LauncherList,
    apps_loaded: bool,
    app_filter: String,
    query_busy: bool,
    design_override: Option<&'static str>,
    show_designs: bool,
    design_brand: Option<Brand>,
    design_filter: String,
}

impl VectraApp {
    /// Mantém estado/worker MCP sem janela, renderer ou contexto OpenGL.
    /// Só transfere o estado para eframe quando uma operação pede interface.
    pub fn mcp_background(
        workspace: Arc<crate::developer::Workspace>,
    ) -> Option<(Self, egui::Context)> {
        let ctx = egui::Context::default();
        let mut app = Self::create(&ctx, Bridge::background(), Tools::default());
        app.mcp = Some(crate::mcp::start(None, workspace));
        loop {
            if !app
                .mcp
                .as_ref()
                .unwrap()
                .alive
                .load(std::sync::atomic::Ordering::SeqCst)
            {
                return None;
            }
            app.poll(None, &ctx);
            let call = app
                .mcp
                .as_ref()
                .unwrap()
                .calls
                .recv_timeout(Duration::from_millis(50));
            match call {
                Ok(call) if call.cancelled.load(std::sync::atomic::Ordering::SeqCst) => {
                    let _ = call.reply.send(Err("Requisição MCP cancelada.".into()));
                }
                Ok(call) if call.operation.needs_window() => {
                    if let crate::mcp::Operation::RequestSession(serial) = &call.operation
                        && let Err(error) = app.can_request_remote_session(serial)
                    {
                        let _ = call.reply.send(Err(error));
                        continue;
                    }
                    app.mcp_initial_call = Some(call);
                    return Some((app, ctx));
                }
                Ok(call) => app.handle_mcp(call, &ctx),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return None,
            }
            if app.mcp_reloading {
                // O executor stdio confirma a resposta antes de o supervisor fechar stdin.
                let endpoint = app.mcp.as_ref().unwrap();
                let wait = Instant::now();
                while endpoint.alive.load(std::sync::atomic::Ordering::SeqCst)
                    && wait.elapsed() < Duration::from_secs(1)
                {
                    std::thread::sleep(Duration::from_millis(10));
                }
                return None;
            }
        }
    }
    pub fn attach_mcp_context(&mut self, ctx: &egui::Context) {
        // Antes da UI só existe descoberta: nenhuma sessão/entrada pode ter começado.
        debug_assert!(self.active.is_none());
        self.bridge = Bridge::with_context(ctx.clone());
        *self.mcp.as_ref().unwrap().repaint.lock().unwrap() = Some(ctx.clone());
    }
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::create(
            &cc.egui_ctx,
            Bridge::with_context(cc.egui_ctx.clone()),
            Tools::default(),
        )
    }

    fn create(ctx: &egui::Context, bridge: Bridge, tools: Tools) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = CARD;
        visuals.window_stroke = Stroke::new(1.0_f32, LINE);
        visuals.window_corner_radius = egui::CornerRadius::same(14);
        visuals.menu_corner_radius = egui::CornerRadius::same(10);
        visuals.extreme_bg_color = Color32::from_rgb(12, 15, 20);
        visuals.override_text_color = None;
        visuals.weak_text_color = Some(MUTED);
        visuals.selection.bg_fill = MINT.gamma_multiply(0.20);
        visuals.selection.stroke = Stroke::new(1.0_f32, MINT.gamma_multiply(0.75));
        visuals.widgets.noninteractive.bg_fill = CARD;
        visuals.widgets.noninteractive.weak_bg_fill = CARD;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(9);
        visuals.widgets.inactive.bg_fill = SURFACE;
        visuals.widgets.inactive.weak_bg_fill = ELEVATED;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(47, 56, 72));
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(8);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(42, 50, 65);
        visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(42, 50, 65);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, MINT.gamma_multiply(0.45));
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(8);
        visuals.widgets.active.bg_fill = MINT.gamma_multiply(0.22);
        visuals.widgets.active.weak_bg_fill = MINT.gamma_multiply(0.22);
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, MINT.gamma_multiply(0.75));
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        visuals.widgets.active.corner_radius = egui::CornerRadius::same(8);
        visuals.widgets.open.bg_fill = ELEVATED;
        visuals.widgets.open.weak_bg_fill = ELEVATED;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, MINT.gamma_multiply(0.55));
        visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
        visuals.widgets.open.corner_radius = egui::CornerRadius::same(8);
        ctx.set_visuals(visuals);
        ctx.style_mut(|s| {
            s.spacing.item_spacing = Vec2::new(8.0, 8.0);
            s.spacing.button_padding = Vec2::new(12.0, 6.0);
            s.spacing.combo_height = 260.0;
            s.text_styles
                .insert(egui::TextStyle::Body, FontId::proportional(14.0));
            s.text_styles
                .insert(egui::TextStyle::Button, FontId::proportional(13.0));
            s.text_styles
                .insert(egui::TextStyle::Heading, FontId::proportional(18.5));
        });
        let mut app = Self {
            mcp: None,
            mcp_preview: None,
            mcp_preview_id: 0,
            mcp_reloading: false,
            mcp_initial_call: None,
            show_mcp: false,
            ai: ai_panel::AiState::default(),
            mcp_setup: None,
            mcp_setup_report: None,
            mcp_setup_probe: None,
            mcp_setup_info: None,
            remote_permissions: crate::automation::Permissions::default(),
            bridge,
            tool_setup: if tools.ready() {
                ToolSetup::Idle
            } else {
                ToolSetup::Checking
            },
            tools,
            devices: Vec::new(),
            selected: None,
            active: None,
            pending_window: None,
            mirror: None,
            mouse_escape: None,
            busy: false,
            page: Page::Mirror,
            options: SessionOptions::default(),
            consent: false,
            consent_owner: false,
            consent_limits: false,
            consent_device: None,
            command: String::new(),
            command_error: None,
            precision: precision::Pad::default(),
            gestures_open: false,
            shortcuts: precision::Shortcuts::System,
            logs: VecDeque::new(),
            notice: None,
            landscape: false,
            show_activity: false,
            quick_search: None,
            history_filter: String::new(),
            history_errors: false,
            transfer_filter: TransferFilter::default(),
            started: Instant::now(),
            scan_requested: None,
            network_busy: false,
            pair_endpoint: String::new(),
            pair_code: String::new(),
            network_endpoint: String::new(),
            network_kind: NetworkKind::Wifi,
            recent_networks: Default::default(),
            tcp_consent: false,
            pending_network_selection: None,
            input_denied: false,
            video_size: None,
            frames: FrameHistory::default(),
            view: View::default(),
            transfer_store: None,
            destination: Destination::default(),
            file_path: String::new(),
            pick_files: false,
            pin_applied: None,
            overview: None,
            launchers: LauncherList::default(),
            apps_loaded: false,
            app_filter: String::new(),
            query_busy: false,
            design_override: None,
            show_designs: false,
            design_brand: None,
            design_filter: String::new(),
        };
        app.log("VectraSCG iniciado. Nenhuma sessão autorizada.", false);
        app
    }

    fn log(&mut self, text: impl Into<String>, error: bool) {
        if self.logs.len() == 100 {
            self.logs.pop_front();
        }
        let elapsed = self.started.elapsed().as_secs();
        self.logs.push_back(Log {
            time: format!("{:02}:{:02}", elapsed / 60, elapsed % 60),
            text: text.into(),
            error,
        });
    }

    fn report(&mut self, message: impl Into<String>, error: bool) {
        let message = message.into();
        self.log(message.clone(), error);
        self.notice = Some((message, error));
    }

    fn stop(&mut self, ctx: &egui::Context) {
        self.notice = None;
        self.reset_session_ui(ctx);
        self.bridge.disconnect();
    }

    fn reset_session_ui(&mut self, ctx: &egui::Context) {
        crate::ai::scrub_string(&mut self.command);
        self.command_error = None;
        ctx.data_mut(|data| {
            data.remove::<egui::text_edit::TextEditState>(egui::Id::new("device_command"))
        });
        if self.ai.android {
            self.ai.on_android_session_ended(ctx);
        }
        self.remote_permissions = crate::automation::Permissions::default();
        self.clear_device_data();
        self.pick_files = false;
        self.show_designs = false;
        self.mirror = None;
        self.mouse_escape = None;
        self.pending_window = None;
        self.active = None;
        self.busy = false;
        self.video_size = None;
        self.frames = FrameHistory::default();
        self.input_denied = false;
        self.pin_applied = None;
        if self.view.fullscreen {
            self.view.set_fullscreen(ctx, false);
        }
    }

    fn poll(&mut self, frame: Option<&eframe::Frame>, ctx: &egui::Context) {
        while let Ok(event) = self.bridge.events.try_recv() {
            if event
                .generation()
                .is_some_and(|generation| !self.bridge.is_current(generation))
            {
                continue;
            }
            match event {
                Event::ToolsInstalled(result) => match result {
                    Ok(tools) => {
                        self.tools = tools;
                        self.tool_setup = ToolSetup::Idle;
                        self.report("ADB e scrcpy verificados. Buscando aparelhos…", false);
                    }
                    Err(error) => {
                        self.log(&error, true);
                        self.tool_setup = ToolSetup::Failed(error);
                    }
                },
                Event::Devices(devices, tools) => {
                    if matches!(self.tool_setup, ToolSetup::Checking) || tools.ready() {
                        self.tool_setup = ToolSetup::Idle;
                    }
                    self.devices = devices;
                    self.tools = tools;
                    if let Some((serial, deadline)) = &self.pending_network_selection {
                        if Instant::now() >= *deadline {
                            self.pending_network_selection = None;
                        } else if let Some(matched) = self
                            .devices
                            .iter()
                            .find(|device| crate::network::same_address(&device.serial, serial))
                            .map(|device| device.serial.clone())
                        {
                            self.pending_network_selection = None;
                            self.selected = Some(matched);
                            self.tcp_consent = false;
                        }
                    }
                    if !self
                        .devices
                        .iter()
                        .any(|d| Some(&d.serial) == self.selected.as_ref())
                    {
                        self.selected = self.devices.first().map(|d| d.serial.clone());
                        self.tcp_consent = false;
                    }
                }
                Event::Started {
                    mcp,
                    deadline,
                    pid,
                    title,
                    device,
                    read_only,
                    generation: _,
                    input_mode,
                    transfers,
                } => {
                    self.remote_permissions = mcp;
                    self.clear_device_data();
                    self.transfer_store = transfers;
                    self.pin_applied = None;
                    self.report(
                        format!(
                            "Sessão autorizada: {} · {}.",
                            device.model,
                            if read_only {
                                "somente visualizar"
                            } else {
                                "controle habilitado"
                            }
                        ),
                        false,
                    );
                    self.active = Some(Active {
                        deadline,
                        device,
                        read_only,
                        since: Instant::now(),
                        input_mode,
                    });
                    self.input_denied = false;
                    self.video_size = None;
                    self.frames = FrameHistory::default();
                    self.pending_window = Some(PendingWindow {
                        pid,
                        title,
                        since: Instant::now(),
                    });
                    self.busy = true;
                }
                Event::Stopped { reason, .. } => {
                    self.reset_session_ui(ctx);
                    self.log(reason.clone(), false);
                    apply_stop_notice(&mut self.notice, reason);
                }
                Event::SessionError { reason, .. } => {
                    self.reset_session_ui(ctx);
                    self.report(reason, true);
                }
                Event::Notice { message, .. } => self.report(message, false),
                Event::Queried { result, .. } => {
                    self.query_busy = false;
                    match result {
                        Ok(Data::Overview(data)) => self.overview = Some((*data, Instant::now())),
                        Ok(Data::Apps(apps)) => {
                            self.launchers.replace(apps);
                            self.apps_loaded = true;
                        }
                        Err(error) => self.report(error, true),
                    }
                }
                Event::Transfers { store, .. } => {
                    store.acknowledge();
                    self.transfer_store = Some(store);
                }
                Event::CommandError { message, .. } | Event::Error(message) => {
                    self.report(message, true)
                }
                Event::VideoSize { size, .. } => self.video_size = Some(size),
                Event::FrameRateSample { sample, .. } => {
                    if self.options.show_fps && self.active.is_some() {
                        self.frames.push(sample);
                    }
                }
                Event::InputPermissionDenied { .. } => {
                    self.input_denied = true;
                    self.report("O Android bloqueou os toques (INJECT_EVENTS). A imagem pode continuar. Use UHID ou habilite a permissão no aparelho; veja o guia em Configuração.", true);
                }
                Event::NetworkFinished(outcome) => {
                    self.network_busy = false;
                    match outcome {
                        Ok(outcome) => {
                            self.record_network_outcome(outcome.select);
                            self.report(outcome.message, false);
                        }
                        Err(error) => self.report(error, true),
                    }
                }
            }
        }
        if let Some(pending) = &self.pending_window
            && let Some(frame) = frame
        {
            match MirrorWindow::attach(pending.pid, &pending.title, frame) {
                Ok(Some(mirror)) => {
                    self.mirror = Some(mirror);
                    self.mouse_escape = Some(EscapeHotkey::new(ctx.clone()));
                    self.pending_window = None;
                    self.busy = false;
                }
                Ok(None) if pending.since.elapsed() > Duration::from_secs(20) => {
                    self.stop(ctx);
                    self.report("A tela não abriu em 20 segundos. Confira a autorização, o diagnóstico e as permissões adicionais do fabricante.", true);
                }
                Ok(None) => {}
                Err(error) => {
                    self.stop(ctx);
                    self.report(error, true);
                }
            }
        }
        if self
            .mouse_escape
            .as_ref()
            .is_some_and(EscapeHotkey::take_requested)
            && self.mirror.as_ref().is_some_and(MirrorWindow::app_focused)
        {
            self.release_input();
        }
        if let Some(hotkeys) = &self.mouse_escape {
            let actions = hotkeys.take_view_actions();
            if !self.any_modal_open() && self.mirror.as_ref().is_some_and(MirrorWindow::app_focused)
            {
                if actions & 2 != 0 {
                    self.toggle_compact(ctx);
                }
                if actions & 4 != 0 {
                    self.view.pin(ctx);
                }
                if actions & 8 != 0 {
                    self.view.set_fullscreen(ctx, !self.view.fullscreen);
                }
            }
        }
    }

    fn repaint_delay(&self, now: Instant) -> Option<Duration> {
        if self.busy {
            Some(Duration::from_millis(40))
        } else if self.mirror.is_some() {
            Some(Duration::from_millis(250))
        } else if self.active.is_some() {
            Some(Duration::from_secs(1))
        } else {
            self.scan_requested.and_then(|at| {
                (at + Duration::from_secs(2))
                    .checked_duration_since(now)
                    .filter(|delay| !delay.is_zero())
            })
        }
    }

    fn release_input(&mut self) {
        if let Some(mirror) = &mut self.mirror {
            match mirror.release_input() {
                Ok(()) => self.report("Mouse e teclado devolvidos ao PC. Clique na imagem ou em Usar teclado para retomar.", false),
                Err(error) => self.report(error, true),
            }
        }
    }

    fn focus_input(&mut self) {
        if let Some(mirror) = &mut self.mirror
            && let Err(error) = mirror.focus_input()
        {
            self.report(error, true);
        }
    }

    fn selected_device(&self) -> Option<Device> {
        self.devices
            .iter()
            .find(|d| Some(&d.serial) == self.selected.as_ref())
            .cloned()
    }

    fn any_modal_open(&self) -> bool {
        self.consent
            || self.show_mcp
            || self.show_designs
            || self.ai.open
            || self.quick_search.is_some()
    }

    fn request_consent(&mut self) {
        if let Some(device) = self.selected_device()
            && device.state == DeviceState::Ready
            && self.tools.ready()
            && !self.network_busy
        {
            self.quick_search = None;
            self.show_designs = false;
            self.ai.open = false;
            self.pending_network_selection = None;
            self.consent_owner = false;
            self.options.mcp = crate::automation::Permissions::default();
            self.consent_limits = false;
            self.consent_device = Some(device);
            self.show_mcp = false;
            self.consent = true;
        }
    }

    fn input(&mut self, command: DeviceCommand) {
        if self.active.as_ref().is_some_and(|a| !a.read_only)
            && !self.busy
            && let Err(error) = self.bridge.input(command)
        {
            self.report(error, true);
        }
    }

    fn active_phone_design(&self) -> (&'static PhoneDesign, bool) {
        if let Some(id) = self.design_override {
            return (phones::by_id(id), false);
        }
        let device = self
            .active
            .as_ref()
            .map(|active| &active.device)
            .or_else(|| {
                self.selected
                    .as_ref()
                    .and_then(|serial| self.devices.iter().find(|d| &d.serial == serial))
            });
        let Some(device) = device else {
            return (phones::by_id(phones::GENERIC_ID), true);
        };
        let overview = self
            .overview
            .as_ref()
            .filter(|_| self.active.is_some())
            .map(|(o, _)| o);
        let manufacturer = overview
            .map(|o| o.manufacturer.as_str())
            .filter(|m| !m.is_empty());
        let model = overview
            .map(|o| o.model.as_str())
            .filter(|m| !m.is_empty() && (device.model.is_empty() || device.model == device.serial))
            .unwrap_or(device.model.as_str());
        let product = (!device.product.is_empty()).then_some(device.product.as_str());
        (phones::match_device(model, manufacturer, product), true)
    }

    fn aspect(&self) -> f32 {
        if let Some(size) = self.video_size {
            return size.aspect();
        }
        let (design, _) = self.active_phone_design();
        let portrait = design.portrait_aspect.unwrap_or(9.0 / 19.5);
        if self.landscape {
            1.0 / portrait
        } else {
            portrait
        }
    }

    fn clear_device_data(&mut self) {
        self.precision = precision::Pad::default();
        self.shortcuts = precision::Shortcuts::System;
        self.app_filter.clear();
        self.overview = None;
        self.launchers.clear();
        self.apps_loaded = false;
        self.query_busy = false;
    }

    fn query_device(&mut self, query: Query) {
        if self.active.is_none() || self.query_busy {
            return;
        }
        match self.bridge.query(query) {
            Ok(()) => {
                self.query_busy = true;
                // Um refresh que falhou não deve deixar o mapa com uma escala antiga.
                if matches!(query, Query::Overview)
                    && let Some((info, _)) = &mut self.overview
                {
                    info.display_size = None;
                }
            }
            Err(error) => self.report(error, true),
        }
    }

    fn toggle_compact(&mut self, ctx: &egui::Context) {
        if let Some(mirror) = &mut self.mirror {
            let _ = mirror.release_input();
        }
        self.view.toggle(ctx, self.aspect());
        self.pin_applied = None;
        self.navigate_to(Page::Mirror);
    }

    fn upload(&mut self, paths: Vec<PathBuf>) -> bool {
        if !self.active.as_ref().is_some_and(|active| !active.read_only) {
            self.report("Para enviar arquivos, inicie uma sessão autorizada de controle. Somente visualizar não permite cópias.", true);
            return false;
        }
        match self.bridge.upload(paths, self.destination) {
            Ok(()) => {
                if !self.view.compact {
                    self.navigate_to(Page::Files);
                }
                self.report(
                    "Envio adicionado à fila. Confira o progresso em Transferências.",
                    false,
                );
                true
            }
            Err(error) => {
                self.report(error, true);
                false
            }
        }
    }

    fn compact_page(&mut self, ctx: &egui::Context) -> Rect {
        if self.active.is_none() {
            self.view.hide_controls = false;
        }
        if let Some((message, true)) = &self.notice {
            let message = message.clone();
            egui::TopBottomPanel::bottom("compact_error")
                .frame(
                    egui::Frame::new()
                        .fill(Color32::from_rgb(28, 17, 21))
                        .stroke(Stroke::new(1.0_f32, RED.gamma_multiply(0.35)))
                        .inner_margin(egui::Margin::symmetric(10, 8)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        status_dot(ui, RED, 7.0);
                        ui.label(RichText::new("Aviso").color(RED).size(12.0).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if compact_pill_button(ui, "Fechar", false, RED).clicked() {
                                self.notice = None;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(64.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(message).color(TEXT).size(12.0));
                        });
                });
        }
        let can_control =
            self.active.as_ref().is_some_and(|a| !a.read_only) && self.mirror.is_some();
        let has_session = self.active.is_some() || self.busy;
        if !self.view.hide_controls || self.page == Page::Files {
            egui::TopBottomPanel::top("compact_toolbar")
                .frame(
                    egui::Frame::new()
                        .fill(PANEL)
                        .stroke(Stroke::new(1.0_f32, LINE_SOFT))
                        .inner_margin(egui::Margin::symmetric(8, 6)),
                )
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    ui.horizontal_wrapped(|ui| {
                        let (grip_rect, grip_resp) =
                            ui.allocate_exact_size(Vec2::new(22.0, 24.0), Sense::drag());
                        if ui.is_rect_visible(grip_rect) {
                            let bg = if grip_resp.hovered() || grip_resp.dragged() {
                                ELEVATED
                            } else {
                                Color32::TRANSPARENT
                            };
                            ui.painter().rect_filled(grip_rect, 6, bg);
                            paint_grip_dots(
                                ui.painter(),
                                Rect::from_min_size(
                                    grip_rect.min + Vec2::new(2.0, 4.0),
                                    Vec2::new(9.0, 16.0),
                                ),
                                if grip_resp.hovered() { TEXT } else { MUTED },
                            );
                            let dot_color = if self.mirror.is_some() {
                                MINT
                            } else if self.busy || self.network_busy {
                                AMBER
                            } else {
                                MUTED.gamma_multiply(0.6)
                            };
                            ui.painter().circle_filled(
                                Pos2::new(grip_rect.max.x - 4.5, grip_rect.center().y),
                                2.6,
                                dot_color,
                            );
                        }
                        if grip_resp
                            .on_hover_cursor(egui::CursorIcon::Grab)
                            .on_hover_text("Arraste para mover a janela.")
                            .drag_started()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                        if vec_pill_button(ui, VecIcon::Panel, "Painel", false, MINT)
                            .on_hover_text("Ctrl+Alt+F9 retorna ao painel completo.")
                            .clicked()
                        {
                            self.toggle_compact(ctx);
                        }
                        if vec_pill_button(ui, VecIcon::Pin, "Fixar", self.view.pinned, MINT)
                            .on_hover_text("Sempre sobre outras janelas. Ctrl+Alt+F10.")
                            .clicked()
                        {
                            self.view.pin(ctx);
                        }
                        if vec_pill_button(
                            ui,
                            VecIcon::Upload,
                            "Envios",
                            self.page == Page::Files,
                            MINT,
                        )
                        .on_hover_text("Abrir ou ocultar a fila de transferências de arquivos.")
                        .clicked()
                        {
                            let next = if self.page == Page::Files {
                                Page::Mirror
                            } else {
                                Page::Files
                            };
                            self.navigate_to(next);
                        }
                        ui.spacing_mut().button_padding = Vec2::new(7.0, 4.0);
                        ui.menu_button(RichText::new("Mais").size(11.5), |ui| {
                            ui.set_min_width(210.0);
                            ui.add_enabled_ui(can_control, |ui| {
                                ui.menu_button("Navegação e edição", |ui| {
                                    ui.set_width(228.0);
                                    self.directional_keys(ui, true);
                                });
                                ui.menu_button("Sistema e mídia", |ui| {
                                    for (label,key) in [
                                        ("Voltar",Key::Back), ("Início",Key::Home), ("Recentes",Key::Recents),
                                        ("Reproduzir ou pausar",Key::PlayPause), ("Anterior",Key::Previous), ("Próxima",Key::Next),
                                        ("Volume −",Key::VolumeDown), ("Volume +",Key::VolumeUp), ("Mudo",Key::Mute)
                                    ] {
                                        if ui.button(label).clicked() {
                                            self.input(DeviceCommand::Key(key));
                                            ui.close();
                                        }
                                    }
                                });
                            });
                            ui.separator();
                            if ui
                                .add_enabled(
                                    can_control,
                                    egui::Button::new("Liberar mouse · Ctrl+Alt+F8"),
                                )
                                .clicked()
                            {
                                self.release_input();
                                ui.close();
                            }
                            if ui
                                .add_enabled(
                                    can_control,
                                    egui::Button::new("Usar teclado no Android"),
                                )
                                .clicked()
                            {
                                self.focus_input();
                                ui.close();
                            }
                            if ui
                                .button(if self.view.fullscreen {
                                    "Sair de tela cheia"
                                } else {
                                    "Tela cheia · Ctrl+Alt+F11"
                                })
                                .clicked()
                            {
                                self.view.set_fullscreen(ctx, !self.view.fullscreen);
                                ui.close();
                            }
                            ui.separator();
                            ui.label(
                                RichText::new("Tamanho da janela")
                                    .size(11.0)
                                    .color(MUTED),
                            );
                            for (label, width) in [
                                ("Pequeno · 280 px", 280.0),
                                ("Médio · 360 px", 360.0),
                                ("Grande · 480 px", 480.0),
                            ] {
                                if ui.button(label).clicked() {
                                    self.view.resize(ctx, self.aspect(), width);
                                    ui.close();
                                }
                            }
                            if self
                                .mouse_escape
                                .as_ref()
                                .is_some_and(EscapeHotkey::compact_available)
                                && ui
                                    .button("Somente imagem · sem barra")
                                    .on_hover_text("Ctrl+Alt+F9 retorna ao painel. A janela continuará redimensionável pelos tamanhos do menu ao voltar.")
                                    .clicked()
                            {
                                self.view.hide_controls = true;
                                ui.close();
                            }
                            ui.separator();
                            if ui
                                .add_enabled(
                                    has_session,
                                    egui::Button::new(RichText::new("Encerrar sessão").color(RED)),
                                )
                                .clicked()
                            {
                                self.stop(ctx);
                                ui.close();
                            }
                        });
                    });
                });
        }
        let mut screen = Rect::NOTHING;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(0))
            .show(ctx, |ui| {
                if self.page == Page::Files {
                    egui::ScrollArea::vertical()
                        .id_salt("compact_files")
                        .show(ui, |ui| {
                            egui::Frame::new()
                                .inner_margin(egui::Margin::symmetric(12, 12))
                                .show(ui, |ui| self.files_page(ui));
                        });
                } else {
                    let area = ui.available_rect_before_wrap();
                    screen = fit_into(area, self.aspect());
                    if self.mirror.is_none() {
                        let p = ui.painter_at(area);
                        p.rect_stroke(
                            area,
                            0,
                            Stroke::new(1.0_f32, LINE_SOFT),
                            egui::StrokeKind::Inside,
                        );
                        let outer = screen.shrink2(Vec2::new(8.0, 10.0));
                        if outer.width() >= 110.0 && outer.height() >= 180.0 {
                            let (design, _) = self.active_phone_design();
                            let frame_landscape = outer.width() > outer.height();
                            let scale =
                                (outer.width().min(outer.height()) / 240.0).clamp(0.45, 0.90);
                            let oled = phone_inner_rect(outer, design, frame_landscape, scale);
                            let glow_color = if self.busy { AMBER } else { MINT };
                            paint_phone_hardware(
                                &p,
                                outer,
                                oled,
                                design,
                                PhoneFrameStyle {
                                    landscape: frame_landscape,
                                    live: false,
                                    busy: self.busy,
                                    scale,
                                },
                            );
                            paint_phone_cutout_idle(
                                &p,
                                oled,
                                design,
                                frame_landscape,
                                scale,
                                glow_color,
                            );
                            let emblem_center = Pos2::new(oled.center().x, oled.center().y - 36.0);
                            paint_vectra_stage_emblem(
                                &p.with_clip_rect(oled),
                                emblem_center,
                                20.0,
                                glow_color,
                            );
                            let text_w = (oled.width() - 20.0).max(60.0);
                            let title_galley = centered_wrapped_galley(
                                &p,
                                if self.busy {
                                    "Preparando tela…"
                                } else {
                                    "Modo tela pronto"
                                },
                                FontId::proportional(if oled.width() < 185.0 {
                                    13.5
                                } else {
                                    15.0
                                }),
                                TEXT,
                                text_w,
                            );
                            let title_y = oled.center().y - 4.0;
                            p.galley(
                                Pos2::new(
                                    oled.center().x - title_galley.rect.center().x,
                                    title_y - title_galley.rect.min.y,
                                ),
                                title_galley.clone(),
                                TEXT,
                            );
                            let sub_galley = centered_wrapped_galley(
                                &p,
                                if self.busy {
                                    "Aguardando vídeo do Android"
                                } else {
                                    "Volte ao painel para autorizar"
                                },
                                FontId::proportional(11.0),
                                MUTED,
                                text_w,
                            );
                            let sub_h = sub_galley.size().y;
                            p.galley(
                                Pos2::new(
                                    oled.center().x - sub_galley.rect.center().x,
                                    title_y + title_galley.size().y + 4.0 - sub_galley.rect.min.y,
                                ),
                                sub_galley,
                                MUTED,
                            );
                            if !self.busy && oled.height() >= 220.0 {
                                let btn_y = (title_y + title_galley.size().y + 4.0 + sub_h + 26.0)
                                    .min(oled.max.y - 24.0);
                                let btn_rect = Rect::from_center_size(
                                    Pos2::new(oled.center().x, btn_y),
                                    Vec2::new((oled.width() - 36.0).clamp(110.0, 156.0), 32.0),
                                );
                                ui.scope_builder(
                                    egui::UiBuilder::new()
                                        .max_rect(btn_rect)
                                        .layout(Layout::top_down(Align::Center)),
                                    |ui| {
                                        if vec_button(
                                            ui,
                                            VecIcon::Panel,
                                            "Abrir painel",
                                            MINT,
                                            true,
                                            btn_rect.size(),
                                        )
                                        .clicked()
                                        {
                                            self.toggle_compact(ctx);
                                        }
                                    },
                                );
                            }
                            p.rect_filled(
                                Rect::from_center_size(
                                    Pos2::new(oled.center().x, oled.max.y - 7.0),
                                    Vec2::new((oled.width() * 0.34).clamp(28.0, 72.0), 3.0),
                                ),
                                2,
                                Color32::from_rgb(44, 52, 66),
                            );
                        } else {
                            ui.centered_and_justified(|ui| {
                                ui.label(
                                    RichText::new(if self.busy {
                                        "Preparando sua tela…"
                                    } else {
                                        "Use Painel para autorizar."
                                    })
                                    .size(12.0)
                                    .color(MUTED),
                                );
                            });
                        }
                    }
                }
            });
        screen
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("navigation")
            .exact_width(224.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, LINE_SOFT))
                    .inner_margin(egui::Margin::symmetric(16, 18)),
            )
            .show(ctx, |ui| {
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                    paint_brand_mark(ui.painter(), rect);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new("VectraSCG").size(18.0).strong());
                        ui.label(
                            RichText::new("Controle Android local")
                                .size(11.0)
                                .color(MUTED),
                        );
                    });
                });
                ui.add_space(16.0);
                small(ui, "ESPAÇO DE TRABALHO");
                ui.add_space(2.0);
                {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let mut nav_group = |items: &[(Page, NavIcon, &str)]| {
                        for &(page, icon, label) in items {
                            if nav_item(ui, icon, label, self.page == page).clicked() {
                                self.navigate_to(page);
                            }
                            ui.add_space(2.0);
                        }
                    };
                    nav_group(&[
                        (Page::Mirror, NavIcon::Mirror, "Espelhamento"),
                        (Page::Device, NavIcon::Device, "Central do Android"),
                        (Page::Files, NavIcon::Files, "Transferências"),
                        (Page::Connections, NavIcon::Connections, "Conexões"),
                        (Page::Commands, NavIcon::Commands, "Ações rápidas"),
                    ]);
                }
                ui.add_space(8.0);
                let (sep_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter().line_segment(
                    [sep_rect.left_center(), sep_rect.right_center()],
                    Stroke::new(1.0_f32, LINE_SOFT),
                );
                ui.add_space(8.0);
                small(ui, "SISTEMA E SEGURANÇA");
                ui.add_space(2.0);
                {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (page, icon, label) in [
                        (Page::Settings, NavIcon::Settings, "Configuração"),
                        (Page::Broken, NavIcon::Broken, "Tela quebrada"),
                        (Page::Privacy, NavIcon::Privacy, "Privacidade"),
                    ] {
                        if nav_item(ui, icon, label, self.page == page).clicked() {
                            self.navigate_to(page);
                        }
                        ui.add_space(2.0);
                    }
                }
                ui.add_space(8.0);
                if ui.button("Busca rápida   Ctrl+K").clicked() {
                    self.open_quick_search();
                }
                if ui.available_height() >= 96.0 {
                    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(
                            RichText::new(concat!(
                                "Versão ",
                                env!("CARGO_PKG_VERSION"),
                                " · Windows x64"
                            ))
                            .size(11.0)
                            .color(MUTED),
                        );
                        ui.add_space(4.0);
                        egui::Frame::new()
                            .fill(CARD)
                            .stroke(Stroke::new(1.0_f32, LINE))
                            .corner_radius(12)
                            .inner_margin(11)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width().max(100.0));
                                ui.spacing_mut().item_spacing.y = 3.0;
                                if let Some(active) = &self.active {
                                    let t_icon = if active.device.transport == Transport::Usb {
                                        VecIcon::Usb
                                    } else {
                                        VecIcon::Wifi
                                    };
                                    ui.horizontal(|ui| {
                                        let (ir, _) = ui
                                            .allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                        paint_vec_icon(ui.painter(), ir, t_icon, MINT);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&active.device.model)
                                                    .strong()
                                                    .size(13.0),
                                            )
                                            .truncate(),
                                        );
                                    });
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(if active.read_only {
                                                "Sessão somente visualizar"
                                            } else {
                                                "Sessão com controle ativo"
                                            })
                                            .size(11.5)
                                            .color(MINT),
                                        )
                                        .truncate(),
                                    );
                                } else if let Some(device) = self.selected_device() {
                                    let state_color = if device.state == DeviceState::Ready {
                                        MINT
                                    } else {
                                        AMBER
                                    };
                                    let t_icon = if device.transport == Transport::Usb {
                                        VecIcon::Usb
                                    } else {
                                        VecIcon::Wifi
                                    };
                                    ui.horizontal(|ui| {
                                        let (ir, _) = ui
                                            .allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                        paint_vec_icon(ui.painter(), ir, t_icon, state_color);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&device.model).strong().size(13.0),
                                            )
                                            .truncate(),
                                        );
                                    });
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(device.state.label())
                                                .size(11.5)
                                                .color(state_color),
                                        )
                                        .truncate(),
                                    );
                                } else {
                                    ui.horizontal(|ui| {
                                        let (ir, _) = ui
                                            .allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                        paint_vec_icon(
                                            ui.painter(),
                                            ir,
                                            VecIcon::Shield,
                                            MUTED.gamma_multiply(0.8),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new("Sem aparelho ativo")
                                                    .strong()
                                                    .size(13.0),
                                            )
                                            .truncate(),
                                        );
                                    });
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new("Controle local · IA por API opcional")
                                                .size(11.0)
                                                .color(MUTED),
                                        )
                                        .truncate(),
                                    );
                                }
                            });
                    });
                }
            });
    }

    fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("header")
            .exact_height(76.0)
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .stroke(Stroke::new(1.0_f32, LINE_SOFT))
                    .inner_margin(egui::Margin::symmetric(24, 14)),
            )
            .show(ctx, |ui| {
                let has_session = self.active.is_some() || self.busy;
                let has_input = self.active.as_ref().is_some_and(|a| !a.read_only)
                    && self.mirror.is_some();
                let reserved_right = if has_session {
                    84.0 + 128.0 + if has_input { 116.0 + 112.0 + 24.0 } else { 8.0 } + 18.0
                } else {
                    84.0 + 128.0 + 18.0
                };
                let left_text_w = (ui.available_width() - reserved_right - 52.0).max(120.0);
                ui.horizontal_centered(|ui| {
                    let (emblem_r, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                    if ui.is_rect_visible(emblem_r) {
                        ui.painter().rect_filled(emblem_r, 10, ELEVATED);
                        ui.painter().rect_stroke(
                            emblem_r,
                            10,
                            Stroke::new(1.0_f32, MINT.gamma_multiply(0.32)),
                            egui::StrokeKind::Inside,
                        );
                        paint_nav_icon(
                            ui.painter(),
                            emblem_r.shrink(9.0),
                            self.page.nav_icon(),
                            MINT,
                        );
                    }
                    ui.add_space(4.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_text_w, 44.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let (title, subtitle) = match self.page {
                                Page::Mirror => (
                                    "Espelhamento",
                                    "Visualize e opere seu Android com consentimento local.",
                                ),
                                Page::Connections => (
                                    "Conexões",
                                    "Configure transporte USB, Wi-Fi sem fio ou Bluetooth PAN.",
                                ),
                                Page::Commands => (
                                    "Ações rápidas",
                                    "Atalhos físicos, controles de mídia e ações tipadas.",
                                ),
                                Page::Broken => (
                                    "Tela quebrada",
                                    "Diagnóstico realista conforme o estado atual do aparelho.",
                                ),
                                Page::Privacy => (
                                    "Privacidade e limites",
                                    "Duas etapas de confiança e nenhuma coleta remota.",
                                ),
                                Page::Settings => (
                                    "Configuração",
                                    "Ferramentas locais, vídeo, entrada e checklist pré-conexão.",
                                ),
                                Page::Files => (
                                    "Transferências",
                                    "Cópias seguras do PC ao Android com pasta dedicada por lote.",
                                ),
                                Page::Device => (
                                    "Central do Android",
                                    "Consultas sob demanda, mídia e atalhos de configuração.",
                                ),
                            };
                            ui.add(
                                egui::Label::new(RichText::new(title).size(20.5).strong())
                                    .truncate(),
                            );
                            ui.add(
                                egui::Label::new(RichText::new(subtitle).size(12.0).color(MUTED))
                                    .truncate(),
                            );
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if vec_button(
                            ui,
                            VecIcon::Compact,
                            "Só tela",
                            CYAN,
                            false,
                            Vec2::new(84.0, 32.0),
                        )
                        .on_hover_text("Janela compacta para usar o celular ao lado de outros aplicativos. Ctrl+Alt+F9 alterna durante a sessão.")
                        .clicked()
                        {
                            self.toggle_compact(ctx);
                        }
                        if has_session {
                            if vec_button(
                                ui,
                                VecIcon::Power,
                                "Encerrar sessão",
                                RED,
                                true,
                                Vec2::new(128.0, 32.0),
                            )
                            .clicked()
                            {
                                self.stop(ctx);
                            }
                            if has_input {
                                if vec_button(
                                    ui,
                                    VecIcon::Mouse,
                                    "Liberar mouse",
                                    CYAN,
                                    false,
                                    Vec2::new(116.0, 32.0),
                                )
                                .on_hover_text("Ctrl + Alt + F8 devolve mouse e teclado ao PC. Alt esquerdo também alterna a captura UHID.")
                                .clicked()
                                {
                                    self.release_input();
                                }
                                if ui
                                    .add_enabled_ui(self.page == Page::Mirror, |ui| {
                                        vec_button(
                                            ui,
                                            VecIcon::Keyboard,
                                            "Usar teclado",
                                            MINT,
                                            true,
                                            Vec2::new(112.0, 32.0),
                                        )
                                        .on_hover_text("Direcionar o teclado do PC à janela Android. Selecione antes um campo de texto no celular.")
                                    })
                                    .inner
                                    .clicked()
                                {
                                    self.focus_input();
                                }
                            }
                        } else {
                            self.mcp_status_button(ui);
                        }
                    });
                });
            });
    }

    fn footer(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("footer")
            .exact_height(42.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, LINE_SOFT))
                    .inner_margin(egui::Margin::symmetric(24, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let color = if self.active.is_some() { MINT } else { MUTED };
                    status_dot(ui, color, 8.0);
                    let input_focused = self
                        .mirror
                        .as_ref()
                        .is_some_and(MirrorWindow::input_focused);
                    ui.label(
                        RichText::new(session_footer_label(self.active.as_ref(), input_focused))
                            .size(12.0)
                            .color(color),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let history_label = if self.logs.is_empty() {
                            "Histórico".to_owned()
                        } else {
                            format!("Histórico ({})", self.logs.len())
                        };
                        if compact_pill_button(ui, &history_label, self.show_activity, MINT)
                            .clicked()
                        {
                            self.show_activity = !self.show_activity;
                        }
                        self.mcp_status_button(ui);
                    });
                });
            });
        if self.show_activity {
            egui::TopBottomPanel::bottom("activity")
                .default_height(136.0)
                .height_range(84.0..=240.0)
                .frame(
                    egui::Frame::new()
                        .fill(Color32::from_rgb(14, 17, 23))
                        .stroke(Stroke::new(1.0_f32, LINE_SOFT))
                        .inner_margin(egui::Margin::symmetric(24, 12)),
                )
                .show(ctx, |ui| {
                    self.activity_ui(ui);
                });
        }
    }

    fn notice_banner(&mut self, ui: &mut egui::Ui) {
        let Some((message, error)) = &self.notice else {
            return;
        };
        let message = message.clone();
        let error = *error;
        let accent = if error { RED } else { MINT };
        let fill = if error {
            Color32::from_rgb(28, 17, 21)
        } else {
            Color32::from_rgb(16, 26, 24)
        };
        let frame_resp = egui::Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, accent.gamma_multiply(0.32)))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width().max(120.0));
                ui.horizontal_top(|ui| {
                    ui.add_space(4.0);
                    let (nr, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    paint_vec_icon(
                        ui.painter(),
                        nr,
                        if error {
                            VecIcon::Alert
                        } else {
                            VecIcon::Check
                        },
                        accent,
                    );
                    let text_w = (ui.available_width() - 78.0).max(80.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(text_w, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_max_width(text_w);
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                            egui::ScrollArea::vertical()
                                .id_salt("notice_scroll")
                                .max_height(76.0)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(message).size(12.5).color(TEXT),
                                        )
                                        .wrap(),
                                    );
                                });
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if compact_pill_button(ui, "Fechar", false, accent).clicked() {
                            self.notice = None;
                        }
                    });
                });
            });
        let stripe = Rect::from_min_size(
            frame_resp.response.rect.min + Vec2::new(4.0, 6.0),
            Vec2::new(3.0, (frame_resp.response.rect.height() - 12.0).max(8.0)),
        );
        ui.painter().rect_filled(stripe, 2, accent);
        ui.add_space(8.0);
    }

    fn connection_panel(&mut self, ui: &mut egui::Ui, show_chassis_fallback: bool) {
        side_card(ui, |ui| {
            section_heading(ui, VecIcon::Usb, "CONEXÃO", MINT);
            ui.add_space(3.0);
            if self.devices.is_empty() {
                paint_empty_device_diagram(ui, AMBER);
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    status_dot(ui, AMBER.gamma_multiply(0.85), 9.0);
                    ui.label(RichText::new("Aguardando seu Android").strong());
                });
                ui.label(
                    RichText::new("Conecte via USB ou configure uma rede local.")
                        .color(MUTED)
                        .size(12.0),
                );
            } else {
                let selected_text = self
                    .selected_device()
                    .map(|d| d.model)
                    .unwrap_or_else(|| "Selecione".into());
                let old_selection = self.selected.clone();
                let mut picked = false;
                ui.add_enabled_ui(
                    self.active.is_none() && !self.busy && !self.network_busy,
                    |ui| {
                        egui::ComboBox::from_id_salt("device")
                            .selected_text(selected_text)
                            .width(ui.available_width())
                            .show_ui(ui, |ui| {
                                for device in &self.devices {
                                    if ui
                                        .selectable_value(
                                            &mut self.selected,
                                            Some(device.serial.clone()),
                                            format!(
                                                "{} · {}",
                                                device.model,
                                                device.transport.label()
                                            ),
                                        )
                                        .clicked()
                                    {
                                        picked = true;
                                    }
                                }
                            });
                    },
                );
                if old_selection != self.selected || picked {
                    self.pending_network_selection = None;
                    if old_selection != self.selected {
                        self.tcp_consent = false;
                    }
                }
                if let Some(device) = self.selected_device() {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        let t_icon = if device.transport == Transport::Usb {
                            VecIcon::Usb
                        } else {
                            VecIcon::Wifi
                        };
                        let _ = vec_pill_button(ui, t_icon, device.transport.label(), true, MINT);
                        badge(
                            ui,
                            device.state.label(),
                            if device.state == DeviceState::Ready {
                                MINT
                            } else {
                                AMBER
                            },
                        );
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("Identificador: {}", device.serial))
                                .size(11.5)
                                .color(MUTED),
                        )
                        .truncate(),
                    );
                }
            }
            ui.add_space(8.0);
            if self.active.is_none() {
                let ready = self.tools.ready()
                    && !self.busy
                    && self
                        .selected_device()
                        .is_some_and(|d| d.state == DeviceState::Ready);
                if primary_button(
                    ui,
                    ready && !self.network_busy,
                    "Autorizar e conectar",
                    ui.available_width(),
                )
                .clicked()
                {
                    self.request_consent();
                }
            } else if let Some(active) = &self.active {
                ui.horizontal_wrapped(|ui| {
                    badge(
                        ui,
                        if active.read_only {
                            "Somente visualizar"
                        } else {
                            "Controle habilitado"
                        },
                        MINT,
                    );
                    badge(
                        ui,
                        &format!("{} min", active.since.elapsed().as_secs() / 60),
                        MUTED,
                    );
                });
                ui.label(RichText::new(&active.device.model).size(12.5).strong());
                if let Some(deadline) = active.deadline {
                    let left = deadline.saturating_duration_since(Instant::now()).as_secs();
                    ui.label(
                        RichText::new(format!("Encerra em {:02}:{:02}", left / 60, left % 60))
                            .size(12.0)
                            .color(if left <= 60 { AMBER } else { CYAN }),
                    );
                }
                if !active.read_only && self.options.screen_off {
                    ui.label(
                        RichText::new("Pedido para apagar a tela enviado · confira no aparelho")
                            .size(11.5)
                            .color(AMBER),
                    );
                }
                if self.options.show_fps {
                    ui.horizontal_wrapped(|ui| {
                        let text = self
                            .frames
                            .current(Instant::now())
                            .map(|sample| format!("{} FPS", sample.fps))
                            .unwrap_or_else(|| "Aguardando FPS".into());
                        if compact_pill_button(ui, &text, false, CYAN)
                            .on_hover_text("Ver o gráfico de fluidez na Central do Android")
                            .clicked()
                        {
                            self.navigate_to(Page::Device);
                        }
                    });
                }
            }
            ui.add_space(6.0);
            let gap = ui.spacing().item_spacing.x;
            let half = ((ui.available_width() - gap) * 0.5).max(88.0);
            let cooling = self
                .scan_requested
                .is_some_and(|at| at.elapsed() < Duration::from_secs(2));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled_ui(
                        !cooling && !self.busy && !self.network_busy && !self.tool_setup.pending(),
                        |ui| {
                            vec_button(
                                ui,
                                VecIcon::Search,
                                "Buscar",
                                MINT,
                                false,
                                Vec2::new(half, 34.0),
                            )
                        },
                    )
                    .inner
                    .clicked()
                {
                    self.scan_requested = Some(Instant::now());
                    if let Err(error) = self.bridge.refresh() {
                        self.report(error, true);
                    }
                }
                if vec_button(
                    ui,
                    VecIcon::Wifi,
                    "Redes",
                    CYAN,
                    false,
                    Vec2::new(half, 34.0),
                )
                .on_hover_text("Wi-Fi e Bluetooth PAN")
                .clicked()
                {
                    self.navigate_to(Page::Connections);
                }
            });
        });
        ui.add_space(8.0);
        if self.input_denied {
            card(ui, |ui| {
                section_heading(ui, VecIcon::Alert, "CONTROLE DE TOQUE BLOQUEADO", AMBER);
                ui.label(
                    RichText::new("Restrição do Android (INJECT_EVENTS). UHID oferece mouse e teclado físicos quando disponíveis.")
                        .size(12.0)
                        .color(MUTED),
                );
                if ui.button("Ver solução").clicked() {
                    self.navigate_to(Page::Settings);
                }
            });
            ui.add_space(10.0);
        } else if !self.tools.ready() {
            card(ui, |ui| {
                if !self.tool_setup.pending() {
                    section_heading(ui, VecIcon::Alert, "FERRAMENTAS AUSENTES", AMBER);
                }
                self.tool_setup_controls(ui, true);
            });
            ui.add_space(10.0);
        } else if self
            .selected_device()
            .is_some_and(|d| d.state == DeviceState::Unauthorized)
        {
            card(ui, |ui| {
                section_heading(ui, VecIcon::Alert, "FALTA AUTORIZAR NO APARELHO", AMBER);
                ui.label(
                    RichText::new(
                        "Aceite a chave RSA no Android (USB) ou pareie na depuração sem fio.",
                    )
                    .size(12.0)
                    .color(MUTED),
                );
                if ui.button("Ajuda para tela quebrada").clicked() {
                    self.navigate_to(Page::Broken);
                }
            });
            ui.add_space(10.0);
        }
        side_card(ui, |ui| {
            if self.active.as_ref().is_some_and(|a| !a.read_only) {
                self.shortcut_selector(ui);
            } else {
                section_heading(ui, VecIcon::Phone, "ATALHOS DO APARELHO", MINT);
            }
            ui.add_space(3.0);
            let enabled = self.active.as_ref().is_some_and(|a| !a.read_only) && !self.busy;
            let tile_width = ((ui.available_width() - 8.0) * 0.5).max(104.0);
            ui.add_enabled_ui(enabled, |ui| {
                match self.shortcuts {
                    precision::Shortcuts::System => (),
                    precision::Shortcuts::Keys => return self.directional_keys(ui, true),
                    precision::Shortcuts::Gesture => return self.gesture_shortcuts(ui),
                }
                egui::Grid::new("quick_controls")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        for (index, (label, key)) in [
                            ("Voltar", Key::Back),
                            ("Início", Key::Home),
                            ("Recentes", Key::Recents),
                            ("Acordar", Key::Wake),
                            ("Volume −", Key::VolumeDown),
                            ("Volume +", Key::VolumeUp),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            if key_tile_button(ui, Vec2::new(tile_width, 34.0), label, key, MINT)
                                .clicked()
                            {
                                self.input(DeviceCommand::Key(key));
                            }
                            if index % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
            });
            if self.active.as_ref().is_some_and(|a| !a.read_only) {
                ui.add_space(6.0);
                ui.label(RichText::new("Com o vídeo em foco, Alt esquerdo + O apaga a tela física. Alt esquerdo + Shift + O acende.").size(11.5).color(MUTED));
                if vec_button(
                    ui,
                    VecIcon::Keyboard,
                    "Layout / teclado na tela",
                    MINT,
                    false,
                    Vec2::new(ui.available_width(), 32.0),
                )
                .clicked()
                {
                    self.input(DeviceCommand::KeyboardSettings);
                }
                if self
                    .mouse_escape
                    .as_ref()
                    .is_some_and(|hotkey| !hotkey.available())
                {
                    ui.colored_label(AMBER, "Ctrl+Alt+F8 indisponível. Use Alt ou Liberar mouse.");
                }
            }
        });
        ui.add_space(6.0);
        side_card(ui, |ui| {
            section_heading(ui, VecIcon::Mouse, "ENTRADA E SUPORTE", CYAN);
            ui.add_space(4.0);
            let mode = self
                .active
                .as_ref()
                .map(|a| a.input_mode)
                .unwrap_or(self.options.input_mode);
            ui.label(RichText::new(mode.label()).size(12.5).strong());
            ui.add(
                egui::Label::new(
                    RichText::new(if mode == InputMode::Hid {
                        "Clique no vídeo para controlar · Alt esq. ou Ctrl+Alt+F8 libera."
                    } else {
                        "Clique = toque · Botão direito = voltar · exige permissão."
                    })
                    .size(11.5)
                    .color(MUTED),
                )
                .wrap(),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if compact_pill_button(ui, "Preferências", false, MINT).clicked() {
                    self.navigate_to(Page::Settings);
                }
                if compact_pill_button(ui, "Tela quebrada", false, MINT).clicked() {
                    self.navigate_to(Page::Broken);
                }
                if show_chassis_fallback
                    && vec_pill_button(
                        ui,
                        VecIcon::Palette,
                        &format!("Chassi ({})", phones::DESIGNS.len()),
                        self.show_designs,
                        CYAN,
                    )
                    .clicked()
                {
                    self.show_designs = true;
                }
            });
        });
    }

    fn mirror_page(&mut self, ui: &mut egui::Ui) -> Rect {
        let available = ui.available_rect_before_wrap();
        let side_width = 302.0;
        let workspace = Rect::from_min_max(
            available.min,
            Pos2::new(available.max.x - side_width - 20.0, available.max.y),
        );
        let side = Rect::from_min_max(
            Pos2::new(available.max.x - side_width, available.min.y),
            available.max,
        );
        let stage_bar_visible = workspace.height() >= 340.0 && workspace.width() >= 320.0;
        ui.scope_builder(egui::UiBuilder::new().max_rect(side), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("right_scroll")
                .show(ui, |ui| self.connection_panel(ui, !stage_bar_visible));
        });
        let painter = ui.painter_at(workspace);
        painter.rect_filled(workspace, 18, PANEL);
        painter.rect_stroke(
            workspace,
            18,
            Stroke::new(1.0_f32, LINE),
            egui::StrokeKind::Inside,
        );
        painter.line_segment(
            [
                workspace.min + Vec2::new(24.0, 1.0),
                Pos2::new(workspace.max.x - 24.0, workspace.min.y + 1.0),
            ],
            Stroke::new(1.0_f32, Color32::from_white_alpha(8)),
        );
        let (design, auto_design) = self.active_phone_design();
        let stage_rect = if stage_bar_visible {
            let bar_rect = Rect::from_min_max(
                Pos2::new(workspace.min.x + 14.0, workspace.min.y + 8.0),
                Pos2::new(workspace.max.x - 14.0, workspace.min.y + 42.0),
            );
            let right_label = if let Some(size) = self.video_size {
                match self.frames.current(Instant::now()) {
                    Some(sample) if bar_rect.width() > 440.0 => {
                        format!("{} × {} px · {} FPS", size.width, size.height, sample.fps)
                    }
                    _ => format!("{} × {} px", size.width, size.height),
                }
            } else if self.landscape {
                "Paisagem".to_owned()
            } else {
                "Retrato".to_owned()
            };
            let right_w = ui
                .painter()
                .layout_no_wrap(right_label.clone(), FontId::proportional(11.5), TEXT)
                .size()
                .x
                + if self.video_size.is_some() {
                    26.0
                } else {
                    36.0
                };
            let gap = ui.spacing().item_spacing.x;
            let chassi_label = format!("Chassi ({})", phones::DESIGNS.len());
            let chassi_w = ui
                .painter()
                .layout_no_wrap(chassi_label.clone(), FontId::proportional(11.5), TEXT)
                .size()
                .x
                + 34.0;
            let auto_w = if auto_design { 0.0 } else { 54.0 + gap };
            let left_total_w = (bar_rect.width() - right_w - gap).max(110.0);
            let name_max_w = (left_total_w - 16.0 - chassi_w - auto_w - gap * 2.0).max(40.0);
            ui.scope_builder(egui::UiBuilder::new().max_rect(bar_rect), |ui| {
                ui.set_clip_rect(bar_rect.intersect(ui.clip_rect()));
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_total_w, bar_rect.height()),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let (icon_r, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            paint_vec_icon(
                                ui.painter(),
                                icon_r,
                                VecIcon::Phone,
                                rgb(design.glow_rgb),
                            );
                            ui.allocate_ui_with_layout(
                                Vec2::new(name_max_w, bar_rect.height()),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(design.name).size(12.5).strong(),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                            if vec_pill_button(
                                ui,
                                VecIcon::Palette,
                                &chassi_label,
                                self.show_designs,
                                CYAN,
                            )
                            .clicked()
                            {
                                self.show_designs = true;
                            }
                            if !auto_design
                                && compact_pill_button(ui, "Auto", false, MINT).clicked()
                            {
                                self.design_override = None;
                            }
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.video_size.is_some() {
                            badge(ui, &right_label, MINT);
                        } else if vec_pill_button(
                            ui,
                            VecIcon::Rotate,
                            if self.landscape {
                                "Paisagem"
                            } else {
                                "Retrato"
                            },
                            self.landscape,
                            MINT,
                        )
                        .on_hover_text("Alternar orientação da moldura antes de espelhar.")
                        .clicked()
                        {
                            self.landscape = !self.landscape;
                        }
                    });
                });
            });
            painter.line_segment(
                [
                    Pos2::new(workspace.min.x + 14.0, workspace.min.y + 45.0),
                    Pos2::new(workspace.max.x - 14.0, workspace.min.y + 45.0),
                ],
                Stroke::new(1.0_f32, LINE_SOFT),
            );
            Rect::from_min_max(
                Pos2::new(workspace.min.x, workspace.min.y + 46.0),
                Pos2::new(workspace.max.x, workspace.max.y - 32.0),
            )
        } else {
            workspace
        };

        let aspect = self.aspect();
        let fitted = fit_video(stage_rect.size(), aspect);
        let (width, height) = (fitted.x, fitted.y);
        let is_landscape = width > height;
        let (outer, screen) =
            phone_outer_and_screen(stage_rect.center(), fitted, design, is_landscape);
        paint_studio_vector_backdrop(
            &painter,
            stage_rect,
            outer,
            self.mirror.is_some(),
            self.busy,
        );
        paint_phone_hardware(
            &painter,
            outer,
            screen,
            design,
            PhoneFrameStyle {
                landscape: is_landscape,
                live: self.mirror.is_some(),
                busy: self.busy,
                scale: 1.0,
            },
        );

        if self.mirror.is_none() && width >= 110.0 && height >= 110.0 {
            let oled_painter = ui.painter_at(screen);
            let accent = if self.busy { AMBER } else { MINT };
            paint_phone_cutout_idle(&oled_painter, screen, design, is_landscape, 1.0, accent);

            // Barra discreta superior interna da tela simulada
            if height >= 200.0 && !is_landscape {
                let top_pad = match design.camera {
                    CameraLayout::TopBezel => 10.0,
                    _ => 12.0,
                };
                if design.camera != CameraLayout::TopLeftPunchHole {
                    oled_painter.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(screen.min.x + 14.0, screen.min.y + top_pad),
                            Vec2::new(18.0, 3.0),
                        ),
                        2,
                        Color32::from_rgb(36, 44, 58),
                    );
                }
                if design.camera != CameraLayout::TopRightPunchHole {
                    for i in 0..3 {
                        oled_painter.circle_filled(
                            Pos2::new(
                                screen.max.x - 16.0 - (i as f32) * 7.0,
                                screen.min.y + top_pad + 1.5,
                            ),
                            1.6,
                            if i == 0 {
                                accent.gamma_multiply(0.75)
                            } else {
                                Color32::from_rgb(48, 57, 72)
                            },
                        );
                    }
                }
            }

            let compact_oled = height < 250.0 || width < 220.0;
            let emblem_r = if compact_oled {
                18.0
            } else if width < 260.0 {
                23.0
            } else {
                27.0
            };
            let emblem_d = emblem_r * 2.0;
            let text_w = (screen.width() - 28.0).max(60.0);
            let title_galley = centered_wrapped_galley(
                &oled_painter,
                if self.busy {
                    "Preparando tela…"
                } else {
                    "Pronto para espelhar"
                },
                FontId::proportional(if width < 205.0 || compact_oled {
                    15.0
                } else {
                    18.5
                }),
                TEXT,
                text_w,
            );
            let sub_galley = centered_wrapped_galley(
                &oled_painter,
                if self.busy {
                    "Aguardando vídeo do Android"
                } else {
                    "Conecte seu aparelho e autorize ao lado"
                },
                FontId::proportional(if compact_oled { 11.0 } else { 12.5 }),
                MUTED,
                text_w,
            );
            let gap1 = if compact_oled { 10.0 } else { 14.0 };
            let gap2 = if compact_oled { 5.0 } else { 7.0 };
            let gap3 = if compact_oled { 10.0 } else { 14.0 };
            let avail_h = (screen.height() - if is_landscape { 26.0 } else { 42.0 }).max(90.0);
            let chip_block_h = gap3 + 24.0;
            let base_h = emblem_d + gap1 + title_galley.size().y + gap2 + sub_galley.size().y;
            let show_chip = self.selected_device().is_some()
                && avail_h >= base_h + chip_block_h
                && width >= 150.0;
            let total_h = base_h + if show_chip { chip_block_h } else { 0.0 };
            let min_top = screen.min.y + if is_landscape { 14.0 } else { 26.0 };
            let top_y = (screen.center().y - total_h * 0.5).max(min_top);
            let emblem_c = Pos2::new(screen.center().x, top_y + emblem_r);
            paint_vectra_stage_emblem(&oled_painter, emblem_c, emblem_r, accent);

            let title_y = top_y + emblem_d + gap1;
            oled_painter.galley(
                Pos2::new(
                    screen.center().x - title_galley.rect.center().x,
                    title_y - title_galley.rect.min.y,
                ),
                title_galley.clone(),
                TEXT,
            );
            let sub_y = title_y + title_galley.size().y + gap2;
            oled_painter.galley(
                Pos2::new(
                    screen.center().x - sub_galley.rect.center().x,
                    sub_y - sub_galley.rect.min.y,
                ),
                sub_galley.clone(),
                MUTED,
            );
            if show_chip && let Some(device) = self.selected_device() {
                let chip_color = if device.state == DeviceState::Ready {
                    MINT
                } else {
                    AMBER
                };
                let chip_text = format!("{} · {}", device.model, device.state.label());
                let chip_w = (screen.width() - 28.0).clamp(80.0, 210.0);
                let chip_y = sub_y + sub_galley.size().y + gap3 + 12.0;
                let chip_rect = Rect::from_center_size(
                    Pos2::new(screen.center().x, chip_y),
                    Vec2::new(chip_w, 24.0),
                );
                oled_painter.rect_filled(chip_rect, 12, chip_color.gamma_multiply(0.12));
                oled_painter.rect_stroke(
                    chip_rect,
                    12,
                    Stroke::new(1.0_f32, chip_color.gamma_multiply(0.32)),
                    egui::StrokeKind::Inside,
                );
                let inner_chip = chip_rect.shrink2(Vec2::new(10.0, 2.0));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(inner_chip)
                        .layout(Layout::top_down(Align::Center)),
                    |ui| {
                        ui.set_clip_rect(inner_chip.intersect(ui.clip_rect()));
                        ui.centered_and_justified(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(chip_text).size(11.0).color(chip_color),
                                )
                                .truncate(),
                            );
                        });
                    },
                );
            }
            oled_painter.rect_filled(
                Rect::from_center_size(
                    Pos2::new(screen.center().x, screen.max.y - 11.0),
                    Vec2::new((width * 0.34).clamp(32.0, 78.0), 3.0),
                ),
                2,
                Color32::from_rgb(48, 57, 72),
            );
        }
        #[cfg(not(windows))]
        if self.mirror.is_some() {
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                "Tela aberta na janela do scrcpy",
                FontId::proportional(14.0),
                TEXT,
            );
        }
        if stage_bar_visible {
            let cap_rect = Rect::from_min_max(
                Pos2::new(workspace.min.x + 16.0, workspace.max.y - 26.0),
                Pos2::new(workspace.max.x - 16.0, workspace.max.y - 6.0),
            );
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(cap_rect)
                    .layout(Layout::top_down(Align::Center)),
                |ui| {
                    ui.set_clip_rect(cap_rect.intersect(ui.clip_rect()));
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{} · Acesso local mediante sua autorização.",
                                design.name
                            ))
                            .size(11.5)
                            .color(MUTED),
                        )
                        .truncate(),
                    );
                },
            );
        }
        screen
    }

    fn command_page(&mut self, ui: &mut egui::Ui) {
        page_intro(
            ui,
            "Ações rápidas e comandos",
            "Use o direcional, prepare um gesto ou envie um comando para a sessão atual.",
        );
        ui.horizontal_wrapped(|ui| {
            for (title, gestures) in [("Controle e comandos", false), ("Gestos de precisão", true)]
            {
                if pill_choice(ui, title, self.gestures_open == gestures, MINT).clicked() {
                    self.gestures_open = gestures;
                }
            }
        });
        ui.add_space(10.0);
        if self.gestures_open {
            self.gestures_page(ui);
            return;
        }
        let enabled = self.active.as_ref().is_some_and(|a| !a.read_only) && !self.busy;
        if !enabled {
            banner(
                ui,
                "Conecte uma sessão com controle para usar ações ou enviar comandos. O modo somente visualizar bloqueia entradas.",
                AMBER,
            );
            ui.add_space(12.0);
        }
        paired_cards_row(
            ui,
            "commands_top_row",
            self,
            |ui, app| {
                small(ui, "NAVEGAÇÃO E SISTEMA");
                ui.add_space(6.0);
                let tile_w = ((ui.available_width() - 8.0) * 0.5).max(115.0);
                ui.add_enabled_ui(enabled, |ui| {
                    egui::Grid::new("commands_nav_grid")
                        .num_columns(2)
                        .min_col_width(tile_w)
                        .max_col_width(tile_w)
                        .spacing([8.0, 8.0])
                        .show(ui, |ui| {
                            for (index, (label, key)) in [
                                ("Voltar", Key::Back),
                                ("Início", Key::Home),
                                ("Recentes", Key::Recents),
                                ("Acordar tela", Key::Wake),
                                ("Botão energia", Key::Power),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                if key_tile_button(ui, Vec2::new(tile_w, 36.0), label, key, MINT)
                                    .clicked()
                                {
                                    app.input(DeviceCommand::Key(key));
                                }
                                if index % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                            if vec_button(
                                ui,
                                VecIcon::Keyboard,
                                "Layout do teclado",
                                MINT,
                                false,
                                Vec2::new(tile_w, 36.0),
                            )
                            .clicked()
                            {
                                app.input(DeviceCommand::KeyboardSettings);
                            }
                            ui.end_row();
                        });
                });
            },
            |ui, app| {
                small(ui, "MÍDIA E SOM");
                ui.add_space(6.0);
                let tile_w = ((ui.available_width() - 8.0) * 0.5).max(115.0);
                ui.add_enabled_ui(enabled, |ui| {
                    egui::Grid::new("commands_media_grid")
                        .num_columns(2)
                        .min_col_width(tile_w)
                        .max_col_width(tile_w)
                        .spacing([8.0, 8.0])
                        .show(ui, |ui| {
                            for (index, (label, key)) in [
                                ("Reproduzir / pausar", Key::PlayPause),
                                ("Anterior", Key::Previous),
                                ("Próxima", Key::Next),
                                ("Parar mídia", Key::StopMedia),
                                ("Volume −", Key::VolumeDown),
                                ("Volume +", Key::VolumeUp),
                                ("Mudo", Key::Mute),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                if key_tile_button(ui, Vec2::new(tile_w, 36.0), label, key, MINT)
                                    .clicked()
                                {
                                    app.input(DeviceCommand::Key(key));
                                }
                                if index % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                });
            },
        );
        ui.add_space(12.0);
        card(ui, |ui| {
            small(ui, "DIRECIONAL E EDIÇÃO");
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(320.0,0.0),Layout::top_down(Align::Min),|ui| {
                    ui.add_enabled_ui(enabled,|ui|self.directional_keys(ui,false));
                });
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("Navegue sem mover o mouse").strong());
                    ui.label(RichText::new("Use Tab e as setas para mudar o foco. Enter confirma e Esc depende do aplicativo. Apagar remove antes do cursor e Delete remove à frente.").size(12.5).color(MUTED));
                    ui.label(RichText::new("No espelhamento, escolha Direcional. Em Só tela, abra Mais.").size(12.5).color(CYAN));
                });
            });
        });
        ui.add_space(12.0);
        card(ui, |ui| {
            small(ui, "AÇÃO POR ATALHO DE TEXTO");
            ui.add_space(6.0);
            let mut submit = false;
            ui.add_enabled_ui(enabled, |ui| {
                ui.horizontal(|ui| {
                    let input_w = (ui.available_width() - 116.0).max(160.0);
                    let output = singleline_input(
                        &mut self.command,
                        "Ex.: toque 540 960 ou texto Hello world",
                        input_w,
                    )
                    .id(egui::Id::new("device_command"))
                    .char_limit(1200)
                    .show(ui);
                    let response = output.response;
                    let mut state = output.state;
                    state.clear_undoer();
                    state.store(ui.ctx(), response.id);
                    submit = primary_button(ui, enabled, "Enviar", 104.0).clicked()
                        || (enabled
                            && response.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                });
            });
            if submit {
                match commands::parse(&self.command) {
                    Ok(command) => {
                        self.input(command);
                        crate::ai::scrub_string(&mut self.command);
                        self.command_error = None;
                    }
                    Err(error) => self.command_error = Some(error),
                }
            }
            if let Some(error) = &self.command_error {
                ui.add_space(4.0);
                ui.colored_label(RED, error);
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Sugestões:").size(12.0).color(MUTED));
                for example in [
                    "toque 540 960",
                    "arraste 500 1500 500 400 300",
                    "texto Hello world",
                    "enter",
                    "apagar",
                ] {
                    if compact_pill_button(ui, example, self.command == example, MINT).clicked() {
                        self.command = example.into();
                        self.command_error = None;
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("O texto digitado não é salvo no histórico. Coordenadas seguem os pixels da tela do Android.")
                    .color(MUTED)
                    .size(12.0),
            );
            ui.add_space(8.0);
            egui::CollapsingHeader::new("Referência de atalhos de texto")
                .default_open(false)
                .show(ui, |ui| {
                    egui::Grid::new("command_reference")
                        .num_columns(2)
                        .spacing([24.0, 10.0])
                        .show(ui, |ui| {
                            for (command, description) in [
                                ("inicio · voltar · recentes", "Navegação do Android"),
                                ("cima · baixo · esquerda · direita", "Navegação direcional"),
                                ("tab · esc · backspace · delete", "Foco e edição de texto"),
                                ("toque 540 960", "Tocar em uma coordenada da tela"),
                                (
                                    "arraste 500 1500 500 400 300",
                                    "Deslizar entre dois pontos em 300 ms",
                                ),
                                (
                                    "texto Hello world",
                                    "Digitar texto ASCII; acentos/emojis pela tela espelhada",
                                ),
                                ("volume+ · volume- · mudo", "Ajustar ou silenciar o áudio"),
                                (
                                    "reproduzir · anterior · proxima · parar-midia",
                                    "Controlar reprodução de mídia",
                                ),
                                ("acordar · energia", "Acordar ou bloquear a tela"),
                                (
                                    "enter · apagar · teclado",
                                    "Confirmar, apagar ou abrir layout",
                                ),
                            ] {
                                badge(ui, command, MINT);
                                ui.label(RichText::new(description).color(MUTED).size(13.0));
                                ui.end_row();
                            }
                        });
                });
        });
        ui.add_space(12.0);
        banner(
            ui,
            "Ações alteram o aparelho como toques físicos. Telas protegidas ou restrições do fabricante podem recusar entradas.",
            AMBER,
        );
    }

    fn broken_page(&mut self, ui: &mut egui::Ui) {
        page_intro(
            ui,
            "Tela quebrada: o que ainda é possível?",
            "O cabo USB sozinho não concede acesso. O resultado depende do estado do Android e de autorizações anteriores.",
        );
        let cards = [
            (
                "Pode funcionar",
                MINT,
                "Sem imagem, mas o celular ainda inicia",
                "Se a depuração do transporte escolhido já estava ativa e este PC já foi autorizado/pareado, você pode tentar visualizar e operar o Android, mesmo com o painel apagado. A captura do sistema e a conexão precisam continuar funcionando. Senha ou PIN continuam sendo necessários quando solicitados.",
            ),
            (
                "Alternativa parcial",
                MINT,
                "A imagem aparece, mas o toque não funciona",
                "Um mouse USB via OTG pode ajudar a desbloquear e configurar o Android. Com uma única porta, talvez seja preciso parear um mouse Bluetooth antes de reconectar ao PC e aceitar o diálogo RSA. Um hub comum não garante OTG e ADB simultâneos. O VectraSCG não ativa a depuração remotamente.",
            ),
            (
                "Requer autorização",
                AMBER,
                "O PC aparece como “não autorizado”",
                "É preciso autorizar no Android: aceitar RSA por USB ou usar o código da depuração sem fio. O botão do VectraSCG não substitui essas etapas. Sem imagem e sem acesso prévio, pode ser necessário reparo temporário ou tela externa em modelos compatíveis.",
            ),
            (
                "Fora de alcance",
                RED,
                "Depuração não configurada ou Android não inicia",
                "Não é possível ativar depuração sem acesso prévio, controlar um Android que não inicia ou extrair dados criptografados sem credenciais. Uma porta USB danificada impede USB, mas Wi-Fi pode ajudar se já configurado e autorizado. PAN exige preparação anterior, rede funcional e suporte do fabricante.",
            ),
        ];
        for (row_idx, pair) in cards.chunks(2).enumerate() {
            if let [left, right] = pair {
                paired_cards_row(
                    ui,
                    &format!("broken_row_{row_idx}"),
                    &mut (),
                    |ui, _| {
                        badge(ui, left.0, left.1);
                        ui.add_space(4.0);
                        ui.label(RichText::new(left.2).size(16.5).strong());
                        ui.add_space(2.0);
                        ui.label(RichText::new(left.3).color(MUTED));
                    },
                    |ui, _| {
                        badge(ui, right.0, right.1);
                        ui.add_space(4.0);
                        ui.label(RichText::new(right.2).size(16.5).strong());
                        ui.add_space(2.0);
                        ui.label(RichText::new(right.3).color(MUTED));
                    },
                );
            } else {
                for (tag, color, title, body) in pair {
                    card(ui, |ui| {
                        badge(ui, tag, *color);
                        ui.add_space(4.0);
                        ui.label(RichText::new(*title).size(16.5).strong());
                        ui.add_space(2.0);
                        ui.label(RichText::new(*body).color(MUTED));
                    });
                }
            }
            ui.add_space(10.0);
        }
        banner(
            ui,
            "Também há limites depois de conectar: senha/PIN, biometria, telas bancárias/DRM, políticas corporativas e permissões do fabricante continuam valendo. Não há garantia de controle de telas protegidas. iPhone/iPad não são suportados nesta versão.",
            AMBER,
        );
        ui.add_space(12.0);
        ui.hyperlink_to(
            "Documentação oficial: depuração e autorização USB",
            "https://developer.android.com/tools/adb#Enabling",
        );
    }

    fn privacy_page(&mut self, ui: &mut egui::Ui) {
        page_intro(
            ui,
            "Permissão clara em cada sessão",
            "Você autoriza o aparelho no Android e escolhe o acesso no VectraSCG. São duas etapas distintas.",
        );
        let items = [
            (
                "1",
                "Confiança do Android",
                "Por USB, ative depuração e aceite RSA no celular. No Wi-Fi moderno, habilite Depuração sem fio e pareie por código. PAN precisa de Bluetooth/rede configurados e ADB previamente autorizado. Essas relações de confiança podem persistir após fechar o programa.",
            ),
            (
                "2",
                "Consentimento no VectraSCG",
                "Antes de cada conexão, confirme que possui autorização e conhece os limites. Escolha somente visualizar ou permitir controle. A sessão não reconecta automaticamente após desconexão.",
            ),
            (
                "3",
                "Acesso durante a sessão",
                "Controle permite tocar, digitar, navegar e interagir com aplicativos dentro das permissões do Android. Na janela espelhada, arrastar arquivos pode transferi-los, e arrastar APK pode solicitar instalação. Autorize controle apenas em um PC confiável.",
            ),
            (
                "4",
                "Área de transferência e áudio",
                "Sincronização automática de clipboard e áudio começam desativados. Copiar/colar manualmente na tela do scrcpy ainda pode transferir texto quando o controle está habilitado. Evite copiar informações sensíveis durante a sessão.",
            ),
            (
                "5",
                "Encerrar e revogar",
                "Encerrar sessão fecha o scrcpy e invalida comandos pendentes; uma ação já enviada pode terminar. Não revoga RSA, pareamento Wi-Fi, Bluetooth ou ADB TCP/IP. Use Desativar ADB TCP/IP para o modo legado; esqueça o PC/desligue a depuração sem fio e o compartilhamento PAN no Android quando necessário.",
            ),
            (
                "6",
                "Privacidade local",
                "Sem conta ou telemetria. O VectraSCG não salva vídeo, senhas, comandos digitados nem imagens da tela. Diagnósticos ficam apenas na memória desta execução, podem incluir modelo/serial e podem ser limpos em Histórico. Aplicativos do celular continuam usando suas próprias conexões.",
            ),
        ];
        for (row_idx, pair) in items.chunks(2).enumerate() {
            if let [left, right] = pair {
                paired_cards_row(
                    ui,
                    &format!("privacy_row_{row_idx}"),
                    &mut (),
                    |ui, _| {
                        ui.horizontal_top(|ui| {
                            step_badge(ui, left.0, MINT);
                            let w = ui.available_width().max(60.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(w, 0.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(RichText::new(left.1).size(16.5).strong())
                                            .wrap(),
                                    );
                                },
                            );
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new(left.2).color(MUTED));
                    },
                    |ui, _| {
                        ui.horizontal_top(|ui| {
                            step_badge(ui, right.0, MINT);
                            let w = ui.available_width().max(60.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(w, 0.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(right.1).size(16.5).strong(),
                                        )
                                        .wrap(),
                                    );
                                },
                            );
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new(right.2).color(MUTED));
                    },
                );
            } else {
                for (step, title, body) in pair {
                    card(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            step_badge(ui, step, MINT);
                            let w = ui.available_width().max(60.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(w, 0.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(RichText::new(*title).size(16.5).strong())
                                            .wrap(),
                                    );
                                },
                            );
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new(*body).color(MUTED));
                    });
                }
            }
            ui.add_space(10.0);
        }
        ui.hyperlink_to(
            "Conheça o mecanismo de controle do scrcpy",
            "https://github.com/Genymobile/scrcpy/blob/master/doc/control.md",
        );
    }

    fn design_gallery_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_designs {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.show_designs = false;
            return;
        }
        let (active_design, auto_active) = self.active_phone_design();
        let active_id = active_design.id;
        let id = egui::Id::new("phone_design_gallery");
        let modal_w = (ctx.content_rect().width() - 96.0).clamp(300.0, 840.0);
        let default_h = (ctx.content_rect().height() - 48.0).clamp(280.0, 740.0);
        egui::Modal::new(id)
            .area(
                egui::Modal::default_area(id)
                    .fade_in(false)
                    .default_size(Vec2::new(modal_w + 42.0, default_h)),
            )
            .frame(
                egui::Frame::new()
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .corner_radius(16)
                    .inner_margin(20),
            )
            .show(ctx, |ui| {
                ui.set_width(modal_w);
                ui.set_max_width(modal_w);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                let left_top_w = (modal_w - 76.0).max(160.0);
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_top_w, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.horizontal_wrapped(|ui| {
                                badge(
                                    ui,
                                    &format!("{} modelos suportados", phones::DESIGNS.len()),
                                    MINT,
                                );
                                if self.design_override.is_some()
                                    && compact_pill_button(ui, "Voltar ao automático", false, MINT)
                                        .clicked()
                                {
                                    self.design_override = None;
                                    self.show_designs = false;
                                }
                            });
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if compact_pill_button(ui, "Fechar", false, MUTED).clicked() {
                            self.show_designs = false;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.heading("Escolha o visual do chassi");
                ui.add(
                    egui::Label::new(
                        RichText::new(if auto_active {
                            format!(
                                "Em uso (Automático): {} · Selecionar manualmente muda só a moldura visual.",
                                active_design.name
                            )
                        } else {
                            format!(
                                "Em uso (Manual): {} · Trocar para Automático identifica o aparelho selecionado.",
                                active_design.name
                            )
                        })
                        .size(12.0)
                        .color(MUTED),
                    )
                    .wrap(),
                );
                ui.add_space(6.0);
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    ui.spacing_mut().button_padding = Vec2::new(10.0, 4.0);
                    ui.horizontal_wrapped(|ui| {
                        if pill_choice(
                            ui,
                            &format!("Todos ({})", phones::DESIGNS.len()),
                            self.design_brand.is_none(),
                            MINT,
                        )
                        .clicked()
                        {
                            self.design_brand = None;
                        }
                        for brand in Brand::ALL {
                            if pill_choice(
                                ui,
                                brand.short_label(),
                                self.design_brand == Some(brand),
                                MINT,
                            )
                            .clicked()
                            {
                                self.design_brand = Some(brand);
                            }
                        }
                    });
                });
                ui.add_space(6.0);
                let clear_w = if self.design_filter.is_empty() {
                    0.0
                } else {
                    74.0
                };
                ui.horizontal(|ui| {
                    ui.add(singleline_input(
                        &mut self.design_filter,
                        "Filtrar por modelo, linha ou material (ex: Ultra, Pixel, Fold, Nothing)…",
                        (modal_w - clear_w - 14.0).max(140.0),
                    ));
                    if !self.design_filter.is_empty()
                        && compact_pill_button(ui, "Limpar", false, MUTED).clicked()
                    {
                        self.design_filter.clear();
                    }
                });
                ui.add_space(8.0);
                let query = self.design_filter.trim().to_lowercase();
                let filtered: Vec<&'static PhoneDesign> = phones::DESIGNS
                    .iter()
                    .filter(|d| self.design_brand.is_none_or(|b| d.brand == b))
                    .filter(|d| {
                        query.is_empty()
                            || d.name.to_lowercase().contains(&query)
                            || d.subtitle.to_lowercase().contains(&query)
                            || d.id.contains(&query)
                            || d.brand.label().to_lowercase().contains(&query)
                    })
                    .collect();
                let cols = if modal_w >= 740.0 {
                    3
                } else if modal_w >= 460.0 {
                    2
                } else {
                    1
                };
                let grid_w = (modal_w - 22.0).max(200.0);
                let card_w = ((grid_w - (cols as f32 - 1.0) * 10.0) / cols as f32)
                    .floor()
                    .max(180.0);
                let total_rows = filtered.len().div_ceil(cols) as f32;
                let content_rows_h = if filtered.is_empty() {
                    64.0
                } else {
                    total_rows * 112.0 - 8.0
                };
                let header_used_h = ui.min_rect().height().max(150.0);
                let avail_scroll_h =
                    (ctx.content_rect().height() - header_used_h - 104.0).clamp(112.0, 452.0);
                let max_rows = if ctx.content_rect().height() >= 820.0 {
                    4.0
                } else if ctx.content_rect().height() >= 600.0 {
                    3.0
                } else {
                    2.0
                };
                let visible_rows = ((avail_scroll_h + 10.0) / 112.0)
                    .floor()
                    .clamp(1.0, max_rows);
                // Cada carta tem 102 px e o espaçamento vertical da grade é 10 px (+2 px de folga).
                let max_h = (visible_rows * 112.0 - 8.0).max(104.0);
                egui::ScrollArea::vertical()
                    .id_salt("phone_gallery_scroll")
                    .min_scrolled_height(max_h.min(content_rows_h))
                    .max_height(max_h)
                    .show(ui, |ui| {
                        if filtered.is_empty() {
                            ui.add_space(20.0);
                            ui.label(
                                RichText::new("Nenhum chassi corresponde ao filtro digitado.")
                                    .color(MUTED),
                            );
                            return;
                        }
                        egui::Grid::new("phone_gallery_grid")
                            .num_columns(cols)
                            .min_col_width(card_w)
                            .max_col_width(card_w)
                            .spacing([10.0, 10.0])
                            .show(ui, |ui| {
                                for (index, design) in filtered.iter().enumerate() {
                                    if paint_design_card(
                                        ui,
                                        card_w,
                                        design,
                                        design.id == active_id,
                                        auto_active,
                                    )
                                    .clicked()
                                    {
                                        self.design_override = Some(design.id);
                                        self.show_designs = false;
                                    }
                                    if (index + 1) % cols == 0 {
                                        ui.end_row();
                                    }
                                }
                            });
                    });
            });
    }

    fn consent_dialog(&mut self, ctx: &egui::Context) {
        if !self.consent {
            return;
        }
        let id = egui::Id::new("session_consent");
        let modal_w = (ctx.content_rect().width() - 80.0).clamp(300.0, 560.0);
        let default_h = (ctx.content_rect().height() - 48.0).clamp(280.0, 760.0);
        egui::Modal::new(id)
            .area(
                egui::Modal::default_area(id)
                    .fade_in(false)
                    .default_size(Vec2::new(modal_w + 42.0, default_h)),
            )
            .frame(
                egui::Frame::new()
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .corner_radius(16)
                    .inner_margin(20),
            )
            .show(ctx, |ui| {
                ui.set_width(modal_w);
                ui.set_max_width(modal_w);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                egui::ScrollArea::vertical()
                    .id_salt("consent_scroll")
                    .max_height((ctx.content_rect().height() - 104.0).clamp(180.0, 680.0))
                    .show(ui, |ui| {
                        ui.set_max_width((modal_w - 18.0).max(240.0));
                        badge(ui, "Autorização de sessão", MINT);
                        ui.add_space(4.0);
                        ui.heading("Seu celular. Sua permissão.");
                        ui.add_space(4.0);
                        if let Some(device) = &self.consent_device {
                            egui::Frame::new()
                                .fill(ELEVATED)
                                .stroke(Stroke::new(1.0_f32, LINE))
                                .corner_radius(10)
                                .inner_margin(10)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width().max(120.0));
                                    ui.horizontal_wrapped(|ui| {
                                        status_dot(ui, MINT, 8.0);
                                        ui.label(RichText::new(&device.model).strong());
                                        badge(ui, device.transport.label(), MINT);
                                    });
                                    ui.add_space(2.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&device.serial).size(12.0).color(MUTED),
                                        )
                                        .truncate(),
                                    );
                                });
                            ui.add_space(8.0);
                        }
                        ui.label("O Android precisa ter a depuração do transporte escolhido ativa e este PC autorizado. Controle permite interagir com aplicativos e dados, como ao tocar no aparelho, e pode permitir transferências de arquivos pela tela espelhada.");
                        ui.add_space(6.0);
                        banner(ui, "Tela quebrada: só funciona se o Android inicia, o transporte está configurado e o PC já está autorizado ou você consegue autorizar no aparelho. Sem isso, este software não consegue conceder acesso. Senhas e telas protegidas continuam protegidas.", AMBER);
                        ui.add_space(8.0);
                        egui::Frame::new()
                            .fill(ELEVATED)
                            .stroke(Stroke::new(1.0_f32, LINE_SOFT))
                            .corner_radius(10)
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width().max(120.0));
                                let previous = self.options.clone();
                                ui.checkbox(&mut self.options.read_only, "Somente visualizar (sem controle ou transferência de arquivos)");
                                if !self.options.read_only {
                                    input_mode_picker(ui, &mut self.options.input_mode);
                                    if self.options.input_mode == InputMode::Hid {
                                        ui.label(RichText::new("Clique na imagem para usar mouse e teclado. Alt esquerdo ou Ctrl+Alt+F8 libera o cursor. UHID depende do aparelho; não concede permissões de toque.").size(12.0).color(MINT));
                                    }
                                    ui.checkbox(&mut self.options.clipboard, "Permitir sincronização automática da área de transferência");
                                }
                                pc_only_shortcut(ui, &mut self.options);
                                power_options(ui, &mut self.options);
                                self.mcp_permissions_ui(ui);
                                session_timer_picker(ui, &mut self.options);
                                ui.checkbox(&mut self.options.audio, "Permitir transmissão de áudio, se disponível");
                                video_summary(ui, &self.options);
                                if self.options != previous {
                                    self.consent_limits = false;
                                }
                            });
                        ui.add_space(6.0);
                        ui.label(RichText::new("Copiar/colar manualmente ainda transfere texto no modo controle. Encerrar a sessão não revoga confiança USB, pareamento sem fio ou ADB TCP/IP no Android.").color(MUTED).size(12.0));
                        ui.add_space(8.0);
                        egui::Frame::new()
                            .fill(MINT.gamma_multiply(0.06))
                            .stroke(Stroke::new(1.0_f32, MINT.gamma_multiply(0.24)))
                            .corner_radius(10)
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width().max(120.0));
                                ui.checkbox(&mut self.consent_owner, "Sou o proprietário ou tenho autorização para acessar este aparelho.");
                                ui.checkbox(&mut self.consent_limits, "Li os limites e autorizo apenas esta sessão, com as opções acima.");
                            });
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add(
                                    egui::Button::new("Cancelar")
                                        .fill(ELEVATED)
                                        .stroke(Stroke::new(1.0_f32, LINE))
                                        .min_size(Vec2::new(110.0, 38.0)),
                                )
                                .clicked()
                            {
                                self.consent = false;
                                self.consent_device = None;
                            }
                            let present = self.consent_device.as_ref().is_some_and(|wanted| {
                                self.devices
                                    .iter()
                                    .any(|d| d.serial == wanted.serial && d.state == DeviceState::Ready)
                            });
                            let auth_w = ui.available_width().clamp(160.0, 270.0);
                            if primary_button(
                                ui,
                                self.consent_owner && self.consent_limits && present,
                                "Autorizar esta sessão",
                                auth_w,
                            )
                            .clicked()
                            {
                                if let Some(device) = self.consent_device.take() {
                                    let mut options = self.options.clone();
                                    if !options.mcp.enabled {
                                        options.mcp = crate::automation::Permissions::default();
                                    }
                                    if options.read_only {
                                        options.mcp.files = false;
                                        options.clipboard = false;
                                    }
                                    match self.bridge.connect(device, options) {
                                        Ok(()) => {
                                            self.busy = true;
                                            self.notice = None;
                                            self.navigate_to(Page::Mirror);
                                        }
                                        Err(error) => self.report(error, true),
                                    }
                                }
                                self.consent = false;
                            }
                        });
                        if !self.consent_device.as_ref().is_some_and(|wanted| {
                            self.devices
                                .iter()
                                .any(|d| d.serial == wanted.serial && d.state == DeviceState::Ready)
                        }) && self.consent
                        {
                            ui.add_space(4.0);
                            ui.colored_label(
                                AMBER,
                                "O aparelho não está mais pronto. Reconecte antes de autorizar.",
                            );
                        }
                    });
            });
    }

    fn render_ui(&mut self, ctx: &egui::Context, dragging_files: bool) -> Rect {
        let mut screen = Rect::NOTHING;
        if self.view.compact {
            screen = self.compact_page(ctx);
        } else {
            self.sidebar(ctx);
            self.header(ctx);
            self.footer(ctx);
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(BG)
                        .inner_margin(egui::Margin::symmetric(26, 16)),
                )
                .show(ctx, |ui| {
                    self.notice_banner(ui);
                    if self.page == Page::Mirror {
                        screen = self.mirror_page(ui);
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt(("page_scroll", self.page))
                            .show(ui, |ui| {
                                ui.set_max_width(ui.available_width().min(960.0));
                                match self.page {
                                    Page::Connections => self.network_page(ui),
                                    Page::Commands => self.command_page(ui),
                                    Page::Broken => self.broken_page(ui),
                                    Page::Privacy => self.privacy_page(ui),
                                    Page::Settings => self.settings_page(ui),
                                    Page::Files => self.files_page(ui),
                                    Page::Device => self.device_page(ui),
                                    Page::Mirror => {}
                                }
                            });
                    }
                });
        }
        if dragging_files {
            let rect = ctx.content_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("file_drop_overlay"),
            ));
            painter.rect_filled(rect, 0, Color32::from_black_alpha(215));
            let enabled = self.active.as_ref().is_some_and(|active| !active.read_only);
            let accent = if enabled { MINT } else { AMBER };
            let box_rect = Rect::from_center_size(
                rect.center(),
                Vec2::new(
                    (rect.width() - 64.0).clamp(220.0, 440.0),
                    (rect.height() - 64.0).clamp(140.0, 220.0),
                ),
            );
            painter.rect_filled(box_rect, 18, CARD);
            painter.rect_stroke(
                box_rect,
                18,
                Stroke::new(1.5_f32, accent.gamma_multiply(0.55)),
                egui::StrokeKind::Inside,
            );
            let icon_c = Pos2::new(box_rect.center().x, box_rect.center().y - 34.0);
            painter.circle_filled(icon_c, 22.0, accent.gamma_multiply(0.14));
            painter.line_segment(
                [icon_c + Vec2::new(0.0, 7.0), icon_c + Vec2::new(0.0, -7.0)],
                Stroke::new(2.0_f32, accent),
            );
            painter.line_segment(
                [
                    icon_c + Vec2::new(-5.0, -2.0),
                    icon_c + Vec2::new(0.0, -7.0),
                ],
                Stroke::new(2.0_f32, accent),
            );
            painter.line_segment(
                [icon_c + Vec2::new(5.0, -2.0), icon_c + Vec2::new(0.0, -7.0)],
                Stroke::new(2.0_f32, accent),
            );
            let drop_text_w = (box_rect.width() - 32.0).max(120.0);
            let title_galley = centered_wrapped_galley(
                &painter,
                if enabled {
                    "Solte para copiar ao Android"
                } else {
                    "Inicie uma sessão de controle"
                },
                FontId::proportional(19.0),
                TEXT,
                drop_text_w,
            );
            painter.galley(
                Pos2::new(
                    box_rect.center().x - title_galley.rect.center().x,
                    box_rect.center().y + 2.0 - title_galley.rect.min.y,
                ),
                title_galley,
                TEXT,
            );
            let sub_galley = centered_wrapped_galley(
                &painter,
                if enabled {
                    "Os arquivos serão enviados pela fila em Transferências"
                } else {
                    "Cópias pelo painel exigem autorização de controle"
                },
                FontId::proportional(12.5),
                MUTED,
                drop_text_w,
            );
            painter.galley(
                Pos2::new(
                    box_rect.center().x - sub_galley.rect.center().x,
                    box_rect.center().y + 32.0 - sub_galley.rect.min.y,
                ),
                sub_galley,
                MUTED,
            );
        }
        self.consent_dialog(ctx);
        self.design_gallery_dialog(ctx);
        self.mcp_status_dialog(ctx);
        self.ai_dialog(ctx);
        self.quick_search_dialog(ctx);
        screen
    }
}

impl eframe::App for VectraApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(call) = self.mcp_initial_call.take() {
            if call.cancelled.load(std::sync::atomic::Ordering::SeqCst) {
                let _ = call.reply.send(Err("Requisição MCP cancelada.".into()));
            } else {
                self.handle_mcp(call, ctx);
            }
        }
        self.poll_mcp(ctx);
        self.poll_ai(ctx);
        if self.mcp_reloading {
            return;
        }
        self.view.sync_fullscreen(ctx);
        self.poll(Some(frame), ctx);
        self.page_shortcuts(ctx);
        let modifiers = egui::Modifiers {
            ctrl: true,
            alt: true,
            ..Default::default()
        };
        if !self.any_modal_open() {
            if ctx.input_mut(|input| input.consume_key(modifiers, egui::Key::F9)) {
                self.toggle_compact(ctx);
            }
            if ctx.input_mut(|input| input.consume_key(modifiers, egui::Key::F10)) {
                self.view.pin(ctx);
            }
            if ctx.input_mut(|input| input.consume_key(modifiers, egui::Key::F11)) {
                self.view.set_fullscreen(ctx, !self.view.fullscreen);
            }
        }
        if std::mem::take(&mut self.pick_files) {
            if let Some(mirror) = &mut self.mirror {
                let _ = mirror.place(Rect::NOTHING, ctx.pixels_per_point(), false);
            }
            match crate::native::pick_files(frame) {
                Ok(Some(paths)) => {
                    let _ = self.upload(paths);
                }
                Ok(None) => {}
                Err(error) => self.report(error, true),
            }
        }
        let dropped = ctx.input_mut(|input| std::mem::take(&mut input.raw.dropped_files));
        if !dropped.is_empty() && !self.any_modal_open() {
            if dropped.iter().any(|file| file.path.is_none()) {
                self.report(
                    "Salve os arquivos virtuais no PC antes de enviá-los ao Android.",
                    true,
                );
            } else {
                let _ = self.upload(dropped.into_iter().filter_map(|file| file.path).collect());
            }
        }
        let dragging_files =
            !self.any_modal_open() && ctx.input(|input| !input.raw.hovered_files.is_empty());
        let screen = self.render_ui(ctx, dragging_files);
        let modal_open = self.any_modal_open();
        if let Some(mirror) = &mut self.mirror {
            let visible = self.page == Page::Mirror
                && !modal_open
                && screen.is_positive()
                && !dragging_files
                && !egui::Popup::is_any_open(ctx);
            let place = if visible {
                screen
            } else {
                Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0))
            };
            let result = (|| {
                if self.pin_applied != Some(self.view.pinned) {
                    mirror.set_on_top(self.view.pinned)?;
                    self.pin_applied = Some(self.view.pinned);
                }
                mirror.place(place, ctx.pixels_per_point(), visible)
            })();
            if let Err(error) = result {
                self.stop(ctx);
                self.report(error, true);
            }
        }
        // Eventos do worker, MCP, atalhos e animações acordam a UI. Em repouso,
        // agende apenas prazos realmente visíveis, sem um redraw periódico vazio.
        if let Some(delay) = self.repaint_delay(Instant::now()) {
            ctx.request_repaint_after(delay);
        }
    }
}

fn format_device_name(manufacturer: &str, model: &str) -> String {
    let mfg = manufacturer.trim();
    let mdl = model.trim();
    if mfg.is_empty() && mdl.is_empty() {
        "Aparelho Android".into()
    } else if mfg.is_empty() {
        mdl.to_owned()
    } else if mdl.is_empty() {
        mfg.to_owned()
    } else if mdl
        .to_ascii_lowercase()
        .starts_with(&mfg.to_ascii_lowercase())
    {
        mdl.to_owned()
    } else {
        format!("{mfg} {mdl}")
    }
}

fn apply_stop_notice(notice: &mut Option<(String, bool)>, reason: String) {
    // O ACK de cancelamento chega depois da falha da janela. Ele não pode apagar
    // a causa que fez a interface cancelar a sessão.
    if !notice.as_ref().is_some_and(|(_, error)| *error) {
        *notice = Some((reason, false));
    }
}

fn input_mode_picker(ui: &mut egui::Ui, mode: &mut InputMode) {
    egui::ComboBox::from_id_salt("input_mode")
        .selected_text(mode.label())
        .show_ui(ui, |ui| {
            for value in [InputMode::Hid, InputMode::Touch] {
                ui.selectable_value(mode, value, value.label());
            }
        });
}

fn session_timer_picker(ui: &mut egui::Ui, options: &mut SessionOptions) {
    let label = options.session_limit.map_or_else(
        || "Sem temporizador".into(),
        |limit| format!("{} minutos", limit.as_secs() / 60),
    );
    egui::ComboBox::from_label("Encerrar automaticamente esta sessão")
        .selected_text(label)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut options.session_limit, None, "Sem temporizador");
            for minutes in [2u64, 5, 10, 15, 30, 60, 120] {
                ui.selectable_value(
                    &mut options.session_limit,
                    Some(Duration::from_secs(minutes * 60)),
                    format!("{minutes} minutos"),
                );
            }
        });
    ui.label(RichText::new("O prazo começa ao iniciar o scrcpy. Encerra apenas a sessão local; ações já enviadas podem terminar e a confiança ADB permanece. Operações em andamento podem atrasar o encerramento alguns segundos.").size(11.0).color(MUTED));
}

fn pc_only_shortcut(ui: &mut egui::Ui, options: &mut SessionOptions) {
    if options.read_only {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if pill_choice(
            ui,
            "Poupar bateria · só no PC",
            options.pc_only_prepared(),
            CYAN,
        )
        .clicked()
        {
            options.prepare_pc_only();
            ui.ctx().request_repaint();
        }
        if (options.screen_off || options.no_power_on || options.stay_awake)
            && ui.button("Restaurar energia padrão").clicked()
        {
            options.screen_off = false;
            options.no_power_on = false;
            options.stay_awake = false;
        }
    });
    ui.label(RichText::new("Usa Mínimo e H.264, desativa o áudio e pede para apagar a tela física. Não pede para acordar o Android nem o mantém acordado.").size(12.0).color(MUTED));
}

fn power_options(ui: &mut egui::Ui, options: &mut SessionOptions) {
    if options.read_only {
        ui.label(RichText::new("Somente visualizar bloqueia controles de energia e sincronização da área de transferência. O app não solicita que o aparelho acorde.").size(12.0).color(MUTED));
        return;
    }
    ui.checkbox(
        &mut options.stay_awake,
        "Manter Android acordado enquanto estiver carregando",
    );
    ui.checkbox(
        &mut options.screen_off,
        "Apagar tela física ao iniciar o espelhamento",
    );
    ui.checkbox(
        &mut options.no_power_on,
        "Não solicitar que o Android acorde ao conectar",
    );
    if options.stay_awake {
        ui.label(RichText::new("Durante a carga, o scrcpy altera temporariamente uma preferência e tenta restaurá-la ao sair.").size(12.0).color(AMBER));
    }
    if options.screen_off || options.no_power_on {
        ui.label(RichText::new("O Android pode bloquear, acender a tela ou interromper o vídeo. Se já estiver em repouso, talvez seja preciso acordá-lo manualmente. A opção não desbloqueia o celular.").size(12.0).color(AMBER));
    }
}

fn video_summary(ui: &mut egui::Ui, options: &SessionOptions) {
    let duration = options.session_limit.unwrap_or(Duration::from_secs(60));
    let estimate = format!("{:.1}", options.video_budget_mb(duration)).replace('.', ",");
    let period = if options.session_limit.is_some() {
        format!("em {} min", duration.as_secs() / 60)
    } else {
        "por minuto".to_owned()
    };
    ui.label(
        RichText::new(format!(
            "Vídeo solicitado · {} · até {} px · {} FPS · {} Mb/s · {}",
            options.codec.label(),
            options.quality.settings().0,
            options.frame_rate.fps(),
            options.target_mbps(),
            options.video_buffer.label()
        ))
        .size(12.0)
        .color(CYAN),
    );
    ui.label(RichText::new(format!(
        "Cerca de {estimate} MB de vídeo {period} na taxa escolhida. O tráfego real varia e pode incluir áudio e outros dados."
    )).size(11.5).color(MUTED));
}

fn session_footer_label(active: Option<&Active>, input_focused: bool) -> &'static str {
    match active {
        None => "Nenhum celular sob controle",
        Some(active) if active.read_only => "Sessão autorizada · somente visualizar",
        Some(_) if input_focused => "Teclado direcionado ao Android",
        Some(_) => "Sessão autorizada · teclado no PC",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_tools_wait_for_discovery_and_an_explicit_click() {
        let ctx = egui::Context::default();
        let fixture = crate::test_support::Fixture::new();
        // O worker já tem as ferramentas simuladas e recusa uma instalação tardia.
        let bridge = Bridge::with_tools(fixture.tools());
        let mut app = VectraApp::create(&ctx, bridge, Tools::default());
        let draw = |app: &mut VectraApp, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(302.0, 780.0))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.connection_panel(ui, false));
                },
            )
            .shapes
            .into_iter()
            .filter_map(|s| {
                if let egui::epaint::Shape::Text(t) = s.shape {
                    Some((
                        t.galley.text().to_owned(),
                        t.galley.rect.translate(t.pos.to_vec2()),
                    ))
                } else {
                    None
                }
            })
            .collect::<std::collections::HashMap<_, _>>()
        };
        let pending = draw(&mut app, vec![]);
        assert!(pending.contains_key("Verificando ADB e scrcpy…"));
        assert!(!pending.contains_key("FERRAMENTAS AUSENTES"));
        app.tool_setup = ToolSetup::Idle;
        let idle = draw(&mut app, vec![]);
        let button = idle["Instalar / Baixar\nautomaticamente"];
        let settings = idle["Abrir\nconfiguração"];
        assert!(button.right() < settings.left() && settings.right() <= 302.0);
        assert!((button.center().y - settings.center().y).abs() < 2.0);
        assert!(matches!(app.tool_setup, ToolSetup::Idle));
        let pos = button.center();
        let click = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        draw(&mut app, vec![egui::Event::PointerMoved(pos), click(true)]);
        draw(&mut app, vec![click(false)]);
        assert!(matches!(app.tool_setup, ToolSetup::Installing));
        assert!(!app.can_reload());
        assert!(!draw(&mut app, vec![]).contains_key("Instalar / Baixar\nautomaticamente"));
        assert!(app.active.is_none() && !app.consent);
    }

    #[test]
    fn pages_render_without_a_device_and_teardown_clears_pending_ui_actions() {
        let fixture = crate::test_support::Fixture::new();
        let ctx = egui::Context::default();
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(fixture.tools()), fixture.tools());
        for page in [
            Page::Connections,
            Page::Commands,
            Page::Broken,
            Page::Privacy,
            Page::Settings,
            Page::Files,
            Page::Device,
        ] {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1080.0, 740.0))),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| match page {
                        Page::Connections => app.network_page(ui),
                        Page::Commands => app.command_page(ui),
                        Page::Broken => app.broken_page(ui),
                        Page::Privacy => app.privacy_page(ui),
                        Page::Settings => app.settings_page(ui),
                        Page::Files => app.files_page(ui),
                        Page::Device => app.device_page(ui),
                        Page::Mirror => unreachable!(),
                    });
                },
            );
            assert!(!output.shapes.is_empty());
        }
        app.view.compact = true;
        app.page = Page::Files;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(280.0, 620.0))),
                ..Default::default()
            },
            |ctx| {
                app.compact_page(ctx);
            },
        );
        assert!(!output.shapes.is_empty());
        app.pick_files = true;
        app.query_busy = true;
        app.app_filter = "com.exemplo.privado".into();
        app.view.fullscreen = true;
        app.pin_applied = Some(true);
        app.reset_session_ui(&ctx);
        assert!(
            !app.pick_files && !app.query_busy && !app.view.fullscreen && app.pin_applied.is_none()
        );
        assert!(app.app_filter.is_empty());
        assert!(!fixture.dir.join("launch.log").exists());
        assert!(!fixture.dir.join("push.log").exists());
    }

    #[test]
    fn phone_fits_available_area_in_both_orientations_and_small_windows() {
        for workspace in [Vec2::new(600.0, 700.0), Vec2::new(150.0, 200.0)] {
            for aspect in [496.0 / 1080.0, 1080.0 / 496.0, 1.0] {
                let size = fit_video(workspace, aspect);
                assert!(size.x <= workspace.x - 68.0 + 0.01);
                assert!(size.y <= workspace.y - 100.0 + 0.01);
                assert!((size.x / size.y - aspect).abs() < 0.001);
            }
        }
    }

    #[test]
    fn stop_acknowledgement_preserves_the_original_display_failure() {
        let mut notice = Some(("A janela de espelhamento foi encerrada.".into(), true));
        apply_stop_notice(&mut notice, "Sessão encerrada no VectraSCG.".into());
        assert_eq!(
            notice,
            Some(("A janela de espelhamento foi encerrada.".into(), true))
        );
    }

    #[test]
    fn normal_stop_reports_local_shutdown_without_claiming_android_revocation() {
        let mut notice = Some(("Sessão autorizada".into(), false));
        apply_stop_notice(
            &mut notice,
            "Sessão encerrada no VectraSCG. A autorização do Android não foi alterada.".into(),
        );
        assert!(matches!(notice, Some((message, false)) if message.contains("não foi alterada")));
    }

    #[test]
    fn footer_never_claims_keyboard_control_during_read_only_session() {
        let device = Device {
            serial: "ABC123".into(),
            model: "Pixel".into(),
            product: String::new(),
            state: crate::bridge::DeviceState::Ready,
            transport: crate::bridge::Transport::Usb,
        };
        let active_ro = Active {
            deadline: None,
            device: device.clone(),
            read_only: true,
            since: Instant::now(),
            input_mode: InputMode::Hid,
        };
        assert_eq!(
            session_footer_label(Some(&active_ro), true),
            "Sessão autorizada · somente visualizar"
        );
        let active_rw = Active {
            deadline: None,
            device,
            read_only: false,
            since: Instant::now(),
            input_mode: InputMode::Hid,
        };
        assert_eq!(
            session_footer_label(Some(&active_rw), true),
            "Teclado direcionado ao Android"
        );
        assert_eq!(
            session_footer_label(Some(&active_rw), false),
            "Sessão autorizada · teclado no PC"
        );
        assert_eq!(
            session_footer_label(None, true),
            "Nenhum celular sob controle"
        );
    }

    #[test]
    fn formats_overview_device_name_without_duplicate_manufacturer() {
        assert_eq!(
            format_device_name("Xiaomi", "Xiaomi 23124RA7EO"),
            "Xiaomi 23124RA7EO"
        );
        assert_eq!(
            format_device_name("Samsung", "SM-S928B"),
            "Samsung SM-S928B"
        );
        assert_eq!(format_device_name("", ""), "Aparelho Android");
    }

    #[test]
    fn emblem_halos_are_concentric_in_full_and_compact_sizes() {
        for radius in [18.0_f32, 20.0, 23.0, 27.0] {
            let ctx = egui::Context::default();
            let center = Pos2::new(167.0, 183.5);
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                paint_vectra_stage_emblem(&ctx.debug_painter(), center, radius, MINT);
            });
            let circles: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| {
                    if let egui::Shape::Circle(circle) = &shape.shape {
                        (circle.radius > radius * 0.3).then_some(circle)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(circles.len(), 6, "Dois halos, círculos internos e contorno");
            for circle in circles {
                assert_eq!(circle.center, center, "Halo deslocado do símbolo");
            }
        }
    }

    #[test]
    fn mirror_and_compact_idle_states_render_in_all_orientations_and_sizes() {
        let fixture = crate::test_support::Fixture::new();
        let ctx = egui::Context::default();
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(fixture.tools()), fixture.tools());
        app.devices.push(Device {
            serial: "192.168.1.50:5555".into(),
            model: "Aparelho com nome muito extenso para testar truncamento".into(),
            product: String::new(),
            state: DeviceState::Ready,
            transport: Transport::Network(NetworkKind::Wifi),
        });
        app.selected = Some("192.168.1.50:5555".into());
        for landscape in [false, true] {
            app.landscape = landscape;
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1080.0, 740.0))),
                    ..Default::default()
                },
                |ctx| {
                    app.sidebar(ctx);
                    app.header(ctx);
                    app.footer(ctx);
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let screen = app.mirror_page(ui);
                        assert!(screen.is_positive());
                    });
                },
            );
            assert!(!output.shapes.is_empty());
        }
        app.view.compact = true;
        app.page = Page::Mirror;
        for (size, landscape) in [
            (Vec2::new(360.0, 780.0), false),
            (Vec2::new(280.0, 620.0), false),
            (Vec2::new(240.0, 300.0), true),
        ] {
            app.landscape = landscape;
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ctx| {
                    let screen = app.compact_page(ctx);
                    assert!(screen.is_positive());
                },
            );
            assert!(!output.shapes.is_empty());
        }
    }

    #[test]
    fn active_phone_design_matches_selected_device_and_respects_manual_override() {
        let fixture = crate::test_support::Fixture::new();
        let ctx = egui::Context::default();
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(fixture.tools()), fixture.tools());

        let (initial, auto) = app.active_phone_design();
        assert_eq!(initial.id, phones::GENERIC_ID);
        assert!(auto);

        app.devices.push(Device {
            serial: "USB-S24U".into(),
            model: "SM S928B".into(),
            product: "e3qxxx e3q".into(),
            state: DeviceState::Ready,
            transport: Transport::Usb,
        });
        app.devices.push(Device {
            serial: "WIFI-PIX".into(),
            model: "192.168.1.40:5555".into(),
            product: "shiba".into(),
            state: DeviceState::Ready,
            transport: Transport::Network(NetworkKind::Wifi),
        });
        app.selected = Some("USB-S24U".into());
        let (matched_sam, auto) = app.active_phone_design();
        assert_eq!(matched_sam.id, "galaxy-s24-ultra");
        assert!(auto);

        app.selected = Some("WIFI-PIX".into());
        let (matched_pix, auto) = app.active_phone_design();
        assert_eq!(matched_pix.id, "pixel-8");
        assert!(auto);

        app.design_override = Some("nothing-phone-2");
        let (manual, auto) = app.active_phone_design();
        assert_eq!(manual.id, "nothing-phone-2");
        assert!(!auto);

        app.design_override = None;
        assert_eq!(app.active_phone_design().0.id, "pixel-8");
    }

    #[test]
    fn phone_designs_and_gallery_modal_render_across_hardware_profiles() {
        let fixture = crate::test_support::Fixture::new();
        let ctx = egui::Context::default();
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(fixture.tools()), fixture.tools());

        let sample_ids = [
            "galaxy-s24-ultra",
            "galaxy-a55",
            "galaxy-z-fold6",
            "galaxy-z-flip6",
            "xiaomi-14-ultra",
            "pixel-9-pro",
            "oneplus-12",
            "rog-phone-8",
            "nothing-phone-2a",
            "xperia-1-vi",
            "cat-rugged",
        ];
        for id in sample_ids {
            app.design_override = Some(id);
            for landscape in [false, true] {
                app.landscape = landscape;
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            Vec2::new(1080.0, 740.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let screen = app.mirror_page(ui);
                            assert!(screen.is_positive(), "Falha ao renderizar {id}");
                        });
                    },
                );
                assert!(!output.shapes.is_empty());
            }
        }

        app.show_designs = true;
        app.design_brand = Some(Brand::Xiaomi);
        app.design_filter = "Ultra".into();
        let gallery = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1080.0, 740.0))),
                ..Default::default()
            },
            |ctx| {
                app.design_gallery_dialog(ctx);
            },
        );
        assert!(!gallery.shapes.is_empty());
    }

    #[test]
    fn vector_layout_and_device_overview_render_cleanly() {
        let fixture = crate::test_support::Fixture::new();
        let ctx = egui::Context::default();
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(fixture.tools()), fixture.tools());

        app.devices.push(Device {
            serial: "PIXEL-8-TEST".into(),
            model: "Pixel 8".into(),
            product: "shiba".into(),
            state: DeviceState::Ready,
            transport: Transport::Usb,
        });
        app.selected = Some("PIXEL-8-TEST".into());
        app.overview = Some((
            Overview {
                manufacturer: "Google".into(),
                model: "Pixel 8".into(),
                display_size: Some([1080, 2400]),
                android: "15".into(),
                api: "35".into(),
                battery: Some(84.0),
                temperature: Some(31.5),
                charging: Some(true),
                ram: Some((4_000_000_000, 8_000_000_000)),
                storage: Some((60_000_000_000, 128_000_000_000)),
                warnings: vec!["Teste de aviso de consulta".into()],
            },
            Instant::now(),
        ));

        for error in [false, true] {
            app.notice = Some(("Aviso vetorial de teste".into(), error));
            let shell = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1080.0, 740.0))),
                    ..Default::default()
                },
                |ctx| {
                    app.sidebar(ctx);
                    app.header(ctx);
                    app.footer(ctx);
                    egui::CentralPanel::default().show(ctx, |ui| {
                        app.notice_banner(ui);
                        let screen = app.mirror_page(ui);
                        assert!(screen.is_positive());
                    });
                },
            );
            assert!(!shell.shapes.is_empty());
        }

        let short_window = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(620.0, 320.0))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let screen = app.mirror_page(ui);
                    assert!(screen.width() > 0.0 && screen.height() > 0.0);
                    app.connection_panel(ui, true);
                });
            },
        );
        assert!(!short_window.shapes.is_empty());

        let overview_out = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1080.0, 740.0))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.device_page(ui);
                });
            },
        );
        assert!(!overview_out.shapes.is_empty());

        let files_out = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1080.0, 740.0))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.files_page(ui);
                });
            },
        );
        assert!(!files_out.shapes.is_empty());
    }

    #[test]
    fn all_pages_and_modals_render_without_overlap_or_horizontal_overflow() {
        fn collect_texts(
            shape: &egui::epaint::Shape,
            clip: Rect,
            layer: u8,
            out: &mut Vec<(String, Rect, Rect, u8)>,
        ) {
            match shape {
                egui::epaint::Shape::Text(ts) => {
                    let r = ts.galley.rect.translate(ts.pos.to_vec2());
                    out.push((ts.galley.text().to_owned(), r, clip, layer));
                }
                egui::epaint::Shape::Vec(v) => {
                    for s in v {
                        collect_texts(s, clip, layer, out);
                    }
                }
                _ => {}
            }
        }

        let fixture = crate::test_support::Fixture::new();
        let ctx = egui::Context::default();
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(fixture.tools()), fixture.tools());

        // 1. Garante ausência de glifos ausentes (U+FFFD) em caracteres PT-BR e símbolos da UI.
        let mut unknown_uv = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            unknown_uv = ctx.fonts_mut(|f| {
                let g = f.layout_no_wrap(
                    "\u{FFFD}".into(),
                    FontId::proportional(14.0),
                    Color32::WHITE,
                );
                g.rows
                    .first()
                    .and_then(|r| r.glyphs.first())
                    .map(|gl| gl.uv_rect)
            });
            let probes = [
                '°', '·', '×', '“', '”', '…', '−', 'ã', 'á', 'à', 'â', 'é', 'ê', 'í', 'ó', 'ô',
                'õ', 'ú', 'ç', 'Á', 'Ã', 'Ç', 'É', 'Í', 'Ó', 'Õ',
            ];
            for ch in probes {
                let g_uv = ctx.fonts_mut(|f| {
                    let g = f.layout_no_wrap(
                        ch.to_string(),
                        FontId::proportional(14.0),
                        Color32::WHITE,
                    );
                    (
                        g.rows
                            .first()
                            .and_then(|r| r.glyphs.first())
                            .map(|gl| gl.uv_rect),
                        g.size(),
                    )
                });
                assert!(
                    g_uv.0 != unknown_uv && g_uv.1.x > 0.1,
                    "glifo ausente para U+{:04X} ({ch})",
                    ch as u32
                );
            }
        });

        let mut failures = Vec::new();
        let mut audit = |name: &str, size: Vec2, is_modal_or_compact: bool, app: &mut VectraApp| {
            let mut last = None;
            for _ in 0..3 {
                last = Some(ctx.run(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ctx| {
                        let _ = app.render_ui(ctx, false);
                    },
                ));
            }
            let out = last.unwrap();
            let mut texts = Vec::new();
            let mut layer = 0u8;
            for cs in &out.shapes {
                // O egui::Modal insere um retângulo translúcido em tela cheia antes do diálogo.
                if let egui::epaint::Shape::Rect(rs) = &cs.shape
                    && rs.fill.a() > 0
                    && rs.fill != BG
                    && rs.rect.width() >= size.x - 2.0
                    && rs.rect.height() >= size.y - 2.0
                {
                    layer = layer.saturating_add(1);
                }
                collect_texts(&cs.shape, cs.clip_rect, layer, &mut texts);
            }
            // Confere se algum caractere efetivamente renderizado na UI usa glifo de substituição.
            ctx.fonts_mut(|f| {
                for (txt, _, _, _) in &texts {
                    for ch in txt
                        .chars()
                        .filter(|c| !c.is_control() && !c.is_whitespace())
                    {
                        let g = f.layout_no_wrap(
                            ch.to_string(),
                            FontId::proportional(14.0),
                            Color32::WHITE,
                        );
                        let uv = g
                            .rows
                            .first()
                            .and_then(|r| r.glyphs.first())
                            .map(|gl| gl.uv_rect);
                        if uv == unknown_uv || g.size().x <= 0.1 {
                            failures.push(format!(
                                "[{name} {}x{}] MISSING_GLYPH U+{:04X} ({ch:?}) em {:?}",
                                size.x, size.y, ch as u32, txt
                            ));
                        }
                    }
                }
            });

            let screen = Rect::from_min_size(Pos2::ZERO, size);
            let modal_overlay = layer > 0;
            if name.contains("Modal") {
                assert!(
                    modal_overlay && texts.iter().any(|(_, _, _, l)| *l == layer),
                    "[{name} {}x{}] modal não renderizado ou camada não detectada (layer={layer})",
                    size.x,
                    size.y
                );
            }
            for (txt, rect, clip, txt_layer) in &texts {
                // Com modal aberto, ignora a camada de fundo para validar apenas o modal ativo.
                if modal_overlay && *txt_layer < layer {
                    continue;
                }
                let horizontal_bad = rect.min.x < clip.min.x - 1.5
                    || rect.max.x > clip.max.x + 1.5
                    || rect.min.x < screen.min.x - 1.0
                    || rect.max.x > screen.max.x + 1.0;
                // Chrome fixo (header, footer, barra do palco), palco espelhado e modo compacto nunca devem cortar verticalmente.
                // A coluna direita (right_scroll) rola verticalmente apenas quando há banner de aviso ou alertas extras.
                let is_chrome =
                    !is_modal_or_compact && (clip.max.y <= 90.0 || clip.min.y >= size.y - 50.0);
                let in_mirror_stage = name.starts_with("Mirror") && rect.max.x < size.x - 332.0;
                let mirror_no_scroll = name.ends_with("NoNotice");
                let vertical_bad = if is_chrome || in_mirror_stage || mirror_no_scroll {
                    rect.min.y < screen.min.y - 1.0
                        || rect.max.y > screen.max.y + 1.0
                        || rect.min.y < clip.min.y - 1.5
                        || rect.max.y > clip.max.y + 1.5
                } else if is_modal_or_compact {
                    rect.min.y < screen.min.y - 1.0 || rect.max.y > screen.max.y + 1.0
                } else {
                    false
                };
                if horizontal_bad || vertical_bad {
                    failures.push(format!(
                        "[{name} {}x{}] CLIP_OR_OUTSIDE(h={horizontal_bad},v={vertical_bad}): {:?} rect={:?} clip={:?}",
                        size.x, size.y, txt, rect, clip
                    ));
                }
            }
            for i in 0..texts.len() {
                for j in (i + 1)..texts.len() {
                    let (t1, r1, c1, l1) = &texts[i];
                    let (t2, r2, c2, l2) = &texts[j];
                    if modal_overlay && (*l1 < layer || *l2 < layer) {
                        continue;
                    }
                    if l1 == l2
                        && r1.intersects(*r2)
                        && c1.intersects(*c2)
                        && r1.intersect(*r2).area() > 4.0
                    {
                        failures.push(format!(
                            "[{name} {}x{}] TEXT_OVERLAP: {:?} {:?} vs {:?} {:?}",
                            size.x, size.y, t1, r1, t2, r2
                        ));
                    }
                }
            }
        };

        app.tools = Tools::default();
        app.tool_setup = ToolSetup::Failed(
            "Falha no download. Confira a conexão com o GitHub e tente novamente.".into(),
        );
        for page in [Page::Mirror, Page::Settings] {
            app.page = page;
            audit("missing_tools", Vec2::new(1080.0, 720.0), false, &mut app);
        }
        app.tools = fixture.tools();
        app.tool_setup = ToolSetup::Idle;
        app.page = Page::Mirror;
        app.devices.push(Device {
            serial: "USB-S24U-LONG-SERIAL-0001".into(),
            model: "Samsung Galaxy S24 Ultra".into(),
            product: "e3qxxx".into(),
            state: DeviceState::Ready,
            transport: Transport::Usb,
        });
        app.selected = Some("USB-S24U-LONG-SERIAL-0001".into());
        app.active = Some(Active {
            deadline: None,
            device: app.devices[0].clone(),
            read_only: false,
            since: Instant::now(),
            input_mode: InputMode::Hid,
        });
        app.mirror = None;
        app.notice = Some((
            "Aviso de teste com mensagem suficientemente longa para verificar quebra de linha em telas estreitas sem estourar o cartao.".into(),
            false,
        ));
        app.overview = Some((
            Overview {
                manufacturer: "Samsung".into(),
                model: "Galaxy S24 Ultra".into(),
                display_size: Some([1080, 2340]),
                android: "15".into(),
                api: "35".into(),
                battery: Some(85.0),
                temperature: Some(32.0),
                charging: Some(true),
                ram: Some((5_200_000_000, 12_000_000_000)),
                storage: Some((120_000_000_000, 256_000_000_000)),
                warnings: vec![],
            },
            Instant::now(),
        ));
        app.options.show_fps = true;
        app.frames.push(crate::video::FrameSample {
            fps: 58,
            skipped: 2,
            at: Instant::now(),
        });
        app.launchers.replace(vec![
            crate::device::Launcher::parse("com.whatsapp/com.whatsapp.HomeActivity").unwrap(),
            crate::device::Launcher::parse("com.android.settings/.Settings").unwrap(),
        ]);

        for size in [
            Vec2::new(980.0, 660.0),
            Vec2::new(1080.0, 740.0),
            Vec2::new(1280.0, 720.0),
            Vec2::new(1320.0, 880.0),
            Vec2::new(1920.0, 1080.0),
        ] {
            app.view.compact = false;
            app.page = Page::Mirror;
            app.show_designs = false;
            app.show_mcp = false;
            app.consent = false;
            app.landscape = false;
            audit("MirrorPortrait", size, false, &mut app);
            app.shortcuts = precision::Shortcuts::Keys;
            audit("MirrorKeys", size, false, &mut app);
            app.active.as_mut().unwrap().input_mode = InputMode::Touch;
            app.video_size = Some(VideoSize {
                width: 224,
                height: 480,
            });
            app.shortcuts = precision::Shortcuts::Gesture;
            audit("MirrorGestures", size, false, &mut app);
            app.shortcuts = precision::Shortcuts::System;
            app.active.as_mut().unwrap().input_mode = InputMode::Hid;
            app.video_size = None;
            app.landscape = true;
            audit("MirrorLandscape", size, false, &mut app);
            app.landscape = false;
            app.design_override = Some("galaxy-z-fold6");
            app.show_designs = true;
            audit("ChassiModal", size, true, &mut app);
            app.show_designs = false;
            app.design_override = None;
            app.show_mcp = true;
            audit("McpModal", size, true, &mut app);
            app.show_mcp = false;
            app.consent_device = Some(app.devices[0].clone());
            app.consent = true;
            audit("ConsentModal", size, true, &mut app);
            app.consent = false;
            for (label, page) in [
                ("Device", Page::Device),
                ("Files", Page::Files),
                ("Connections", Page::Connections),
                ("Commands", Page::Commands),
                ("Settings", Page::Settings),
                ("Broken", Page::Broken),
                ("Privacy", Page::Privacy),
            ] {
                app.page = page;
                if page == Page::Connections {
                    app.network_kind = NetworkKind::Wifi;
                    audit("ConnectionsWifi", size, false, &mut app);
                    app.network_kind = NetworkKind::BluetoothPan;
                    audit("ConnectionsPan", size, false, &mut app);
                } else if page == Page::Commands {
                    audit(label, size, false, &mut app);
                    app.gestures_open = true;
                    audit("Precision", size, false, &mut app);
                    app.gestures_open = false;
                } else {
                    audit(label, size, false, &mut app);
                }
            }
        }
        app.page = Page::Mirror;
        app.notice = None;
        app.view.compact = true;
        audit("Compact280", Vec2::new(280.0, 620.0), true, &mut app);
        audit("Compact240", Vec2::new(240.0, 480.0), true, &mut app);

        app.view.compact = false;
        app.active = None;
        app.devices.clear();
        app.selected = None;
        app.notice = None;
        app.page = Page::Mirror;
        audit(
            "MirrorEmptyNoNotice",
            Vec2::new(1080.0, 740.0),
            false,
            &mut app,
        );

        assert!(
            failures.is_empty(),
            "Foram encontrados {} problemas de layout:\n{}",
            failures.len(),
            failures
                .iter()
                .take(35)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    #[test]
    fn paired_cards_and_pages_do_not_grow_across_frames() {
        let fixture = crate::test_support::Fixture::new();
        let ctx = egui::Context::default();
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(fixture.tools()), fixture.tools());
        let size = Vec2::new(1360.0, 860.0);

        let measure_bottom = |ctx: &egui::Context, app: &mut VectraApp| -> f32 {
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ctx| {
                    let _ = app.render_ui(ctx, false);
                },
            );
            let mut max_y = 0.0_f32;
            for cs in &out.shapes {
                if cs.clip_rect.max.y < size.y - 40.0 && cs.clip_rect.min.y > 70.0 {
                    max_y = max_y.max(cs.shape.visual_bounding_rect().max.y);
                }
            }
            max_y
        };

        for (label, page) in [
            ("Device", Page::Device),
            ("Files", Page::Files),
            ("Connections", Page::Connections),
            ("Commands", Page::Commands),
            ("Settings", Page::Settings),
            ("Broken", Page::Broken),
            ("Privacy", Page::Privacy),
        ] {
            app.page = page;
            let frame1 = measure_bottom(&ctx, &mut app);
            let frame2 = measure_bottom(&ctx, &mut app);
            let mut frame25 = frame2;
            for _ in 0..23 {
                frame25 = measure_bottom(&ctx, &mut app);
            }
            assert!(
                (frame2 - frame1).abs() < 24.0,
                "Página {label} saltou inesperadamente ao igualar cartões pareados (frame 1: {frame1}, frame 2: {frame2})"
            );
            assert!(
                (frame25 - frame2).abs() < 0.05,
                "Página {label} derivou verticalmente entre o frame 2 ({frame2}) e o frame 25 ({frame25})"
            );
        }
    }

    #[test]
    fn modal_state_blocks_drop_and_view_hotkeys_and_navigate_resets_tcp_consent() {
        let ctx = egui::Context::default();
        let tools = Tools {
            adb: None,
            scrcpy: None,
        };
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
        assert!(!app.any_modal_open());

        app.tcp_consent = true;
        app.navigate_to(Page::Connections);
        assert!(!app.tcp_consent);

        app.show_designs = true;
        assert!(app.any_modal_open());
        let esc_input = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = ctx.run(esc_input, |ctx| app.design_gallery_dialog(ctx));
        assert!(!app.show_designs);
        assert!(!app.any_modal_open());

        app.show_mcp = true;
        assert!(app.any_modal_open());
    }
}
