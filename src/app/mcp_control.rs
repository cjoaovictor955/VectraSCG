use super::*;
use crate::{
    automation,
    mcp::{self, Call, Operation, PreviewOptions, PreviewPage},
};
use serde_json::json;
use std::sync::atomic::Ordering;

impl VectraApp {
    pub(super) fn poll_mcp(&mut self, ctx: &egui::Context) {
        if let Some(result) = self.mcp_setup_probe.as_ref().map(|rx| rx.try_recv())
            && !matches!(result, Err(std::sync::mpsc::TryRecvError::Empty))
        {
            self.mcp_setup_probe = None;
            self.mcp_setup_info = Some(result.unwrap_or_else(|_| {
                Err("A verificação do pacote MCP encerrou sem resposta. Tente novamente.".into())
            }));
        }
        if let Some(result) = self.mcp_setup.as_ref().map(|rx| rx.try_recv())
            && !matches!(result, Err(std::sync::mpsc::TryRecvError::Empty))
        {
            self.mcp_setup = None;
            self.mcp_setup_report = Some(match result {
                Ok(value) => value.unwrap_or_else(|error| error),
                Err(_) => "Worker de configuração encerrou sem resposta; tente novamente.".into(),
            });
        }
        if self
            .mcp_preview
            .as_ref()
            .is_some_and(|(_, call)| call.cancelled.load(Ordering::SeqCst))
            && let Some((_, call)) = self.mcp_preview.take()
        {
            let _ = call.reply.send(Err("Captura de preview cancelada.".into()));
        }
        let pending_id = self.mcp_preview.as_ref().map(|(id, _)| *id);
        let image = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Screenshot {
                    user_data, image, ..
                } if user_data
                    .data
                    .as_ref()
                    .and_then(|v| v.downcast_ref::<u64>())
                    .copied()
                    == pending_id
                    && pending_id.is_some() =>
                {
                    Some(image.clone())
                }
                _ => None,
            })
        });
        if let Some(image) = image
            && let Some((_, call)) = self.mcp_preview.take()
        {
            std::thread::spawn(move || {
                let _ = call.reply.send(crate::developer::encode_frame(&image));
            });
        }
        if self
            .mcp
            .as_ref()
            .is_some_and(|endpoint| !endpoint.alive.load(Ordering::SeqCst))
        {
            self.stop(ctx);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        for _ in 0..16 {
            let call = self
                .mcp
                .as_ref()
                .and_then(|endpoint| endpoint.calls.try_recv().ok());
            let Some(call) = call else {
                break;
            };
            if call.cancelled.load(Ordering::SeqCst) {
                let _ = call.reply.send(Err("Requisição MCP cancelada.".into()));
                continue;
            }
            self.handle_mcp(call, ctx);
        }
    }

    pub(super) fn require_remote_session(&self, session: u64) -> Result<(), String> {
        if self.active.as_ref().is_none_or(|active| {
            active
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
        }) || self.busy
            || !self.bridge.is_current(session)
            || !self.remote_permissions.enabled
        {
            return Err("Sessão ausente, substituída ou acesso MCP não autorizado pelo operador. Consulte vectra_status.".into());
        }
        Ok(())
    }

    pub(super) fn can_request_remote_session(&self, serial: &str) -> Result<(), String> {
        if self.active.is_some() || self.busy || self.consent || self.network_busy {
            return Err(
                "Uma sessão ou autorização já está em andamento. Não será substituída pelo MCP."
                    .into(),
            );
        }
        if !self.tools.ready() {
            return Err("Ferramentas de conexão indisponíveis.".into());
        }
        if !self
            .devices
            .iter()
            .any(|device| device.serial == serial && device.state == DeviceState::Ready)
        {
            return Err("Serial exato não encontrado como pronto. Consulte vectra_devices.".into());
        }
        Ok(())
    }

    fn apply_preview(
        &mut self,
        options: PreviewOptions,
        ctx: &egui::Context,
    ) -> Result<serde_json::Value, String> {
        let PreviewOptions {
            page,
            compact,
            design,
            viewport,
            landscape,
        } = options;
        if self.consent {
            return Err(
                "Feche ou conclua manualmente o consentimento antes de mudar o preview.".into(),
            );
        }
        if landscape.is_some() && (self.active.is_some() || self.busy) {
            return Err("A orientação do preview só pode mudar sem sessão Android.".into());
        }
        if design
            .as_deref()
            .is_some_and(|id| !mcp::valid_preview_design(id))
        {
            return Err("ID de chassi desconhecido.".into());
        }
        let full_panel = matches!(page, PreviewPage::Quick | PreviewPage::Gestures);
        if full_panel && compact == Some(true) {
            return Err("Esta página exige o painel completo e a galeria fechada.".into());
        }
        if matches!(
            page,
            PreviewPage::Quick
                | PreviewPage::Gestures
                | PreviewPage::Mcp
                | PreviewPage::Ai
                | PreviewPage::AiChat
        ) && design.as_deref() == Some("gallery")
        {
            return Err("A galeria de chassis não pode ser aberta junto com outro diálogo.".into());
        }
        // Valida tudo antes de alterar a janela, a página ou as preferências visuais.
        let selected = match page {
            PreviewPage::Mirror => Page::Mirror,
            PreviewPage::Connections => Page::Connections,
            PreviewPage::Commands | PreviewPage::Gestures => Page::Commands,
            PreviewPage::Broken => Page::Broken,
            PreviewPage::Privacy => Page::Privacy,
            PreviewPage::History | PreviewPage::Quick => self.page,
            PreviewPage::Settings | PreviewPage::Mcp | PreviewPage::Ai | PreviewPage::AiChat => {
                Page::Settings
            }
            PreviewPage::Files => Page::Files,
            PreviewPage::Device => Page::Device,
        };
        let compact = if full_panel { Some(false) } else { compact };
        if let Some(compact) = compact
            && compact != self.view.compact
        {
            self.toggle_compact(ctx);
        }
        if let Some(landscape) = landscape {
            self.landscape = landscape;
        }
        if let Some([width, height]) = viewport {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                width as f32,
                height as f32,
            )));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        self.navigate_to(selected);
        if matches!(page, PreviewPage::Gestures | PreviewPage::Commands) {
            self.gestures_open = page == PreviewPage::Gestures;
        }
        self.quick_search = None;
        self.show_mcp = page == PreviewPage::Mcp;
        self.ai.open = matches!(page, PreviewPage::Ai | PreviewPage::AiChat);
        if self.ai.open {
            self.ai.configure = page == PreviewPage::Ai;
        }
        self.show_activity = page == PreviewPage::History;
        self.show_designs = design.as_deref() == Some("gallery");
        if let Some(design) = design
            && design != "gallery"
        {
            self.design_override = if design == "auto" {
                None
            } else {
                Some(crate::phones::by_id(&design).id)
            };
        }
        if page == PreviewPage::Quick {
            self.open_quick_search();
        }
        ctx.request_repaint();
        Ok(mcp::text_result(
            json!({"ui_updated":true,"designs":crate::phones::DESIGNS.iter().map(|p|p.id).collect::<Vec<_>>()}),
        ))
    }

    pub(super) fn can_reload(&self) -> bool {
        self.active.is_none()
            && !self.busy
            && !self.consent
            && !self.network_busy
            && !self.query_busy
            && self.mcp_setup.is_none()
            && !matches!(self.tool_setup, ToolSetup::Installing)
            && self.mcp_preview.is_none()
            && !self.ai.blocks_reload()
    }

    pub(super) fn handle_mcp(&mut self, call: Call, ctx: &egui::Context) {
        if self.mcp_reloading {
            let _ = call.reply.send(Err("Recarga MCP em andamento.".into()));
            return;
        }
        let result = match call.operation {
            Operation::Diagnostics => Ok(mcp::text_result(self.diagnostics())),
            Operation::Runtime => Err("Use o supervisor MCP para consultar o ciclo de vida.".into()),
            Operation::Reload => {
                if !self.can_reload() {
                    Err("Recarga bloqueada: encerre sessão/consentimento, aguarde operações e desconecte a IA com chave/conversa ativa.".into())
                } else {
                    self.mcp_reloading = true;
                    let repaint = ctx.clone();
                    // Dá tempo ao executor stdio para confirmar a resposta; a UI já
                    // está bloqueada para impedir nova autorização entre ACK e saída.
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(150));
                        repaint.send_viewport_cmd(egui::ViewportCommand::Close);
                        repaint.request_repaint();
                    });
                    Ok(mcp::text_result(json!({"reload_ready":true})))
                }
            }
            Operation::Dev(_) => Err("Operação de workspace deve executar no worker de desenvolvimento.".into()),
            Operation::CaptureUi => {
                if self.mcp_preview.is_some() { let _ = call.reply.send(Err("Captura anterior em andamento.".into())); return; }
                self.mcp_preview_id = self.mcp_preview_id.wrapping_add(1);
                self.mcp_preview = Some((self.mcp_preview_id, call));
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(self.mcp_preview_id)));
                return;
            }
            Operation::Ui(options) => self.apply_preview(options, ctx),
            Operation::Status | Operation::Devices => {
                let refresh = matches!(call.operation, Operation::Devices).then(|| self.bridge.refresh());
                let refresh_requested = refresh.as_ref().is_some_and(Result::is_ok);
                let refresh_error = refresh.and_then(Result::err);
                Ok(mcp::text_result(json!({
                    "version":env!("CARGO_PKG_VERSION"),"developer_mode":self.mcp.is_some(),"workspace":self.mcp.as_ref().map(|m|m.workspace.display().to_string()),"mcp_transport":self.mcp.as_ref().map(|_| "stdio"), "refresh_requested":refresh_requested,"refresh_error":refresh_error,
                    "tools_ready":self.tools.ready(),"awaiting_user_consent":self.consent,"preparing":self.busy,
                    "session_id":self.active.as_ref().map(|_| self.bridge.generation()),
                    "session":self.active.as_ref().map(|active| json!({"serial":active.device.serial,"read_only":active.read_only,"input_mode":active.input_mode.label(),"remaining_seconds":active.deadline.map(|deadline| deadline.saturating_duration_since(Instant::now()).as_secs())})),
                    "permissions":{"enabled":self.remote_permissions.enabled,"screen":self.remote_permissions.screen,"files":self.remote_permissions.files},
                    "view":{"compact":self.view.compact,"pinned":self.view.pinned,"fullscreen":self.view.fullscreen},
                    "mcp":self.mcp_snapshot(),
                    "viewport":{"width":ctx.content_rect().width(),"height":ctx.content_rect().height(),"pixels_per_point":ctx.pixels_per_point(),"landscape":self.landscape},
                    "devices":self.devices.iter().map(|device| json!({"serial":device.serial,"model":device.model,"state":format!("{:?}",device.state),"transport":device.transport.label()})).collect::<Vec<_>>()
                })))
            }
            Operation::RequestSession(serial) => self.can_request_remote_session(&serial).map(|()| {
                if self.view.compact { self.toggle_compact(ctx); }
                self.selected = Some(serial);
                self.request_consent();
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                self.report("Cliente MCP solicitou uma sessão. Somente o operador pode autorizar na janela.", false);
                mcp::text_result(json!({"state":"awaiting_user_consent","message":"Autorize manualmente e selecione as permissões MCP. Não há controle até isso acontecer."}))
            }),
            Operation::End(session) => self.require_remote_session(session).map(|_| {
                self.stop(ctx);
                mcp::text_result(json!({"ended":true,"android_trust_revoked":false}))
            }),
            Operation::Transfers(session) | Operation::CancelTransfers(session) => self.require_remote_session(session).and_then(|_| {
                if !self.remote_permissions.files { return Err("Permissão MCP de arquivos ausente.".into()); }
                if matches!(call.operation, Operation::CancelTransfers(_)) && let Some(store) = &self.transfer_store {
                    store.cancel_all();
                }
                let rows = self.transfer_store.as_ref().map(|store|store.snapshot()).unwrap_or_default();
                let paused = self.transfer_store.as_ref().is_some_and(|store| store.is_paused());
                let transfers: Vec<_> = rows.iter().map(|row| json!({
                    "id": row.id, "title": row.title, "status": row.status.label(),
                    "files": row.files, "completed": row.done, "bytes": row.bytes,
                    "copied_bytes": row.copied, "destination": row.destination, "detail": row.detail
                })).collect();
                Ok(mcp::text_result(json!({"paused": paused, "transfers": transfers})))
            }),
            Operation::Remote { session, action } => {
                if let Err(error) = self.require_remote_session(session) { let _ = call.reply.send(Err(error)); return; }
                let reply = call.reply;
                let fallback = reply.clone();
                let name = match &action { automation::Action::Screenshot => "imagem Android", automation::Action::Upload(..) => "cópia de arquivos", automation::Action::Query(_) => "consulta Android", automation::Action::Command(_) => "comando Android" };
                self.log(format!("MCP solicitou {name}; execução sujeita às permissões da sessão."), false);
                let result = self.bridge.remote(automation::Request { action, cancelled: call.cancelled, reply: Box::new(move |result| { let _ = reply.send(result.map(mcp::outcome_result)); }) });
                if let Err(error) = result { let _ = fallback.send(Err(error)); }
                return;
            }
        };
        let _ = call.reply.send(result);
    }

    pub(super) fn mcp_permissions_ui(&mut self, ui: &mut egui::Ui) {
        if self.mcp.is_none() && !self.ai.android {
            return;
        }
        ui.separator();
        ui.label(
            RichText::new("Automação por IA / MCP · autorização manual por sessão")
                .color(AMBER)
                .strong(),
        );
        ui.checkbox(
            &mut self.options.mcp.enabled,
            "Permitir que IA/API e cliente MCP consultem e enviem comandos nesta sessão",
        );
        ui.add_enabled_ui(self.options.mcp.enabled, |ui| {
            ui.checkbox(
                &mut self.options.mcp.screen,
                "Permitir enviar imagens do Android à IA/API ou cliente MCP",
            );
            ui.add_enabled_ui(!self.options.read_only, |ui| {
                ui.checkbox(
                    &mut self.options.mcp.files,
                    "Permitir cópias de arquivos escolhidos pela IA/API ou cliente MCP",
                );
            });
        });
        ui.label(RichText::new("O cliente de IA receberá os dados permitidos e poderá processá-los conforme suas próprias configurações. Somente visualizar bloqueia entrada e cópias. Capturas não são salvas pelo VectraSCG. Encerrar a sessão revoga este acesso local; não revoga a confiança ADB.").size(11.0).color(MUTED));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicBool, mpsc};
    #[test]
    fn developer_preview_cannot_authorize_android_and_returns_renderer_image() {
        let fixture = crate::test_support::Fixture::new();
        let ctx = egui::Context::default();
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(fixture.tools()), fixture.tools());
        let (_tx, calls) = mpsc::sync_channel(16);
        app.mcp = Some(mcp::Endpoint {
            supervisor_updates: None,
            repaint: Arc::new(std::sync::Mutex::new(Some(ctx.clone()))),
            calls,
            alive: Arc::new(AtomicBool::new(true)),
            workspace: fixture.dir.clone(),
            connection: Arc::new(std::sync::Mutex::new(mcp::ConnectionInfo::default())),
        });
        app.devices = vec![fixture.device()];
        app.show_mcp = true;
        let (reply, rx) = mpsc::channel();
        app.handle_mcp(
            Call {
                operation: Operation::RequestSession(fixture.device().serial),
                cancelled: Arc::new(AtomicBool::new(false)),
                reply,
            },
            &ctx,
        );
        assert_eq!(
            rx.recv().unwrap().unwrap()["structuredContent"]["state"],
            "awaiting_user_consent"
        );
        assert!(app.consent && !app.options.mcp.enabled && app.active.is_none() && !app.show_mcp);
        assert!(!fixture.dir.join("scrcpy-args.txt").exists());
        app.consent = false;
        let original_page = app.page;
        let (reply, invalid) = mpsc::channel();
        app.handle_mcp(
            Call {
                operation: Operation::Ui(PreviewOptions {
                    page: PreviewPage::Settings,
                    compact: Some(!app.view.compact),
                    design: Some("invalid-design".into()),
                    viewport: Some([1080, 740]),
                    landscape: Some(true),
                }),
                cancelled: Arc::new(AtomicBool::new(false)),
                reply,
            },
            &ctx,
        );
        assert!(invalid.recv().unwrap().is_err());
        assert!(
            app.page == original_page && !app.view.compact && !app.landscape,
            "Uma recusa de preview deve preservar o estado anterior."
        );
        let (reply, rx) = mpsc::channel();
        app.handle_mcp(
            Call {
                operation: Operation::CaptureUi,
                cancelled: Arc::new(AtomicBool::new(false)),
                reply,
            },
            &ctx,
        );
        app.poll_mcp(&ctx);
        assert!(
            app.mcp_preview.is_some(),
            "Não descartar solicitação antes de receber Screenshot"
        );
        let current_id = app.mcp_preview.as_ref().unwrap().0;
        // Uma resposta atrasada de captura cancelada não pode satisfazer a próxima solicitação.
        let _ = ctx.run(
            egui::RawInput {
                events: vec![egui::Event::Screenshot {
                    viewport_id: egui::ViewportId::ROOT,
                    user_data: egui::UserData::new(current_id.wrapping_sub(1)),
                    image: Arc::new(egui::ColorImage::new([1, 1], vec![egui::Color32::BLACK])),
                }],
                ..Default::default()
            },
            |ctx| app.poll_mcp(ctx),
        );
        assert!(app.mcp_preview.is_some());
        assert!(rx.try_recv().is_err());
        let _ = ctx.run(
            egui::RawInput {
                events: vec![egui::Event::Screenshot {
                    viewport_id: egui::ViewportId::ROOT,
                    user_data: egui::UserData::new(current_id),
                    image: Arc::new(egui::ColorImage::new([1, 1], vec![egui::Color32::WHITE])),
                }],
                ..Default::default()
            },
            |ctx| app.poll_mcp(ctx),
        );
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(3)).unwrap().unwrap()["content"][0]["type"],
            "image"
        );
    }
    #[test]
    fn reload_refuses_consent_busy_and_active_android_sessions() {
        let ctx = egui::Context::default();
        let tools = Tools {
            adb: None,
            scrcpy: None,
        };
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
        assert_eq!(app.diagnostics()["mcp"]["reload_ready"], true);
        for state in 0..3 {
            app.consent = state == 0;
            app.busy = state == 1;
            app.active = (state == 2).then(|| Active {
                deadline: None,
                device: Device {
                    serial: "TEST-ONLY".into(),
                    model: "Simulado".into(),
                    product: String::new(),
                    state: DeviceState::Ready,
                    transport: Transport::Usb,
                },
                read_only: true,
                since: Instant::now(),
                input_mode: InputMode::Hid,
            });
            assert_eq!(app.diagnostics()["mcp"]["reload_ready"], false);
            let (reply, rx) = std::sync::mpsc::channel();
            app.handle_mcp(
                Call {
                    operation: Operation::Reload,
                    cancelled: Arc::new(AtomicBool::new(false)),
                    reply,
                },
                &ctx,
            );
            assert!(rx.recv().unwrap().is_err());
            assert!(!app.mcp_reloading);
        }
    }
}
