//! Preparação de transportes, independente da autorização de espelhamento.
use super::*;

const PAIR_CODE_ID: &str = "connections_pair_code_input";
const ADDRESS_LIMIT: usize = 100;

fn address_input<'a>(field: &'a mut String, hint: &'a str, width: f32) -> egui::TextEdit<'a> {
    singleline_input(field, hint, width).char_limit(ADDRESS_LIMIT + 1)
}

fn parse_address(input: &str) -> Result<Endpoint, String> {
    // O campo retém um caractere extra para detectar colagens truncadas antes de trim().
    if input.chars().count() > ADDRESS_LIMIT {
        return Err("Endereço longo demais. Cole somente o IP e a porta do Android.".into());
    }
    Endpoint::parse(input)
}

fn address_feedback(ui: &mut egui::Ui, input: &str, parsed: &Result<Endpoint, String>) {
    if let Err(error) = parsed
        && !input.trim().is_empty()
    {
        let (message, color) =
            if input.trim_end().ends_with(':') && input.chars().count() <= ADDRESS_LIMIT {
                ("Digite a porta exibida no Android (1 a 65535).", MUTED)
            } else {
                (error.as_str(), AMBER)
            };
        ui.label(RichText::new(message).size(12.0).color(color));
    }
}

fn edit_port(field: &mut String, mut address: egui::text_edit::TextEditOutput, source: &Endpoint) {
    *field = source.connection_prefix();
    let cursor = egui::text::CCursor::new(field.len());
    address
        .state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(cursor)));
    address
        .state
        .store(&address.response.ctx, address.response.id);
    address.response.request_focus();
}

fn clear_pair_code_state(ctx: &egui::Context) {
    ctx.data_mut(|data| {
        data.remove::<egui::text_edit::TextEditState>(egui::Id::new(PAIR_CODE_ID));
    });
}

impl VectraApp {
    pub(super) fn submit_network(&mut self, action: NetworkAction) {
        if self.active.is_some() || self.busy || self.network_busy || self.consent {
            return;
        }
        match self.bridge.network(action) {
            Ok(()) => {
                self.pending_network_selection = None;
                self.network_busy = true;
                self.notice = None;
            }
            Err(error) => self.report(error, true),
        }
    }

    pub(super) fn record_network_outcome(&mut self, select: Option<String>) {
        if let Some(serial) = &select {
            self.recent_networks.record(serial, self.network_kind);
        }
        self.pending_network_selection =
            select.map(|serial| (serial, Instant::now() + Duration::from_secs(8)));
    }

