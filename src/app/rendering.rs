//! Desenho vetorial e widgets compartilhados; sem estado de sessão ou I/O.
use super::{AMBER, BG, CARD, CYAN, ELEVATED, LINE, LINE_SOFT, MINT, MUTED, PANEL, SURFACE, TEXT};
use crate::{
    commands::Key,
    phones::{ButtonLayout, CameraLayout, ChassisDetail, PhoneDesign},
};
use eframe::egui::{
    self, Align, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

#[derive(Clone, Copy)]
pub(super) enum NavIcon {
    Mirror,
    Device,
    Files,
    Connections,
    Commands,
    Settings,
    Broken,
    Privacy,
}

pub(super) fn fit_into(area: Rect, aspect: f32) -> Rect {
    let height = area.height().min(area.width() / aspect).max(1.0);
    Rect::from_center_size(area.center(), Vec2::new((height * aspect).max(1.0), height))
}

pub(super) fn fit_video(workspace: Vec2, aspect: f32) -> Vec2 {
    let bounds = (workspace - Vec2::new(68.0, 100.0)).max(Vec2::splat(1.0));
    let height = bounds.y.min(bounds.x / aspect);
    Vec2::new(height * aspect, height)
}

#[derive(Clone, Copy)]
pub(super) struct PhoneFrameStyle {
    pub(super) landscape: bool,
    pub(super) live: bool,
    pub(super) busy: bool,
    pub(super) scale: f32,
}

pub(super) const fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub(super) fn phone_bezel_edges(design: &PhoneDesign, landscape: bool) -> (f32, f32, f32, f32) {
    if landscape {
        (
            design.top_bezel,
            design.bottom_bezel,
            design.side_bezel,
            design.side_bezel,
        )
    } else {
        (
            design.side_bezel,
            design.side_bezel,
            design.top_bezel,
            design.bottom_bezel,
        )
    }
}

pub(super) fn phone_outer_and_screen(
    center: Pos2,
    fitted_screen: Vec2,
    design: &PhoneDesign,
    landscape: bool,
) -> (Rect, Rect) {
    let (left, right, top, bottom) = phone_bezel_edges(design, landscape);
    let outer = Rect::from_center_size(
        center,
        Vec2::new(
            fitted_screen.x + left + right,
            fitted_screen.y + top + bottom,
        ),
    );
    let screen = Rect::from_min_size(outer.min + Vec2::new(left, top), fitted_screen);
    (outer, screen)
}

pub(super) fn phone_inner_rect(
    outer: Rect,
    design: &PhoneDesign,
    landscape: bool,
    scale: f32,
) -> Rect {
    let (left, right, top, bottom) = phone_bezel_edges(design, landscape);
    let max_x = outer.width() * 0.16;
    let max_y = outer.height() * 0.14;
    let l = (left * scale).clamp(2.0, max_x.max(2.0));
    let r = (right * scale).clamp(2.0, max_x.max(2.0));
    let t = (top * scale).clamp(3.0, max_y.max(3.0));
    let b = (bottom * scale).clamp(3.0, max_y.max(3.0));
    Rect::from_min_max(
        Pos2::new(outer.min.x + l, outer.min.y + t),
        Pos2::new(
            (outer.max.x - r).max(outer.min.x + l + 4.0),
            (outer.max.y - b).max(outer.min.y + t + 4.0),
        ),
    )
}

pub(super) fn edge_protrusion(
    chassis: Rect,
    landscape: bool,
    right_edge: bool,
    frac: f32,
    length: f32,
    thick: f32,
) -> Rect {
    if !landscape {
        let x = if right_edge {
            chassis.max.x - 0.5
        } else {
            chassis.min.x - thick + 0.5
        };
        Rect::from_min_size(
            Pos2::new(x, chassis.min.y + chassis.height() * frac),
            Vec2::new(thick, length),
        )
    } else {
        let y = if right_edge {
            chassis.min.y - thick + 0.5
        } else {
            chassis.max.y - 0.5
        };
        Rect::from_min_size(
            Pos2::new(chassis.min.x + chassis.width() * frac, y),
            Vec2::new(length, thick),
        )
    }
}

pub(super) fn paint_button(
    painter: &egui::Painter,
    rect: Rect,
    color: Color32,
    highlight: Color32,
    scale: f32,
) {
    let r = (2.0 * scale).clamp(1.0, 3.0).round() as u8;
    painter.rect_filled(rect, r, color);
    if scale >= 0.75 && rect.height() >= 8.0 && rect.width() >= 2.5 {
        painter.line_segment(
            [
                rect.min + Vec2::new(0.6, 2.5),
                Pos2::new(rect.min.x + 0.6, rect.max.y - 2.5),
            ],
            Stroke::new(0.9_f32, highlight.gamma_multiply(0.55)),
        );
    }
}

pub(super) fn paint_phone_buttons(
    painter: &egui::Painter,
    chassis: Rect,
    design: &PhoneDesign,
    style: PhoneFrameStyle,
    power_color: Color32,
) {
    let s = style.scale;
    let metal = rgb(design.bevel_rgb).gamma_multiply(0.82);
    let accent = design.power_accent_rgb.map(rgb).unwrap_or(power_color);
    let active_power = if style.live {
        MINT.gamma_multiply(0.85)
    } else {
        accent
    };
    let t = (3.4 * s).clamp(1.5, 4.4);
    let hl = rgb(design.bevel_rgb);

    match design.buttons {
        ButtonLayout::Standard => {
            for frac in [0.18, 0.255] {
                let r = edge_protrusion(chassis, style.landscape, false, frac, 30.0 * s, t);
                paint_button(painter, r, metal, hl, s);
            }
            let p = edge_protrusion(chassis, style.landscape, true, 0.24, 42.0 * s, t);
            paint_button(painter, p, active_power, hl, s);
        }
        ButtonLayout::KeyIslandRight => {
            let island = edge_protrusion(chassis, style.landscape, true, 0.17, 138.0 * s, t * 0.55);
            painter.rect_filled(island, 2, rgb(design.frame_rgb));
            for (frac, len, col) in [
                (0.185, 28.0 * s, metal),
                (0.26, 28.0 * s, metal),
                (0.35, 38.0 * s, active_power),
            ] {
                let r = edge_protrusion(chassis, style.landscape, true, frac, len, t);
                paint_button(painter, r, col, hl, s);
            }
        }
        ButtonLayout::PixelRightStack => {
            let p = edge_protrusion(chassis, style.landscape, true, 0.185, 32.0 * s, t);
            paint_button(painter, p, active_power, hl, s);
            let vol = edge_protrusion(chassis, style.landscape, true, 0.265, 62.0 * s, t);
            paint_button(painter, vol, metal, hl, s);
        }
        ButtonLayout::AlertSliderLeft => {
            let slider =
                edge_protrusion(chassis, style.landscape, false, 0.145, 16.0 * s, t * 1.15);
            paint_button(painter, slider, accent, hl, s);
            for frac in [0.22, 0.29] {
                let v = edge_protrusion(chassis, style.landscape, false, frac, 28.0 * s, t);
                paint_button(painter, v, metal, hl, s);
            }
            let p = edge_protrusion(chassis, style.landscape, true, 0.24, 42.0 * s, t);
            paint_button(painter, p, active_power, hl, s);
        }
        ButtonLayout::GamingTriggers => {
            let trigger_col = design.power_accent_rgb.map(rgb).unwrap_or(CYAN);
            for frac in [0.09, 0.79] {
                let trg = edge_protrusion(chassis, style.landscape, true, frac, 44.0 * s, t * 1.1);
                paint_button(painter, trg, trigger_col.gamma_multiply(0.85), hl, s);
            }
            let p = edge_protrusion(chassis, style.landscape, true, 0.40, 38.0 * s, t);
            paint_button(painter, p, active_power, hl, s);
            let v = edge_protrusion(chassis, style.landscape, false, 0.22, 54.0 * s, t);
            paint_button(painter, v, metal, hl, s);
        }
        ButtonLayout::CameraShutter => {
            let vol = edge_protrusion(chassis, style.landscape, true, 0.19, 54.0 * s, t);
            let p = edge_protrusion(chassis, style.landscape, true, 0.30, 34.0 * s, t);
            let shutter = edge_protrusion(chassis, style.landscape, true, 0.72, 26.0 * s, t * 1.15);
            paint_button(painter, vol, metal, hl, s);
            paint_button(painter, p, active_power, hl, s);
            paint_button(painter, shutter, accent, hl, s);
        }
        ButtonLayout::RuggedKeys => {
            let ptt = edge_protrusion(chassis, style.landscape, false, 0.19, 46.0 * s, t * 1.3);
            paint_button(painter, ptt, accent, hl, s);
            for (frac, len, col) in [
                (0.19, 34.0 * s, metal),
                (0.28, 34.0 * s, metal),
                (0.38, 44.0 * s, active_power),
            ] {
                let r = edge_protrusion(chassis, style.landscape, true, frac, len, t * 1.25);
                paint_button(painter, r, col, hl, s);
            }
        }
    }
}

pub(super) fn paint_chassis_details(
    painter: &egui::Painter,
    outer: Rect,
    chassis: Rect,
    design: &PhoneDesign,
    style: PhoneFrameStyle,
) {
    let s = style.scale;
    let bevel = rgb(design.bevel_rgb);
    let glow = if style.live {
        MINT
    } else {
        rgb(design.glow_rgb)
    };
    match design.detail {
        ChassisDetail::None => {}
        ChassisDetail::SPen => {
            if s >= 0.55 {
                let cap = if !style.landscape {
                    Rect::from_min_size(
                        Pos2::new(outer.min.x + 16.0 * s, outer.max.y - 5.5 * s),
                        Vec2::new(14.0 * s, 3.6 * s),
                    )
                } else {
                    Rect::from_min_size(
                        Pos2::new(outer.max.x - 5.5 * s, outer.max.y - 30.0 * s),
                        Vec2::new(3.6 * s, 14.0 * s),
                    )
                };
                painter.rect_filled(cap, 2, bevel.gamma_multiply(0.7));
                painter.rect_stroke(
                    cap,
                    2,
                    Stroke::new(0.8_f32, glow.gamma_multiply(0.6)),
                    egui::StrokeKind::Inside,
                );
            }
        }
        ChassisDetail::FoldHinge => {
            let hinge = if !style.landscape {
                Rect::from_min_size(
                    Pos2::new(chassis.min.x - 1.5 * s, chassis.min.y + 18.0 * s),
                    Vec2::new(4.5 * s, (chassis.height() - 36.0 * s).max(12.0)),
                )
            } else {
                Rect::from_min_size(
                    Pos2::new(chassis.min.x + 18.0 * s, chassis.max.y - 3.0 * s),
                    Vec2::new((chassis.width() - 36.0 * s).max(12.0), 4.5 * s),
                )
            };
            painter.rect_filled(hinge, 2, bevel.gamma_multiply(0.9));
        }
        ChassisDetail::FlipHinge => {
            if !style.landscape {
                for x in [chassis.min.x - 1.5 * s, chassis.max.x - 1.5 * s] {
                    let cap = Rect::from_center_size(
                        Pos2::new(x + 1.5 * s, outer.center().y),
                        Vec2::new(4.2 * s, 18.0 * s),
                    );
                    painter.rect_filled(cap, 2, bevel.gamma_multiply(0.95));
                }
            } else {
                for y in [chassis.min.y - 1.5 * s, chassis.max.y - 1.5 * s] {
                    let cap = Rect::from_center_size(
                        Pos2::new(outer.center().x, y + 1.5 * s),
                        Vec2::new(18.0 * s, 4.2 * s),
                    );
                    painter.rect_filled(cap, 2, bevel.gamma_multiply(0.95));
                }
            }
        }
        ChassisDetail::IrBlaster => {
            if s >= 0.65 {
                let ir = if !style.landscape {
                    Pos2::new(outer.center().x + 28.0 * s, chassis.min.y + 1.8 * s)
                } else {
                    Pos2::new(chassis.min.x + 1.8 * s, outer.center().y - 28.0 * s)
                };
                painter.circle_filled(ir, (2.2 * s).max(1.5), Color32::from_rgb(18, 22, 32));
                painter.circle_filled(ir, (1.0 * s).max(0.8), glow.gamma_multiply(0.55));
            }
        }
        ChassisDetail::NothingGlyphs => {
            let alpha = if style.live { 0.42 } else { 0.20 };
            let glyph_col = Color32::from_rgb(225, 232, 245).gamma_multiply(alpha);
            painter.rect_stroke(
                outer.expand(1.0),
                (f32::from(design.outer_radius) * s)
                    .clamp(4.0, 26.0)
                    .round() as u8,
                Stroke::new((1.6 * s).max(1.0), glyph_col),
                egui::StrokeKind::Inside,
            );
            if s >= 0.55 {
                let dot = if !style.landscape {
                    Pos2::new(outer.center().x, outer.max.y - 5.5 * s)
                } else {
                    Pos2::new(outer.max.x - 5.5 * s, outer.center().y)
                };
                painter.circle_filled(
                    dot,
                    2.2 * s,
                    Color32::from_rgb(235, 84, 72).gamma_multiply(0.75),
                );
            }
        }
        ChassisDetail::ArmorBumpers => {
            let pad = (16.0 * s).clamp(6.0, outer.width().min(outer.height()) * 0.22);
            let t = (4.5 * s).clamp(2.0, 5.5);
            let armor = Color32::from_rgb(44, 48, 54);
            for corner in [
                Rect::from_min_size(chassis.min - Vec2::splat(t * 0.4), Vec2::new(pad, t)),
                Rect::from_min_size(
                    Pos2::new(chassis.max.x - pad + t * 0.4, chassis.min.y - t * 0.4),
                    Vec2::new(pad, t),
                ),
                Rect::from_min_size(
                    Pos2::new(chassis.min.x - t * 0.4, chassis.max.y - t * 0.6),
                    Vec2::new(pad, t),
                ),
                Rect::from_min_size(
                    Pos2::new(chassis.max.x - pad + t * 0.4, chassis.max.y - t * 0.6),
                    Vec2::new(pad, t),
                ),
            ] {
                painter.rect_filled(corner, 2, armor);
            }
        }
        ChassisDetail::GamerAccent => {
            if s >= 0.55 {
                let led = design.power_accent_rgb.map(rgb).unwrap_or(glow);
                let strip = if !style.landscape {
                    Rect::from_center_size(
                        Pos2::new(outer.center().x, outer.max.y - 5.0 * s),
                        Vec2::new(36.0 * s, 2.6 * s),
                    )
                } else {
                    Rect::from_center_size(
                        Pos2::new(outer.max.x - 5.0 * s, outer.center().y),
                        Vec2::new(2.6 * s, 36.0 * s),
                    )
                };
                painter.rect_filled(strip, 2, led.gamma_multiply(0.75));
            }
        }
    }
}

pub(super) fn paint_phone_hardware(
    painter: &egui::Painter,
    outer: Rect,
    screen: Rect,
    design: &PhoneDesign,
    style: PhoneFrameStyle,
) {
    let s = style.scale;
    let frame = rgb(design.frame_rgb);
    let bevel = rgb(design.bevel_rgb);
    let aura = if style.live {
        MINT
    } else if style.busy {
        AMBER
    } else {
        rgb(design.glow_rgb)
    };
    if s >= 0.7 {
        let aura_radius = outer.width().max(outer.height()) * 0.62;
        painter.circle_filled(outer.center(), aura_radius, aura.gamma_multiply(0.025));
        painter.circle_filled(
            outer.center(),
            aura_radius * 0.72,
            aura.gamma_multiply(0.045),
        );
        painter.circle_filled(
            outer.center(),
            aura_radius * 0.45,
            aura.gamma_multiply(0.075),
        );
        for (dy, exp, alpha, dr) in [
            (18.0, 10.0, 18_u8, 8.0),
            (10.0, 5.0, 38, 5.0),
            (4.0, 2.5, 64, 3.0),
        ] {
            let r = (f32::from(design.outer_radius) + dr)
                .clamp(4.0, 42.0)
                .round() as u8;
            painter.rect_filled(
                outer.translate(Vec2::new(0.0, dy)).expand(exp),
                r,
                Color32::from_black_alpha(alpha),
            );
        }
    }

    let chassis = outer.expand((3.0 * s).clamp(1.2, 3.2));
    let outer_r =
        (f32::from(design.outer_radius) * s).clamp(4.0, outer.width().min(outer.height()) * 0.25);
    let chassis_r = (outer_r + 3.0 * s).clamp(5.0, 34.0).round() as u8;
    let glass_r = outer_r.round() as u8;
    let screen_r = (outer_r - design.side_bezel * 0.45 * s)
        .clamp(3.0, 18.0)
        .round() as u8;

    let power_color = if style.live {
        MINT.gamma_multiply(0.75)
    } else {
        design.power_accent_rgb.map(rgb).unwrap_or(bevel)
    };
    paint_phone_buttons(painter, chassis, design, style, power_color);

    painter.rect_filled(chassis, chassis_r, frame);
    painter.rect_stroke(
        chassis,
        chassis_r,
        Stroke::new((1.1 * s).max(0.8), bevel),
        egui::StrokeKind::Inside,
    );

    if s >= 0.75 {
        let antenna_color = Color32::from_rgb(24, 29, 38);
        let inset = (36.0 * s).min(chassis.height() * 0.22);
        for tick in [
            Rect::from_min_size(
                Pos2::new(chassis.min.x, chassis.min.y + inset),
                Vec2::new(3.0, 4.5),
            ),
            Rect::from_min_size(
                Pos2::new(chassis.max.x - 3.0, chassis.min.y + inset),
                Vec2::new(3.0, 4.5),
            ),
            Rect::from_min_size(
                Pos2::new(chassis.min.x, chassis.max.y - inset - 4.5),
                Vec2::new(3.0, 4.5),
            ),
            Rect::from_min_size(
                Pos2::new(chassis.max.x - 3.0, chassis.max.y - inset - 4.5),
                Vec2::new(3.0, 4.5),
            ),
        ] {
            painter.rect_filled(tick, 0, antenna_color);
        }
    }

    painter.rect_filled(outer.expand(0.6), glass_r, Color32::from_rgb(17, 20, 26));
    painter.rect_filled(outer, glass_r, Color32::from_rgb(7, 9, 13));
    painter.rect_stroke(
        outer,
        glass_r,
        Stroke::new(1.0_f32, bevel.gamma_multiply(0.45)),
        egui::StrokeKind::Inside,
    );

    paint_chassis_details(painter, outer, chassis, design, style);

    if s >= 0.55 {
        let speaker_len = (28.0 * s).clamp(12.0, 36.0);
        let speaker_rect = if !style.landscape {
            Rect::from_center_size(
                Pos2::new(outer.center().x, (outer.min.y + screen.min.y) * 0.5),
                Vec2::new(speaker_len, (2.8 * s).max(1.8)),
            )
        } else {
            Rect::from_center_size(
                Pos2::new((outer.min.x + screen.min.x) * 0.5, outer.center().y),
                Vec2::new((2.8 * s).max(1.8), speaker_len),
            )
        };
        painter.rect_filled(speaker_rect, 2, Color32::from_rgb(24, 29, 38));

        if design.camera == CameraLayout::TopBezel {
            let cam = if !style.landscape {
                Pos2::new(
                    outer.center().x + 22.0 * s,
                    (outer.min.y + screen.min.y) * 0.5,
                )
            } else {
                Pos2::new(
                    (outer.min.x + screen.min.x) * 0.5,
                    outer.center().y - 22.0 * s,
                )
            };
            painter.circle_filled(cam, (3.8 * s).max(2.0), Color32::from_rgb(18, 24, 34));
            painter.circle_filled(cam, (1.8 * s).max(1.0), Color32::from_rgb(10, 20, 34));
            painter.circle_filled(
                cam + Vec2::new(-0.5, -0.5),
                (0.9 * s).max(0.6),
                CYAN.gamma_multiply(0.7),
            );
        }

        if design.bottom_bezel >= 20.0 && design.detail != ChassisDetail::GamerAccent {
            let nav_rect = if !style.landscape {
                Rect::from_center_size(
                    Pos2::new(outer.center().x, outer.max.y - 6.0 * s),
                    Vec2::new((48.0 * s).min(outer.width() * 0.35), (2.6 * s).max(1.6)),
                )
            } else {
                Rect::from_center_size(
                    Pos2::new(outer.max.x - 6.0 * s, outer.center().y),
                    Vec2::new((2.6 * s).max(1.6), (48.0 * s).min(outer.height() * 0.35)),
                )
            };
            painter.rect_filled(nav_rect, 2, Color32::from_rgb(44, 52, 66));
        }
    }

    painter.rect_filled(screen, screen_r, Color32::from_rgb(10, 13, 18));
    painter.rect_stroke(
        screen,
        screen_r,
        Stroke::new(1.0_f32, Color32::from_rgb(32, 39, 50)),
        egui::StrokeKind::Inside,
    );
}

pub(super) fn paint_phone_cutout_idle(
    painter: &egui::Painter,
    screen: Rect,
    design: &PhoneDesign,
    landscape: bool,
    scale: f32,
    accent: Color32,
) {
    let s = scale;
    let cam_inset = (10.5 * s).clamp(5.0, 13.0);
    let draw_lens = |pos: Pos2| {
        let ring = (4.6 * s).clamp(2.2, 5.2);
        let glass = (2.4 * s).clamp(1.2, 3.0);
        painter.circle_filled(pos, ring, Color32::from_rgb(4, 5, 8));
        painter.circle_stroke(
            pos,
            ring,
            Stroke::new(0.8_f32, Color32::from_rgb(34, 42, 56)),
        );
        painter.circle_filled(pos, glass, Color32::from_rgb(12, 22, 38));
        painter.circle_filled(
            pos + Vec2::new(-0.7 * s, -0.7 * s),
            (0.95 * s).max(0.6),
            accent.gamma_multiply(0.75),
        );
    };
    let edge_point = |along_top: f32| -> Pos2 {
        if !landscape {
            Pos2::new(
                screen.min.x + screen.width() * along_top,
                screen.min.y + cam_inset,
            )
        } else {
            Pos2::new(
                screen.min.x + cam_inset,
                screen.max.y - screen.height() * along_top,
            )
        }
    };
    match design.camera {
        CameraLayout::TopBezel => {}
        CameraLayout::CenterPunchHole => draw_lens(edge_point(0.5)),
        CameraLayout::TopLeftPunchHole => draw_lens(edge_point(0.14)),
        CameraLayout::TopRightPunchHole => draw_lens(edge_point(0.86)),
        CameraLayout::PillIsland => {
            let center = edge_point(0.5);
            let pill_size = if !landscape {
                Vec2::new((26.0 * s).clamp(12.0, 28.0), (9.5 * s).clamp(4.5, 10.5))
            } else {
                Vec2::new((9.5 * s).clamp(4.5, 10.5), (26.0 * s).clamp(12.0, 28.0))
            };
            let pill = Rect::from_center_size(center, pill_size);
            painter.rect_filled(pill, 8, Color32::from_rgb(4, 5, 8));
            painter.rect_stroke(
                pill,
                8,
                Stroke::new(0.8_f32, Color32::from_rgb(34, 42, 56)),
                egui::StrokeKind::Inside,
            );
            let delta = if !landscape {
                Vec2::new(6.0 * s, 0.0)
            } else {
                Vec2::new(0.0, 6.0 * s)
            };
            painter.circle_filled(
                center + delta,
                (2.2 * s).clamp(1.0, 2.6),
                Color32::from_rgb(12, 24, 42),
            );
            painter.circle_filled(
                center - delta,
                (1.6 * s).clamp(0.8, 2.0),
                Color32::from_rgb(18, 28, 44),
            );
        }
        CameraLayout::Teardrop => {
            let center = if !landscape {
                Pos2::new(screen.center().x, screen.min.y + 7.5 * s)
            } else {
                Pos2::new(screen.min.x + 7.5 * s, screen.center().y)
            };
            let drop_size = if !landscape {
                Vec2::new((18.0 * s).clamp(9.0, 20.0), (14.0 * s).clamp(7.0, 15.0))
            } else {
                Vec2::new((14.0 * s).clamp(7.0, 15.0), (18.0 * s).clamp(9.0, 20.0))
            };
            painter.rect_filled(
                Rect::from_center_size(center, drop_size),
                8,
                Color32::from_rgb(5, 7, 10),
            );
            draw_lens(center);
        }
    }
}

pub(super) fn paint_design_card(
    ui: &mut egui::Ui,
    width: f32,
    design: &PhoneDesign,
    is_active: bool,
    auto_active: bool,
) -> egui::Response {
    // Toda a carta precisa estar dentro de uma única alocação no pai para que o
    // egui::Grid não trate elementos internos como colunas adicionais.
    let card_h = 102.0;
    ui.allocate_ui_with_layout(
        Vec2::new(width, card_h),
        Layout::top_down(Align::LEFT),
        |ui| {
            let desired = Vec2::new(width, card_h);
            let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
            if ui.is_rect_visible(rect) {
                let painter = ui.painter_at(rect);
                let fill = if is_active {
                    MINT.gamma_multiply(0.11)
                } else if response.hovered() {
                    ELEVATED
                } else {
                    SURFACE
                };
                let stroke = if is_active {
                    Stroke::new(1.4_f32, MINT)
                } else if response.hovered() {
                    Stroke::new(1.0_f32, CYAN.gamma_multiply(0.65))
                } else {
                    Stroke::new(1.0_f32, LINE)
                };
                painter.rect_filled(rect, 12, fill);
                painter.rect_stroke(rect, 12, stroke, egui::StrokeKind::Inside);

                let aspect = design.portrait_aspect.unwrap_or(9.0 / 19.5);
                let preview_h = 74.0;
                let preview_w = (preview_h * aspect).clamp(32.0, 52.0);
                let thumb_outer = Rect::from_center_size(
                    Pos2::new(rect.min.x + 36.0, rect.center().y),
                    Vec2::new(preview_w, preview_h),
                );
                let thumb_scale = (preview_w / 110.0).clamp(0.32, 0.45);
                let thumb_screen = phone_inner_rect(thumb_outer, design, false, thumb_scale);
                paint_phone_hardware(
                    &painter,
                    thumb_outer,
                    thumb_screen,
                    design,
                    PhoneFrameStyle {
                        landscape: false,
                        live: is_active,
                        busy: false,
                        scale: thumb_scale,
                    },
                );
                paint_phone_cutout_idle(
                    &painter,
                    thumb_screen,
                    design,
                    false,
                    thumb_scale,
                    rgb(design.glow_rgb),
                );

                let text_area = Rect::from_min_max(
                    Pos2::new(rect.min.x + 70.0, rect.min.y + 8.0),
                    Pos2::new(rect.max.x - 10.0, rect.max.y - 6.0),
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(text_area)
                        .layout(Layout::top_down(Align::LEFT)),
                    |ui| {
                        ui.set_clip_rect(text_area.intersect(ui.clip_rect()));
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
                        ui.horizontal(|ui| {
                            let pill_reserve = if is_active { 46.0 } else { 0.0 };
                            let brand_w = (text_area.width() - pill_reserve).max(40.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(brand_w, 16.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(design.brand.short_label())
                                                .size(10.5)
                                                .color(rgb(design.glow_rgb)),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                            if is_active {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let tag_text = if auto_active { "Auto" } else { "Ativo" };
                                    let galley = ui.painter().layout_no_wrap(
                                        tag_text.to_owned(),
                                        FontId::proportional(10.0),
                                        MINT,
                                    );
                                    let (pr, _) = ui.allocate_exact_size(
                                        Vec2::new(galley.size().x + 12.0, 16.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().rect_filled(pr, 8, MINT.gamma_multiply(0.14));
                                    ui.painter().rect_stroke(
                                        pr,
                                        8,
                                        Stroke::new(1.0_f32, MINT.gamma_multiply(0.32)),
                                        egui::StrokeKind::Inside,
                                    );
                                    ui.painter().galley(
                                        Pos2::new(
                                            pr.center().x - galley.size().x * 0.5,
                                            pr.center().y - galley.size().y * 0.5,
                                        ),
                                        galley,
                                        MINT,
                                    );
                                });
                            }
                        });
                        ui.add(
                            egui::Label::new(RichText::new(design.name).size(13.0).strong())
                                .truncate(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(design.subtitle).size(11.0).color(MUTED),
                            )
                            .wrap(),
                        );
                    },
                );
            }
            response.on_hover_cursor(egui::CursorIcon::PointingHand)
        },
    )
    .inner
}

pub(super) fn card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let _ = card_styled(ui, None, egui::Margin::same(18), content);
}

pub(super) fn side_card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let _ = card_styled(ui, None, egui::Margin::symmetric(15, 11), content);
}

pub(super) fn card_styled(
    ui: &mut egui::Ui,
    min_inner_height: Option<f32>,
    inner_margin: egui::Margin,
    content: impl FnOnce(&mut egui::Ui),
) -> (Rect, f32) {
    let resp = egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, LINE))
        .corner_radius(14)
        .inner_margin(inner_margin)
        .show(ui, |ui| {
            ui.set_width((ui.available_width()).max(100.0));
            let top_y = ui.cursor().min.y;
            content(ui);
            // Medimos a altura natural do conteúdo e expandimos a partir do topo do cartão;
            // chamar `set_min_height` após os widgets alocaria espaço extra abaixo do cursor.
            let natural_inner_h = ui.min_rect().height();
            if let Some(h) = min_inner_height
                && h > natural_inner_h
            {
                ui.expand_to_include_y(top_y + h);
            }
            natural_inner_h
        });
    let r = resp.response.rect;
    ui.painter().line_segment(
        [
            Pos2::new(r.min.x + 18.0, r.min.y + 1.0),
            Pos2::new(r.max.x - 18.0, r.min.y + 1.0),
        ],
        Stroke::new(1.0_f32, Color32::from_white_alpha(8)),
    );
    (r, resp.inner)
}

