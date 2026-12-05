//! A webcam's picture large over the globe, or filling it. A wide picture (a
//! panorama strip) fills the view's height and is looked along by dragging, a 360°
//! one round and round, with the compass marked where the camera's direction is
//! known; a narrower one is fitted whole. Either zooms by scrolling (the sharpest
//! picture the service offers loads behind it). Under it, the camera's archive: the
//! day, and a timeline of its pictures.
use super::shown::Shown;
use super::timeline::Timeline;
use crate::app::ui::surface::{Surface, Width};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2, vec2};
use globecraft_core::language::Lang;
use globecraft_data::webcams::{ArchiveKind, Webcam};

/// The large view: its size at first and at least, and the rows under the picture.
const LARGE_HEIGHT_POINTS: f32 = 580.0;
const LARGE_MIN_SIZE: Vec2 = vec2(420.0, 320.0);
const FOOTER_POINTS: f32 = 30.0;
const TIMELINE_POINTS: f32 = 34.0;
/// Room beside the timeline's slider for its buttons and labels.
const TIMELINE_LABELS_POINTS: f32 = 300.0;
/// How far a scroll zooms (per point scrolled), and how far in at most.
const ZOOM_PER_POINT: f32 = 0.003;
const MAX_ZOOM: f32 = 16.0;
/// The compass marks along a strip: every this many degrees, labelled every second.
const COMPASS_STEP_DEG: f32 = 45.0;
const COMPASS_TICK_POINTS: f32 = 10.0;
const COMPASS_TEXT_POINTS: f32 = 13.0;
const COMPASS_LABELS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

/// Where the large view looks: zoomed (one: fitted) around a point of the picture
/// (0 to 1 across and down), and whether it fills the globe's area.
#[derive(Clone, Copy)]
pub(super) struct LargeView {
    zoom: f32,
    centre: Pos2,
    maximized: bool,
    /// Looking around inside a panorama, in perspective, rather than along the strip.
    around: bool,
    look: super::look::Look,
}

impl Default for LargeView {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            centre: Pos2::new(0.5, 0.5),
            maximized: false,
            around: false,
            look: super::look::Look::default(),
        }
    }
}

/// What the user did in the large view.
pub(super) struct Outcome {
    pub(super) open: bool,
    /// Another day, this many later (or earlier, negative).
    pub(super) day_step: Option<i32>,
    /// Another frame picked (`Some(None)`: back to the present).
    pub(super) frame: Option<Option<usize>>,
    /// The timeline started (`true`) or stopped playing.
    pub(super) play: Option<bool>,
}

impl LargeView {
    /// Shows `shown`, `camera`'s picture, with its archive `timeline`.
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        lang: Lang,
        camera: &Webcam,
        shown: &Shown,
        timeline: Timeline<'_>,
    ) -> Outcome {
        let mut outcome = Outcome {
            open: true,
            day_step: None,
            frame: None,
            play: None,
        };
        let title = lang.format("webcam-large-title", &[("name", (*camera.name).into())]);
        let has_timeline = timeline.kind != ArchiveKind::None;
        let (open, _) = Surface::dialog("webcam_large", &title, Width::Large)
            .height(LARGE_HEIGHT_POINTS)
            .resizable(LARGE_MIN_SIZE)
            .filling_globe(self.maximized)
            .show(ctx, lang, |ui| {
                let below = FOOTER_POINTS + if has_timeline { TIMELINE_POINTS } else { 0.0 };
                let size = ui.available_size() - vec2(0.0, below);
                let (rect, response) =
                    ui.allocate_exact_size(size.max(vec2(1.0, 1.0)), Sense::click_and_drag());
                if self.around && camera.wide() {
                    self.look.show(ui, rect, &response, camera, shown);
                } else {
                    self.picture(ui, rect, &response, camera, shown);
                }
                if has_timeline {
                    timeline_row(ui, lang, &timeline, &mut outcome);
                }
                ui.horizontal(|ui| {
                    let maximize = if self.maximized {
                        "webcam-restore"
                    } else {
                        "webcam-maximize"
                    };
                    if ui.button(lang.text(maximize)).clicked() {
                        self.maximized = !self.maximized;
                    }
                    if camera.wide() {
                        ui.checkbox(&mut self.around, lang.text("webcam-look-around"))
                            .on_hover_text(lang.text("webcam-look-around-help"));
                    }
                    ui.weak(lang.text(if camera.wide() {
                        "webcam-panorama-help"
                    } else {
                        "photo-zoom-help"
                    }));
                    ui.weak(camera.source.credit());
                });
            });
        outcome.open = open;
        outcome
    }

    /// The picture in `rect`, zoomed and moved by the pointer.
    fn picture(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        response: &egui::Response,
        camera: &Webcam,
        shown: &Shown,
    ) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::BLACK);
        let scroll = if response.hovered() {
            ui.input(|input| input.smooth_scroll_delta.y)
        } else {
            0.0
        };
        if response.double_clicked() {
            *self = Self {
                maximized: self.maximized,
                around: self.around,
                ..Self::default()
            };
        }
        let picture = shown.size.max(Vec2::splat(1.0));
        // Fitted: a strip to the view's height, else the whole picture.
        let mut fit = if camera.wide() {
            rect.height() / picture.y
        } else {
            (rect.width() / picture.x).min(rect.height() / picture.y)
        };
        // A service that forbids stretching: at most a point per pixel, no zoom past it.
        let max_zoom = if camera.source.may_enlarge() {
            MAX_ZOOM
        } else {
            fit = fit.min(1.0);
            (1.0 / fit).max(1.0)
        };
        self.zoom = (self.zoom * (scroll * ZOOM_PER_POINT).exp()).clamp(1.0, max_zoom);
        let drawn = picture * fit * self.zoom;
        if response.dragged() {
            self.centre -= response.drag_delta() / drawn;
        }
        let half = rect.size() / drawn / 2.0;
        let wraps = camera.panorama();
        self.centre.y = clamp_centre(self.centre.y, half.y);
        self.centre.x = if wraps {
            self.centre.x.rem_euclid(1.0)
        } else {
            clamp_centre(self.centre.x, half.x)
        };
        let left = rect.center().x - self.centre.x * drawn.x;
        let top = rect.center().y - self.centre.y * drawn.y;
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        // A panorama is drawn again to either side, so its seam never shows.
        let copies: &[f32] = if wraps { &[-1.0, 0.0, 1.0] } else { &[0.0] };
        for copy in copies {
            let at = Rect::from_min_size(Pos2::new(left + copy * drawn.x, top), drawn);
            if at.intersects(rect) {
                shown.paint(&painter, at, whole);
                if let (Some(heading), Some(fov)) = (camera.heading_deg, camera.fov_deg) {
                    compass(&painter, at, rect, heading, fov);
                }
            }
        }
    }
}

