//! Preferências e ferramentas para a próxima sessão; sem I/O ADB na UI.
use super::*;
use crate::video::{MAX_BITRATE_MBPS, rate_for_budget};

fn video_budget_controls(ui: &mut egui::Ui, options: &mut SessionOptions) {
    let duration = options.session_limit.unwrap_or(Duration::from_secs(60));
    let minutes = duration.as_secs() / 60;
    let id = ui.make_persistent_id(("video_budget_mb", duration));
    let quality = options.quality;
    let estimate = |rate| quality.video_budget_mb(Some(rate), duration);
    let max_mb = estimate(MAX_BITRATE_MBPS).ceil() as u32;
    let mut target = ui
        .data(|data| data.get_temp::<u32>(id))
        .unwrap_or_else(|| options.video_budget_mb(duration).ceil() as u32);
    ui.horizontal(|ui| {
        if ui
            .add(egui::Slider::new(&mut target, 1..=max_mb).text(format!("MB em {minutes} min")))
            .changed()
        {
            ui.data_mut(|data| data.insert_temp(id, target));
        }
        if let Some(rate) = rate_for_budget(target, duration) {
            let mb = format!("{:.1}", estimate(rate)).replace('.', ",");
            if rate == options.target_mbps() {
                ui.label(format!("Taxa atual · {rate} Mb/s ≈ {mb} MB"));
            } else if ui
                .button(format!("Aplicar {rate} Mb/s ≈ {mb} MB"))
                .clicked()
            {
                options.bitrate_mbps = Some(rate);
                ui.ctx().request_repaint();
            }
        } else {
            let minimum = format!("{:.1}", estimate(1)).replace('.', ",");
            ui.label(
                RichText::new(format!(
                    "A 1 Mb/s, são {minimum} MB. Reduza o prazo ou aumente a meta."
                ))
                .color(AMBER),
            );
        }
    });
    ui.label(RichText::new("A meta sugere uma taxa de vídeo. O tráfego real pode ultrapassá-la. Sem temporizador, a estimativa vale por minuto.").size(11.5).color(MUTED));
}

fn video_comparison(ui: &mut egui::Ui, options: &SessionOptions) {
    let duration = options.session_limit.unwrap_or(Duration::from_secs(60));
    let selected = options.video_budget_mb(duration);
    let reference = |quality: Quality| quality.video_budget_mb(None, duration);
    let balanced = reference(Quality::Balanced);
    let ceiling = selected.max(balanced);
    section_heading(ui, VecIcon::Wifi, "TRÁFEGO DE VÍDEO", CYAN);
    for (name, mb, color) in [
        ("Ajuste atual", selected, CYAN),
        ("Mínimo", reference(Quality::Minimal), MINT),
        ("Equilibrado", balanced, MUTED),
    ] {
        metric_bar(
            ui,
            name,
            &format!("{mb:.1} MB").replace('.', ","),
            mb / ceiling,
            color,
        );
    }
    ui.label(
        RichText::new(format!(
            "Estimativa para {} min na taxa escolhida. Exclui áudio e outros dados.",
            duration.as_secs() / 60
        ))
        .size(11.5)
        .color(MUTED),
    );
}