pub(super) fn paired_cards_row<T>(
    ui: &mut egui::Ui,
    id_salt: &str,
    state: &mut T,
    left: impl FnOnce(&mut egui::Ui, &mut T),
    right: impl FnOnce(&mut egui::Ui, &mut T),
) {
    let avail_w = ui.available_width().max(220.0);
    let gap = 12.0;
    let col_w = ((avail_w - gap) * 0.5).max(100.0);
    let bucket = (
        col_w.round() as i32,
        ui.ctx().content_rect().width().round() as i32,
    );
    let mem_id = ui.make_persistent_id(id_salt);
    let target_h = ui.data(|d| {
        d.get_temp::<((i32, i32), f32)>(mem_id)
            .and_then(|(b, h)| (b == bucket).then_some(h))
    });
    let mut h0 = 0.0_f32;
    let mut h1 = 0.0_f32;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.allocate_ui_with_layout(Vec2::new(col_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
            h0 = card_styled(ui, target_h, egui::Margin::same(18), |ui| left(ui, state)).1;
        });
        ui.allocate_ui_with_layout(Vec2::new(col_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
            h1 = card_styled(ui, target_h, egui::Margin::same(18), |ui| right(ui, state)).1;
        });
    });
    let natural_max = h0.max(h1);
    if target_h.is_none_or(|prev| (prev - natural_max).abs() > 0.5) {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(mem_id, (bucket, natural_max)));
}

