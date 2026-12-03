//! Posters (E10): the globe as a Normal screenshot takes it (with its scale bar and
//! credits), laid out with a title band, the place and date, a north arrow and the
//! legend of the layers shown, saved as a PNG or a one-page PDF. At Normal size the
//! layout shows on the globe while the view's tiles arrive, then the screen is taken;
//! at Plus and Pro size the globe is rendered off screen and the same layout drawn
//! over it (`poster_large`).
use super::App;
use super::ui::theme::semibold;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use globecraft_core::commands::params::Poster;
use globecraft_data::files::poster::PosterFormat;
use globecraft_data::settings::screenshot::ScreenshotQuality;
use serde_json::{Value, json};

/// The title band's height and the north arrow's size (points).
const BAND_POINTS: f32 = 66.0;
const TITLE_POINTS: f32 = 26.0;
const SUBTITLE_POINTS: f32 = 13.0;
const NORTH_RADIUS_POINTS: f32 = 20.0;
const MARGIN_POINTS: f32 = 14.0;
const BAND_FILL: Color32 = Color32::from_rgba_premultiplied(245, 245, 245, 235);
const INK: Color32 = Color32::from_rgb(30, 30, 34);
const NORTH_RED: Color32 = Color32::from_rgb(200, 40, 40);

/// The poster sizes offered: Pro Max is left out, a whole picture at eight times the
/// screen's size being held in memory.
const POSTER_QUALITIES: [ScreenshotQuality; 3] = [
    ScreenshotQuality::Normal,
    ScreenshotQuality::Plus,
    ScreenshotQuality::Pro,
];

/// A poster being taken: its title, file type and size.
#[derive(Clone)]
pub(super) struct PosterSpec {
    pub(super) title: String,
    pub(super) format: PosterFormat,
    pub(super) quality: ScreenshotQuality,
}

/// The Poster dialog's fields.
#[derive(Default)]
pub(super) struct PosterDraft {
    title: String,
    pdf: bool,
    quality: ScreenshotQuality,
}

impl App {
    /// `file.poster`: takes a poster titled `title` as a PNG or PDF into the
    /// screenshots folder; without a title, the Poster dialog.
    pub(super) fn poster(&mut self, p: Poster) -> Result<Value, String> {
        let Some(title) = p.title else {
            self.frame.poster_draft = Some(PosterDraft {
                title: self.lang.text("poster-default-title").into(),
                pdf: false,
                quality: ScreenshotQuality::Normal,
            });
            return Ok(json!({"dialog": true}));
        };
        let format = match p.format.as_deref() {
            None | Some("png") => PosterFormat::Png,
            Some("pdf") => PosterFormat::Pdf,
            Some(other) => return Err(format!("format: png or pdf, not '{other}'")),
        };
        let quality = match p.quality.as_deref() {
            None => ScreenshotQuality::Normal,
            Some(code) => ScreenshotQuality::from_code(code)
                .filter(|quality| POSTER_QUALITIES.contains(quality))
                .ok_or_else(|| format!("quality: normal, plus or pro, not '{code}'"))?,
        };
        self.take_poster(PosterSpec {
            title: title.trim().to_owned(),
            format,
            quality,
        })?;
        Ok(json!({
            "folder": self.settings.screenshot_dir,
            "format": format.extension(),
            "quality": quality.code(),
        }))
    }

    /// The layout over the globe while a poster is being taken from the screen.
    pub(super) fn paint_poster(&mut self, ui: &egui::Ui, viewport: Rect) {
        if let Some(spec) = self
            .frame
            .capture
            .as_ref()
            .and_then(|capture| capture.poster.clone())
        {
            self.paint_poster_layout(ui, viewport, &spec);
        }
    }

