use super::*;

const LOW_BATTERY_PERCENT: f32 = 20.0;

// Limiares de orientação local para a última leitura, sem monitoramento contínuo.
fn resource_tips(info: &Overview) -> impl Iterator<Item = &'static str> {
    [
        (info.battery.is_some_and(|p| p < LOW_BATTERY_PERCENT) && info.charging != Some(true))
            .then_some("Bateria baixa. Priorize as tarefas essenciais e encerre a sessão ao terminar."),
        info.ram
            .is_some_and(|(available, _)| available < 512 * 1024 * 1024)
            .then_some("Pouca RAM disponível. Se houver travamentos, teste o perfil Mínimo na próxima sessão."),
        info.storage
            .is_some_and(|(available, _)| available < 1024 * 1024 * 1024)
            .then_some("Pouco espaço livre. Confira o tamanho do lote antes de enviar arquivos."),
    ]
    .into_iter()
    .flatten()
}

impl VectraApp {
    fn frame_monitor(&self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            let current = self.frames.current(Instant::now());
            ui.horizontal_wrapped(|ui| {
                section_heading(ui, VecIcon::Panel, "FLUIDEZ DO VÍDEO", MINT);
                badge(ui, self.options.codec.label(), CYAN);
                if let Some(sample) = current {
                    badge(ui, &format!("{} FPS", sample.fps), MINT);
                    if sample.skipped > 0 {
                        badge(ui, &format!("{} pulados na amostra", sample.skipped), AMBER);
                    }
                } else {
                    ui.label(RichText::new("Aguardando amostra do scrcpy…").color(MUTED));
                }
            });
            let samples = self.frames.samples();
            if samples.is_empty() {
                return;
            }
            ui.add_space(8.0);
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::hover());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 8, ELEVATED);
            let plot = rect.shrink(7.0);
            let scale = samples
                .iter()
                .map(|s| s.fps)
                .max()
                .unwrap_or(0)
                .max(u32::from(self.options.frame_rate.fps())) as f32;
            let step = plot.width() / FrameHistory::CAPACITY as f32;
            painter.hline(plot.x_range(), plot.center().y, Stroke::new(1.0_f32, LINE));
            for (index, sample) in samples.iter().rev().enumerate() {
                let right = plot.right() - step * index as f32;
                let height = (plot.height() * sample.fps as f32 / scale).max(1.0);
                let bar = Rect::from_min_max(
                    Pos2::new(right - step + 2.0, plot.bottom() - height),
                    Pos2::new(right, plot.bottom()),
                );
                let color = if current.is_none() {
                    MUTED
                } else if sample.skipped > 0 {
                    AMBER
                } else {
                    MINT
                };
                painter.rect_filled(bar, 2, color);
            }
            ui.add_space(5.0);
            ui.label(RichText::new(format!(
                "Amostras recentes ({}) · escala de 0 a {scale:.0} FPS · amarelo indica quadros pulados. Uma imagem parada pode gerar 0 FPS.",
                samples.len()
            )).size(12.0).color(MUTED));
        });
    }

    pub(super) fn device_page(&mut self, ui: &mut egui::Ui) {
        page_intro(
            ui,
            "Seu Android, em um lugar só",
            "Consultas sob demanda, controles de mídia e acesso rápido aos aplicativos e configurações. Nenhuma configuração é alterada ao abrir esta página.",
        );
        if self.active.is_some() && self.options.show_fps {
            self.frame_monitor(ui);
            ui.add_space(12.0);
        }
        let connected = self.active.is_some() && !self.busy;
        let control = self.active.as_ref().is_some_and(|active| !active.read_only) && !self.busy;
        card(ui, |ui| {
            let avail = ui.available_width().max(200.0);
            let right_w = if self.query_busy { 286.0 } else { 172.0 };
            let left_w = (avail - right_w - 8.0).max(110.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 0.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        section_heading(ui, VecIcon::Cpu, "VISÃO GERAL DO APARELHO", MINT);
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            connected && !self.query_busy,
                            egui::Button::new("Atualizar informações")
                                .fill(ELEVATED)
                                .stroke(Stroke::new(1.0_f32, LINE))
                                .min_size(Vec2::new(160.0, 34.0)),
                        )
                        .clicked()
                    {
                        self.query_device(Query::Overview);
                    }
                    if self.query_busy {
                        ui.label(RichText::new("Consultando…").size(12.0).color(MINT));
                        ui.spinner();
                    }
                });
            });
            if let Some(deadline) = self.active.as_ref().and_then(|active| active.deadline) {
                let seconds = deadline.saturating_duration_since(Instant::now()).as_secs();
                ui.add_space(6.0);
                banner(
                    ui,
                    &format!(
                        "Encerramento programado em {:02}:{:02}. Operações em andamento podem atrasar alguns segundos.",
                        seconds / 60,
                        seconds % 60
                    ),
                    AMBER,
                );
            }
            if !connected {
                ui.add_space(6.0);
                banner(
                    ui,
                    "Autorize uma sessão para consultar. Somente visualizar permite estas consultas de leitura.",
                    AMBER,
                );
            }
            if let Some((info, updated)) = &self.overview {
                ui.add_space(8.0);
                let device_title = format_device_name(&info.manufacturer, &info.model);
                let android_ver = if info.android.is_empty() {
                    "?"
                } else {
                    info.android.as_str()
                };
                let api_ver = if info.api.is_empty() {
                    "?"
                } else {
                    info.api.as_str()
                };
                egui::Frame::new()
                    .fill(ELEVATED)
                    .stroke(Stroke::new(1.0_f32, LINE_SOFT))
                    .corner_radius(10)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        let avail = ui.available_width().max(160.0);
                        ui.set_width(avail);
                        let updated_text =
                            format!("Atualizado há {} s", updated.elapsed().as_secs());
                        let right_w = ui
                            .painter()
                            .layout_no_wrap(updated_text.clone(), FontId::proportional(11.5), MUTED)
                            .size()
                            .x
                            + 12.0;
                        let left_w = (avail - right_w - 8.0).max(80.0);
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(left_w, 0.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        status_dot(ui, MINT, 8.0);
                                        ui.label(RichText::new(&device_title).size(15.5).strong());
                                        badge(ui, &format!("Android {android_ver}"), MINT);
                                        badge(ui, &format!("API {api_ver}"), MUTED);
                                    });
                                },
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(updated_text).size(11.5).color(MUTED),
                                    )
                                    .truncate(),
                                );
                            });
                        });
                    });
                ui.add_space(10.0);
                ui.columns(3, |cols| {
                    egui::Frame::new()
                        .fill(ELEVATED)
                        .stroke(Stroke::new(1.0_f32, LINE_SOFT))
                        .corner_radius(10)
                        .inner_margin(12)
                        .show(&mut cols[0], |ui| {
                            ui.set_width(ui.available_width().max(80.0));
                            ui.set_min_height(84.0);
                            section_heading(ui, VecIcon::Battery, "ENERGIA", MINT);
                            ui.add_space(4.0);
                            if let Some(percent) = info.battery {
                                let bat_color = if percent < LOW_BATTERY_PERCENT {
                                    RED
                                } else if percent < 40.0 {
                                    AMBER
                                } else {
                                    MINT
                                };
                                metric_bar(
                                    ui,
                                    "Bateria",
                                    &format!("{percent:.0}%"),
                                    percent / 100.0,
                                    bat_color,
                                );
                            } else {
                                ui.label(
                                    RichText::new("Bateria: indisponível")
                                        .size(12.5)
                                        .color(MUTED),
                                );
                            }
                            ui.add_space(4.0);
                            if let Some(charging) = info.charging {
                                ui.label(
                                    RichText::new(if charging {
                                        "Carregando"
                                    } else {
                                        "Não carregando"
                                    })
                                    .size(11.5)
                                    .color(if charging {
                                        MINT
                                    } else {
                                        MUTED
                                    }),
                                );
                            }
                            if let Some(temperature) = info.temperature {
                                ui.label(
                                    RichText::new(format!("Temperatura: {temperature:.1} °C"))
                                        .size(11.5)
                                        .color(MUTED),
                                );
                            }
                        });
                    for (col_idx, (icon, tag, label, value, color)) in [
                        (VecIcon::Cpu, "MEMÓRIA", "RAM disponível", info.ram, CYAN),
                        (
                            VecIcon::Storage,
                            "ARMAZENAMENTO",
                            "Espaço livre",
                            info.storage,
                            MINT,
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        egui::Frame::new()
                            .fill(ELEVATED)
                            .stroke(Stroke::new(1.0_f32, LINE_SOFT))
                            .corner_radius(10)
                            .inner_margin(12)
                            .show(&mut cols[col_idx + 1], |ui| {
                                ui.set_width(ui.available_width().max(80.0));
                                ui.set_min_height(84.0);
                                section_heading(ui, icon, tag, color);
                                ui.add_space(4.0);
                                if let Some((available, total)) = value {
                                    let fraction = if total > 0 {
                                        available as f32 / total as f32
                                    } else {
                                        0.0
                                    };
                                    metric_bar(
                                        ui,
                                        label,
                                        &format!(
                                            "{} / {}",
                                            files::size_label(available),
                                            files::size_label(total)
                                        ),
                                        fraction,
                                        color,
                                    );
                                } else {
                                    ui.label(
                                        RichText::new(format!("{label}: indisponível"))
                                            .size(12.5)
                                            .color(MUTED),
                                    );
                                }
                            });
                    }
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("RAM disponível inclui memória recuperável pelo Android. Armazenamento corresponde ao volume compartilhado, não ao espaço privado de cada app. Valores dependem do fabricante.")
                        .color(MUTED)
                        .size(12.0),
                );
                let mut tips = resource_tips(info).peekable();
                if tips.peek().is_some() {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Sugestões da última consulta").strong());
                    for tip in tips {
                        ui.label(RichText::new(tip).size(12.5).color(AMBER));
                    }
                }
                for warning in &info.warnings {
                    ui.add_space(4.0);
                    ui.colored_label(AMBER, warning);
                }
            }
        });
        ui.add_space(12.0);
        paired_cards_row(
            ui,
            "device_media_settings_row",
            self,
            |ui, app| {
                section_heading(ui, VecIcon::Phone, "MÍDIA E VOLUME", MINT);
                ui.add_space(6.0);
                let btn_w = ((ui.available_width() - 8.0) * 0.5).max(115.0);
                ui.add_enabled_ui(control, |ui| {
                    egui::Grid::new("device_media_grid")
                        .num_columns(2)
                        .min_col_width(btn_w)
                        .max_col_width(btn_w)
                        .spacing([8.0, 8.0])
                        .show(ui, |ui| {
                            for (index, (label, key)) in [
                                ("Anterior", Key::Previous),
                                ("Reproduzir / pausar", Key::PlayPause),
                                ("Próxima", Key::Next),
                                ("Parar mídia", Key::StopMedia),
                                ("Mudo", Key::Mute),
                                ("Volume −", Key::VolumeDown),
                                ("Volume +", Key::VolumeUp),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                if key_tile_button(ui, Vec2::new(btn_w, 36.0), label, key, MINT)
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
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Atua na sessão de mídia que o Android escolher; o app de mídia precisa aceitar a tecla. UHID usa relatórios físicos; Toque direto depende de INJECT_EVENTS.")
                        .size(12.0)
                        .color(MUTED),
                );
            },
            |ui, app| {
                section_heading(ui, VecIcon::Shield, "CONFIGURAÇÕES NO APARELHO", CYAN);
                ui.add_space(6.0);
                let btn_w = ((ui.available_width() - 8.0) * 0.5).max(115.0);
                ui.add_enabled_ui(control, |ui| {
                    egui::Grid::new("device_settings_grid")
                        .num_columns(2)
                        .min_col_width(btn_w)
                        .max_col_width(btn_w)
                        .spacing([8.0, 8.0])
                        .show(ui, |ui| {
                            for (index, setting) in Setting::ALL.into_iter().enumerate() {
                                if ui
                                    .add_sized(
                                        [btn_w, 36.0],
                                        egui::Button::new(setting.label())
                                            .fill(ELEVATED)
                                            .stroke(Stroke::new(1.0_f32, LINE))
                                            .corner_radius(9),
                                    )
                                    .clicked()
                                {
                                    app.input(DeviceCommand::Settings(setting));
                                }
                                if index % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Abre a tela para você decidir no Android. Não ativa Wi-Fi/Bluetooth, não concede acessibilidade e não altera preferências.")
                        .size(12.0)
                        .color(MUTED),
                );
            },
        );
        ui.add_space(12.0);
        card(ui, |ui| {
            let total_apps = self.launchers.len();
            let mut refresh_apps = false;
            let avail = ui.available_width().max(260.0);
            let left_w = (avail - 224.0).max(120.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.horizontal_wrapped(|ui| {
                            section_heading(
                                ui,
                                VecIcon::Grid,
                                "APLICATIVOS COM ÍCONE NO LANÇADOR",
                                MINT,
                            );
                        });
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            connected && !self.query_busy,
                            egui::Button::new("Carregar / atualizar aplicativos")
                                .fill(ELEVATED)
                                .stroke(Stroke::new(1.0_f32, LINE))
                                .min_size(Vec2::new(210.0, 34.0)),
                        )
                        .clicked()
                    {
                        refresh_apps = true;
                    }
                });
            });
            if refresh_apps {
                self.query_device(Query::Apps);
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new("Lista e favoritos valem só nesta sessão. Os identificadores do Android podem diferir dos nomes comerciais. Abrir exige controle autorizado.")
                    .size(12.0)
                    .color(MUTED),
            );
            if total_apps == 0 {
                if self.apps_loaded {
                    ui.colored_label(MUTED, "O Android não informou atividades do lançador.");
                }
                return;
            }
            ui.add_space(6.0);
            let filter_w = (ui.available_width() - 20.0).max(120.0);
            ui.add_enabled_ui(connected, |ui| {
                let output = singleline_input(
                    &mut self.app_filter,
                    "Buscar por pacote e atividade, em qualquer ordem",
                    filter_w,
                )
                .char_limit(1025)
                .show(ui);
                // Evite recuperar a busca de uma sessão anterior com Ctrl+Z.
                let mut state = output.state;
                state.clear_undoer();
                state.store(ui.ctx(), output.response.id);
            });
            let count = self.launchers.favorite_count();
            ui.horizontal_wrapped(|ui| {
                let only = self.launchers.favorites_only();
                if compact_pill_button(ui, "Todos", !only, MINT).clicked() {
                    self.launchers.set_favorites_only(false);
                }
                if compact_pill_button(ui, &format!("Favoritos · {count}"), only, AMBER).clicked()
                {
                    self.launchers.set_favorites_only(true);
                }
                let order = if self.launchers.descending() {
                    "Z → A"
                } else {
                    "A → Z"
                };
                if compact_pill_button(ui, order, false, MUTED)
                    .on_hover_text("Inverter ordem dos identificadores")
                    .clicked()
                {
                    self.launchers.reverse_order();
                }
                if (only || !self.app_filter.is_empty())
                    && compact_pill_button(ui, "Limpar filtros", false, MUTED).clicked()
                {
                    self.app_filter.clear();
                    self.launchers.set_favorites_only(false);
                    ui.ctx().request_repaint();
                }
                let found = self.launchers.filtered(&self.app_filter).1.len();
                badge(ui, &format!("{found} / {total_apps} atividades"), MUTED);
            });
            ui.add_space(6.0);
            let only = self.launchers.favorites_only();
            let (entries, matches, favorites) = self.launchers.filtered(&self.app_filter);
            let mut open = None;
            let mut toggle = None;
            egui::ScrollArea::vertical()
                .id_salt("launcher_list")
                .max_height(310.0)
                .show_rows(ui, 64.0, matches.len(), |ui, range| {
                    for &index in &matches[range] {
                        let app = &entries[index];
                        ui.push_id(app.component(), |ui| {
                            egui::Frame::new()
                                .fill(ELEVATED)
                                .stroke(Stroke::new(1.0_f32, LINE_SOFT))
                                .corner_radius(10)
                                .inner_margin(egui::Margin::symmetric(12, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width().max(120.0));
                                    ui.horizontal(|ui| {
                                        let favorite = favorites.contains(&index);
                                        if compact_pill_button(
                                            ui,
                                            if favorite { "Favorito" } else { "Favoritar" },
                                            favorite,
                                            AMBER,
                                        )
                                        .on_hover_text(if favorite {
                                            "Remover dos favoritos da sessão"
                                        } else {
                                            "Adicionar aos favoritos da sessão"
                                        })
                                        .clicked()
                                        {
                                            toggle = Some(index);
                                        }
                                        let text_w = (ui.available_width() - 168.0).max(80.0);
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(text_w, 36.0),
                                            Layout::top_down(Align::LEFT),
                                            |ui| {
                                                ui.spacing_mut().item_spacing.y = 2.0;
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(app.package()).strong(),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(app.component())
                                                            .size(11.0)
                                                            .color(MUTED),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(app.component());
                                            },
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if ui
                                                    .add_enabled(
                                                        control,
                                                        egui::Button::new(
                                                            RichText::new("Abrir")
                                                                .size(12.0)
                                                                .color(MINT),
                                                        )
                                                        .fill(MINT.gamma_multiply(0.12))
                                                        .stroke(Stroke::new(
                                                            1.0_f32,
                                                            MINT.gamma_multiply(0.35),
                                                        ))
                                                        .min_size(Vec2::new(60.0, 30.0)),
                                                    )
                                                    .clicked()
                                                {
                                                    open = Some(app.clone());
                                                }
                                                if compact_pill_button(
                                                    ui,
                                                    "Copiar ID",
                                                    false,
                                                    MUTED,
                                                )
                                                .clicked()
                                                {
                                                    ui.ctx().copy_text(app.package().into());
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(4.0);
                        });
                    }
                });
            if self.apps_loaded && matches.is_empty() {
                let message = if only && count == 0 {
                    "Selecione Todos e clique em Favoritar na atividade desejada."
                } else {
                    "Nenhuma atividade corresponde aos filtros."
                };
                ui.colored_label(MUTED, message);
            }
            if let Some(index) = toggle {
                self.launchers.toggle_favorite(index);
                ui.ctx().request_repaint();
            }
            if let Some(app) = open {
                self.input(DeviceCommand::Launch(app));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_sufficient_readings_give_no_tips() {
        assert_eq!(resource_tips(&Overview::default()).count(), 0);
        let info = Overview {
            battery: Some(20.0),
            ram: Some((512 << 20, 2 << 30)),
            storage: Some((1 << 30, 16 << 30)),
            ..Default::default()
        };
        assert_eq!(resource_tips(&info).count(), 0);
    }

    #[test]
    fn low_readings_combine_and_charging_suppresses_only_the_battery_tip() {
        let mut info = Overview {
            battery: Some(15.0),
            ram: Some((300 << 20, 2 << 30)),
            storage: Some((0, 16 << 30)),
            ..Default::default()
        };
        assert_eq!(resource_tips(&info).count(), 3);
        info.charging = Some(true);
        let tips = resource_tips(&info).collect::<Vec<_>>();
        assert_eq!(tips.len(), 2);
        assert!(tips.iter().any(|tip| tip.contains("Mínimo")));
        assert!(tips.iter().any(|tip| tip.contains("lote")));
    }
}