pub(super) fn nav_item(
    ui: &mut egui::Ui,
    icon: NavIcon,
    label: &str,
    selected: bool,
) -> egui::Response {
    let desired = Vec2::new(ui.available_width(), 33.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            label,
        )
    });
    if ui.is_rect_visible(rect) {
        let focused = response.has_focus();
        let highlighted = response.hovered() || focused;
        if selected || highlighted {
            let fill = if selected {
                MINT.gamma_multiply(if highlighted { 0.20 } else { 0.14 })
            } else {
                ELEVATED
            };
            let stroke = if focused {
                Stroke::new(2.0_f32, CYAN)
            } else if selected {
                Stroke::new(1.0_f32, MINT.gamma_multiply(0.42))
            } else {
                Stroke::NONE
            };
            ui.painter()
                .rect(rect, 9, fill, stroke, egui::StrokeKind::Inside);
        }
        if selected {
            let indicator = Rect::from_min_size(
                Pos2::new(rect.min.x + 5.0, rect.min.y + 8.0),
                Vec2::new(3.0, rect.height() - 16.0),
            );
            ui.painter().rect_filled(indicator, 2, MINT);
            // Chevron vetorial discreto no item selecionado
            let c = Pos2::new(rect.max.x - 13.0, rect.center().y);
            ui.painter().line_segment(
                [c + Vec2::new(-2.0, -3.5), c + Vec2::new(2.0, 0.0)],
                Stroke::new(1.4_f32, MINT),
            );
            ui.painter().line_segment(
                [c + Vec2::new(2.0, 0.0), c + Vec2::new(-2.0, 3.5)],
                Stroke::new(1.4_f32, MINT),
            );
        }
        let icon_color = if selected {
            MINT
        } else if highlighted {
            TEXT
        } else {
            MUTED
        };
        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.min.x + 22.0, rect.center().y),
            Vec2::splat(16.0),
        );
        paint_nav_icon(ui.painter(), icon_rect, icon, icon_color);
        let text_color = if selected || highlighted { TEXT } else { MUTED };
        ui.painter().text(
            Pos2::new(rect.min.x + 38.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.5),
            text_color,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn paint_brand_mark(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, 11, Color32::from_rgb(15, 29, 28));
    painter.rect_stroke(
        rect,
        11,
        Stroke::new(1.3_f32, MINT.gamma_multiply(0.58)),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.36;
    arc_segments(
        painter,
        c,
        r,
        -135.0,
        45.0,
        14,
        Stroke::new(1.2_f32, CYAN.gamma_multiply(0.45)),
    );
    arc_segments(
        painter,
        c,
        r,
        90.0,
        205.0,
        10,
        Stroke::new(1.2_f32, MINT.gamma_multiply(0.45)),
    );
    painter.circle_filled(c, r * 0.72, MINT.gamma_multiply(0.11));
    painter.line_segment(
        [c + Vec2::new(-7.5, -5.5), c + Vec2::new(0.0, 7.5)],
        Stroke::new(2.8_f32, MINT),
    );
    painter.line_segment(
        [c + Vec2::new(0.0, 7.5), c + Vec2::new(7.5, -5.5)],
        Stroke::new(2.8_f32, MINT),
    );
    painter.circle_filled(c + Vec2::new(0.0, -7.8), 1.8, CYAN);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum VecIcon {
    Usb,
    Wifi,
    Search,
    Phone,
    Rotate,
    Compact,
    Keyboard,
    Mouse,
    Power,
    Pin,
    Upload,
    Panel,
    Palette,
    Shield,
    Alert,
    Check,
    Battery,
    Cpu,
    Storage,
    Grid,
}

pub(super) fn paint_vec_icon(painter: &egui::Painter, rect: Rect, icon: VecIcon, color: Color32) {
    let c = rect.center();
    let s = (rect.width().min(rect.height()) / 14.0).clamp(0.65, 1.5);
    let stroke = Stroke::new(1.4_f32 * s.min(1.15), color);
    let p = |dx: f32, dy: f32| c + Vec2::new(dx * s, dy * s);

    match icon {
        VecIcon::Usb => {
            painter.line_segment([p(0.0, 5.5), p(0.0, -5.5)], stroke);
            painter.line_segment([p(-2.2, -3.5), p(0.0, -5.8)], stroke);
            painter.line_segment([p(2.2, -3.5), p(0.0, -5.8)], stroke);
            painter.circle_filled(p(0.0, 5.5), 1.7 * s, color);
            painter.line_segment([p(0.0, 2.2), p(-3.8, -0.5)], stroke);
            painter.circle_filled(p(-3.8, -1.6), 1.3 * s, color);
            painter.line_segment([p(0.0, 1.0), p(3.8, -1.6)], stroke);
            painter.rect_filled(
                Rect::from_center_size(p(3.8, -2.5), Vec2::splat(2.6 * s)),
                0,
                color,
            );
        }
        VecIcon::Wifi => {
            let base = p(0.0, 4.2);
            painter.circle_filled(base, 1.5 * s, color);
            arc_segments(painter, base, 4.8 * s, -135.0, -45.0, 8, stroke);
            arc_segments(painter, base, 8.2 * s, -135.0, -45.0, 10, stroke);
        }
        VecIcon::Search => {
            let lc = p(-1.2, -1.2);
            painter.circle_stroke(lc, 3.8 * s, stroke);
            painter.line_segment([lc + Vec2::splat(2.7 * s), p(5.2, 5.2)], stroke);
        }
        VecIcon::Phone => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(8.6 * s, 12.6 * s)),
                2,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.circle_filled(p(0.0, -4.0), 0.9 * s, color);
            painter.line_segment([p(-1.8, 4.2), p(1.8, 4.2)], stroke);
        }
        VecIcon::Rotate => {
            arc_segments(painter, c, 4.8 * s, -45.0, 250.0, 14, stroke);
            painter.line_segment([p(2.2, -5.0), p(4.5, -3.2)], stroke);
            painter.line_segment([p(4.5, -3.2), p(2.0, -2.0)], stroke);
        }
        VecIcon::Compact => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(12.2 * s, 9.6 * s)),
                2,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(
                Rect::from_min_size(p(0.5, 0.2), Vec2::new(4.4 * s, 3.4 * s)),
                1,
                color,
            );
        }
        VecIcon::Keyboard => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(12.8 * s, 8.8 * s)),
                2,
                stroke,
                egui::StrokeKind::Inside,
            );
            for kx in [-3.4, -1.1, 1.1, 3.4] {
                painter.circle_filled(p(kx, -1.5), 0.75 * s, color);
            }
            painter.line_segment([p(-3.2, 1.8), p(3.2, 1.8)], stroke);
        }
        VecIcon::Mouse => {
            let pts = [
                p(-3.5, -5.2),
                p(-3.5, 4.6),
                p(-0.8, 2.2),
                p(1.5, 5.4),
                p(2.9, 4.5),
                p(0.8, 1.5),
                p(4.0, 1.0),
                p(-3.5, -5.2),
            ];
            for pair in pts.windows(2) {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
        }
        VecIcon::Power => {
            arc_segments(painter, c, 4.6 * s, -52.0, 232.0, 12, stroke);
            painter.line_segment([p(0.0, -5.8), p(0.0, -1.0)], stroke);
        }
        VecIcon::Pin => {
            painter.line_segment([p(-3.0, -4.5), p(3.0, -4.5)], stroke);
            painter.line_segment([p(-2.0, -4.5), p(-3.5, 1.0)], stroke);
            painter.line_segment([p(2.0, -4.5), p(3.5, 1.0)], stroke);
            painter.line_segment([p(-4.5, 1.0), p(4.5, 1.0)], stroke);
            painter.line_segment([p(0.0, 1.0), p(0.0, 5.8)], stroke);
        }
        VecIcon::Upload => {
            painter.line_segment([p(0.0, 2.2), p(0.0, -5.2)], stroke);
            painter.line_segment([p(-3.0, -2.2), p(0.0, -5.2)], stroke);
            painter.line_segment([p(3.0, -2.2), p(0.0, -5.2)], stroke);
            painter.line_segment([p(-5.0, 2.5), p(-5.0, 5.0)], stroke);
            painter.line_segment([p(-5.0, 5.0), p(5.0, 5.0)], stroke);
            painter.line_segment([p(5.0, 5.0), p(5.0, 2.5)], stroke);
        }
        VecIcon::Panel => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(12.2 * s, 9.6 * s)),
                2,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([p(-1.8, -4.6), p(-1.8, 4.6)], stroke);
        }
        VecIcon::Palette => {
            painter.rect_stroke(
                Rect::from_center_size(p(-1.8, -0.6), Vec2::new(6.8 * s, 10.6 * s)),
                2,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_center_size(p(2.2, 0.8), Vec2::new(6.8 * s, 10.6 * s)),
                2,
                Stroke::new(1.2 * s.min(1.15), color.gamma_multiply(0.65)),
                egui::StrokeKind::Inside,
            );
        }
        VecIcon::Shield => {
            let pts = [
                p(0.0, -5.6),
                p(4.8, -3.6),
                p(4.4, 1.6),
                p(0.0, 5.6),
                p(-4.4, 1.6),
                p(-4.8, -3.6),
                p(0.0, -5.6),
            ];
            for pair in pts.windows(2) {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
            painter.circle_filled(c, 1.4 * s, color);
        }
        VecIcon::Alert => {
            let pts = [p(0.0, -5.2), p(5.4, 4.6), p(-5.4, 4.6), p(0.0, -5.2)];
            for pair in pts.windows(2) {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
            painter.line_segment([p(0.0, -1.6), p(0.0, 1.6)], stroke);
            painter.circle_filled(p(0.0, 3.1), 0.9 * s, color);
        }
        VecIcon::Check => {
            painter.circle_stroke(
                c,
                5.4 * s,
                Stroke::new(1.2 * s.min(1.15), color.gamma_multiply(0.55)),
            );
            painter.line_segment([p(-2.6, 0.2), p(-0.6, 2.4)], stroke);
            painter.line_segment([p(-0.6, 2.4), p(3.0, -2.2)], stroke);
        }
        VecIcon::Battery => {
            painter.rect_stroke(
                Rect::from_center_size(p(-0.8, 0.0), Vec2::new(10.2 * s, 6.8 * s)),
                1.5,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(
                Rect::from_center_size(p(5.2, 0.0), Vec2::new(1.8 * s, 3.2 * s)),
                1,
                color,
            );
            painter.rect_filled(
                Rect::from_min_size(p(-4.4, -1.8), Vec2::new(4.8 * s, 3.6 * s)),
                1,
                color.gamma_multiply(0.75),
            );
        }
        VecIcon::Cpu => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(7.6 * s)),
                1.5,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(Rect::from_center_size(c, Vec2::splat(2.8 * s)), 0.5, color);
            for d in [-2.0, 2.0] {
                painter.line_segment([p(d, -5.6), p(d, -3.8)], stroke);
                painter.line_segment([p(d, 3.8), p(d, 5.6)], stroke);
                painter.line_segment([p(-5.6, d), p(-3.8, d)], stroke);
                painter.line_segment([p(3.8, d), p(5.6, d)], stroke);
            }
        }
        VecIcon::Storage => {
            painter.rect_stroke(
                Rect::from_center_size(p(0.0, -2.5), Vec2::new(11.0 * s, 4.2 * s)),
                1.5,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_center_size(p(0.0, 2.8), Vec2::new(11.0 * s, 4.2 * s)),
                1.5,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.circle_filled(p(-3.2, -2.5), 0.8 * s, color);
            painter.circle_filled(p(-3.2, 2.8), 0.8 * s, color);
        }
        VecIcon::Grid => {
            for dx in [-3.0, 3.0] {
                for dy in [-3.0, 3.0] {
                    painter.rect_stroke(
                        Rect::from_center_size(p(dx, dy), Vec2::splat(4.2 * s)),
                        1.0,
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
    }
}

fn button_surface(
    ui: &egui::Ui,
    rect: Rect,
    response: &egui::Response,
    radius: u8,
    accent: Color32,
    emphasized: bool,
) -> Color32 {
    let enabled = ui.is_enabled();
    let focused = enabled && response.has_focus();
    let highlighted = focused || (enabled && response.hovered());
    let fill = if !enabled {
        PANEL
    } else if response.is_pointer_button_down_on() {
        accent.gamma_multiply(0.24)
    } else if emphasized {
        accent.gamma_multiply(if highlighted { 0.19 } else { 0.14 })
    } else if highlighted {
        SURFACE
    } else {
        ELEVATED
    };
    let border = if focused {
        Stroke::new(2.0_f32, CYAN)
    } else if enabled && (emphasized || highlighted) {
        Stroke::new(
            1.0_f32,
            accent.gamma_multiply(if emphasized { 0.60 } else { 0.48 }),
        )
    } else {
        Stroke::new(1.0_f32, LINE)
    };
    ui.painter()
        .rect(rect, radius, fill, border, egui::StrokeKind::Inside);
    // A Ui já reduz a opacidade de todos os elementos desabilitados.
    if enabled && (emphasized || highlighted) {
        accent
    } else {
        MUTED
    }
}

pub(super) fn vec_pill_button(
    ui: &mut egui::Ui,
    icon: VecIcon,
    label: &str,
    active: bool,
    accent: Color32,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let font = FontId::proportional(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    let desired = Vec2::new((galley.size().x + 32.0).max(58.0), 25.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, active, label)
    });
    if ui.is_rect_visible(rect) {
        let icon_fg = button_surface(ui, rect, &response, 7, accent, active);
        let fg = if enabled && active { accent } else { TEXT };
        let start_x = rect.center().x - (galley.size().x + 16.0) * 0.5;
        paint_vec_icon(
            ui.painter(),
            Rect::from_center_size(Pos2::new(start_x + 6.0, rect.center().y), Vec2::splat(12.0)),
            icon,
            icon_fg,
        );
        let text_pos = Pos2::new(start_x + 16.0, rect.center().y - galley.size().y * 0.5);
        ui.painter().galley(text_pos, galley, fg);
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

pub(super) fn vec_button(
    ui: &mut egui::Ui,
    icon: VecIcon,
    label: &str,
    accent: Color32,
    emphasized: bool,
    size: Vec2,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let font = FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    let width = size.x.max(galley.size().x + 38.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size.y), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    if ui.is_rect_visible(rect) {
        let icon_fg = button_surface(ui, rect, &response, 9, accent, emphasized);
        let fg = if enabled && emphasized { accent } else { TEXT };
        let total_w = 18.0 + galley.size().x;
        let start_x = rect.center().x - total_w * 0.5;
        paint_vec_icon(
            ui.painter(),
            Rect::from_center_size(Pos2::new(start_x + 6.5, rect.center().y), Vec2::splat(13.0)),
            icon,
            icon_fg,
        );
        ui.painter().galley(
            Pos2::new(start_x + 18.0, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

pub(super) fn section_heading(ui: &mut egui::Ui, icon: VecIcon, title: &str, accent: Color32) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        paint_vec_icon(ui.painter(), r, icon, accent);
        ui.label(RichText::new(title).color(MUTED).size(11.5).strong());
    });
}

pub(super) fn paint_vectra_stage_emblem(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    accent: Color32,
) {
    // Brilho e símbolo compartilham a mesma origem em qualquer tamanho de janela.
    painter.circle_filled(center, radius * (72.0 / 27.0), accent.gamma_multiply(0.035));
    painter.circle_filled(center, radius * (46.0 / 27.0), accent.gamma_multiply(0.055));
    painter.circle_filled(center, radius * 1.35, accent.gamma_multiply(0.05));
    for (start, end) in [(-155.0, -55.0), (-25.0, 75.0), (105.0, 185.0)] {
        arc_segments(
            painter,
            center,
            radius * 1.18,
            start,
            end,
            10,
            Stroke::new(1.2_f32, accent.gamma_multiply(0.32)),
        );
    }
    painter.circle_filled(center, radius, CARD);
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(1.2_f32, accent.gamma_multiply(0.48)),
    );
    painter.circle_filled(center, radius - 5.5, accent.gamma_multiply(0.11));
    let s = radius / 28.0;
    painter.line_segment(
        [
            center + Vec2::new(-8.5, -5.0) * s,
            center + Vec2::new(0.0, 8.8) * s,
        ],
        Stroke::new((2.5_f32 * s).max(1.8), accent),
    );
    painter.line_segment(
        [
            center + Vec2::new(0.0, 8.8) * s,
            center + Vec2::new(8.5, -5.0) * s,
        ],
        Stroke::new((2.5_f32 * s).max(1.8), accent),
    );
    painter.circle_filled(center + Vec2::new(0.0, -9.2) * s, (1.9 * s).max(1.2), CYAN);
}

pub(super) fn paint_studio_vector_backdrop(
    painter: &egui::Painter,
    stage: Rect,
    outer: Rect,
    live: bool,
    busy: bool,
) {
    let min_dim = stage.width().min(stage.height());
    if min_dim >= 220.0 {
        let base_r = (outer.width().max(outer.height()) * 0.44).clamp(60.0, min_dim * 0.46);
        let ring_col = if live {
            MINT.gamma_multiply(0.10)
        } else if busy {
            AMBER.gamma_multiply(0.10)
        } else {
            LINE_SOFT.gamma_multiply(0.85)
        };
        for (mul, start, end) in [
            (1.0, -145.0, -35.0),
            (1.0, 35.0, 145.0),
            (1.22, -40.0, 40.0),
            (1.22, 140.0, 220.0),
        ] {
            arc_segments(
                painter,
                outer.center(),
                base_r * mul,
                start,
                end,
                16,
                Stroke::new(1.0_f32, ring_col),
            );
        }
        // Cantoneiras vetoriais de enquadramento no estúdio
        let tick = 12.0;
        let pad = 16.0;
        let tick_col = LINE.gamma_multiply(0.55);
        for (corner, dx, dy) in [
            (Pos2::new(stage.min.x + pad, stage.min.y + pad), 1.0, 1.0),
            (Pos2::new(stage.max.x - pad, stage.min.y + pad), -1.0, 1.0),
            (Pos2::new(stage.min.x + pad, stage.max.y - pad), 1.0, -1.0),
            (Pos2::new(stage.max.x - pad, stage.max.y - pad), -1.0, -1.0),
        ] {
            painter.line_segment(
                [corner, corner + Vec2::new(tick * dx, 0.0)],
                Stroke::new(1.0_f32, tick_col),
            );
            painter.line_segment(
                [corner, corner + Vec2::new(0.0, tick * dy)],
                Stroke::new(1.0_f32, tick_col),
            );
        }
    }
    // Sombra vetorial de apoio no plano do palco
    let floor_rect = Rect::from_center_size(
        Pos2::new(outer.center().x, outer.max.y + 13.0),
        Vec2::new((outer.width() * 0.72).max(24.0), 8.0),
    );
    painter.rect_filled(floor_rect, 4, Color32::from_black_alpha(68));
}

pub(super) fn paint_empty_device_diagram(ui: &mut egui::Ui, accent: Color32) {
    let w = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 50.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, 11, ELEVATED);
        p.rect_stroke(
            rect,
            11,
            Stroke::new(1.0_f32, LINE_SOFT),
            egui::StrokeKind::Inside,
        );
        let cx = rect.center().x;
        let cy = rect.center().y;
        paint_vec_icon(
            p,
            Rect::from_center_size(Pos2::new(cx - 38.0, cy), Vec2::splat(22.0)),
            VecIcon::Phone,
            TEXT,
        );
        for step in [-14.0_f32, -2.0, 10.0] {
            p.circle_filled(Pos2::new(cx + step, cy), 1.8, accent.gamma_multiply(0.65));
        }
        let target = Pos2::new(cx + 38.0, cy);
        p.circle_filled(target, 14.0, accent.gamma_multiply(0.14));
        p.circle_stroke(
            target,
            14.0,
            Stroke::new(1.0_f32, accent.gamma_multiply(0.4)),
        );
        paint_vec_icon(
            p,
            Rect::from_center_size(target, Vec2::splat(14.0)),
            VecIcon::Usb,
            accent,
        );
    }
}

pub(super) fn paint_vector_drop_zone(ui: &mut egui::Ui, enabled: bool) {
    let w = ui.available_width().max(120.0);
    let accent = if enabled { MINT } else { AMBER };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 128.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, 12, Color32::from_rgb(16, 20, 27));
        p.rect_stroke(
            rect,
            12,
            Stroke::new(1.0_f32, accent.gamma_multiply(0.28)),
            egui::StrokeKind::Inside,
        );
        let icon_c = Pos2::new(rect.center().x, rect.center().y - 18.0);
        arc_segments(
            p,
            icon_c,
            23.0,
            -150.0,
            -30.0,
            12,
            Stroke::new(1.2_f32, accent.gamma_multiply(0.35)),
        );
        arc_segments(
            p,
            icon_c,
            23.0,
            30.0,
            150.0,
            12,
            Stroke::new(1.2_f32, accent.gamma_multiply(0.35)),
        );
        p.circle_filled(icon_c, 18.0, accent.gamma_multiply(0.12));
        paint_vec_icon(
            p,
            Rect::from_center_size(icon_c, Vec2::splat(16.0)),
            VecIcon::Upload,
            accent,
        );
        let clipped = p.with_clip_rect(rect.shrink(4.0));
        let text_w = (rect.width() - 24.0).max(60.0);
        let title = centered_wrapped_galley(
            &clipped,
            "Solte arquivos ou pastas aqui",
            FontId::proportional(14.0),
            TEXT,
            text_w,
        );
        let subtitle = centered_wrapped_galley(
            &clipped,
            "Os envios usam pasta exclusiva por lote sem apagar os originais.",
            FontId::proportional(11.5),
            MUTED,
            text_w,
        );
        let title_y = rect.center().y + 10.0;
        clipped.galley(
            Pos2::new(
                rect.center().x - title.rect.center().x,
                title_y - title.rect.min.y,
            ),
            title.clone(),
            TEXT,
        );
        let sub_y = title_y + title.size().y + 3.0;
        clipped.galley(
            Pos2::new(
                rect.center().x - subtitle.rect.center().x,
                sub_y - subtitle.rect.min.y,
            ),
            subtitle,
            MUTED,
        );
    }
}

pub(super) fn paint_grip_dots(painter: &egui::Painter, rect: Rect, color: Color32) {
    for col in 0..2 {
        for row in 0..3 {
            let x = rect.min.x + 2.5 + (col as f32) * 4.5;
            let y = rect.min.y + 3.0 + (row as f32) * 4.5;
            painter.circle_filled(Pos2::new(x, y), 1.25, color);
        }
    }
}

pub(super) fn arc_segments(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_deg: f32,
    end_deg: f32,
    steps: usize,
    stroke: Stroke,
) {
    let mut prev = None;
    for i in 0..=steps {
        let t = (i as f32) / (steps as f32);
        let rad = (start_deg + (end_deg - start_deg) * t).to_radians();
        let pt = Pos2::new(center.x + radius * rad.cos(), center.y + radius * rad.sin());
        if let Some(p) = prev {
            painter.line_segment([p, pt], stroke);
        }
        prev = Some(pt);
    }
}

pub(super) fn paint_nav_icon(painter: &egui::Painter, rect: Rect, icon: NavIcon, color: Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.5_f32, color);
    match icon {
        NavIcon::Mirror => {
            let phone = Rect::from_center_size(c, Vec2::new(9.5, 14.0));
            painter.rect_stroke(phone, 2.5, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [c + Vec2::new(-1.8, -4.5), c + Vec2::new(1.8, -4.5)],
                Stroke::new(1.2_f32, color),
            );
            painter.line_segment(
                [c + Vec2::new(-2.0, 4.5), c + Vec2::new(2.0, 4.5)],
                Stroke::new(1.2_f32, color),
            );
        }
        NavIcon::Device => {
            let box_rect = Rect::from_center_size(c, Vec2::new(11.0, 11.0));
            painter.rect_stroke(box_rect, 2.5, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [c + Vec2::new(-2.5, 1.5), c + Vec2::new(-2.5, -1.5)],
                stroke,
            );
            painter.line_segment([c + Vec2::new(0.0, 2.5), c + Vec2::new(0.0, -2.5)], stroke);
            painter.line_segment([c + Vec2::new(2.5, 0.5), c + Vec2::new(2.5, -2.0)], stroke);
        }
        NavIcon::Files => {
            painter.line_segment(
                [c + Vec2::new(-5.5, -2.5), c + Vec2::new(5.0, -2.5)],
                stroke,
            );
            painter.line_segment([c + Vec2::new(2.0, -5.0), c + Vec2::new(5.0, -2.5)], stroke);
            painter.line_segment([c + Vec2::new(2.0, 0.0), c + Vec2::new(5.0, -2.5)], stroke);
            painter.line_segment([c + Vec2::new(5.5, 2.5), c + Vec2::new(-5.0, 2.5)], stroke);
            painter.line_segment([c + Vec2::new(-2.0, 0.0), c + Vec2::new(-5.0, 2.5)], stroke);
            painter.line_segment([c + Vec2::new(-2.0, 5.0), c + Vec2::new(-5.0, 2.5)], stroke);
        }
        NavIcon::Connections => {
            let base = c + Vec2::new(0.0, 4.5);
            painter.circle_filled(base, 1.6, color);
            arc_segments(painter, base, 5.2, -135.0, -45.0, 8, stroke);
            arc_segments(painter, base, 9.0, -135.0, -45.0, 10, stroke);
        }
        NavIcon::Commands => {
            let pts = [
                c + Vec2::new(1.5, -6.5),
                c + Vec2::new(-4.0, 0.5),
                c + Vec2::new(0.5, 0.5),
                c + Vec2::new(-1.5, 6.5),
                c + Vec2::new(4.0, -0.5),
                c + Vec2::new(-0.5, -0.5),
            ];
            for pair in pts.windows(2) {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
        }
        NavIcon::Settings => {
            for (dy, knob_x) in [(-4.2_f32, -2.5_f32), (0.0, 2.5), (4.2, -1.0)] {
                painter.line_segment(
                    [c + Vec2::new(-6.0, dy), c + Vec2::new(6.0, dy)],
                    Stroke::new(1.3_f32, color),
                );
                painter.circle_filled(c + Vec2::new(knob_x, dy), 2.1, PANEL);
                painter.circle_stroke(c + Vec2::new(knob_x, dy), 2.1, stroke);
            }
        }
        NavIcon::Broken => {
            let phone = Rect::from_center_size(c, Vec2::new(9.5, 14.0));
            painter.rect_stroke(phone, 2.2, stroke, egui::StrokeKind::Inside);
            painter.line_segment([c + Vec2::new(3.5, -4.5), c + Vec2::new(-1.0, 0.0)], stroke);
            painter.line_segment([c + Vec2::new(-1.0, 0.0), c + Vec2::new(1.5, 1.5)], stroke);
            painter.line_segment([c + Vec2::new(1.5, 1.5), c + Vec2::new(-2.0, 4.5)], stroke);
        }
        NavIcon::Privacy => {
            let pts = [
                c + Vec2::new(0.0, -6.5),
                c + Vec2::new(5.5, -4.2),
                c + Vec2::new(5.0, 1.8),
                c + Vec2::new(0.0, 6.5),
                c + Vec2::new(-5.0, 1.8),
                c + Vec2::new(-5.5, -4.2),
                c + Vec2::new(0.0, -6.5),
            ];
            for pair in pts.windows(2) {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
            painter.circle_filled(c, 1.7, color);
        }
    }
}

pub(super) fn paint_key_glyph(painter: &egui::Painter, rect: Rect, key: Key, color: Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.5_f32, color);
    let arrow = |tail: Pos2, tip: Pos2, direction: Vec2| {
        let base = tip - direction * 3.5;
        let side = Vec2::new(-direction.y, direction.x) * 3.5;
        painter.line_segment([tail, tip], stroke);
        painter.line_segment([base + side, tip], stroke);
        painter.line_segment([base - side, tip], stroke);
    };
    match key {
        Key::Back => {
            painter.line_segment([c + Vec2::new(2.0, -4.0), c + Vec2::new(-2.5, 0.0)], stroke);
            painter.line_segment([c + Vec2::new(-2.5, 0.0), c + Vec2::new(2.0, 4.0)], stroke);
        }
        Key::Home => {
            painter.line_segment([c + Vec2::new(-4.5, 0.0), c + Vec2::new(0.0, -4.2)], stroke);
            painter.line_segment([c + Vec2::new(0.0, -4.2), c + Vec2::new(4.5, 0.0)], stroke);
            painter.line_segment([c + Vec2::new(-3.2, 0.0), c + Vec2::new(-3.2, 4.2)], stroke);
            painter.line_segment([c + Vec2::new(3.2, 0.0), c + Vec2::new(3.2, 4.2)], stroke);
            painter.line_segment([c + Vec2::new(-3.2, 4.2), c + Vec2::new(3.2, 4.2)], stroke);
        }
        Key::Recents => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(8.0)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        Key::Wake => {
            painter.circle_stroke(c, 2.4, stroke);
            for (dx, dy) in [(0.0, -4.8), (0.0, 4.8), (-4.8, 0.0), (4.8, 0.0)] {
                painter.line_segment(
                    [c + Vec2::new(dx * 0.72, dy * 0.72), c + Vec2::new(dx, dy)],
                    Stroke::new(1.3_f32, color),
                );
            }
        }
        Key::Power => {
            arc_segments(painter, c, 4.2, -55.0, 235.0, 10, stroke);
            painter.line_segment([c + Vec2::new(0.0, -5.2), c + Vec2::new(0.0, -1.0)], stroke);
        }
        Key::VolumeDown => {
            painter.line_segment([c + Vec2::new(-4.0, 0.0), c + Vec2::new(4.0, 0.0)], stroke);
        }
        Key::VolumeUp => {
            painter.line_segment([c + Vec2::new(-4.0, 0.0), c + Vec2::new(4.0, 0.0)], stroke);
            painter.line_segment([c + Vec2::new(0.0, -4.0), c + Vec2::new(0.0, 4.0)], stroke);
        }
        Key::Mute => {
            painter.line_segment([c + Vec2::new(-3.5, -3.5), c + Vec2::new(3.5, 3.5)], stroke);
            painter.line_segment([c + Vec2::new(3.5, -3.5), c + Vec2::new(-3.5, 3.5)], stroke);
        }
        Key::PlayPause => {
            painter.line_segment(
                [c + Vec2::new(-4.0, -3.5), c + Vec2::new(-0.5, 0.0)],
                stroke,
            );
            painter.line_segment([c + Vec2::new(-0.5, 0.0), c + Vec2::new(-4.0, 3.5)], stroke);
            painter.line_segment([c + Vec2::new(1.5, -3.5), c + Vec2::new(1.5, 3.5)], stroke);
            painter.line_segment([c + Vec2::new(4.2, -3.5), c + Vec2::new(4.2, 3.5)], stroke);
        }
        Key::Previous => {
            painter.line_segment(
                [c + Vec2::new(-3.5, -3.5), c + Vec2::new(-3.5, 3.5)],
                stroke,
            );
            painter.line_segment([c + Vec2::new(3.0, -3.5), c + Vec2::new(-1.0, 0.0)], stroke);
            painter.line_segment([c + Vec2::new(-1.0, 0.0), c + Vec2::new(3.0, 3.5)], stroke);
        }
        Key::Next => {
            painter.line_segment([c + Vec2::new(-3.0, -3.5), c + Vec2::new(1.0, 0.0)], stroke);
            painter.line_segment([c + Vec2::new(1.0, 0.0), c + Vec2::new(-3.0, 3.5)], stroke);
            painter.line_segment([c + Vec2::new(3.5, -3.5), c + Vec2::new(3.5, 3.5)], stroke);
        }
        Key::StopMedia => {
            painter.rect_filled(Rect::from_center_size(c, Vec2::splat(7.0)), 1.5, color);
        }
        Key::Up => arrow(c + Vec2::Y * 5.0, c - Vec2::Y * 5.0, -Vec2::Y),
        Key::Down => arrow(c - Vec2::Y * 5.0, c + Vec2::Y * 5.0, Vec2::Y),
        Key::Left => arrow(c + Vec2::X * 5.0, c - Vec2::X * 5.0, -Vec2::X),
        Key::Right => arrow(c - Vec2::X * 5.0, c + Vec2::X * 5.0, Vec2::X),
        Key::Tab => {
            arrow(c - Vec2::X * 5.0, c + Vec2::X * 2.0, Vec2::X);
            painter.line_segment([c + Vec2::new(5.0, -4.5), c + Vec2::new(5.0, 4.5)], stroke);
        }
        Key::Enter => {
            let bend = c + Vec2::new(4.5, 1.0);
            painter.line_segment([c + Vec2::new(4.5, -4.0), bend], stroke);
            arrow(bend, c + Vec2::new(-4.5, 1.0), -Vec2::X);
        }
        Key::Escape => {
            let tip = c + Vec2::new(-4.0, -4.0);
            painter.line_segment([tip, c + Vec2::new(4.0, 4.0)], stroke);
            painter.line_segment([tip, tip + Vec2::X * 6.0], stroke);
            painter.line_segment([tip, tip + Vec2::Y * 6.0], stroke);
        }
        Key::Delete | Key::ForwardDelete => {
            let sign = if key == Key::Delete { 1.0 } else { -1.0 };
            let point = |x: f32, y: f32| c + Vec2::new(x * sign, y);
            let outline = [
                point(-5.5, 0.0),
                point(-2.0, -4.0),
                point(5.0, -4.0),
                point(5.0, 4.0),
                point(-2.0, 4.0),
                point(-5.5, 0.0),
            ];
            for segment in outline.windows(2) {
                painter.line_segment([segment[0], segment[1]], stroke);
            }
            painter.line_segment([point(-0.5, -1.5), point(2.5, 1.5)], stroke);
            painter.line_segment([point(-0.5, 1.5), point(2.5, -1.5)], stroke);
        }
    }
}

pub(super) fn key_tile_button(
    ui: &mut egui::Ui,
    size: Vec2,
    label: &str,
    key: Key,
    accent: Color32,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(12.5), TEXT);
    let actual_w = size
        .x
        .max(galley.size().x + 42.0)
        .min(ui.available_width().max(size.x));
    let (rect, response) = ui.allocate_exact_size(Vec2::new(actual_w, size.y), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    if ui.is_rect_visible(rect) {
        let glyph_color = button_surface(ui, rect, &response, 9, accent, false);
        let glyph_rect = Rect::from_center_size(
            Pos2::new(rect.min.x + 17.0, rect.center().y),
            Vec2::splat(12.0),
        );
        paint_key_glyph(ui.painter(), glyph_rect, key, glyph_color);
        let p = ui.painter_at(rect.shrink2(Vec2::new(6.0, 2.0)));
        p.galley(
            Pos2::new(rect.min.x + 30.0, rect.center().y - galley.size().y * 0.5),
            galley,
            TEXT,
        );
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

pub(super) fn compact_pill_button(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    accent: Color32,
) -> egui::Response {
    let fill = if active {
        accent.gamma_multiply(0.18)
    } else {
        ELEVATED
    };
    let border = if active {
        accent.gamma_multiply(0.65)
    } else {
        LINE
    };
    let text_color = if active { accent } else { TEXT };
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = Vec2::new(9.0, 4.0);
        ui.add(
            egui::Button::new(RichText::new(label).size(11.5).color(text_color))
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, border))
                .corner_radius(7)
                .min_size(Vec2::new(0.0, 25.0)),
        )
    })
    .inner
}