impl VectraApp {
    fn video_controls(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("video_settings_grid")
            .num_columns(2)
            .spacing([20.0, 10.0])
            .show(ui, |ui| {
                ui.spacing_mut().combo_width = 230.0;
                ui.label("Qualidade de vídeo");
                egui::ComboBox::from_id_salt("quality_combo")
                    .selected_text(self.options.quality.label())
                    .show_ui(ui, |ui| {
                        for quality in [
                            Quality::Minimal,
                            Quality::Compact,
                            Quality::Light,
                            Quality::Medium,
                            Quality::Balanced,
                            Quality::Fine,
                            Quality::Sharp,
                        ] {
                            ui.selectable_value(
                                &mut self.options.quality,
                                quality,
                                quality.label(),
                            );
                        }
                    });
                ui.end_row();
                ui.label("Codec de vídeo");
                egui::ComboBox::from_id_salt("video_codec")
                    .selected_text(self.options.codec.label())
                    .show_ui(ui, |ui| {
                        for codec in Codec::ALL {
                            ui.selectable_value(&mut self.options.codec, codec, codec.label());
                        }
                    });
                ui.end_row();
                ui.label("Taxa de vídeo");
                egui::ComboBox::from_id_salt("video_bitrate")
                    .selected_text(if self.options.bitrate_mbps.is_none() {
                        format!("Do perfil · {} Mb/s", self.options.target_mbps())
                    } else {
                        format!("{} Mb/s", self.options.target_mbps())
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.options.bitrate_mbps,
                            None,
                            "Usar taxa do perfil",
                        );
                        for rate in 1..=MAX_BITRATE_MBPS {
                            ui.selectable_value(
                                &mut self.options.bitrate_mbps,
                                Some(rate),
                                format!("{rate} Mb/s"),
                            );
                        }
                    });
                ui.end_row();
                ui.label("Limite de quadros");
                egui::ComboBox::from_id_salt("fps_combo")
                    .selected_text(self.options.frame_rate.label())
                    .show_ui(ui, |ui| {
                        for value in [
                            FrameRate::Fps5,
                            FrameRate::Fps10,
                            FrameRate::Fps15,
                            FrameRate::Fps20,
                            FrameRate::Fps24,
                            FrameRate::Fps30,
                            FrameRate::Fps45,
                            FrameRate::Fps48,
                            FrameRate::Fps60,
                            FrameRate::Fps90,
                            FrameRate::Fps120,
                        ] {
                            ui.selectable_value(&mut self.options.frame_rate, value, value.label());
                        }
                    });
                ui.end_row();
                ui.label("Suavização de rede");
                egui::ComboBox::from_id_salt("buffer_combo")
                    .selected_text(self.options.video_buffer.label())
                    .show_ui(ui, |ui| {
                        for value in [
                            VideoBuffer::Immediate,
                            VideoBuffer::Smooth50,
                            VideoBuffer::Smooth100,
                        ] {
                            ui.selectable_value(
                                &mut self.options.video_buffer,
                                value,
                                value.label(),
                            );
                        }
                    });
                ui.end_row();
                ui.label("Modo de entrada");
                input_mode_picker(ui, &mut self.options.input_mode);
                ui.end_row();
            });
    }

    pub(super) fn tool_setup_controls(&mut self, ui: &mut egui::Ui, sidebar: bool) {
        if self.tool_setup.pending() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(if matches!(self.tool_setup, ToolSetup::Checking) {
                    "Verificando ADB e scrcpy…"
                } else {
                    "Baixando e verificando ADB e scrcpy…"
                });
            });
            return;
        }
        if let ToolSetup::Failed(error) = &self.tool_setup {
            ui.label(RichText::new(error).color(AMBER).size(12.0));
        }
        ui.label(RichText::new("Baixe o scrcpy 5.0.1 com ADB do GitHub oficial. O PowerShell verifica o pacote e instala em tools/scrcpy ao lado do app.").color(MUTED).size(12.0));
        ui.horizontal(|ui| {
            let width = ui.available_width();
            let gap = ui.spacing().item_spacing.x;
            ui.spacing_mut().button_padding = Vec2::new(6.0, 5.0);
            let primary = if sidebar {
                (width - gap) * 0.55
            } else {
                width.min(260.0)
            };
            let label = if sidebar {
                "Instalar / Baixar\nautomaticamente"
            } else {
                "Instalar / Baixar automaticamente"
            };
            let height = if sidebar { 44.0 } else { 34.0 };
            let install = ui
                .add_enabled_ui(
                    !self.busy && !self.network_busy && self.active.is_none() && self.mcp.is_none(),
                    |ui| {
                        ui.add_sized(
                            [primary, height],
                            egui::Button::new(RichText::new(label).strong().color(BG)).fill(MINT),
                        )
                    },
                )
                .inner
                .on_disabled_hover_text(if self.mcp.is_some() {
                    "Abra VectraSCG.exe para instalar fora da prévia MCP."
                } else {
                    "Aguarde a conclusão da operação atual."
                });
            if install.clicked() {
                match self.bridge.install_tools() {
                    Ok(()) => {
                        self.tool_setup = ToolSetup::Installing;
                        self.notice = None;
                        self.log("Instalação local do ADB e scrcpy solicitada.", false);
                        ui.ctx().request_repaint();
                    }
                    Err(error) => self.tool_setup = ToolSetup::Failed(error),
                }
            }
            if sidebar
                && ui
                    .add_sized(
                        [width - gap - primary, height],
                        egui::Button::new("Abrir\nconfiguração").fill(ELEVATED),
                    )
                    .clicked()
            {
                self.navigate_to(Page::Settings);
            }
        });
    }

    pub(super) fn settings_page(&mut self, ui: &mut egui::Ui) {
        page_intro(
            ui,
            "Preferências e ambiente",
            "Ajuste o vídeo e o controle para a próxima sessão. Encerre uma sessão ativa antes de editar.",
        );
        card(ui, |ui| {
            ui.label(
                RichText::new("Preferências da próxima sessão")
                    .size(17.0)
                    .strong(),
            );
            ui.add_space(4.0);
            ui.add_enabled_ui(self.active.is_none() && !self.busy, |ui| {
                small(ui, "PERFIS RÁPIDOS DE VÍDEO");
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for preset in VideoPreset::ALL {
                        if pill_choice(ui, preset.label(), preset.matches(&self.options), MINT).clicked() {
                            preset.apply(&mut self.options);
                        }
                    }
                });
                ui.label(
                    RichText::new("Mínimo usa 480 px a 15 FPS. Leitura usa 720 px a 5 FPS. Navegação usa 960 px a 24 FPS e Alta fluidez solicita 1280 px a 90 FPS. Os perfis restauram a taxa sugerida e preservam o codec e as permissões.")
                        .size(12.0)
                        .color(MUTED),
                );
                pc_only_shortcut(ui, &mut self.options);
                ui.add_space(8.0);
                egui::Frame::new()
                    .fill(ELEVATED)
                    .stroke(Stroke::new(1.0_f32, LINE_SOFT))
                    .corner_radius(10)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width().max(120.0));
                        if ui.available_width() >= 670.0 {
                            ui.horizontal_top(|ui| {
                                ui.allocate_ui_with_layout(Vec2::new(396.0, 0.0), Layout::top_down(Align::LEFT), |ui| self.video_controls(ui));
                                ui.add_space(10.0);
                                ui.vertical(|ui| video_comparison(ui, &self.options));
                            });
                        } else {
                            self.video_controls(ui);
                            video_comparison(ui, &self.options);
                        }
                        ui.add_space(8.0);
                        video_budget_controls(ui, &mut self.options);
                    });
                if self.options.codec != Codec::H264 {
                    ui.add_space(6.0);
                    ui.label(RichText::new("O Android precisa de um codificador compatível. Se o vídeo falhar, volte para H.264 e inicie outra sessão.").size(12.0).color(AMBER));
                }
                ui.add_space(6.0);
                ui.checkbox(&mut self.options.show_fps, "Mostrar FPS no espelhamento e gráfico na Central do Android");
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Limite solicitado do lado maior do vídeo; o encoder pode arredondar ou reduzir. 90/120 FPS dependem da tela, encoder e rede; 0 ms prioriza resposta imediata.")
                        .color(MUTED)
                        .size(12.0),
                );
                ui.add_space(6.0);
                session_timer_picker(ui, &mut self.options);
                ui.add_space(6.0);
                ui.checkbox(
                    &mut self.options.read_only,
                    "Somente visualizar · bloquear entrada, abertura de apps e cópias",
                );
                if !self.options.read_only {
                    ui.checkbox(
                        &mut self.options.clipboard,
                        "Sincronizar automaticamente a área de transferência",
                    );
                }
                ui.checkbox(
                    &mut self.options.audio,
                    "Transmitir áudio do Android, quando suportado",
                );
                ui.add_space(4.0);
                power_options(ui, &mut self.options);
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("O contador usa as amostras do scrcpy e pode cair a zero com a imagem parada. A captura de áudio depende do Android e do aplicativo.")
                    .color(MUTED)
                    .size(12.0),
            );
        });
        ui.add_space(12.0);
        card(ui, |ui| self.ai_summary(ui));
        ui.add_space(12.0);
        card(ui, |ui| self.mcp_summary(ui));
        ui.add_space(12.0);
        ui.label(RichText::new("Ctrl+K abre Busca rápida · Ctrl+1 a Ctrl+8 alternam páginas · Ctrl+Shift+H abre histórico · F1 abre ajuda. No vídeo Android, use os atalhos da sessão.").size(12.0).color(MUTED));
        ui.vertical(|ui| {
            if ui
                .add(egui::Button::new("Copiar diagnóstico de suporte"))
                .clicked()
            {
                ui.ctx().copy_text(
                    serde_json::to_string_pretty(&self.diagnostics()).expect("diagnóstico JSON"),
                );
                self.report("Diagnóstico copiado para a área de transferência.", false);
            }
            ui.label(
                RichText::new("Sem serial, IP, caminhos ou logs brutos.")
                    .size(11.5)
                    .color(MUTED),
            );
        });
        card(ui, |ui| {
            let avail = ui.available_width().max(180.0);
            let left_w = (avail - 165.0).max(80.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new("Componentes de conexão").size(17.0).strong(),
                            )
                            .wrap(),
                        );
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            self.active.is_none() && !self.busy && !self.tool_setup.pending(),
                            egui::Button::new("Verificar novamente")
                                .fill(ELEVATED)
                                .stroke(Stroke::new(1.0_f32, LINE)),
                        )
                        .clicked()
                        && let Err(error) = self.bridge.refresh()
                    {
                        self.report(error, true);
                    }
                });
            });
            ui.add_space(4.0);
            if self.tool_setup.pending() {
                self.tool_setup_controls(ui, false);
                return;
            }
            ui.horizontal_wrapped(|ui| {
                badge(
                    ui,
                    if self.tools.adb.is_some() {
                        "ADB pronto"
                    } else {
                        "ADB ausente"
                    },
                    if self.tools.adb.is_some() {
                        MINT
                    } else {
                        AMBER
                    },
                );
                badge(
                    ui,
                    if self.tools.scrcpy.is_some() {
                        "scrcpy pronto"
                    } else {
                        "scrcpy ausente"
                    },
                    if self.tools.scrcpy.is_some() {
                        MINT
                    } else {
                        AMBER
                    },
                );
            });
            ui.add_space(4.0);
            if self.tools.ready() {
                ui.label(
                    RichText::new("As ferramentas locais estão instaladas e prontas para uso.")
                        .color(MUTED),
                );
                egui::CollapsingHeader::new("Detalhes avançados de localização")
                    .default_open(false)
                    .show(ui, |ui| {
                        for (name, path) in
                            [("ADB", &self.tools.adb), ("scrcpy", &self.tools.scrcpy)]
                        {
                            ui.label(
                                RichText::new(format!(
                                    "{name}: {}",
                                    path.as_ref()
                                        .map(|p| p.display().to_string())
                                        .unwrap_or_else(|| "Não encontrado".into())
                                ))
                                .size(12.0)
                                .color(MUTED),
                            );
                        }
                    });
            } else {
                self.tool_setup_controls(ui, false);
                ui.label(RichText::new("Sem acesso ao PowerShell? Extraia o ZIP portátil completo em uma pasta limpa. A instalação não concede permissões no Android.").color(MUTED).size(12.0));
            }
        });
        ui.add_space(12.0);
        paired_cards_row(
            ui,
            "settings_bottom_row",
            &mut (),
            |ui, _| {
                ui.label(
                    RichText::new("Mouse, teclado e permissões")
                        .size(17.0)
                        .strong(),
                );
                ui.add_space(4.0);
                ui.label("Clique no vídeo ou em Usar teclado para direcionar as teclas ao Android. Alt esquerdo alterna a captura; Ctrl+Alt+F8 ou Liberar mouse devolvem o foco ao PC.");
                ui.label(RichText::new("Para ç, acentos e símbolos, ajuste no Android o layout do teclado físico para o mesmo do PC (ex.: Português Brasil / ABNT2) em Layout / teclado na tela.").color(MINT));
                ui.add_space(4.0);
                banner(ui, PERMISSION_HELP, AMBER);
                ui.add_space(4.0);
                ui.label(
                    RichText::new("UHID depende do kernel e das ferramentas do aparelho. Se estiver indisponível, use Toque direto após conceder a permissão.")
                        .color(MUTED)
                        .size(12.0),
                );
                ui.hyperlink_to(
                    "Requisitos oficiais e permissão Xiaomi",
                    "https://github.com/Genymobile/scrcpy/blob/v5.0.1/README.md#prerequisites",
                );
            },
            |ui, _| {
                ui.label(
                    RichText::new("Checklist antes de conectar")
                        .size(17.0)
                        .strong(),
                );
                ui.add_space(6.0);
                for (num, step) in [
                    (
                        "1",
                        "Android iniciado e cabo USB com transferência de dados.",
                    ),
                    (
                        "2",
                        "Driver USB do fabricante instalado, se o Windows exigir.",
                    ),
                    ("3", "Opções do desenvolvedor > Depuração USB ativada."),
                    ("4", "Celular desbloqueado e chave RSA deste PC aceita."),
                    ("5", "Sessão autorizada no VectraSCG."),
                ] {
                    step_row(ui, num, MINT, step, MUTED);
                    ui.add_space(2.0);
                }
                ui.add_space(6.0);
                banner(
                    ui,
                    "Alguns fabricantes exigem também “Depuração USB (configurações de segurança)” para injetar toques. Permissões não podem ser aprovadas pelo programa no lugar do usuário.",
                    AMBER,
                );
            },
        );
    }
}
