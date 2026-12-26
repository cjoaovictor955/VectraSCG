//! Teste interativo optativo, compilado somente na suíte de testes.
use crate::{
    bridge::{Bridge, DeviceState, Event, SessionOptions},
    commands::DeviceCommand,
    native::{EscapeHotkey, MirrorWindow},
};
use eframe::egui;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[test]
#[ignore = "Requer Android explicitamente autorizado e operador; abre uma sessão UHID para conferir foco e Ctrl+Alt+F8"]
fn interactive_authorized_focus_and_escape() {
    use winit::platform::windows::EventLoopBuilderExtWindows;
    let serial = std::env::var("VECTRA_HARDWARE_SERIAL")
        .expect("Selecione o Android autorizado para o teste interativo");
    #[derive(Default)]
    struct Outcome {
        focused: bool,
        escaped: bool,
        finished: bool,
        error: Option<String>,
    }
    struct Probe {
        bridge: Bridge,
        serial: String,
        requested: bool,
        pending: Option<(u32, String)>,
        mirror: Option<MirrorWindow>,
        escape: Option<EscapeHotkey>,
        outcome: Arc<Mutex<Outcome>>,
        start: Instant,
    }
    impl eframe::App for Probe {
        fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            ctx.request_repaint_after(Duration::from_millis(30));
            while let Ok(event) = self.bridge.events.try_recv() {
                match event {
                    Event::Devices(devices, _) if !self.requested => {
                        if let Some(device) = devices
                            .into_iter()
                            .find(|d| d.serial == self.serial && d.state == DeviceState::Ready)
                        {
                            self.requested = true;
                            if let Err(error) =
                                self.bridge.connect(device, SessionOptions::default())
                            {
                                self.outcome.lock().unwrap().error = Some(error);
                            }
                        }
                    }
                    Event::Started { pid, title, .. } => self.pending = Some((pid, title)),
                    Event::SessionError { reason, .. }
                    | Event::CommandError {
                        message: reason, ..
                    } => self.outcome.lock().unwrap().error = Some(reason),
                    _ => {}
                }
            }
            if let Some((pid, title)) = &self.pending {
                match MirrorWindow::attach(*pid, title, frame) {
                    Ok(Some(mirror)) => {
                        self.mirror = Some(mirror);
                        self.pending = None;
                        self.escape = Some(EscapeHotkey::new(ctx.clone()));
                    }
                    Ok(None) => {}
                    Err(error) => self.outcome.lock().unwrap().error = Some(error),
                }
            }
            if self
                .escape
                .as_ref()
                .is_some_and(EscapeHotkey::take_requested)
                && let Some(mirror) = &mut self.mirror
            {
                match mirror.release_input() {
                    Ok(()) => self.outcome.lock().unwrap().escaped = true,
                    Err(error) => self.outcome.lock().unwrap().error = Some(error),
                }
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("Teste autorizado de mouse e teclado");
                ui.label("Sem gravação. Digite apenas conteúdo descartável em um campo de teste do Android.");
                ui.scope_builder(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(egui::pos2(380.0, 115.0), egui::vec2(650.0, 500.0))), |ui| {
                    if let Some(mirror) = &mut self.mirror {
                        let focused = mirror.input_focused();
                        if focused { self.outcome.lock().unwrap().focused = true; }
                        ui.label(if focused { "FOCO: ANDROID" } else { "FOCO: PC" });
                        ui.label("Sair da captura: pressione e solte Alt, ou Ctrl+Alt+F8.");
                        ui.label(format!("Atalho de emergência disponível: {}", self.escape.as_ref().is_some_and(EscapeHotkey::available)));
                        if ui.button("Usar teclado do PC").clicked() && let Err(error) = mirror.focus_input() { self.outcome.lock().unwrap().error = Some(error); }
                        if ui.button("Liberar mouse e teclado").clicked() && let Err(error) = mirror.release_input() { self.outcome.lock().unwrap().error = Some(error); }
                    }
                    if ui.button("Layout / teclado na tela").clicked() && let Err(error) = self.bridge.input(DeviceCommand::KeyboardSettings) { self.outcome.lock().unwrap().error = Some(error); }
                    if ui.button("Concluir teste").clicked() {
                        self.outcome.lock().unwrap().finished = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
            if let Some(mirror) = &mut self.mirror
                && let Err(error) = mirror.place(
                    egui::Rect::from_min_size(egui::pos2(30.0, 105.0), egui::vec2(300.0, 665.0)),
                    ctx.pixels_per_point(),
                    true,
                )
            {
                self.outcome.lock().unwrap().error = Some(error);
            }
            if self.start.elapsed() > Duration::from_secs(180)
                || self.outcome.lock().unwrap().error.is_some()
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
    let outcome = Arc::new(Mutex::new(Outcome::default()));
    let captured = outcome.clone();
    eframe::run_native(
        "VectraSCG · Teste de entrada autorizado",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_position([100.0, 60.0])
                .with_inner_size([1080.0, 800.0]),
            renderer: eframe::Renderer::Glow,
            event_loop_builder: Some(Box::new(|builder| {
                builder.with_any_thread(true);
            })),
            ..Default::default()
        },
        Box::new(move |cc| {
            Ok(Box::new(Probe {
                bridge: Bridge::with_context(cc.egui_ctx.clone()),
                serial,
                requested: false,
                pending: None,
                mirror: None,
                escape: None,
                outcome: captured,
                start: Instant::now(),
            }))
        }),
    )
    .unwrap();
    let result = outcome.lock().unwrap();
    assert!(result.error.is_none(), "{:?}", result.error);
    assert!(
        result.focused && result.escaped && result.finished,
        "Conclua o teste após conferir foco e Ctrl+Alt+F8."
    );
}
