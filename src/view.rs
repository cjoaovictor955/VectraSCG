use eframe::egui::{self, Pos2, Vec2, ViewportCommand};

#[derive(Default)]
pub struct View {
    pub compact: bool,
    pub pinned: bool,
    pub fullscreen: bool,
    pub hide_controls: bool,
    previous: Option<(Vec2, Option<Pos2>, bool)>,
}

pub fn compact_size(aspect: f32, width: f32, monitor: Vec2) -> Vec2 {
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        9.0 / 19.5
    };
    let max = (monitor - Vec2::new(80.0, 100.0)).max(Vec2::new(240.0, 300.0));
    let width = width.clamp(240.0, max.x);
    let video_height = (width / aspect).min((max.y - 40.0).max(100.0));
    Vec2::new(
        (video_height * aspect).max(240.0),
        (video_height + 40.0).max(300.0),
    )
}

impl View {
    pub fn toggle(&mut self, ctx: &egui::Context, aspect: f32) {
        if self.fullscreen {
            self.set_fullscreen(ctx, false);
        }
        self.compact = !self.compact;
        self.hide_controls = false;
        if self.compact {
            self.previous = Some(ctx.input(|input| {
                let info = input.viewport();
                (
                    info.inner_rect
                        .map_or(Vec2::new(1320.0, 880.0), |rect| rect.size()),
                    info.outer_rect.map(|rect| rect.min),
                    info.maximized.unwrap_or(false),
                )
            }));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(240.0, 300.0)));
            ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
            self.resize(ctx, aspect, 360.0);
        } else {
            ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(1080.0, 740.0)));
            if let Some((size, position, maximized)) = self.previous.take() {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
                if let Some(position) = position {
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(position));
                }
                ctx.send_viewport_cmd(ViewportCommand::Maximized(maximized));
            }
        }
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if self.pinned {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
    }
    pub fn resize(&mut self, ctx: &egui::Context, aspect: f32, width: f32) {
        if self.fullscreen {
            self.set_fullscreen(ctx, false);
        }
        let monitor = ctx.input(|input| {
            input
                .viewport()
                .monitor_size
                .unwrap_or(Vec2::new(1920.0, 1080.0))
        });
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(compact_size(
            aspect, width, monitor,
        )));
    }
    pub fn pin(&mut self, ctx: &egui::Context) {
        self.pinned = !self.pinned;
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if self.pinned {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
    }
    pub fn set_fullscreen(&mut self, ctx: &egui::Context, value: bool) {
        self.fullscreen = value;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(value));
    }
    pub fn sync_fullscreen(&mut self, ctx: &egui::Context) {
        if let Some(actual) = ctx.input(|i| i.viewport().fullscreen) {
            self.fullscreen = actual;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_sizes_fit_portrait_landscape_and_small_monitors() {
        for monitor in [Vec2::new(1920.0, 1080.0), Vec2::new(1280.0, 720.0)] {
            for aspect in [0.45, 2.2, 1.0] {
                let size = compact_size(aspect, 480.0, monitor);
                assert!(size.x <= monitor.x && size.y <= monitor.y - 80.0);
                assert!(size.x >= 240.0 && size.y >= 100.0);
            }
        }
        assert!(compact_size(f32::NAN, 360.0, Vec2::new(1920.0, 1080.0)).is_finite());
    }
}
