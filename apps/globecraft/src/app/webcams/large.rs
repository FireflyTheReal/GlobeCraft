//! A webcam's picture large over the globe. A wide picture (a panorama strip) fills
//! the view's height and is looked along by dragging, a 360° one round and round; a
//! narrower one is fitted whole. Either zooms by scrolling.
use crate::app::ui::surface::{Surface, Width};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Vec2, vec2};
use globecraft_core::language::Lang;
use globecraft_data::webcams::Webcam;

/// The large view: its size at first and at least, and the line under the picture.
const LARGE_HEIGHT_POINTS: f32 = 560.0;
const LARGE_MIN_SIZE: Vec2 = vec2(420.0, 320.0);
const LARGE_FOOTER_POINTS: f32 = 30.0;
/// How far a scroll zooms (per point scrolled), and how far in at most.
const ZOOM_PER_POINT: f32 = 0.003;
const MAX_ZOOM: f32 = 8.0;

/// Where the large view looks: zoomed (one: fitted) around a point of the picture
/// (0 to 1 across and down).
#[derive(Clone, Copy)]
pub(super) struct LargeView {
    zoom: f32,
    centre: Pos2,
}

impl Default for LargeView {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            centre: Pos2::new(0.5, 0.5),
        }
    }
}

impl LargeView {
    /// Shows `texture`, `camera`'s picture; whether the window is still open.
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        lang: Lang,
        camera: &Webcam,
        texture: &egui::TextureHandle,
    ) -> bool {
        let title = lang.format("webcam-large-title", &[("name", (*camera.name).into())]);
        let (open, _) = Surface::dialog("webcam_large", &title, Width::Large)
            .height(LARGE_HEIGHT_POINTS)
            .resizable(LARGE_MIN_SIZE)
            .show(ctx, lang, |ui| {
                let size = ui.available_size() - vec2(0.0, LARGE_FOOTER_POINTS);
                let (rect, response) =
                    ui.allocate_exact_size(size.max(vec2(1.0, 1.0)), Sense::click_and_drag());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, Color32::BLACK);
                let scroll = if response.hovered() {
                    ui.input(|input| input.smooth_scroll_delta.y)
                } else {
                    0.0
                };
                self.zoom = (self.zoom * (scroll * ZOOM_PER_POINT).exp()).clamp(1.0, MAX_ZOOM);
                let picture = texture.size_vec2().max(Vec2::splat(1.0));
                // Fitted: a strip to the view's height, else the whole picture.
                let fit = if camera.wide() {
                    rect.height() / picture.y
                } else {
                    (rect.width() / picture.x).min(rect.height() / picture.y)
                };
                let shown = picture * fit * self.zoom;
                if response.dragged() {
                    let moved = response.drag_delta() / shown;
                    self.centre -= moved;
                }
                // What part of the picture shows, as fractions of it.
                let half = rect.size() / shown / 2.0;
                let wraps = camera.panorama();
                self.centre.y = clamp_centre(self.centre.y, half.y);
                self.centre.x = if wraps {
                    self.centre.x.rem_euclid(1.0)
                } else {
                    clamp_centre(self.centre.x, half.x)
                };
                let left = rect.center().x - self.centre.x * shown.x;
                let top = rect.center().y - self.centre.y * shown.y;
                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                // A panorama is drawn again to either side, so its seam never shows.
                let copies: &[f32] = if wraps { &[-1.0, 0.0, 1.0] } else { &[0.0] };
                for copy in copies {
                    let at = Rect::from_min_size(Pos2::new(left + copy * shown.x, top), shown);
                    if at.intersects(rect) {
                        painter.image(texture.id(), at, uv, Color32::WHITE);
                    }
                }
                ui.horizontal(|ui| {
                    ui.weak(lang.text(if camera.wide() {
                        "webcam-panorama-help"
                    } else {
                        "photo-zoom-help"
                    }));
                    ui.weak(camera.source.credit());
                });
            });
        open
    }
}

/// A centre that keeps the part shown (half of it `half` wide) inside the picture;
/// the middle when all of it shows.
fn clamp_centre(centre: f32, half: f32) -> f32 {
    if half >= 0.5 {
        0.5
    } else {
        centre.clamp(half, 1.0 - half)
    }
}

#[cfg(test)]
mod tests {
    use super::clamp_centre;

    #[test]
    fn the_part_shown_stays_inside_the_picture() {
        assert_eq!(clamp_centre(0.1, 0.25), 0.25);
        assert_eq!(clamp_centre(0.9, 0.25), 0.75);
        assert_eq!(clamp_centre(0.6, 0.25), 0.6);
        // All of it shows: centred.
        assert_eq!(clamp_centre(0.1, 0.7), 0.5);
    }
}
