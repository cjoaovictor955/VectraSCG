//! O mapa só prepara coordenadas. O único envio é o botão explícito.
use super::*;

type Point = (u16, u16);
const EXAMPLE: [u16; 2] = [1080, 2400];

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Shortcuts {
    System,
    Keys,
    Gesture,
}

#[derive(Clone, Copy, PartialEq)]
enum Gesture {
    Tap,
    Hold,
    Slide,
}

pub(super) struct Pad {
    display: Option<[u16; 2]>,
    kind: Gesture,
    start: Point,
    end: Point,
    duration: u16,
    editing_end: bool,
}

impl Default for Pad {
    fn default() -> Self {
        Self::new(None)
    }
}

// O vídeo só informa orientação e proporção. O encoder arredonda dimensões.
// Limites em pixels vêm do Android, mesmo em vídeo reduzido ou com override.
fn oriented_size(natural: Option<[u16; 2]>, video: Option<VideoSize>) -> Option<[u16; 2]> {
    let [mut x, mut y] = natural?;
    let v = video?;
    if x < 2 || y < 2 || v.width == 0 || v.height == 0 {
        return None;
    }
    if (x > y) != (v.width > v.height) {
        std::mem::swap(&mut x, &mut y);
    }
    let scaled = (f32::from(x) / f32::from(y)) / v.aspect();
    ((scaled - 1.0).abs() <= 0.05).then_some([x, y])
}

fn point_at(size: [u16; 2], fraction: Vec2) -> Point {
    let axis = |length: u16, f: f32| (f.clamp(0.0, 1.0) * f32::from(length - 1)).round() as u16;
    (axis(size[0], fraction.x), axis(size[1], fraction.y))
}

impl Pad {
    fn new(display: Option<[u16; 2]>) -> Self {
        let size = display.unwrap_or(EXAMPLE);
        Self {
            display,
            kind: Gesture::Tap,
            start: point_at(size, Vec2::splat(0.5)),
            end: point_at(size, Vec2::new(0.5, 0.2)),
            duration: 600,
            editing_end: false,
        }
    }

    fn prepare(&self) -> Option<DeviceCommand> {
        let [w, h] = self.display?;
        let inside = |(x, y): Point| x < w && y < h;
        if !inside(self.start) {
            return None;
        }
        let to = match self.kind {
            Gesture::Tap => return Some(DeviceCommand::Tap(self.start.0, self.start.1)),
            Gesture::Hold => self.start,
            Gesture::Slide if inside(self.end) && self.start != self.end => self.end,
            Gesture::Slide => return None,
        };
        (50..=5000)
            .contains(&self.duration)
            .then_some(DeviceCommand::Swipe {
                from: self.start,
                to,
                duration: self.duration,
            })
    }

