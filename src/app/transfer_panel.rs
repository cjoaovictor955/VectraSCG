use super::*;

impl VectraApp {
    pub(super) fn files_page(&mut self, ui: &mut egui::Ui) {
        page_intro(
            ui,
            "Arquivos no seu Android",
            "Solte arquivos ou pastas neste painel. As cópias ficam em uma pasta exclusiva por envio; os originais continuam no PC.",
        );
        let enabled = self.active.as_ref().is_some_and(|active| !active.read_only) && !self.busy;
        card(ui, |ui| {
            section_heading(
                ui,
                VecIcon::Upload,
                "ENVIO PARA O ARMAZENAMENTO COMPARTILHADO",
                MINT,
            );
            ui.add_space(6.0);
            ui.add_enabled_ui(enabled, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Destino dos envios deste painel")
                                .size(12.0)
                                .color(MUTED),
                        );
                        egui::ComboBox::from_id_salt("transfer_destination")
                            .selected_text(self.destination.label())
                            .width(ui.available_width().min(220.0))
                            .show_ui(ui, |ui| {
                                for folder in [
                                    Destination::Downloads,
                                    Destination::Pictures,
                                    Destination::Documents,
                                ] {
                                    ui.selectable_value(
                                        &mut self.destination,
                                        folder,
                                        folder.label(),
                                    );
                                }
                            });
                    });
                    ui.vertical(|ui| {
                        ui.add_space(18.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Selecionar arquivos…")
                                        .color(if enabled { MINT } else { MUTED })
                                        .strong(),
                                )
                                .fill(if enabled {
                                    MINT.gamma_multiply(0.12)
                                } else {
                                    Color32::from_rgb(24, 29, 38)
                                })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if enabled {
                                        MINT.gamma_multiply(0.35)
                                    } else {
                                        LINE
                                    },
                                ))
                                .min_size(Vec2::new(170.0, 36.0)),
                            )
                            .clicked()
                        {
                            self.pick_files = true;
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    let input_w = (ui.available_width() - 150.0).max(160.0);
                    let response = ui.add(singleline_input(
                        &mut self.file_path,
                        "Caminho absoluto de arquivo ou pasta no PC",
                        input_w,
                    ));
                    let enter = enabled
                        && response.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui
                        .add(
                            egui::Button::new("Adicionar à fila")
                                .fill(ELEVATED)
                                .stroke(Stroke::new(1.0_f32, LINE))
                                .min_size(Vec2::new(138.0, 36.0)),
                        )
                        .clicked()
                        || enter
                    {
                        let path = self.file_path.trim().trim_matches('"').to_owned();
                        if !path.is_empty() && self.upload(vec![PathBuf::from(path)]) {
                            self.file_path.clear();
                        }
                    }
                });
            });
            if !enabled {
                ui.add_space(6.0);
                banner(
                    ui,
                    "Inicie uma sessão de controle para copiar arquivos.",
                    AMBER,
                );
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new("O painel copia APK como arquivo; não instala aplicativos. Links/junções são recusados. Limite por lote: 10.000 entradas e 32 níveis de pastas.")
                    .color(MUTED)
                    .size(12.0),
            );
        });
        ui.add_space(12.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                badge(ui, "Via scrcpy", MUTED);
                ui.label(RichText::new("Arrastar diretamente na imagem").strong());
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("A área de vídeo usa o envio nativo do scrcpy: arquivos comuns vão para /sdcard/Download; APKs solicitam instalação. Esse caminho pode substituir arquivos com o mesmo nome e não usa a fila abaixo. Para só copiar, com pastas exclusivas e cancelamento, solte neste painel.")
                    .color(MUTED),
            );
        });
        ui.add_space(12.0);
        let rows = self
            .transfer_store
            .as_ref()
            .map(|store| store.snapshot())
            .unwrap_or_default();
        let summary = files::TransferSummary::from_rows(&rows);
        let paused = self
            .transfer_store
            .as_ref()
            .is_some_and(|store| store.is_paused());
        ui.label(format!(
            "Histórico atual · Arquivos confirmados ({}) · {} · Falhas ({}) · Cancelamentos ({})",
            summary.files,
            files::size_label(summary.copied),
            summary.failed,
            summary.cancelled,
        ));
        ui.horizontal_wrapped(|ui| {
            for (filter, label, count) in [
                (TransferFilter::All, "Todos", rows.len()),
                (TransferFilter::Active, "Em andamento", summary.active),
                (TransferFilter::Done, "Concluídos", summary.done),
                (
                    TransferFilter::Problems,
                    "Falhas / cancelados",
                    summary.failed + summary.cancelled,
                ),
            ] {
                ui.selectable_value(
                    &mut self.transfer_filter,
                    filter,
                    format!("{label} ({count})"),
                );
            }
        });
        ui.horizontal_wrapped(|ui| {
            small(ui, "FILA E HISTÓRICO DA SESSÃO");
            if summary.can_control && let Some(store) = &self.transfer_store {
                let label = if paused { "Retomar fila" } else { "Pausar fila" };
                if compact_pill_button(ui, label, paused, MINT)
                    .on_hover_text("A pausa vale para todos os lotes desta fila e começa depois da operação atual. O temporizador da sessão continua.")
                    .clicked()
                {
                    store.set_paused(!paused);
                    ui.ctx().request_repaint();
                }
            }
            if summary.can_control
                && ui
                    .add(
                        egui::Button::new(RichText::new("Cancelar envios deste painel").color(RED))
                            .fill(RED.gamma_multiply(0.12))
                            .stroke(Stroke::new(1.0_f32, RED.gamma_multiply(0.35))),
                    )
                    .clicked()
                && let Some(store) = &self.transfer_store
            {
                store.cancel_all();
                ui.ctx().request_repaint();
            }
            if rows.len() > summary.active
                && compact_pill_button(ui, "Limpar registros encerrados", false, MUTED)
                    .on_hover_text("Remove todos os registros de conclusão, falha e cancelamento, inclusive os ocultos pelo filtro. Os arquivos permanecem no PC e no Android.")
                    .clicked()
                && let Some(store) = &self.transfer_store
            {
                store.clear_finished();
            }
        });
        if paused {
            ui.label(
                RichText::new("Pausa ativada. A operação em curso pode terminar. O temporizador da sessão continua.")
                    .size(12.0)
                    .color(AMBER),
            );
        }
        ui.label(
            RichText::new("Cancele um envio pelo botão do lote ou cancele todos pelo botão acima. Arquivos já copiados ou parciais podem permanecer no destino.")
                .size(11.5)
                .color(MUTED),
        );
        ui.add_space(6.0);
        if rows.is_empty() {
            card(ui, |ui| {
                paint_vector_drop_zone(ui, enabled);
            });
        }
        let mut visible = rows
            .iter()
            .rev()
            .filter(|row| self.transfer_filter.matches(row.status))
            .peekable();
        if !rows.is_empty() && visible.peek().is_none() {
            ui.label("Nenhum envio corresponde ao filtro.");
        }
        for row in visible {
            ui.push_id((self.bridge.generation(), row.id), |ui| {
                let status_color = match row.status {
                    Status::Done => MINT,
                    Status::Failed | Status::Cancelled => RED,
                    _ => AMBER,
                };
                card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if row.status.active() && !paused {
                            ui.spinner();
                        } else if !row.status.active() {
                            let (sr, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            paint_vec_icon(
                                ui.painter(),
                                sr,
                                match row.status {
                                    Status::Done => VecIcon::Check,
                                    _ => VecIcon::Alert,
                                },
                                status_color,
                            );
                        }
                        ui.label(RichText::new(&row.title).strong());
                        if row.status.active() && row.cancellation_requested() {
                            badge(ui, "Cancelamento solicitado", AMBER);
                        } else {
                            let label = if paused && row.status.active() {
                                "Pausa ativada"
                            } else {
                                row.status.label()
                            };
                            badge(ui, label, status_color);
                            if row.status.active() {
                                // O histórico pode mudar entre pressionar e soltar o botão.
                                let cancel = ui
                                    .scope_builder(
                                        egui::UiBuilder::new().id((
                                            "transfer_cancel",
                                            self.bridge.generation(),
                                            row.id,
                                        )),
                                        |ui| {
                                            compact_pill_button(
                                                ui,
                                                "Cancelar este envio",
                                                false,
                                                RED,
                                            )
                                        },
                                    )
                                    .inner;
                                if cancel
                                    .on_hover_text("Preserva os outros envios da fila.")
                                    .clicked()
                                    && let Some(store) = &self.transfer_store
                                    && store.cancel(row.id)
                                {
                                    ui.ctx().request_repaint();
                                }
                            }
                        }
                    });
                    if row.files > 0 {
                        ui.add_space(4.0);
                        let file_count =
                            format!("{} / {} arquivos confirmados", row.done, row.files);
                        if row.bytes > 0 {
                            metric_bar(
                                ui,
                                &file_count,
                                &format!(
                                    "{} / {}",
                                    files::size_label(row.copied),
                                    files::size_label(row.bytes)
                                ),
                                row.copied as f32 / row.bytes as f32,
                                status_color,
                            )
                            .on_hover_text(
                                "A barra considera os bytes dos arquivos já confirmados pelo ADB.",
                            );
                        } else {
                            metric_bar(
                                ui,
                                &file_count,
                                "0 B",
                                row.done as f32 / row.files as f32,
                                status_color,
                            )
                            .on_hover_text(
                                "Lote de arquivos vazios. A barra considera os arquivos confirmados.",
                            );
                        }
                        ui.horizontal_wrapped(|ui| {
                            if row.done < row.files {
                                let remaining = row.files - row.done;
                                let unit = if remaining == 1 { "arquivo" } else { "arquivos" };
                                ui.label(
                                    RichText::new(format!(
                                        "Sem confirmação · {remaining} {unit} · {}",
                                        files::size_label(row.bytes.saturating_sub(row.copied))
                                    ))
                                    .size(12.0)
                                    .color(status_color),
                                );
                            }
                            if let Some(rate) = row.confirmed_rate() {
                                let speed = if rate == 0 { "< 1 B".to_owned() } else { files::size_label(rate) };
                                ui.label(
                                    RichText::new(format!("Média do lote · {speed}/s"))
                                        .size(12.0)
                                        .color(MUTED),
                                )
                                .on_hover_text("Bytes confirmados divididos pelo tempo de envio desses arquivos via ADB. Exclui espera na fila, pausas e arquivos em trânsito.");
                            }
                        });
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new(&row.detail).size(12.0).color(MUTED));
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        if compact_pill_button(ui, "Copiar destino", false, MINT).clicked() {
                            ui.ctx().copy_text(row.destination.clone());
                        }
                        let path_w = ui.available_width().max(60.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(path_w, 25.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&row.destination).size(12.0).color(MUTED),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                    });
                });
                ui.add_space(8.0);
            });
        }
    }
}
