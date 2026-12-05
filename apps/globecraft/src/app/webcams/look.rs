//! Looking around inside a panorama: its strip as the inside of a cylinder around the
//! camera, seen in perspective, turned by dragging and zoomed by scrolling; the
//! compass along the horizon where the camera's direction is known.
use super::shown::Shown;
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Shape, Stroke, Vec2, epaint::Vertex};
use globecraft_data::webcams::Webcam;

/// The view's width at first and its bounds (degrees across the screen).
const START_VIEW_DEG: f32 = 80.0;
const MIN_VIEW_DEG: f32 = 15.0;
const MAX_VIEW_DEG: f32 = 110.0;
/// How far a scroll narrows the view (per point scrolled).
const ZOOM_PER_POINT: f32 = 0.003;
/// The strip is drawn in slices this many degrees wide, each in this many rows: the
/// strip's edges curve in perspective.
const SLICE_DEG: f32 = 2.0;
const ROWS: usize = 8;
/// The compass marks: every this many degrees, labelled every second.
const COMPASS_STEP_DEG: f32 = 45.0;
const COMPASS_LABELS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
const COMPASS_TEXT_POINTS: f32 = 13.0;

/// Where the look-around view looks: `yaw` degrees from the picture's left edge,
/// `pitch` up from the horizon, `width` degrees across the screen.
#[derive(Clone, Copy)]
pub(super) struct Look {
    yaw: f32,
    pitch: f32,
    width: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            yaw: f32::NAN,
            pitch: 0.0,
            width: START_VIEW_DEG,
        }
    }
}