    fn map(&mut self, ui: &mut egui::Ui) -> Rect {
        let size = self.display.unwrap_or(EXAMPLE);
        let aspect = f32::from(size[0]) / f32::from(size[1]);
        let (area, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 260.0), Sense::hover());
        let height = (area.width() / aspect).min(area.height() - 8.0);
        let rect = Rect::from_center_size(area.center(), Vec2::new(height * aspect, height));
        let response = ui
            .interact(rect, ui.id().with("gesture_map"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Crosshair);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Posicionar gesto no mapa")
        });
        let fraction = |pos: Pos2| point_at(size, (pos - rect.min) / rect.size());
        if let Some(pos) = response.interact_pointer_pos() {
            if self.kind == Gesture::Slide && (response.dragged() || response.drag_stopped()) {
                if let Some(origin) = ui
                    .input(|i| i.pointer.press_origin())
                    .filter(|p| rect.contains(*p))
                {
                    self.start = fraction(origin);
                }
                self.end = fraction(pos);
                self.editing_end = true;
            } else if response.clicked() || response.dragged() || response.drag_stopped() {
                if self.kind == Gesture::Slide && self.editing_end {
                    self.end = fraction(pos);
                } else {
                    self.start = fraction(pos);
                }
            }
        }
        let p = ui.painter();
        p.rect_filled(area, 10, BG);
        p.rect_filled(rect, 5, PANEL);
        p.rect_stroke(
            rect,
            5,
            Stroke::new(1.0_f32, if response.has_focus() { CYAN } else { MUTED }),
            egui::StrokeKind::Inside,
        );
        for step in 1..4 {
            let t = step as f32 / 4.0;
            p.vline(
                rect.left() + rect.width() * t,
                rect.y_range(),
                Stroke::new(1.0_f32, LINE),
            );
            p.hline(
                rect.x_range(),
                rect.top() + rect.height() * t,
                Stroke::new(1.0_f32, LINE),
            );
        }
        let position = |(x, y): Point| {
            rect.min
                + rect.size()
                    * Vec2::new(
                        f32::from(x) / f32::from(size[0] - 1),
                        f32::from(y) / f32::from(size[1] - 1),
                    )
        };
        let mark = |pt, color| {
            p.circle_filled(pt, 7.0, BG);
            p.circle_stroke(pt, 6.0, Stroke::new(1.5_f32, color));
            p.circle_filled(pt, 2.5, color);
        };
        let a = position(self.start);
        if self.kind == Gesture::Slide {
            let b = position(self.end);
            p.line_segment([a, b], Stroke::new(1.75_f32, CYAN));
            if a.distance(b) > 35.0 {
                let mid = a.lerp(b, 0.5);
                let dir = (b - a).normalized();
                let side = Vec2::new(-dir.y, dir.x);
                for delta in [side, -side] {
                    p.line_segment(
                        [mid - dir * 5.0 + delta * 4.0, mid + dir * 2.0],
                        Stroke::new(2.0_f32, CYAN),
                    );
                }
            }
            mark(b, CYAN);
        }
        mark(a, MINT);
        rect
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        let size = self.display.unwrap_or(EXAMPLE);
        ui.horizontal_wrapped(|ui| {
            for (kind, title) in [
                (Gesture::Tap, "Toque"),
                (Gesture::Hold, "Pressionar"),
                (Gesture::Slide, "Deslizar"),
            ] {
                if pill_choice(ui, title, self.kind == kind, CYAN).clicked() {
                    self.kind = kind;
                    self.editing_end = false;
                }
            }
        });
        ui.add_space(6.0);
        let slide = self.kind == Gesture::Slide;
        for end in [false, true] {
            if end && !slide {
                break;
            }
            ui.horizontal(|ui| {
                if compact_pill_button(
                    ui,
                    if end { "Fim" } else { "Início" },
                    self.editing_end == end,
                    if end { CYAN } else { MINT },
                )
                .clicked()
                {
                    self.editing_end = end;
                }
                let pt = if end { &mut self.end } else { &mut self.start };
                ui.add(
                    egui::DragValue::new(&mut pt.0)
                        .range(0..=size[0] - 1)
                        .prefix("X  "),
                );
                ui.add(
                    egui::DragValue::new(&mut pt.1)
                        .range(0..=size[1] - 1)
                        .prefix("Y  "),
                );
            });
        }
        if self.kind != Gesture::Tap {
            ui.add(
                egui::Slider::new(&mut self.duration, 50..=5000)
                    .suffix(" ms")
                    .text("Duração"),
            );
        }
        ui.add_space(8.0);
        small(ui, "POSIÇÕES RÁPIDAS");
        ui.horizontal_wrapped(|ui| {
            if compact_pill_button(ui, "Centro", false, MINT).clicked() {
                self.start = point_at(size, Vec2::splat(0.5));
                self.kind = Gesture::Tap;
                self.editing_end = false;
            }
            for (name, delta) in [
                ("Subir", -Vec2::Y),
                ("Descer", Vec2::Y),
                ("Esquerda", -Vec2::X),
                ("Direita", Vec2::X),
            ] {
                if compact_pill_button(ui, name, false, MINT).clicked() {
                    self.kind = Gesture::Slide;
                    self.start = point_at(size, Vec2::splat(0.5) - delta * 0.3);
                    self.end = point_at(size, Vec2::splat(0.5) + delta * 0.3);
                    self.editing_end = false;
                }
            }
            if slide && compact_pill_button(ui, "Inverter", false, CYAN).clicked() {
                std::mem::swap(&mut self.start, &mut self.end);
            }
        });
        ui.label(
            RichText::new(
                "Os atalhos indicam o sentido do dedo. Ajuste X e Y em pixels antes de enviar.",
            )
            .size(12.0)
            .color(MUTED),
        );
    }
}

