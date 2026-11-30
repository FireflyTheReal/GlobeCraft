//! The weather at the ground (`WTH-11`): NOAA GFS's 2 m temperature as colour over the
//! globe and its sea-level pressure as isobars with H and L at the highs and lows
//! (`globecraft_render::surface_weather` computes them; this draws). Both follow the
//! timeline, as the wind does.
use super::App;
use eframe::egui::{self, Color32, ColorImage, FontId, Pos2, Rect, Stroke, TextureOptions};
use globecraft_core::layers::MapLayer;
use globecraft_data::surface_weather::{Pressure, Temperature};
use globecraft_render::surface_weather::{
    IsobarSegment, PA_PER_HPA, PressureCentre, isobars, pressure_centres, project_temperature,
    smoothed, temperature_colour,
};
use std::sync::Arc;

/// How much of the imagery shows through the temperature's colour.
const TEMPERATURE_ALPHA: f32 = 0.5;
/// The temperature's picture is at most this wide (pixels), and coarser while the
/// view moves: it changes over hundreds of kilometres.
const TEMPERATURE_MAX_WIDTH_PX: usize = 720;
const MOVING_TEMPERATURE_MAX_WIDTH_PX: usize = 360;
const TEMPERATURE_MIN_WIDTH_PX: usize = 120;
/// Isobars every 4 hPa, every fifth (20 hPa) drawn bolder.
const ISOBAR_STEP_PA: f32 = 4.0 * PA_PER_HPA;
const BOLD_ISOBAR_PA: f32 = 20.0 * PA_PER_HPA;
const ISOBAR_WIDTH_POINTS: f32 = 1.1;
const BOLD_ISOBAR_WIDTH_POINTS: f32 = 1.9;
/// Lavender, apart from the borders' white.
const ISOBAR_COLOUR: Color32 = Color32::from_rgba_premultiplied(190, 196, 245, 220);
/// Passes of smoothing before the isobars are found (`smoothed`).
const ISOBAR_SMOOTHING_PASSES: usize = 3;
/// A high's and a low's letter and colour (as weather maps mark them).
const HIGH_COLOUR: Color32 = Color32::from_rgb(70, 140, 255);
const LOW_COLOUR: Color32 = Color32::from_rgb(240, 70, 70);
const CENTRE_LETTER_POINTS: f32 = 22.0;
const CENTRE_VALUE_POINTS: f32 = 11.0;

/// The temperature's picture and the pressure's lines as last drawn.
#[derive(Default)]
pub(super) struct SurfaceWeatherOverlay {
    temperature: Option<egui::TextureHandle>,
    /// What the picture shows: the view, its size and the field.
    temperature_for: Option<(globecraft_core::camera::Basis, Rect, usize, usize, usize)>,
    /// The pressure field the lines and centres were found in, and them.
    pressure_for: Option<PressureLines>,
}

/// A pressure field's isobars and highs and lows, with the field's address.
struct PressureLines {
    field: usize,
    lines: Arc<Vec<IsobarSegment>>,
    centres: Arc<Vec<PressureCentre>>,
}

/// A point on the temperature scale, for the legend's bar (−40 to 40 °C).
pub(super) fn legend_colour(share: f32) -> Color32 {
    let [r, g, b] = temperature_colour(-40.0 + share * 80.0);
    Color32::from_rgb(r, g, b)
}

impl App {
    /// The temperature's colour over the globe, while its layer shows.
    pub(super) fn paint_temperature(
        &mut self,
        painter: &egui::Painter,
        basis: &globecraft_core::camera::Basis,
        rect: Rect,
        moving: bool,
    ) {
        let shown =
            self.layer(MapLayer::Temperature) && self.explorer.on_earth() && !self.flat_earth.open;
        let unix = self.scene_unix();
        let field = shown.then(|| self.live.temperature.field(unix)).flatten();
        let overlay = &mut self.live.surface_weather;
        let Some(field) = field else {
            (overlay.temperature, overlay.temperature_for) = (None, None);
            return;
        };
        let max_width = if moving {
            MOVING_TEMPERATURE_MAX_WIDTH_PX
        } else {
            TEMPERATURE_MAX_WIDTH_PX
        };
        let width = ((rect.width() * painter.ctx().pixels_per_point()) as usize)
            .clamp(TEMPERATURE_MIN_WIDTH_PX, max_width);
        let height = ((width as f32 * rect.height() / rect.width().max(1.0)) as usize).max(1);
        let key = (*basis, rect, width, height, Arc::as_ptr(&field) as usize);
        if overlay.temperature_for != Some(key) {
            let Temperature(values) = field.as_ref();
            let rgba = project_temperature(basis, rect, width, height, values, TEMPERATURE_ALPHA);
            let image = ColorImage::from_rgba_unmultiplied([width, height], &rgba);
            match overlay.temperature.as_mut() {
                Some(texture) => texture.set(image, TextureOptions::LINEAR),
                None => {
                    overlay.temperature = Some(painter.ctx().load_texture(
                        "surface-temperature",
                        image,
                        TextureOptions::LINEAR,
                    ))
                }
            }
            overlay.temperature_for = Some(key);
        }
        if let Some(texture) = &overlay.temperature {
            let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            painter.image(texture.id(), rect, whole, Color32::WHITE);
        }
    }

