use super::*;
use crate::mcp::{self, ConnectionInfo};
use serde_json::{Value, json};
use std::sync::atomic::Ordering;

struct Feature {
    name: &'static str,
    title: &'static str,
    enabled: bool,
    reason: &'static str,
}

impl VectraApp {
    fn mcp_connection(&self) -> (&'static str, Color32, ConnectionInfo, bool) {
        let Some(endpoint) = &self.mcp else {
            return ("MCP desabilitado", MUTED, ConnectionInfo::default(), false);
        };
        let info = endpoint.connection.lock().unwrap().clone();
        if !endpoint.alive.load(Ordering::SeqCst) {
            ("MCP desconectado", RED, info, false)
        } else if info.ready {
            ("MCP habilitado", MINT, info, true)
        } else {
            ("MCP aguardando cliente", AMBER, info, false)
        }
    }

    fn mcp_features(&self, connected: bool) -> Vec<Feature> {
        let base = if self.mcp.is_none() {
            Some("MCP desabilitado nesta edição.")
        } else if !connected {
            Some("Aguardando conexão e inicialização do cliente MCP.")
        } else {
            None
        };
        let session = self
            .require_remote_session(self.bridge.generation())
            .is_ok();
        let read_only = self.active.as_ref().is_some_and(|active| active.read_only);
        mcp::tools()
            .iter()
            .map(|tool| {
                let name = tool["name"].as_str().unwrap();
                let title = match name {
                    "vectra_dev_tree" => "Explorar a árvore de arquivos",
                    "vectra_dev_read_range" => "Ler um trecho de código",
                    "vectra_dev_search" => "Buscar no código",
                    "vectra_dev_diagnostics" => "Diagnóstico sem dados pessoais",
                    "vectra_dev_runtime" => "Estado do supervisor",
                    "vectra_dev_reload" => "Reiniciar interface ativa",
                    "vectra_dev_lifecycle" => "Diagnóstico do ciclo de vida",
                    "vectra_dev_files" => "Listar fontes",
                    "vectra_dev_read" => "Ler código",
                    "vectra_dev_write" => "Criar e editar código",
                    "vectra_dev_cargo" => "Compilar, testar e analisar (Cargo)",
                    "vectra_dev_ui" => "Navegar pela interface e chassis",
                    "vectra_dev_capture" => "Imagem da interface VectraSCG",
                    "vectra_status" => "Estado do VectraSCG e MCP",
                    "vectra_devices" => "Descobrir aparelhos ADB",
                    "vectra_request_session" => "Solicitar autorização manual Android",
                    "vectra_end_session" => "Encerrar sessão Android",
                    "vectra_command" => "Comandos de navegação e entrada",
                    "vectra_overview" => "Consultar informações Android",
                    "vectra_apps" => "Listar aplicativos Android",
                    "vectra_open_app" => "Abrir aplicativo Android",
                    "vectra_settings" => "Abrir configurações Android",
                    "vectra_screen" => "Imagem da tela Android",
                    "vectra_upload" => "Enviar arquivos ao Android",
                    "vectra_transfers" => "Consultar transferências",
                    "vectra_cancel_transfers" => "Cancelar transferências",
                    _ => "Função MCP",
                };
                let blocked = base.or_else(|| match name {
                    "vectra_dev_ui" if self.consent => {
                        Some("Conclua ou feche o consentimento manual.")
                    }
                    "vectra_dev_capture" if self.mcp_preview.is_some() => {
                        Some("Captura anterior em andamento.")
                    }
                    "vectra_dev_reload" if !self.can_reload() => {
                        Some("Recarga adiada: sessão, consentimento, IA ou operação em andamento.")
                    }
                    "vectra_request_session"
                        if self.active.is_some()
                            || self.busy
                            || self.consent
                            || self.network_busy =>
                    {
                        Some("Já existe sessão ou operação em andamento.")
                    }
                    "vectra_request_session" if !self.tools.ready() => {
                        Some("Ferramentas de conexão indisponíveis.")
                    }
                    "vectra_request_session"
                        if !self
                            .devices
                            .iter()
                            .any(|device| device.state == DeviceState::Ready) =>
                    {
                        Some("Nenhum aparelho ADB pronto para solicitar sessão.")
                    }
                    name if name.starts_with("vectra_dev_")
                        || matches!(
                            name,
                            "vectra_status" | "vectra_devices" | "vectra_request_session"
                        ) =>
                    {
                        None
                    }
                    _ if !session => Some("Exige sessão Android ativa e permissão MCP manual."),
                    "vectra_command" | "vectra_open_app" | "vectra_settings" | "vectra_upload"
                        if read_only =>
                    {
                        Some("Somente visualizar bloqueia esta função.")
                    }
                    "vectra_screen" if !self.remote_permissions.screen => {
                        Some("Imagens Android não autorizadas pelo operador.")
                    }
                    "vectra_upload" | "vectra_transfers" | "vectra_cancel_transfers"
                        if !self.remote_permissions.files =>
                    {
                        Some("Arquivos MCP não autorizados pelo operador.")
                    }
                    "vectra_upload" if self.transfer_store.is_none() => {
                        Some("Fila de arquivos indisponível.")
                    }
                    _ => None,
                });
                Feature {
                    name,
                    title,
                    enabled: blocked.is_none(),
                    reason: blocked.unwrap_or(
                        "Disponível para solicitar; cada operação valida seus requisitos.",
                    ),
                }
            })
            .collect()
    }