impl VectraApp {
    pub(super) fn shortcut_selector(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (title, tab) in [
                ("Atalhos", Shortcuts::System),
                ("Direcional", Shortcuts::Keys),
                ("Gestos", Shortcuts::Gesture),
            ] {
                if tab == Shortcuts::Gesture && !self.touch_control() {
                    continue;
                }
                if compact_pill_button(ui, title, self.shortcuts == tab, MINT).clicked() {
                    self.shortcuts = tab;
                }
            }
        });
    }

    fn touch_control(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|a| !a.read_only && a.input_mode == InputMode::Touch)
    }

    fn prepared_gesture(&self) -> Option<DeviceCommand> {
        if !self.touch_control()
            || self.busy
            || self.query_busy
            || self.input_denied
            || self.precision.display != self.gesture_size()
        {
            return None;
        }
        self.precision.prepare()
    }

    pub(super) fn gesture_shortcuts(&mut self, ui: &mut egui::Ui) {
        let cmd = self.prepared_gesture();
        if let Some(command) = &cmd {
            let label = match command {
                DeviceCommand::Tap(x, y) => format!("Toque em ({x}, {y})"),
                DeviceCommand::Swipe {
                    from: (x, y),
                    to: (u, v),
                    duration,
                } if x == u && y == v => format!("Pressionar ({x}, {y}) · {duration} ms"),
                DeviceCommand::Swipe {
                    from: (x, y),
                    to: (u, v),
                    duration,
                } => format!("({x}, {y}) → ({u}, {v}) · {duration} ms"),
                _ => return,
            };
            ui.label(RichText::new(label).size(12.5));
        } else {
            ui.label(
                RichText::new(
                    "Prepare um gesto para a orientação atual e confira o alvo no vídeo.",
                )
                .size(12.0)
                .color(MUTED),
            );
        }
        ui.horizontal_wrapped(|ui| {
            if compact_pill_button(ui, "Preparar gesto", false, MINT).clicked() {
                self.gestures_open = true;
                self.navigate_to(Page::Commands);
            }
            if primary_button(ui, cmd.is_some(), "Enviar gesto", 110.0).clicked()
                && let Some(cmd) = cmd
            {
                self.input(cmd);
            }
        });
    }

    pub(super) fn directional_keys(&mut self, ui: &mut egui::Ui, compact: bool) {
        let gap = 5.0;
        let width = (ui.available_width() - gap * 2.0) / 3.0;
        egui::Grid::new(ui.id().with("directional"))
            .num_columns(3)
            .min_col_width(width)
            .max_col_width(width)
            .spacing([gap, gap])
            .show(ui, |ui| {
                for (idx, (label, key)) in [
                    ("Tab", Key::Tab),
                    ("Cima", Key::Up),
                    ("Esc", Key::Escape),
                    ("Esq.", Key::Left),
                    ("Enter", Key::Enter),
                    ("Dir.", Key::Right),
                    (if compact { "Apag." } else { "Apagar" }, Key::Delete),
                    ("Baixo", Key::Down),
                    ("Del", Key::ForwardDelete),
                ]
                .into_iter()
                .enumerate()
                {
                    let hint = match key {
                        Key::Delete => "Apagar antes do cursor",
                        Key::ForwardDelete => "Apagar à frente do cursor",
                        Key::Left => "Esquerda",
                        Key::Right => "Direita",
                        _ => label,
                    };
                    let response = if width < 84.0 {
                        ui.add_sized(
                            [width, 31.0],
                            egui::Button::new(RichText::new(label).color(if key == Key::Enter {
                                MINT
                            } else {
                                TEXT
                            })),
                        )
                    } else {
                        key_tile_button(
                            ui,
                            Vec2::new(width, 31.0),
                            label,
                            key,
                            if key == Key::Enter { MINT } else { CYAN },
                        )
                    };
                    if response.on_hover_text(hint).clicked() {
                        self.input(DeviceCommand::Key(key));
                    }
                    if idx % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
    }

    fn gesture_size(&self) -> Option<[u16; 2]> {
        self.active.as_ref()?;
        oriented_size(self.overview.as_ref()?.0.display_size, self.video_size)
    }

    pub(super) fn gestures_page(&mut self, ui: &mut egui::Ui) {
        let display = self.gesture_size();
        if self.precision.display != display {
            self.precision = Pad::new(display);
        }
        let control = self.touch_control();
        let ready = control && !self.busy && !self.query_busy && !self.input_denied;
        let status = if self.active.is_none() {
            "Demonstração local. Conecte com Toque direto (SDK) para usar o mapa com o Android."
        } else if !control {
            "Para enviar gestos, inicie uma sessão com controle e Toque direto (SDK)."
        } else if self.input_denied {
            "O Android recusou a entrada. Confira as permissões antes de reconectar."
        } else if self.query_busy {
            "Aguardando informações do Android…"
        } else if display.is_none() {
            "Mapa de exemplo. Atualize as informações e aguarde o vídeo para conferir a proporção."
        } else {
            "Confira a orientação e o alvo antes de enviar. O mapa representa a tela inteira, sem capturar a imagem."
        };
        banner(
            ui,
            status,
            if ready && display.is_some() {
                MINT
            } else {
                AMBER
            },
        );
        ui.add_space(10.0);
        paired_cards_row(
            ui,
            "gesture_panels",
            self,
            |ui, app| {
                let [w, h] = display.unwrap_or(EXAMPLE);
                ui.horizontal_wrapped(|ui| {
                    small(
                        ui,
                        if display.is_some() {
                            "MAPA DO ANDROID"
                        } else {
                            "MAPA DE EXEMPLO"
                        },
                    );
                    badge(ui, &format!("{w} × {h} px"), CYAN);
                });
                ui.add_space(6.0);
                ui.push_id(display, |ui| app.precision.map(ui));
                ui.label(
                    RichText::new("Clique para posicionar. Em Deslizar, arraste do início ao fim.")
                        .color(MUTED)
                        .size(12.0),
                );
            },
            |ui, app| {
                small(ui, "PREPARAR GESTO");
                ui.add_space(6.0);
                ui.push_id(display, |ui| app.precision.controls(ui));
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            app.active.is_some() && !app.busy && !app.query_busy,
                            egui::Button::new("Atualizar informações"),
                        )
                        .on_hover_text("Consulta a resolução e os dados da Central do Android.")
                        .clicked()
                    {
                        app.query_device(Query::Overview);
                    }
                    let cmd = app.prepared_gesture();
                    ui.push_id(display, |ui| {
                        if primary_button(ui, cmd.is_some(), "Enviar gesto", 125.0).clicked()
                            && let Some(cmd) = cmd
                        {
                            app.input(cmd);
                        }
                    });
                });
                if control
                    && compact_pill_button(ui, "Conferir no espelhamento", false, MINT)
                        .on_hover_text("Mostrar o controle ao lado do vídeo, sem enviar o gesto.")
                        .clicked()
                {
                    app.shortcuts = Shortcuts::Gesture;
                    app.navigate_to(Page::Mirror);
                }
                if app.precision.kind == Gesture::Slide && app.precision.start == app.precision.end
                {
                    ui.colored_label(AMBER, "Escolha pontos diferentes ou use Pressionar.");
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_maps_both_endpoints_and_never_uses_pixels_from_the_window() {
        let ctx = egui::Context::default();
        let mut pad = Pad::new(Some(EXAMPLE));
        pad.kind = Gesture::Slide;
        let mut frame = |events| {
            let mut rect = Rect::NOTHING;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(450.0))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| rect = pad.map(ui));
                },
            );
            rect
        };
        let rect = frame(vec![]);
        let a = rect.min + rect.size() * Vec2::new(0.25, 0.75);
        let b = rect.min + rect.size() * Vec2::new(0.75, 0.25);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(a), button(a, true)]);
        frame(vec![egui::Event::PointerMoved(b)]);
        frame(vec![button(b, false)]);
        assert_eq!((pad.start, pad.end), ((270, 1799), (809, 600)));
    }

    #[test]
    fn gesture_is_unavailable_without_current_authorized_geometry() {
        let ctx = egui::Context::default();
        let tools = Tools {
            adb: None,
            scrcpy: None,
        };
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
        app.active = Some(Active {
            device: Device {
                serial: "fixture".into(),
                model: String::new(),
                product: String::new(),
                state: DeviceState::Ready,
                transport: Transport::Usb,
            },
            input_mode: InputMode::Touch,
            deadline: None,
            since: Instant::now(),
            read_only: false,
        });
        app.video_size = Some(VideoSize {
            width: 216,
            height: 480,
        });
        app.overview = Some((
            Overview {
                display_size: Some(EXAMPLE),
                ..Default::default()
            },
            Instant::now(),
        ));
        app.precision = Pad::new(Some(EXAMPLE));
        assert_eq!(app.prepared_gesture(), Some(DeviceCommand::Tap(540, 1200)));
        app.active.as_mut().unwrap().read_only = true;
        assert!(app.prepared_gesture().is_none());
        app.active.as_mut().unwrap().read_only = false;
        app.active.as_mut().unwrap().input_mode = InputMode::Hid;
        assert!(app.prepared_gesture().is_none());
        app.active.as_mut().unwrap().input_mode = InputMode::Touch;
        app.query_busy = true;
        assert!(app.prepared_gesture().is_none());
        app.query_busy = false;
        app.video_size = Some(VideoSize {
            width: 480,
            height: 216,
        });
        assert!(app.prepared_gesture().is_none());
        app.clear_device_data();
        assert!(app.precision.prepare().is_none());
    }

    #[test]
    fn scaled_video_tracks_rotation_without_using_encoder_pixels() {
        let natural = Some([1080, 2400]);
        let video = |width, height| Some(VideoSize { width, height });
        assert_eq!(oriented_size(natural, video(216, 480)), natural);
        assert_eq!(oriented_size(natural, video(480, 216)), Some([2400, 1080]));
        assert_eq!(oriented_size(natural, video(480, 480)), None);
        assert_eq!(oriented_size(natural, None), None);
        assert_eq!(oriented_size(None, video(216, 480)), None);
    }

    #[test]
    fn map_bounds_and_action_validation() {
        let size = [1080, 2400];
        assert_eq!(point_at(size, Vec2::ZERO), (0, 0));
        assert_eq!(point_at(size, Vec2::new(1.1, 1.0)), (1079, 2399));
        assert!(Pad::default().prepare().is_none());
        let mut pad = Pad::new(Some(size));
        assert_eq!(pad.prepare(), Some(DeviceCommand::Tap(540, 1200)));
        pad.kind = Gesture::Hold;
        assert_eq!(
            pad.prepare().unwrap().arguments(),
            [
                "shell", "input", "swipe", "540", "1200", "540", "1200", "600"
            ]
        );
        pad.kind = Gesture::Slide;
        assert_eq!(
            pad.prepare().unwrap().arguments(),
            [
                "shell", "input", "swipe", "540", "1200", "540", "480", "600"
            ]
        );
        pad.duration = 5001;
        assert!(pad.prepare().is_none());
        pad.duration = 300;
        pad.end = pad.start;
        assert!(pad.prepare().is_none());
        pad.end = (1080, 100);
        assert!(pad.prepare().is_none());
    }
}