    /// The isobars, and H and L at the highs and lows, while the pressure shows: on
    /// the relief when it is drawn, and hidden where it stands in front of them.
    pub(super) fn paint_pressure(
        &mut self,
        painter: &egui::Painter,
        basis: &globecraft_core::camera::Basis,
        rect: Rect,
    ) {
        let shown =
            self.layer(MapLayer::Pressure) && self.explorer.on_earth() && !self.flat_earth.open;
        let unix = self.scene_unix();
        let field = shown.then(|| self.live.pressure.field(unix)).flatten();
        let Some(field) = field else {
            self.live.surface_weather.pressure_for = None;
            return;
        };
        let pointer = Arc::as_ptr(&field) as usize;
        let overlay = &mut self.live.surface_weather;
        let (lines, centres) = match &overlay.pressure_for {
            Some(kept) if kept.field == pointer => (kept.lines.clone(), kept.centres.clone()),
            _ => {
                let Pressure(values) = field.as_ref();
                let values = smoothed(values, ISOBAR_SMOOTHING_PASSES);
                let lines = Arc::new(isobars(&values, ISOBAR_STEP_PA));
                let centres = Arc::new(pressure_centres(&values));
                overlay.pressure_for = Some(PressureLines {
                    field: pointer,
                    lines: lines.clone(),
                    centres: centres.clone(),
                });
                (lines, centres)
            }
        };
        let source = self.ground_source();
        let heights = source.heights();
        let ground = heights
            .as_ref()
            .map(|heights| heights as &dyn globecraft_render::overlays::Ground);
        let depth = self.frame.renderer.depth_for(basis, rect);
        let visibility = globecraft_render::overlays::TerrainVisibility::new(basis, ground)
            .map(|visibility| visibility.with_depth(depth.as_deref(), rect));
        let at = |(lat, lon): (f64, f64)| {
            globecraft_render::overlays::project_unhidden(
                basis,
                rect,
                ground,
                visibility.as_ref(),
                lat,
                lon,
            )
            .map(|at| Pos2::new(at.x as f32, at.y as f32))
        };
        let scale = self.settings.map_scale;
        let near = rect.expand(rect.width().max(rect.height()));
        for segment in lines.iter() {
            let (Some(from), Some(to)) = (at(segment.from), at(segment.to)) else {
                continue;
            };
            if !near.contains(from) || !rect.intersects(Rect::from_two_pos(from, to)) {
                continue;
            }
            let bold = (segment.pa % BOLD_ISOBAR_PA).abs() < 1.0;
            let width = if bold {
                BOLD_ISOBAR_WIDTH_POINTS
            } else {
                ISOBAR_WIDTH_POINTS
            };
            painter.line_segment([from, to], Stroke::new(width * scale, ISOBAR_COLOUR));
        }
        for centre in centres.iter() {
            let Some(place) = at((centre.lat, centre.lon)).filter(|place| rect.contains(*place))
            else {
                continue;
            };
            let (letter, colour) = if centre.high {
                ("H", HIGH_COLOUR)
            } else {
                ("L", LOW_COLOUR)
            };
            let shadow = Color32::from_black_alpha(170);
            let letter_font = FontId::proportional(CENTRE_LETTER_POINTS * scale);
            for (offset, ink) in [
                (egui::vec2(1.0, 1.0) * scale, shadow),
                (egui::Vec2::ZERO, colour),
            ] {
                painter.text(
                    place + offset,
                    egui::Align2::CENTER_CENTER,
                    letter,
                    letter_font.clone(),
                    ink,
                );
                painter.text(
                    place + offset + egui::vec2(0.0, CENTRE_LETTER_POINTS * 0.75 * scale),
                    egui::Align2::CENTER_CENTER,
                    format!("{:.0}", centre.pa / PA_PER_HPA),
                    FontId::proportional(CENTRE_VALUE_POINTS * scale),
                    if ink == shadow {
                        shadow
                    } else {
                        Color32::WHITE
                    },
                );
            }
        }
    }
}