    pub(super) fn mcp_snapshot(&self) -> Value {
        let (state, _, info, connected) = self.mcp_connection();
        json!({
            "enabled":self.mcp.is_some(), "connected":connected,"state":state,
            "protocol_version":info.protocol,
            "supervisor_updates":self.mcp.as_ref().and_then(|mcp|mcp.supervisor_updates),
            "client":info.client.as_ref().map(|client|json!({"name":client.name,"title":client.title,"version":client.version,"self_reported":true})),
            "ai":{"client":info.client.as_ref().map(|client|client.label()),"model":Value::Null,"note":"O MCP identifica o cliente, sem informar automaticamente o modelo de IA. Verifique o modelo no cliente."},
            "functions":self.mcp_features(connected).iter().map(|feature|json!({"name":feature.name,"title":feature.title,"enabled":feature.enabled,"reason":feature.reason})).collect::<Vec<_>>()
        })
    }

    pub(super) fn mcp_status_button(&mut self, ui: &mut egui::Ui) {
        let (state, color, info, _) = self.mcp_connection();
        let client = info
            .client
            .as_ref()
            .map_or("Nenhuma IA conectada", |client| client.label());
        if compact_pill_button(ui, state, self.show_mcp, color)
            .on_hover_text(format!("{client}\nVer conexão, IA e funções disponíveis"))
            .clicked()
        {
            self.show_mcp = !self.show_mcp;
        }
    }