    /// The poster's title band, place and date, north arrow and legend over the globe
    /// in `viewport`.
    pub(super) fn paint_poster_layout(&mut self, ui: &egui::Ui, viewport: Rect, spec: &PosterSpec) {
        let painter = ui.painter_at(viewport);
        let band = Rect::from_min_size(viewport.min, Vec2::new(viewport.width(), BAND_POINTS));
        painter.rect_filled(band, 0.0, BAND_FILL);
        let left = band.left() + MARGIN_POINTS;
        painter.text(
            Pos2::new(left, band.top() + 10.0),
            Align2::LEFT_TOP,
            &spec.title,
            semibold(TITLE_POINTS),
            INK,
        );
        let place = format!(
            "{:.4}°, {:.4}° · {} UTC",
            self.cam.lat,
            self.cam.lon,
            globecraft_core::time::iso_utc(self.scene_unix())
                .replace('T', " ")
                .trim_end_matches('Z'),
        );
        painter.text(
            Pos2::new(left, band.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            place,
            FontId::proportional(SUBTITLE_POINTS),
            INK,
        );
        // North arrow: up on screen is the view's heading.
        let centre = Pos2::new(
            band.right() - MARGIN_POINTS - NORTH_RADIUS_POINTS,
            band.center().y,
        );
        painter.circle(
            centre,
            NORTH_RADIUS_POINTS,
            Color32::WHITE,
            Stroke::new(1.0, INK),
        );
        let turn = -(self.cam.heading as f32).to_radians();
        let along = |x: f32, y: f32| {
            centre
                + Vec2::new(
                    x * turn.cos() - y * turn.sin(),
                    x * turn.sin() + y * turn.cos(),
                ) * NORTH_RADIUS_POINTS
        };
        painter.add(egui::Shape::convex_polygon(
            vec![along(0.0, -0.8), along(0.3, 0.1), along(-0.3, 0.1)],
            NORTH_RED,
            Stroke::NONE,
        ));
        painter.add(egui::Shape::convex_polygon(
            vec![along(0.3, 0.1), along(0.0, 0.7), along(-0.3, 0.1)],
            INK,
            Stroke::NONE,
        ));
        painter.text(
            centre - Vec2::new(NORTH_RADIUS_POINTS + 10.0, 0.0),
            Align2::CENTER_CENTER,
            "N",
            semibold(SUBTITLE_POINTS),
            NORTH_RED,
        );
        // The legend of the layers shown, under the band.
        if !self.legend_kinds().is_empty() {
            let ctx = ui.ctx().clone();
            egui::Area::new(egui::Id::new("poster-legend"))
                .order(egui::Order::Foreground)
                .fixed_pos(Pos2::new(left, band.bottom() + MARGIN_POINTS))
                .interactable(false)
                // Whole from the first frame: a Plus or Pro poster lays out in two.
                .fade_in(false)
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_max_width(viewport.width() / 3.0);
                        self.legend_pane(ui);
                    });
                });
        }
    }

    /// The Poster dialog, while open.
    pub(super) fn poster_dialog(&mut self, ctx: &egui::Context) {
        let Some(draft) = &mut self.frame.poster_draft else {
            return;
        };
        let lang = self.lang;
        let (mut save, mut close) = (false, false);
        let modal = egui::Modal::new(egui::Id::new("poster")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.heading(lang.text("poster-dialog-title"));
            ui.horizontal(|ui| {
                ui.label(lang.text("poster-dialog-name"));
                ui.text_edit_singleline(&mut draft.title);
            });
            ui.horizontal(|ui| {
                ui.radio_value(&mut draft.pdf, false, "PNG");
                ui.radio_value(&mut draft.pdf, true, "PDF");
            });
            ui.horizontal(|ui| {
                for quality in POSTER_QUALITIES {
                    let label = super::still_shot::quality_label(lang, quality);
                    ui.radio_value(&mut draft.quality, quality, label);
                }
            });
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                save = ui.button(lang.text("poster-dialog-save")).clicked();
                close = ui.button(lang.text("quit-places-cancel")).clicked();
            });
        });
        if modal.should_close() {
            close = true;
        }
        if save {
            let params = json!({
                "title": draft.title,
                "format": if draft.pdf { "pdf" } else { "png" },
                "quality": draft.quality.code(),
            });
            self.frame.poster_draft = None;
            self.run_reporting("file.poster", params);
        } else if close {
            self.frame.poster_draft = None;
        }
    }
}