pub(super) fn pill_choice(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    accent: Color32,
) -> egui::Response {
    let fill = if selected {
        accent.gamma_multiply(0.18)
    } else {
        ELEVATED
    };
    let border = if selected {
        accent.gamma_multiply(0.75)
    } else {
        LINE
    };
    let text = if selected { accent } else { TEXT };
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = Vec2::new(11.0, 5.0);
        ui.add(
            egui::Button::new(RichText::new(label).size(12.5).color(text))
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, border))
                .corner_radius(9)
                .min_size(Vec2::new(0.0, 28.0)),
        )
    })
    .inner
}

pub(super) fn status_dot(ui: &mut egui::Ui, color: Color32, box_size: f32) {
    let (dot, _) = ui.allocate_exact_size(Vec2::splat(box_size), Sense::hover());
    ui.painter().circle_filled(dot.center(), 3.2, color);
}

pub(super) fn step_badge(ui: &mut egui::Ui, step: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 10.0, color.gamma_multiply(0.14));
    ui.painter().circle_stroke(
        rect.center(),
        10.0,
        Stroke::new(1.0_f32, color.gamma_multiply(0.35)),
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        step,
        FontId::proportional(11.0),
        color,
    );
}

pub(super) fn step_row(
    ui: &mut egui::Ui,
    step: &str,
    color: Color32,
    text: &str,
    text_color: Color32,
) {
    ui.horizontal_top(|ui| {
        step_badge(ui, step, color);
        let w = ui.available_width().max(60.0);
        ui.allocate_ui_with_layout(Vec2::new(w, 0.0), Layout::top_down(Align::LEFT), |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.add(egui::Label::new(RichText::new(text).color(text_color)).wrap());
        });
    });
}