impl Look {
    pub(super) fn show(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        response: &egui::Response,
        camera: &Webcam,
        shown: &Shown,
    ) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::BLACK);
        let fov = camera.fov_deg.unwrap_or(360.0).clamp(1.0, 360.0);
        // The picture's height in degrees: its pixels are as many degrees tall as wide.
        let tall = fov * shown.size.y / shown.size.x.max(1.0);
        if self.yaw.is_nan() {
            self.yaw = fov / 2.0;
        }
        if response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            self.width =
                (self.width * (-scroll * ZOOM_PER_POINT).exp()).clamp(MIN_VIEW_DEG, MAX_VIEW_DEG);
        }
        let focal = rect.width() / 2.0 / (self.width / 2.0).to_radians().tan();
        if response.dragged() {
            let moved = response.drag_delta();
            self.yaw -= (moved.x / focal).atan().to_degrees();
            self.pitch += (moved.y / focal).atan().to_degrees();
        }
        let full = fov >= 359.0;
        let half_view = self.width / 2.0;
        self.yaw = if full {
            self.yaw.rem_euclid(360.0)
        } else {
            self.yaw
                .clamp(half_view.min(fov / 2.0), (fov - half_view).max(fov / 2.0))
        };
        let screen_tall = (rect.height() / 2.0 / focal).atan().to_degrees();
        let pitch_room = (tall / 2.0 - screen_tall).max(0.0);
        self.pitch = self.pitch.clamp(-pitch_room, pitch_room);
        let project = |angle: f32, elevation: f32| -> Option<Pos2> {
            // `angle` degrees right of the view's middle, `elevation` up.
            let (phi, theta) = (angle.to_radians(), self.pitch.to_radians());
            let height = elevation.to_radians().tan();
            let (x, y, z) = (
                phi.sin(),
                height * theta.cos() - phi.cos() * theta.sin(),
                height * theta.sin() + phi.cos() * theta.cos(),
            );
            (z > 0.01).then(|| rect.center() + Vec2::new(focal * x / z, -focal * y / z))
        };
        // The slices of the strip in view, split where a texture column ends.
        let reach = half_view * 1.6 + SLICE_DEG;
        let mut angle = -reach;
        while angle < reach {
            let next = (angle + SLICE_DEG).min(reach);
            for (from, to, unwrapped) in pieces(self.yaw + angle, self.yaw + next, fov, full) {
                let u = |deg: f32| deg / fov;
                // Degrees right of the view's middle.
                let view = |deg: f32| unwrapped + (deg - from) - self.yaw;
                if let Some((texture, column_from, column_to)) =
                    shown.column_at(u(from).midpoint(u(to)))
                {
                    let mut mesh = Mesh::with_texture(texture);
                    for row in 0..=ROWS {
                        let v = row as f32 / ROWS as f32;
                        let elevation = tall / 2.0 - v * tall;
                        for deg in [from, to] {
                            let Some(at) = project(view(deg), elevation) else {
                                continue;
                            };
                            let across = (u(deg) - column_from) / (column_to - column_from);
                            mesh.vertices.push(Vertex {
                                pos: at,
                                uv: Pos2::new(across, v),
                                color: Color32::WHITE,
                            });
                        }
                    }
                    if mesh.vertices.len() == 2 * (ROWS + 1) {
                        for row in 0..ROWS as u32 {
                            let i = row * 2;
                            mesh.add_triangle(i, i + 1, i + 2);
                            mesh.add_triangle(i + 1, i + 3, i + 2);
                        }
                        painter.add(Shape::mesh(mesh));
                    }
                }
            }
            angle = next;
        }
        if let Some(heading) = camera.heading_deg {
            // The bearing at the picture's left edge.
            let left = heading - fov / 2.0;
            let font = egui::FontId::proportional(COMPASS_TEXT_POINTS);
            let first = ((left + self.yaw - reach) / COMPASS_STEP_DEG).ceil() as i32;
            let last = ((left + self.yaw + reach) / COMPASS_STEP_DEG).floor() as i32;
            for step in first..=last {
                let bearing = step as f32 * COMPASS_STEP_DEG;
                let Some(at) = project(bearing - left - self.yaw, 0.0) else {
                    continue;
                };
                if !rect.x_range().contains(at.x) {
                    continue;
                }
                let top = Pos2::new(at.x, rect.top());
                let cardinal = step.rem_euclid(2) == 0;
                painter.line_segment(
                    [top, top + Vec2::new(0.0, if cardinal { 10.0 } else { 5.0 })],
                    Stroke::new(1.5, Color32::WHITE),
                );
                if cardinal {
                    let label =
                        COMPASS_LABELS[step.rem_euclid(COMPASS_LABELS.len() as i32) as usize];
                    let text = top + Vec2::new(0.0, 12.0);
                    painter.text(
                        text + Vec2::splat(1.0),
                        egui::Align2::CENTER_TOP,
                        label,
                        font.clone(),
                        Color32::BLACK,
                    );
                    painter.text(
                        text,
                        egui::Align2::CENTER_TOP,
                        label,
                        font.clone(),
                        Color32::WHITE,
                    );
                }
            }
        }
    }
}

/// The parts of the strip between `from` and `to` degrees (from its left edge, as the
/// view turns: past 360 or below 0 for a full strip), each in the picture's own
/// degrees with where it starts as turned: a 360° strip wraps round, a narrower one
/// ends.
fn pieces(from: f32, to: f32, fov: f32, full: bool) -> Vec<(f32, f32, f32)> {
    if !full {
        let (from, to) = (from.max(0.0), to.min(fov));
        return if from < to {
            vec![(from, to, from)]
        } else {
            Vec::new()
        };
    }
    let start = from.rem_euclid(360.0);
    let end = start + (to - from);
    if end <= 360.0 {
        vec![(start, end, from)]
    } else {
        vec![
            (start, 360.0, from),
            (0.0, end - 360.0, from + (360.0 - start)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::pieces;

    #[test]
    fn a_full_strip_wraps_and_a_narrow_one_ends() {
        assert_eq!(
            pieces(350.0, 362.0, 360.0, true),
            [(350.0, 360.0, 350.0), (0.0, 2.0, 360.0)]
        );
        assert_eq!(pieces(-4.0, -2.0, 360.0, true), [(356.0, 358.0, -4.0)]);
        assert_eq!(pieces(-4.0, 2.0, 200.0, false), [(0.0, 2.0, 0.0)]);
        assert!(pieces(205.0, 210.0, 200.0, false).is_empty());
    }
}