    fn ensure_setup_info(&mut self, ctx: &egui::Context) {
        if self.mcp_setup_info.is_some() || self.mcp_setup_probe.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = ctx.clone();
        self.mcp_setup_probe = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(crate::setup::Setup::local());
            repaint.request_repaint();
        });
    }

    pub(super) fn mcp_summary(&mut self, ui: &mut egui::Ui) {
        let (_, _, _, connected) = self.mcp_connection();
        let features = self.mcp_features(connected);
        self.mcp_summary_with(ui, &features);
    }

    fn mcp_summary_with(&mut self, ui: &mut egui::Ui, features: &[Feature]) {
        let (state, color, info, _) = self.mcp_connection();
        let avail_w = ui.available_width().max(180.0);
        let right_reserve = if self.show_mcp { 0.0 } else { 112.0 };
        let left_w = (avail_w - right_reserve).max(120.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 0.0),
                Layout::left_to_right(Align::Center).with_main_wrap(true),
                |ui| {
                    status_dot(ui, color, 8.0);
                    ui.label(RichText::new(state).strong().color(color));
                },
            );
            if !self.show_mcp {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if compact_pill_button(ui, "IA e funções", false, color).clicked() {
                        self.show_mcp = true;
                    }
                });
            }
        });
        ui.add_space(4.0);
        if let Some(client) = &info.client {
            ui.label(
                RichText::new(format!(
                    "Cliente de IA: {} · versão {}",
                    client.label(),
                    client.version
                ))
                .strong(),
            );
            ui.label(RichText::new("O cliente informa a própria identidade. Confira o modelo de IA no aplicativo conectado.").size(12.0).color(MUTED));
        } else {
            ui.label("IA conectada: nenhuma.");
            ui.label(RichText::new(if self.mcp.is_some() { "Servidor de desenvolvimento iniciado; aguardando o cliente concluir a conexão MCP." } else { "Para usar IA, conecte um cliente MCP ao executável exclusivo VectraSCG-Dev-MCP.exe com --workspace. Esta edição comum não inicia o servidor." }).size(12.0).color(MUTED));
        }
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!(
                "{} de {} funções disponíveis",
                features.iter().filter(|feature| feature.enabled).count(),
                features.len()
            ))
            .strong()
            .color(color),
        );
        if let Some(endpoint) = &self.mcp {
            let supervisor = match endpoint.supervisor_updates {
                Some(count) => RichText::new(format!("Supervisor {} · Atualização automática · Trocas nesta conexão: {count}",env!("CARGO_PKG_VERSION"))).color(MUTED),
                None => RichText::new("Conexão antiga. Reconecte o MCP uma vez para ativar a atualização automática do supervisor.").color(AMBER),
            };
            ui.label(supervisor.size(12.0));
            ui.label(RichText::new("Código, Cargo e preview pertencem ao desenvolvedor. Controle, imagens e arquivos Android dependem das autorizações manuais desta sessão.").size(12.0).color(MUTED));
        }
        if self.mcp.is_none() {
            ui.separator();
            ui.label(
                RichText::new(
                    "Conexão automática · Antigravity, Codex, Claude Code, Cursor e Gemini CLI",
                )
                .strong(),
            );
            ui.label(RichText::new("Configurar os clientes detectados permite acesso de desenvolvimento ao código. Preserva outros servidores e aprovações; cria backup antes de editar. Recarregue o cliente após o cadastro. O Android exige autorização separada.").size(11.5).color(MUTED));
            self.ensure_setup_info(ui.ctx());
            if let Some(Ok(setup)) = &self.mcp_setup_info {
                ui.label(
                    RichText::new(format!("Workspace: {}", setup.workspace().display()))
                        .size(11.0)
                        .color(MUTED),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            self.mcp_setup.is_none(),
                            egui::Button::new("Configurar clientes automaticamente")
                                .fill(ELEVATED)
                                .stroke(Stroke::new(1.0_f32, LINE))
                                .min_size(Vec2::new(220.0, 34.0)),
                        )
                        .clicked()
                    {
                        let (tx, rx) = std::sync::mpsc::channel();
                        let repaint = ui.ctx().clone();
                        self.mcp_setup = Some(rx);
                        self.mcp_setup_report = Some("Configurando clientes locais…".into());
                        let setup = setup.clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(setup.install_detected());
                            repaint.request_repaint();
                        });
                    }
                    if ui
                        .add(
                            egui::Button::new("Copiar configuração para outro CLI")
                                .fill(ELEVATED)
                                .stroke(Stroke::new(1.0_f32, LINE))
                                .min_size(Vec2::new(210.0, 34.0)),
                        )
                        .clicked()
                    {
                        ui.ctx().copy_text(setup.config().to_string());
                        self.mcp_setup_report = Some("Configuração MCP stdio copiada. Importe em qualquer cliente com suporte a esse formato. CLIs com esquema próprio exigem adaptação.".into());
                    }
                });
            }
            if let Some(Err(error)) = &self.mcp_setup_info {
                ui.label(RichText::new(error).size(12.0).color(AMBER));
            } else if self.mcp_setup_info.is_none() {
                ui.label(
                    RichText::new("Verificando pacote de desenvolvimento…")
                        .size(12.0)
                        .color(MUTED),
                );
            }
            if ui
                .add_enabled(
                    self.mcp_setup_probe.is_none() && self.mcp_setup.is_none(),
                    egui::Button::new("Rever pacote MCP"),
                )
                .clicked()
            {
                self.mcp_setup_info = None;
                self.ensure_setup_info(ui.ctx());
            }
            if let Some(report) = &self.mcp_setup_report {
                ui.add_space(4.0);
                ui.label(RichText::new(report).size(12.0));
            }
        }
    }

    pub(super) fn mcp_status_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_mcp {
            return;
        }
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.show_mcp = false;
            ctx.request_repaint();
            return;
        }
        let (_, _, info, connected) = self.mcp_connection();
        let features = self.mcp_features(connected);
        // O vídeo SDL é ocultado enquanto esse modal existe, como na galeria de chassis.
        let id = egui::Id::new("mcp_status_dialog");
        let modal_w = (ctx.content_rect().width() - 80.0).clamp(280.0, 680.0);
        let default_h = (ctx.content_rect().height() - 48.0).clamp(280.0, 740.0);
        // Sem fade e com altura inicial suficiente para evitar corte no limite padrão de 400 px do Modal.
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
                let left_w = (modal_w - 86.0).max(150.0);
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.heading("MCP · IA e funções");
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if compact_pill_button(ui, "Fechar", false, MUTED).clicked() {
                            self.show_mcp = false;
                        }
                    });
                });
                ui.add_space(4.0);
                self.mcp_summary_with(ui, &features);
                ui.separator();
                if let Some(protocol) = info.protocol {
                    ui.label(
                        RichText::new(format!("Protocolo: {protocol} · transporte local stdio"))
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.add_space(4.0);
                }
                let header_used_h = ui.min_rect().height().max(150.0);
                let row_gap = 8.0_f32;
                let row_mem_id = ui.make_persistent_id("mcp_feature_row_h");
                let w_bucket = modal_w.round() as i32;
                let measured_row_h = ui
                    .data(|d| {
                        d.get_temp::<(i32, f32)>(row_mem_id)
                            .and_then(|(b, h)| (b == w_bucket).then_some(h))
                    })
                    .unwrap_or(54.0);
                let stride = measured_row_h + row_gap;
                let avail_h =
                    (ctx.content_rect().height() - header_used_h - 112.0).clamp(stride, 360.0);
                let max_rows = if ctx.content_rect().height() >= 760.0 {
                    5.0
                } else {
                    4.0
                };
                let visible_rows = ((avail_h + row_gap) / stride).floor().clamp(1.0, max_rows);
                let height = (visible_rows * stride - row_gap).max(measured_row_h);
                let content_h = if features.is_empty() {
                    measured_row_h
                } else {
                    features.len() as f32 * stride - row_gap
                };
                let mut observed_row_h = 0.0_f32;
                egui::ScrollArea::vertical()
                    .id_salt("mcp_functions")
                    .min_scrolled_height(height.min(content_h))
                    .max_height(height)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = row_gap;
                        for feature in &features {
                            let tag_color = if feature.enabled { MINT } else { MUTED };
                            let resp = egui::Frame::new()
                                .fill(ELEVATED)
                                .stroke(Stroke::new(1.0_f32, LINE_SOFT))
                                .corner_radius(10)
                                .inner_margin(egui::Margin::symmetric(12, 7))
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 3.0;
                                    let row_w = ui.available_width().max(160.0);
                                    ui.set_width(row_w);
                                    ui.horizontal(|ui| {
                                        badge(
                                            ui,
                                            if feature.enabled {
                                                "Disponível"
                                            } else {
                                                "Bloqueada"
                                            },
                                            tag_color,
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(feature.title).strong(),
                                            )
                                            .truncate(),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(feature.name)
                                                            .monospace()
                                                            .size(11.0)
                                                            .color(CYAN),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );
                                    });
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(feature.reason)
                                                .size(11.5)
                                                .color(MUTED),
                                        )
                                        .truncate(),
                                    );
                                });
                            observed_row_h = observed_row_h.max(resp.response.rect.height());
                        }
                    });
                if observed_row_h > 0.0 && (observed_row_h - measured_row_h).abs() > 0.5 {
                    ui.data_mut(|d| d.insert_temp(row_mem_id, (w_bucket, observed_row_h)));
                    ctx.request_repaint();
                }
                ui.add_space(10.0);
                ui.label(RichText::new("As funções não selecionam ou instalam uma IA. Disponibilidade do modelo e serviço depende do cliente de IA conectado.").size(11.5).color(MUTED));
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, atomic::AtomicBool, mpsc};

    #[test]
    fn mcp_status_distinguishes_disabled_waiting_client_and_android_permissions() {
        let fixture = crate::test_support::Fixture::new();
        let ctx = egui::Context::default();
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(fixture.tools()), fixture.tools());
        let disabled = app.mcp_snapshot();
        assert_eq!(disabled["enabled"], false);
        assert!(
            disabled["functions"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["enabled"] == false)
        );
        let (_tx, calls) = mpsc::sync_channel(16);
        let connection = Arc::new(Mutex::new(ConnectionInfo::default()));
        app.mcp = Some(mcp::Endpoint {
            supervisor_updates: Some(3),
            repaint: Arc::new(std::sync::Mutex::new(Some(ctx.clone()))),
            workspace: fixture.dir.clone(),
            calls,
            alive: Arc::new(AtomicBool::new(true)),
            connection: connection.clone(),
        });
        assert_eq!(app.mcp_snapshot()["connected"], false);
        *connection.lock().unwrap() = ConnectionInfo {
            client: Some(mcp::ClientInfo {
                name: "test-client".into(),
                title: Some("IA de teste".into()),
                version: "1".into(),
            }),
            protocol: Some("2025-11-25".into()),
            ready: true,
        };
        let snapshot = app.mcp_snapshot();
        assert_eq!(snapshot["client"]["name"], "test-client");
        assert_eq!(snapshot["supervisor_updates"], 3);
        assert_eq!(snapshot["ai"]["client"], "IA de teste");
        assert!(snapshot["ai"]["model"].is_null());
        let enabled = |app: &VectraApp, name: &str| -> bool {
            app.mcp_snapshot()["functions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["name"] == name)
                .unwrap()["enabled"]
                .as_bool()
                .unwrap()
        };
        assert!(enabled(&app, "vectra_dev_write"));
        assert!(!enabled(&app, "vectra_command"));
        app.active = Some(Active {
            deadline: None,
            device: fixture.device(),
            read_only: true,
            since: Instant::now(),
            input_mode: InputMode::Hid,
        });
        app.remote_permissions.enabled = true;
        assert!(enabled(&app, "vectra_overview"));
        assert!(!enabled(&app, "vectra_command"));
        assert!(!enabled(&app, "vectra_screen"));
        app.remote_permissions.screen = true;
        assert!(enabled(&app, "vectra_screen"));
        app.remote_permissions.files = true;
        assert!(!enabled(&app, "vectra_upload"));
        app.active.as_mut().unwrap().read_only = false;
        assert!(enabled(&app, "vectra_command"));
        app.active.as_mut().unwrap().deadline = Some(Instant::now() - Duration::from_secs(1));
        assert!(!enabled(&app, "vectra_command"));
        assert!(enabled(&app, "vectra_dev_read"));
        app.mcp
            .as_ref()
            .unwrap()
            .alive
            .store(false, Ordering::SeqCst);
        assert!(
            app.mcp_snapshot()["functions"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["enabled"] == false)
        );
    }

    #[test]
    fn mcp_panel_renders_disabled_and_connected_states_without_authorizing_a_session() {
        let fixture = crate::test_support::Fixture::new();
        let ctx = egui::Context::default();
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(fixture.tools()), fixture.tools());
        for (index, size) in [Vec2::new(1080.0, 740.0), Vec2::new(1320.0, 880.0)]
            .into_iter()
            .enumerate()
        {
            if index == 1 {
                let (_tx, calls) = mpsc::sync_channel(16);
                app.mcp = Some(mcp::Endpoint {
                    supervisor_updates: None,
                    repaint: Arc::new(std::sync::Mutex::new(Some(ctx.clone()))),
                    workspace: fixture.dir.clone(),
                    calls,
                    alive: Arc::new(AtomicBool::new(true)),
                    connection: Arc::new(Mutex::new(ConnectionInfo {
                        client: Some(mcp::ClientInfo {
                            name: "test".into(),
                            title: None,
                            version: "1".into(),
                        }),
                        ready: true,
                        protocol: Some("2025-11-25".into()),
                    })),
                });
            }
            app.show_mcp = true;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.mcp_summary(ui));
                    app.mcp_status_dialog(ctx);
                },
            );
        }
        assert!(app.active.is_none() && !app.options.mcp.enabled);
        assert!(!fixture.dir.join("scrcpy-args.txt").exists());
    }
}