pub(super) fn metric_bar(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    fraction: f32,
    color: Color32,
) -> egui::Response {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let width = ui.available_width().max(80.0);
    let inner_resp = ui.vertical(|ui| {
        ui.set_width(width);
        let val_w = ui
            .painter()
            .layout_no_wrap(value.to_owned(), FontId::proportional(12.0), TEXT)
            .size()
            .x;
        let label_w = (width - val_w - 8.0).max(36.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(label_w, 0.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(label).size(12.0).color(MUTED)).truncate(),
                    );
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(value).size(12.0).strong().color(TEXT));
            });
        });
        ui.add_space(3.0);
        let (track, bar_resp) = ui.allocate_exact_size(Vec2::new(width, 7.0), Sense::hover());
        if ui.is_rect_visible(track) {
            ui.painter()
                .rect_filled(track, 4, Color32::from_rgb(13, 16, 22));
            ui.painter().rect_stroke(
                track,
                4,
                Stroke::new(1.0_f32, LINE_SOFT),
                egui::StrokeKind::Inside,
            );
            if fraction > 0.01 {
                let fill_w = (track.width() * fraction).max(6.0).min(track.width());
                let fill_rect = Rect::from_min_size(track.min, Vec2::new(fill_w, track.height()));
                ui.painter().rect_filled(fill_rect, 4, color);
            }
        }
        bar_resp
    });
    inner_resp.inner
}