/// The compass along the top of a picture drawn at `at`, whose middle looks `heading`
/// and which is `fov` degrees wide.
fn compass(painter: &egui::Painter, at: Rect, view: Rect, heading: f32, fov: f32) {
    let left_bearing = heading - fov / 2.0;
    let first = (left_bearing / COMPASS_STEP_DEG).ceil() as i32;
    let last = ((left_bearing + fov) / COMPASS_STEP_DEG).floor() as i32;
    let font = egui::FontId::proportional(COMPASS_TEXT_POINTS);
    for step in first..=last {
        let bearing = step as f32 * COMPASS_STEP_DEG;
        let x = at.left() + (bearing - left_bearing) / fov * at.width();
        if !(view.left()..=view.right()).contains(&x) {
            continue;
        }
        let label = COMPASS_LABELS[step.rem_euclid(COMPASS_LABELS.len() as i32) as usize];
        let top = view.top();
        let cardinal = step.rem_euclid(2) == 0;
        let length = if cardinal {
            COMPASS_TICK_POINTS
        } else {
            COMPASS_TICK_POINTS / 2.0
        };
        painter.line_segment(
            [Pos2::new(x, top), Pos2::new(x, top + length)],
            Stroke::new(1.5, Color32::WHITE),
        );
        if cardinal {
            let text = Pos2::new(x, top + length + 2.0);
            painter.text(
                text + vec2(1.0, 1.0),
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

/// The archive's row: the day (for services that keep days) and the timeline of its
/// pictures, the present at its right end.
fn timeline_row(ui: &mut egui::Ui, lang: Lang, timeline: &Timeline<'_>, outcome: &mut Outcome) {
    ui.horizontal(|ui| {
        if timeline.kind == ArchiveKind::Days {
            if ui
                .button("◀")
                .on_hover_text(lang.text("webcam-earlier-day"))
                .clicked()
            {
                outcome.day_step = Some(-1);
            }
            ui.label(if timeline.days_back == 0 {
                lang.text("webcam-today").to_owned()
            } else {
                lang.format("webcam-days-ago", &[("days", timeline.days_back.into())])
            });
            if ui
                .add_enabled(timeline.days_back > 0, egui::Button::new("▶"))
                .on_hover_text(lang.text("webcam-later-day"))
                .clicked()
            {
                outcome.day_step = Some(1);
            }
        }
        match timeline.frames {
            None => {
                ui.spinner();
                ui.label(lang.text("webcam-archive-loading"));
            }
            Some(Err(error)) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    lang.format("webcam-archive-error", &[("error", error.clone().into())]),
                );
            }
            Some(Ok(frames)) if frames.is_empty() => {
                ui.label(lang.text("webcam-archive-empty"));
            }
            Some(Ok(frames)) => {
                // The present is one past the last frame.
                let present = frames.len();
                let mut at = timeline.at.unwrap_or(present);
                let label = match timeline.at.and_then(|at| frames.get(at)) {
                    Some(frame) => frame.label.to_string(),
                    None => lang.text("webcam-now").to_owned(),
                };
                let (play, play_help) = if timeline.playing {
                    ("⏸", "webcam-timeline-pause")
                } else {
                    ("▶", "webcam-timeline-play")
                };
                if ui
                    .button(play)
                    .on_hover_text(lang.text(play_help))
                    .clicked()
                {
                    outcome.play = Some(!timeline.playing);
                }
                ui.spacing_mut().slider_width =
                    (ui.available_width() - TIMELINE_LABELS_POINTS).max(80.0);
                let slider = ui.add(egui::Slider::new(&mut at, 0..=present).show_value(false));
                // Each step while dragging: the pictures fetched ahead show at once.
                if slider.changed() {
                    outcome.frame = Some((at < present).then_some(at));
                    outcome.play = timeline.playing.then_some(false);
                }
                ui.label(label);
                ui.weak(lang.format(
                    "webcam-timeline-kept",
                    &[("kept", timeline.kept.into()), ("frames", present.into())],
                ))
                .on_hover_text(lang.text("webcam-timeline-kept-help"));
                if timeline.loading_picture {
                    ui.spinner();
                }
                if timeline.at.is_some() && ui.button(lang.text("webcam-now")).clicked() {
                    outcome.frame = Some(None);
                }
            }
        }
    });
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
