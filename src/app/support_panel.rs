use super::*;
use serde_json::{Value, json};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum TransferFilter {
    #[default]
    All,
    Active,
    Done,
    Problems,
}
impl TransferFilter {
    pub(super) fn matches(self, status: Status) -> bool {
        match self {
            Self::All => true,
            Self::Active => status.active(),
            Self::Done => status == Status::Done,
            Self::Problems => matches!(status, Status::Failed | Status::Cancelled),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QuickAction {
    Page(Page),
    History,
    Ai,
    CopyDiagnostics,
}

const QUICK_ACTIONS: &[(QuickAction, &str, &str)] = &[
    (
        QuickAction::Page(Page::Mirror),
        "Espelhamento",
        "tela video celular",
    ),
    (
        QuickAction::Page(Page::Device),
        "Central do Android",
        "apps bateria armazenamento",
    ),
    (
        QuickAction::Page(Page::Files),
        "Transferências",
        "transferencias arquivos copiar",
    ),
    (
        QuickAction::Page(Page::Connections),
        "Conexões",
        "conexoes usb wifi bluetooth parear",
    ),
    (
        QuickAction::Page(Page::Commands),
        "Ações rápidas",
        "acoes comandos atalhos",
    ),
    (
        QuickAction::Page(Page::Settings),
        "Configuração",
        "configuracao preferencias codec h264 h265 hevc av1 vp8 vp9 fps bitrate fluidez qualidade resolucao economia minimo leitura energia bateria tela apagada apagar fisica temporizador poupar instalar ferramentas adb scrcpy",
    ),
    (
        QuickAction::Page(Page::Broken),
        "Tela quebrada",
        "ajuda suporte reparo",
    ),
    (
        QuickAction::Page(Page::Privacy),
        "Privacidade",
        "permissoes seguranca",
    ),
    (
        QuickAction::History,
        "Abrir histórico",
        "historico atividade eventos erros",
    ),
    (
        QuickAction::Ai,
        "Abrir Central de IA",
        "api conversa modelos",
    ),
    (
        QuickAction::CopyDiagnostics,
        "Copiar diagnóstico técnico",
        "diagnostico suporte json copiar",
    ),
];

pub(super) struct QuickSearch {
    query: String,
    focus: bool,
    selected: usize,
}

fn fold_pt(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars().flat_map(|c| c.to_lowercase()) {
        out.push(match ch {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            '\u{300}'..='\u{303}' | '\u{308}' | '\u{327}' | '-' | '‑' | '‐' | '.' => continue,
            'ç' => 'c',
            other => other,
        });
    }
    out
}

fn quick_matches(query: &str) -> impl Iterator<Item = (QuickAction, &'static str)> {
    static INDEX: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let index = INDEX.get_or_init(|| {
        QUICK_ACTIONS
            .iter()
            .map(|(_, label, keywords)| fold_pt(&format!("{label} {keywords}")))
            .collect()
    });
    let folded = fold_pt(query);
    let only_punctuation = !query.trim().is_empty() && folded.trim().is_empty();
    QUICK_ACTIONS
        .iter()
        .zip(index)
        .filter_map(move |(&(action, label, _), entry)| {
            (!only_punctuation && folded.split_whitespace().all(|word| entry.contains(word)))
                .then_some((action, label))
        })
}

impl VectraApp {
    pub(super) fn navigate_to(&mut self, page: Page) {
        self.page = page;
        self.tcp_consent = false;
        if page != Page::Connections {
            crate::ai::scrub_string(&mut self.pair_code);
        }
    }

    fn can_open_quick_search(&self) -> bool {
        !self.consent && !self.show_mcp && !self.show_designs && !self.view.compact && !self.ai.open
    }

    pub(super) fn open_quick_search(&mut self) {
        if self.can_open_quick_search() {
            self.quick_search = Some(QuickSearch {
                query: String::new(),
                focus: true,
                selected: 0,
            });
        }
    }

    pub(super) fn quick_search_dialog(&mut self, ctx: &egui::Context) {
        if !self.can_open_quick_search() {
            self.quick_search = None;
            return;
        }
        let Some(search) = self.quick_search.as_mut() else {
            return;
        };
        let modal_id = egui::Id::new("quick_search");
        let modal = egui::Modal::new(modal_id)
            .area(
                egui::Modal::default_area(modal_id)
                    .default_height(510.0)
                    .fade_in(false),
            )
            .show(ctx, |ui| {
                let width = (ctx.content_rect().width() - 64.0).clamp(200.0, 460.0);
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.heading("Busca rápida");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Fechar").clicked() {
                            ui.close();
                        }
                    });
                });
                let input_id = egui::Id::new("quick_search_query");

                let focused = ui.memory(|memory| memory.has_focus(input_id));
                let pressed = |key| {
                    focused && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key))
                };
                let submit = pressed(egui::Key::Enter);
                let up = pressed(egui::Key::ArrowUp);
                let down = pressed(egui::Key::ArrowDown);
                if up || down {
                    // A navegação espacial do egui é agendada antes do consumo da tecla.
                    ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
                }
                let input = ui.add(
                    egui::TextEdit::singleline(&mut search.query)
                        .id(input_id)
                        .char_limit(96)
                        .desired_width(width)
                        .hint_text("Busque uma página ou ação local"),
                );
                if !ui.is_sizing_pass() && std::mem::take(&mut search.focus) {
                    input.request_focus();
                }
                ui.label(
                    RichText::new("Selecione com as setas · Enter abre · Esc fecha")
                        .size(12.0)
                        .color(MUTED),
                );
                let matches: Vec<_> = quick_matches(&search.query).collect();
                if input.changed() || search.selected >= matches.len() {
                    search.selected = 0;
                }
                if matches.is_empty() {
                    ui.label("Nenhum resultado.");
                    return None;
                }
                if up {
                    search.selected = search.selected.checked_sub(1).unwrap_or(matches.len() - 1);
                } else if down {
                    search.selected = (search.selected + 1) % matches.len();
                }
                if submit {
                    return Some(matches[search.selected].0);
                }
                egui::ScrollArea::vertical()
                    .id_salt("quick_search_results")
                    .max_height((ctx.content_rect().height() - 150.0).clamp(90.0, 400.0))
                    .show(ui, |ui| {
                        let btn_w = ui.available_width().max(120.0);
                        for (index, (action, label)) in matches.into_iter().enumerate() {
                            let selected = search.selected == index;
                            let response = ui.add_sized(
                                [btn_w, 28.0],
                                egui::Button::new(label).selected(selected),
                            );
                            if selected && (up || down || input.changed() || input.gained_focus()) {
                                response.scroll_to_me(None);
                            }
                            if response.clicked() {
                                return Some(action);
                            }
                        }
                        None
                    })
                    .inner
            });
        if modal.should_close() {
            self.quick_search = None;
            return;
        }
        if let Some(action) = modal.inner {
            self.quick_search = None;
            match action {
                QuickAction::Page(page) => self.navigate_to(page),
                QuickAction::History => self.show_activity = true,
                QuickAction::Ai => {
                    self.navigate_to(Page::Settings);
                    self.ai.open = true;
                }
                QuickAction::CopyDiagnostics => {
                    ctx.copy_text(
                        serde_json::to_string_pretty(&self.diagnostics())
                            .expect("diagnóstico JSON"),
                    );
                    self.report("Diagnóstico técnico copiado.", false);
                }
            }
            ctx.request_repaint();
        }
    }

    pub(super) fn diagnostics(&self) -> Value {
        // Lista permitida: não serialize estruturas que carreguem serial, rede ou logs.
        let read_only = self
            .active
            .as_ref()
            .map_or(self.options.read_only, |a| a.read_only);
        let tool_state = match self.tool_setup {
            ToolSetup::Checking => "checking",
            ToolSetup::Installing => "installing",
            ToolSetup::Failed(_) => "failed",
            ToolSetup::Idle if self.tools.ready() => "ready",
            ToolSetup::Idle => "missing",
        };
        json!({
            "version":env!("CARGO_PKG_VERSION"),"platform":std::env::consts::OS,
            "architecture":std::env::consts::ARCH,"renderer":"Glow/OpenGL",
            "tools":{"adb":self.tools.adb.is_some(),"scrcpy":self.tools.scrcpy.is_some(),"state":tool_state},
            "requested_settings":{
                "max_size":self.options.quality.settings().0,
                "max_fps":self.options.frame_rate.fps(),
                "bitrate_mbps":self.options.target_mbps(),
                "codec":self.options.codec.label(),
                "audio":self.options.audio,
                "screen_off":!read_only && self.options.screen_off,
                "stay_awake":!read_only && self.options.stay_awake,
                "no_power_on":read_only || self.options.no_power_on,
                "session_limit_seconds":self.options.session_limit.map(|limit|limit.as_secs())
            },
            "devices":{"listed":self.devices.len(),"ready":self.devices.iter().filter(|d|d.state==DeviceState::Ready).count()},
            "session":{"active":self.active.is_some(),"read_only":self.active.as_ref().map(|s|s.read_only),"preparing":self.busy,"input_denied":self.input_denied},
            "video":self.video_size.as_ref().map(|s|json!({"width":s.width,"height":s.height})),
            "frame_counter": self.frames.current(Instant::now()).map(|sample| json!({
                "fps": sample.fps, "skipped": sample.skipped
            })),
            "view":{"compact":self.view.compact,"pinned":self.view.pinned,"fullscreen":self.view.fullscreen},
            "mcp":{"enabled":self.mcp.is_some(),"android":self.remote_permissions.enabled,"screen":self.remote_permissions.screen,"files":self.remote_permissions.files},
            "history":{"entries":self.logs.len(),"errors":self.logs.iter().filter(|l|l.error).count()},
            "privacy":"Sem serial, IP, caminhos, logs brutos, aplicativos ou conteúdo Android."
        })
    }
    pub(super) fn page_shortcuts(&mut self, ctx: &egui::Context) {
        if !self.can_open_quick_search() {
            return;
        }
        let ctrl = egui::Modifiers {
            ctrl: true,
            ..Default::default()
        };
        if ctx.input_mut(|input| input.consume_key(ctrl, egui::Key::K)) {
            if self.quick_search.is_some() {
                self.quick_search = None;
            } else {
                self.open_quick_search();
            }
            return;
        }
        if self.quick_search.is_some() {
            return;
        }
        for (key, page) in [
            (egui::Key::Num1, Page::Mirror),
            (egui::Key::Num2, Page::Device),
            (egui::Key::Num3, Page::Files),
            (egui::Key::Num4, Page::Connections),
            (egui::Key::Num5, Page::Commands),
            (egui::Key::Num6, Page::Settings),
            (egui::Key::Num7, Page::Broken),
            (egui::Key::Num8, Page::Privacy),
        ] {
            if ctx.input_mut(|i| i.consume_key(ctrl, key)) {
                self.navigate_to(page);
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F1)) {
            self.navigate_to(Page::Broken);
        }
        let history = egui::Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        };
        if ctx.input_mut(|i| i.consume_key(history, egui::Key::H)) {
            self.show_activity = !self.show_activity;
        }
    }
    pub(super) fn activity_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            small(ui, "HISTÓRICO RECENTE");
            ui.label(
                RichText::new("Só nesta execução · Ctrl+Shift+H")
                    .size(11.5)
                    .color(MUTED),
            );
            if ui
                .add(egui::Button::new("Copiar diagnóstico"))
                .on_hover_text("Copia somente o resumo técnico sem identificadores ou logs brutos.")
                .clicked()
            {
                ui.ctx().copy_text(
                    serde_json::to_string_pretty(&self.diagnostics()).expect("diagnóstico JSON"),
                );
            }
            if ui.add(egui::Button::new("Limpar")).clicked() {
                self.logs.clear();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.history_filter)
                    .hint_text("Buscar no histórico")
                    .char_limit(128)
                    .desired_width(270.0),
            );
            ui.checkbox(&mut self.history_errors, "Somente erros");
        });
        let query = self.history_filter.to_lowercase();
        let mut count = 0;
        egui::ScrollArea::vertical()
            .id_salt("history_entries")
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for entry in self.logs.iter().filter(|l| {
                    (!self.history_errors || l.error)
                        && (query.is_empty() || l.text.to_lowercase().contains(&query))
                }) {
                    count += 1;
                    ui.horizontal_top(|ui| {
                        status_dot(ui, if entry.error { RED } else { MINT }, 10.0);
                        ui.label(RichText::new(&entry.time).size(11.5).color(MUTED));
                        ui.add(
                            egui::Label::new(
                                RichText::new(&entry.text).size(12.5).color(if entry.error {
                                    RED
                                } else {
                                    TEXT
                                }),
                            )
                            .wrap(),
                        );
                    });
                }
                if count == 0 {
                    ui.label(if self.logs.is_empty() {
                        "Nenhum evento registrado ainda."
                    } else {
                        "Nenhum registro corresponde ao filtro."
                    });
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quick_search_finds_local_actions_by_multiple_words() {
        assert!(matches!(
            quick_matches("wifi conexoes").next(),
            Some((QuickAction::Page(Page::Connections), _))
        ));
        assert!(matches!(
            quick_matches("copiar diagnostico").next(),
            Some((QuickAction::CopyDiagnostics, _))
        ));
        assert!(quick_matches("formatar dispositivo").next().is_none());
    }
    #[test]
    fn quick_search_handles_hyphens_and_combining_accents() {
        assert!(quick_matches("---").next().is_none());
        assert_eq!(
            quick_matches("H.265").next().unwrap().0,
            QuickAction::Page(Page::Settings)
        );
        for query in ["Wi-Fi", "wi‑fi", "conexo\u{303}es", "WiFi   USB"] {
            assert_eq!(
                quick_matches(query).next().map(|(action, _)| action),
                Some(QuickAction::Page(Page::Connections)),
                "{query}"
            );
        }
    }

    #[test]
    fn quick_search_keyboard_navigates_and_clears_pairing_code() {
        let ctx = egui::Context::default();
        let tools = Tools {
            adb: None,
            scrcpy: None,
        };
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
        app.page = Page::Connections;
        app.pair_code = "012345".into();
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let mut frame = |events| {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    app.page_shortcuts(ctx);
                    app.quick_search_dialog(ctx);
                },
            );
        };
        frame(vec![key(egui::Key::K, egui::Modifiers::CTRL)]);
        frame(vec![]);
        frame(vec![egui::Event::Text("transferencias".into())]);
        frame(vec![key(egui::Key::Enter, egui::Modifiers::NONE)]);
        assert!(
            app.page == Page::Files && app.quick_search.is_none(),
            "Busca restante: {:?}",
            app.quick_search.as_ref().map(|search| &search.query)
        );
        assert!(app.pair_code.is_empty());
    }
    #[test]
    fn quick_search_arrows_wrap_and_enter_opens_selected_page() {
        let ctx = egui::Context::default();
        let tools = Tools {
            adb: None,
            scrcpy: None,
        };
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
        app.open_quick_search();
        for key in [
            None,
            None,
            Some(egui::Key::ArrowUp),
            Some(egui::Key::ArrowDown),
            Some(egui::Key::ArrowDown),
            Some(egui::Key::Enter),
        ] {
            let events = key
                .into_iter()
                .map(|key| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .collect();
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| app.quick_search_dialog(ctx),
            );
            if key == Some(egui::Key::ArrowUp) {
                assert_eq!(
                    app.quick_search.as_ref().unwrap().selected,
                    QUICK_ACTIONS.len() - 1
                );
            }
        }
        assert_eq!(app.page, Page::Device);
        assert!(app.quick_search.is_none());
    }

    #[test]
    fn diagnostics_never_include_sensitive_log_or_device_values() {
        let ctx = egui::Context::default();
        let tools = Tools {
            adb: None,
            scrcpy: None,
        };
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
        app.log("segredo-simulado 192.168.5.10 C:/privado", true);
        app.devices.push(Device {
            serial: "serial-secreto".into(),
            model: "modelo-privado".into(),
            product: String::new(),
            state: DeviceState::Ready,
            transport: Transport::Usb,
        });
        app.options.prepare_pc_only();
        assert_eq!(app.diagnostics()["requested_settings"]["screen_off"], true);
        app.options.read_only = true;
        app.tool_setup = ToolSetup::Failed("segredo-simulado".into());
        let value = app.diagnostics();
        assert_eq!(value["tools"]["state"], "failed");
        assert_eq!(value["requested_settings"]["screen_off"], false);
        assert_eq!(value["requested_settings"]["no_power_on"], true);
        assert_eq!(value["requested_settings"]["max_fps"], 15);
        let text = value.to_string();
        assert_eq!(value["history"]["errors"], 1);
        assert_eq!(value["devices"]["ready"], 1);
        for private in [
            "segredo-simulado",
            "192.168.5.10",
            "C:/privado",
            "serial-secreto",
            "modelo-privado",
        ] {
            assert!(!text.contains(private));
        }
    }
    #[test]
    fn transfer_filters_distinguish_pending_completed_and_problems() {
        for status in [
            Status::Queued,
            Status::Preparing,
            Status::Sending,
            Status::Done,
            Status::Cancelled,
            Status::Failed,
        ] {
            assert!(TransferFilter::All.matches(status));
            assert_eq!(TransferFilter::Active.matches(status), status.active());
            assert_eq!(TransferFilter::Done.matches(status), status == Status::Done);
            assert_eq!(
                TransferFilter::Problems.matches(status),
                matches!(status, Status::Failed | Status::Cancelled)
            );
        }
    }
    #[test]
    fn page_shortcuts_navigate_but_cannot_interfere_with_consent() {
        let ctx = egui::Context::default();
        let tools = Tools {
            adb: None,
            scrcpy: None,
        };
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
        let input = |key| egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers {
                    ctrl: true,
                    ..Default::default()
                },
            }],
            ..Default::default()
        };
        let _ = ctx.run(input(egui::Key::Num3), |ctx| app.page_shortcuts(ctx));
        assert!(app.page == Page::Files);
        app.consent = true;
        let _ = ctx.run(input(egui::Key::Num4), |ctx| app.page_shortcuts(ctx));
        assert!(app.page == Page::Files);
        app.consent = false;
        app.view.compact = true;
        let _ = ctx.run(input(egui::Key::Num6), |ctx| app.page_shortcuts(ctx));
        assert!(app.page == Page::Files);
    }

    #[test]
    fn quick_search_matches_unaccented_portuguese_queries_and_scrubs_pairing_code() {
        for (query, expected) in [
            ("configuracao", QuickAction::Page(Page::Settings)),
            ("tela apagada", QuickAction::Page(Page::Settings)),
            ("mínimo", QuickAction::Page(Page::Settings)),
            ("conexoes", QuickAction::Page(Page::Connections)),
            ("transferencias", QuickAction::Page(Page::Files)),
            ("acoes", QuickAction::Page(Page::Commands)),
            ("historico", QuickAction::History),
        ] {
            let found: Vec<_> = quick_matches(query).collect();
            assert!(
                found.iter().any(|(action, _)| *action == expected),
                "esperado {expected:?} para consulta {query}, obtido {found:?}"
            );
        }

        let ctx = egui::Context::default();
        let tools = Tools {
            adb: None,
            scrcpy: None,
        };
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
        app.navigate_to(Page::Connections);
        app.pair_code = "654321".into();
        app.navigate_to(Page::Settings);
        assert!(app.pair_code.is_empty());
    }
}