pub(super) fn small(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).color(MUTED).size(11.0).strong());
}
pub(super) fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.14))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.30)))
        .corner_radius(11)
        .inner_margin(egui::Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(color).size(11.0).strong());
        });
}
pub(super) fn primary_button(
    ui: &mut egui::Ui,
    enabled: bool,
    label: &str,
    width: f32,
) -> egui::Response {
    let effective = enabled && ui.is_enabled();
    let (fill, border, text_color) = if effective {
        (MINT, Color32::from_rgb(138, 240, 206), BG)
    } else {
        (Color32::from_rgb(28, 36, 46), LINE, MUTED)
    };
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).color(text_color).strong().size(13.5))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, border))
            .min_size(Vec2::new(width, 38.0))
            .corner_radius(9),
    )
}
pub(super) fn singleline_input<'a>(
    text: &'a mut String,
    hint: &'a str,
    width: f32,
) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(text)
        .hint_text(hint)
        .margin(egui::Margin::symmetric(10, 8))
        .desired_width(width)
}
pub(super) fn centered_wrapped_galley(
    painter: &egui::Painter,
    text: &str,
    font_id: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job =
        egui::text::LayoutJob::simple(text.to_owned(), font_id, color, max_width.max(40.0));
    job.halign = Align::Center;
    painter.layout_job(job)
}