    fn recent_networks_card(&mut self, ui: &mut egui::Ui, enabled: bool) {
        if self.recent_networks.entries().is_empty() {
            return;
        }
        let mut prefill = None;
        let mut remove = None;
        let mut clear = false;
        ui.add_space(12.0);
        card(ui, |ui| {
            small(ui, "CONEXÕES RECENTES");
            ui.add_space(4.0);
            ui.label(
                RichText::new("Endereços confirmados nesta execução. Preencha o campo e confira a porta antes de conectar.")
                    .size(12.0)
                    .color(MUTED),
            );
            for (endpoint, kind) in self.recent_networks.entries() {
                ui.push_id(endpoint, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let address = endpoint.to_string();
                        if ui
                            .add_enabled(enabled, egui::Button::new(address.as_str()))
                            .on_hover_text("Preencher endereço de conexão")
                            .clicked()
                        {
                            prefill = Some((address, *kind));
                        }
                        badge(ui, kind.label(), MUTED);
                        if ui
                            .button("Remover")
                            .on_hover_text("Retirar da lista sem desconectar o aparelho")
                            .clicked()
                        {
                            remove = Some(endpoint.clone());
                        }
                    });
                });
            }
            clear = ui.button("Limpar recentes").clicked();
        });
        if let Some((endpoint, kind)) = prefill {
            self.network_endpoint = endpoint;
            self.network_kind = kind;
            self.pending_network_selection = None;
            if kind == NetworkKind::BluetoothPan {
                crate::ai::scrub_string(&mut self.pair_code);
                clear_pair_code_state(ui.ctx());
            }
        }
        if clear {
            self.recent_networks.clear();
        } else if let Some(endpoint) = remove {
            self.recent_networks.remove(&endpoint);
        }
    }

    pub(super) fn network_page(&mut self, ui: &mut egui::Ui) {
        page_intro(
            ui,
            "Escolha como chegar ao seu Android.",
            "Conectar ou parear o transporte não inicia o espelhamento. A sessão ainda exige seu consentimento.",
        );
        if self.active.is_some() || self.busy {
            banner(
                ui,
                "Encerre a sessão antes de parear ou alterar o transporte. Os dispositivos também aparecem em Espelhamento.",
                AMBER,
            );
            ui.add_space(12.0);
        }
        if self.network_busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new("Aguardando resposta do Android / ADB…")
                        .color(MINT)
                        .size(13.0),
                );
            });
            ui.add_space(8.0);
        }
        let enabled = self.active.is_none()
            && !self.busy
            && !self.network_busy
            && !self.consent
            && self.tools.ready();
        card(ui, |ui| {
            small(ui, "TRANSPORTE DE REDE");
            ui.add_space(4.0);
            ui.add_enabled_ui(enabled, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if pill_choice(
                        ui,
                        "Wi-Fi / rede local",
                        self.network_kind == NetworkKind::Wifi,
                        MINT,
                    )
                    .clicked()
                    {
                        self.network_kind = NetworkKind::Wifi;
                        self.pending_network_selection = None;
                    }
                    if pill_choice(
                        ui,
                        "Bluetooth PAN · experimental",
                        self.network_kind == NetworkKind::BluetoothPan,
                        AMBER,
                    )
                    .clicked()
                    {
                        self.network_kind = NetworkKind::BluetoothPan;
                        crate::ai::scrub_string(&mut self.pair_code);
                        clear_pair_code_state(ui.ctx());
                        self.pending_network_selection = None;
                    }
                });
            });
            ui.add_space(6.0);
            if self.network_kind == NetworkKind::BluetoothPan {
                banner(
                    ui,
                    "Bluetooth comum não espelha a tela. Este modo usa ADB sobre uma rede IP Bluetooth PAN já configurada; depende do Windows, do Android e do adaptador. Pode ser lento ou indisponível. O app não configura nem comprova a rota física.",
                    AMBER,
                );
                ui.add_space(6.0);
                for (num, text) in [
                    (
                        "1",
                        "Pareie PC e celular nas configurações Bluetooth dos sistemas.",
                    ),
                    (
                        "2",
                        "No Android, ative compartilhamento de conexão por Bluetooth.",
                    ),
                    ("3", "No Windows, conecte à rede pessoal (PAN) do celular."),
                    (
                        "4",
                        "Com USB autorizado, ative o modo de compatibilidade abaixo.",
                    ),
                    (
                        "5",
                        "Informe o IP do celular na interface PAN e a porta 5555. Não use o IP do adaptador do PC.",
                    ),
                ] {
                    step_row(ui, num, AMBER, text, TEXT);
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Consulte o IP PAN nas propriedades da rede. Se o vídeo travar, reduza a taxa da próxima sessão. Para poupar mais banda, desative o áudio em Configuração.")
                        .size(12.0)
                        .color(MUTED),
                );
                ui.horizontal_wrapped(|ui| {
                    for (preset, label) in [
                        (VideoPreset::Minimum, "Mínimo · 1 Mb/s"),
                        (VideoPreset::Economy, "Econômico · 2 Mb/s"),
                    ] {
                        if ui
                            .add_enabled(
                                enabled,
                                egui::Button::new(label).selected(preset.matches(&self.options)),
                            )
                            .clicked()
                        {
                            preset.apply(&mut self.options);
                            self.report(
                                format!(
                                    "Próxima sessão · {} · {} px · {} FPS.",
                                    preset.label(),
                                    self.options.quality.settings().0,
                                    self.options.frame_rate.fps()
                                ),
                                false,
                            );
                        }
                    }
                });
                ui.hyperlink_to(
                    "Guia Microsoft para conectar a uma rede PAN",
                    "https://support.microsoft.com/en-us/windows/hardware/bluetooth/connect-to-a-bluetooth-network-in-windows",
                );
            } else {
                ui.label("Mantenha PC e Android na mesma rede local. No Android 11+, prefira Depuração sem fio e pareamento por código. Redes de convidados, isolamento de clientes e firewalls podem impedir a conexão.");
                ui.label(
                    RichText::new("O modo escolhido é um rótulo de uso: o Windows decide a rota IP. O VectraSCG não cria hotspot, abre portas no roteador nem configura Bluetooth automaticamente.")
                        .size(12.0)
                        .color(MUTED),
                );
            }
        });
        ui.add_space(12.0);
        if self.network_kind != NetworkKind::BluetoothPan {
            card(ui, |ui| {
                badge(ui, "Wi-Fi sem cabo · Android 11+", MINT);
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Parear este PC por código")
                        .size(17.5)
                        .strong(),
                );
                ui.label(
                    RichText::new("No Android: Opções do desenvolvedor > Depuração sem fio > Parear dispositivo com código. Digite o IP:porta de PAREAMENTO e os 6 dígitos exibidos. O código expira; deixe essa tela aberta no celular.")
                        .color(MUTED),
                );
                ui.add_space(6.0);
                ui.add_enabled_ui(enabled, |ui| {
                    let address = ui
                        .horizontal_wrapped(|ui| {
                            let address = ui
                                .vertical(|ui| {
                                    small(ui, "IP:PORTA DE PAREAMENTO");
                                    address_input(
                                        &mut self.pair_endpoint,
                                        "192.168.1.20:37123",
                                        240.0,
                                    )
                                    .id(egui::Id::new("connections_pair_endpoint"))
                                    .show(ui)
                                })
                                .inner;
                            ui.vertical(|ui| {
                                small(ui, "CÓDIGO DE 6 DÍGITOS");
                                let code_out =
                                    singleline_input(&mut self.pair_code, "000000", 135.0)
                                        .id(egui::Id::new(PAIR_CODE_ID))
                                        .password(true)
                                        // Um dígito excedente deve invalidar a colagem, sem enviar só os seis primeiros.
                                        .char_limit(7)
                                        .show(ui);
                                let mut code_state = code_out.state;
                                code_state.clear_undoer();
                                code_state.store(ui.ctx(), code_out.response.id);
                            });
                            address
                        })
                        .inner;
                    let pair = parse_address(&self.pair_endpoint);
                    address_feedback(ui, &self.pair_endpoint, &pair);
                    let valid_code = PairingCode::is_valid(&self.pair_code);
                    if !valid_code && !self.pair_code.is_empty() {
                        ui.label(
                            RichText::new("O código precisa de 6 dígitos de 0 a 9, sem espaços.")
                                .size(12.0)
                                .color(AMBER),
                        );
                    }
                    if self.pair_endpoint.trim().is_empty()
                        && let Ok(connection) = parse_address(&self.network_endpoint)
                        && ui
                            .button("Usar IP da conexão")
                            .on_hover_text("Digite a porta do diálogo de pareamento.")
                            .clicked()
                    {
                        edit_port(&mut self.pair_endpoint, address, &connection);
                    }
                    ui.add_space(6.0);
                    if primary_button(
                        ui,
                        enabled && pair.is_ok() && valid_code,
                        "Parear este PC",
                        190.0,
                    )
                    .clicked()
                    {
                        let action = pair.and_then(|endpoint| {
                            clear_pair_code_state(ui.ctx());
                            PairingCode::parse(std::mem::take(&mut self.pair_code))
                                .map(|code| NetworkAction::Pair { endpoint, code })
                        });
                        match action {
                            Ok(action) => self.submit_network(action),
                            Err(error) => self.report(error, true),
                        }
                    }
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Parear cria confiança persistente no Android. O código é enviado pela entrada privada do ADB, não aparece na linha de comando e não é salvo no histórico. Para revogar, esqueça este PC em Depuração sem fio no celular.")
                        .size(12.0)
                        .color(MUTED),
                );
            });
            ui.add_space(12.0);
        }
        card(ui, |ui| {
            badge(ui, "Conectar endereço", MINT);
            ui.add_space(4.0);
            ui.label(
                RichText::new("Conectar pelo endereço do celular")
                    .size(17.5)
                    .strong(),
            );
            ui.label(
                RichText::new(if self.network_kind == NetworkKind::BluetoothPan {
                    "Use o IP do celular na rede PAN. ADB TCP/IP precisa estar ativo; o pareamento Bluetooth não concede autorização ADB."
                } else {
                    "Na tela principal de Depuração sem fio, copie o IP e a porta de CONEXÃO. Essa porta normalmente é diferente da porta de pareamento. No modo legado preparado por USB, use a porta 5555."
                })
                .color(MUTED),
            );
            ui.add_space(6.0);
            ui.add_enabled_ui(enabled, |ui| {
                let (address, connection) = ui.horizontal_wrapped(|ui| {
                    let address = address_input(&mut self.network_endpoint, "192.168.1.20:38457", 290.0)
                        .id(egui::Id::new("connections_network_endpoint"))
                        .show(ui);
                    let connection = parse_address(&self.network_endpoint);
                    let submit = ui.is_enabled()
                        && address.response.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    if (primary_button(ui, enabled && connection.is_ok(), "Conectar transporte", 185.0).clicked() || submit)
                        && let Ok(endpoint) = &connection
                    {
                        self.submit_network(NetworkAction::Connect {
                            endpoint: endpoint.clone(),
                            kind: self.network_kind,
                        });
                    }
                    (address, connection)
                }).inner;
                address_feedback(ui, &self.network_endpoint, &connection);
                let mut prefix_source = None;
                if let Ok(endpoint) = &connection
                    && ui.button("Alterar porta").on_hover_text("Manter o IP e digitar a nova porta de conexão").clicked()
                {
                    prefix_source = Some(endpoint);
                }
                let pair = parse_address(&self.pair_endpoint);
                if self.network_kind == NetworkKind::Wifi && let Ok(pair) = &pair {
                    if self.network_endpoint.trim().is_empty() {
                        if ui.button("Usar IP do pareamento")
                            .on_hover_text("Preencher só o IP. Digite a porta indicada na tela principal de Depuração sem fio.")
                            .clicked()
                        {
                            prefix_source = Some(pair);
                        }
                    } else if connection.as_ref() == Ok(pair) {
                        ui.label(RichText::new("Esse endereço repete a porta de pareamento. Confira a porta na tela principal de Depuração sem fio.").size(12.0).color(AMBER));
                    } else if let Ok(endpoint) = &connection && !pair.same_host(endpoint) {
                        ui.label(RichText::new("O IP ou a interface difere do pareamento. Confira se o destino é o celular desejado.").size(12.0).color(AMBER));
                    }
                }
                if let Some(source) = prefix_source {
                    edit_port(&mut self.network_endpoint, address, source);
                    self.pending_network_selection = None;
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("Depois da conexão, selecione o aparelho abaixo e clique Autorizar sessão. Portas podem mudar após reinício ou troca de rede. Sem configuração/autorização prévia, uma tela quebrada continua sendo um impedimento.")
                    .size(12.0)
                    .color(MUTED),
            );
        });
        self.recent_networks_card(ui, enabled && !self.network_busy);
        ui.add_space(12.0);
        card(ui, |ui| {
            small(ui, "DISPOSITIVOS DETECTADOS");
            ui.add_space(4.0);
            if self.devices.is_empty() {
                ui.label(
                    RichText::new(
                        "Nenhum dispositivo encontrado. Use um cabo USB ou configure a conexão acima.",
                    )
                    .color(MUTED),
                );
            }
            ui.add_enabled_ui(enabled, |ui| {
                let old_selection = self.selected.clone();
                for device in &self.devices {
                    let is_selected = self.selected.as_deref() == Some(device.serial.as_str());
                    let state_color = if device.state == DeviceState::Ready {
                        MINT
                    } else {
                        AMBER
                    };
                    let row_resp = egui::Frame::new()
                        .fill(if is_selected {
                            MINT.gamma_multiply(0.10)
                        } else {
                            ELEVATED
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if is_selected {
                                MINT.gamma_multiply(0.45)
                            } else {
                                LINE
                            },
                        ))
                        .corner_radius(10)
                        .inner_margin(egui::Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            let avail = ui.available_width().max(140.0);
                            ui.set_width(avail);
                            let serial_galley = ui.painter().layout_no_wrap(
                                device.serial.clone(),
                                FontId::proportional(11.5),
                                MUTED,
                            );
                            let serial_w = serial_galley.size().x.min(avail * 0.36).max(60.0);
                            let left_w = (avail - serial_w - 12.0).max(80.0);
                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(left_w, 0.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            status_dot(ui, state_color, 8.0);
                                            ui.label(RichText::new(&device.model).strong());
                                            badge(ui, device.transport.label(), MINT);
                                            badge(ui, device.state.label(), state_color);
                                        });
                                    },
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&device.serial).size(11.5).color(MUTED),
                                        )
                                        .truncate(),
                                    );
                                });
                            });
                        })
                        .response
                        .interact(Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if row_resp.clicked() {
                        self.selected = Some(device.serial.clone());
                        self.pending_network_selection = None;
                    }
                    ui.add_space(4.0);
                }
                if old_selection != self.selected {
                    self.tcp_consent = false;
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let device = self.selected_device();
                    let can_auth = device
                        .as_ref()
                        .is_some_and(|d| d.state == DeviceState::Ready);
                    if primary_button(ui, can_auth, "Autorizar sessão", 185.0).clicked() {
                        self.request_consent();
                    }
                    if ui
                        .add_enabled(
                            device
                                .as_ref()
                                .is_some_and(|d| matches!(d.transport, Transport::Network(_))),
                            egui::Button::new("Desconectar transporte")
                                .fill(ELEVATED)
                                .stroke(Stroke::new(1.0_f32, LINE))
                                .min_size(Vec2::new(175.0, 38.0)),
                        )
                        .clicked()
                        && let Some(device) = device
                    {
                        self.submit_network(NetworkAction::Disconnect {
                            serial: device.serial,
                        });
                    }
                });
            });
        });
        ui.add_space(12.0);
        card(ui, |ui| {
            badge(
                ui,
                "Compatibilidade · Android antigo / Bluetooth PAN",
                AMBER,
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("Preparar ADB de rede usando USB")
                    .size(17.5)
                    .strong(),
            );
            banner(
                ui,
                "Este modo reinicia o ADB do celular para escutar na porta TCP 5555 e não garante criptografia TLS. Pode ficar ativo mesmo após fechar o VectraSCG e expor depuração em outras interfaces do celular. Use somente uma rede confiável. O pareamento Bluetooth não substitui a autorização ADB.",
                AMBER,
            );
            ui.add_space(6.0);
            ui.label("Primeiro conecte e autorize o aparelho por USB, selecione-o na lista acima e marque a autorização. Depois informe o IP do celular na rede escolhida. Prefira o pareamento moderno por código no Wi-Fi quando disponível.");
            ui.add_enabled_ui(enabled, |ui| {
                ui.checkbox(&mut self.tcp_consent, "Autorizo ativar ADB TCP/IP no aparelho USB selecionado e entendo que devo desativá-lo depois.");
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let device = self.selected_device();
                    let usb_ready = device.as_ref().is_some_and(|d| d.transport == Transport::Usb && d.state == DeviceState::Ready);
                    if ui
                        .add_enabled(
                            usb_ready && self.tcp_consent,
                            egui::Button::new("Ativar ADB TCP/IP por USB")
                                .min_size(Vec2::new(190.0, 36.0)),
                        )
                        .clicked()
                        && let Some(device) = device.clone()
                    {
                        self.tcp_consent = false;
                        self.submit_network(NetworkAction::EnableTcp {
                            usb_serial: device.serial,
                        });
                    }
                    if ui
                        .add_enabled(
                            device.as_ref().is_some_and(|d| d.state == DeviceState::Ready),
                            egui::Button::new("Desativar ADB TCP/IP")
                                .min_size(Vec2::new(170.0, 36.0)),
                        )
                        .clicked()
                        && let Some(device) = device
                    {
                        self.submit_network(NetworkAction::DisableTcp {
                            serial: device.serial,
                        });
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("Desativar envia o retorno do ADB legado ao modo USB e pode derrubar a rede. Se a conexão já caiu, reconecte por USB ou reinicie o Android. A depuração sem fio moderna e o pareamento Bluetooth são gerenciados separadamente nos sistemas.")
                    .size(12.0)
                    .color(MUTED),
            );
        });
        ui.add_space(12.0);
        ui.hyperlink_to(
            "Guia oficial Android: depuração por Wi-Fi",
            "https://developer.android.com/tools/adb#wireless-android11-command-line",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_address_cannot_hide_a_suffix_after_the_widget_limit() {
        let ctx = egui::Context::default();
        let mut field = String::new();
        let pasted = format!("{:<ADDRESS_LIMIT$} extra", "192.168.1.20:5555");
        for events in [vec![], vec![egui::Event::Paste(pasted)]] {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.add(address_input(&mut field, "", 290.0)).request_focus();
                    });
                },
            );
        }
        assert_eq!(field.len(), ADDRESS_LIMIT + 1);
        assert!(parse_address(&field[..ADDRESS_LIMIT]).is_ok());
        assert!(parse_address(&field).is_err());
    }

    #[test]
    fn changing_port_keeps_the_interface_and_focus_but_requires_a_new_port() {
        let ctx = egui::Context::default();
        let mut field = "[fe80::1%3]:37001".to_owned();
        let source = parse_address(&field).unwrap();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let address = address_input(&mut field, "", 290.0).show(ui);
                let id = address.response.id;
                edit_port(&mut field, address, &source);
                assert!(ctx.memory(|memory| memory.has_focus(id)));
            });
        });
        assert_eq!(field, "[fe80::1%3]:");
        assert!(parse_address(&field).is_err());
    }
}