pub(super) fn banner(ui: &mut egui::Ui, text: &str, color: Color32) {
    let resp = egui::Frame::new()
        .fill(color.gamma_multiply(0.08))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.28)))
        .corner_radius(10)
        .inner_margin(egui::Margin {
            left: 16,
            right: 14,
            top: 11,
            bottom: 11,
        })
        .show(ui, |ui| {
            let w = ui.available_width().max(100.0);
            ui.set_width(w);
            ui.horizontal_top(|ui| {
                let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                paint_vec_icon(ui.painter(), icon_r, VecIcon::Alert, color);
                let text_w = (ui.available_width() - 4.0).max(60.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(text_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.add(
                            egui::Label::new(RichText::new(text).color(color).size(13.0)).wrap(),
                        );
                    },
                );
            });
        });
    let stripe = Rect::from_min_size(
        resp.response.rect.min + Vec2::new(5.0, 8.0),
        Vec2::new(3.0, (resp.response.rect.height() - 16.0).max(8.0)),
    );
    ui.painter().rect_filled(stripe, 2, color);
}
pub(super) fn page_intro(ui: &mut egui::Ui, title: &str, description: &str) {
    ui.label(RichText::new(title).size(22.0).strong());
    ui.label(RichText::new(description).color(MUTED));
    ui.add_space(16.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_tile_focus_follows_the_selected_control_without_moving_it() {
        let ctx = egui::Context::default();
        let mut bounds = [Rect::NOTHING; 2];
        for frame in 0..3 {
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    for (i, (label, key)) in [("Cima", Key::Up), ("Baixo", Key::Down)]
                        .into_iter()
                        .enumerate()
                    {
                        let response =
                            key_tile_button(ui, Vec2::new(112.0, 34.0), label, key, MINT);
                        if frame == 0 {
                            bounds[i] = response.rect;
                        } else {
                            assert_eq!(response.rect, bounds[i]);
                        }
                        if i == frame {
                            response.request_focus();
                        }
                    }
                });
            });
            if frame > 0 {
                let rings: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Rect(r) if r.stroke.color == CYAN && r.stroke.width >= 1.5 => {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(rings, [bounds[frame - 1]]);
            }
        }
    }
}
