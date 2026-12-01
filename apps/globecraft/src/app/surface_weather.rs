//! The weather at the ground (`WTH-11`): NOAA GFS's 2 m temperature as colour over the
//! globe, and its sea-level pressure both as colour (as NOAA's weatherView shows it)
//! and as isobars with H and L at the highs and lows, the isobars closer and less
//! smoothed the lower the camera (Julien, 2026-11-30)
//! (`globecraft_render::surface_weather` computes them; this draws). Both follow the
//! timeline, as the wind does.
use super::App;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Stroke};
use globecraft_core::layers::MapLayer;
use globecraft_data::surface_weather::Pressure;
use globecraft_data::surface_weather::ScalarField;
use globecraft_render::surface_weather::{
    IsobarSegment, PA_PER_HPA, PressureCentre, isobars, precipitation_colour, pressure_centres,
    pressure_colour, smoothed, temperature_colour,
};
use std::sync::Arc;

/// Isobars every 4 hPa seen from far, every 2 hPa below `CLOSER_ISOBARS_KM` and every
/// hectopascal below `CLOSEST_ISOBARS_KM`; every 20 hPa drawn bolder.
const ISOBAR_STEP_PA: f32 = 4.0 * PA_PER_HPA;
const CLOSER_ISOBARS_KM: f64 = 3_000.0;
const CLOSEST_ISOBARS_KM: f64 = 800.0;
const BOLD_ISOBAR_PA: f32 = 20.0 * PA_PER_HPA;
const ISOBAR_WIDTH_POINTS: f32 = 1.1;
const BOLD_ISOBAR_WIDTH_POINTS: f32 = 1.9;
/// Lavender, apart from the borders' white.
const ISOBAR_COLOUR: Color32 = Color32::from_rgba_premultiplied(190, 196, 245, 220);
/// Passes of smoothing before the isobars are found (`smoothed`), from far and
/// closer in: far off, the reduction's noise over mountains tangles them; close in
/// the lows and highs keep their shape.
const ISOBAR_SMOOTHING_PASSES: usize = 3;
const CLOSER_SMOOTHING_PASSES: usize = 2;
const CLOSEST_SMOOTHING_PASSES: usize = 1;
/// A high's and a low's letter and colour (as weather maps mark them).
const HIGH_COLOUR: Color32 = Color32::from_rgb(70, 140, 255);
const LOW_COLOUR: Color32 = Color32::from_rgb(240, 70, 70);
const CENTRE_LETTER_POINTS: f32 = 22.0;
const CENTRE_VALUE_POINTS: f32 = 11.0;

/// The pressure's lines as last found (the colour pictures are `screen_rasters`).
#[derive(Default)]
pub(super) struct SurfaceWeatherOverlay {
    /// The pressure field the lines and centres were found in, and them.
    pressure_for: Option<PressureLines>,
}

/// A pressure field's isobars and highs and lows at a detail, with the field and the
/// smoothed field they were found in. The field itself is kept, not its address: a
/// new forecast freed the old one and could take its place in memory, and then
/// looked like it (audit 2026-12-01).
struct PressureLines {
    field: Arc<Pressure>,
    detail: Detail,
    smooth: Arc<ScalarField>,
    lines: Arc<Vec<IsobarSegment>>,
    centres: Arc<Vec<PressureCentre>>,
}

/// How close the isobars are and how smoothed the field they follow.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Detail {
    step_pa: f32,
    passes: usize,
}

/// The isobars' detail for a camera `altitude_km` up.
fn detail(altitude_km: f64) -> Detail {
    if altitude_km < CLOSEST_ISOBARS_KM {
        Detail {
            step_pa: PA_PER_HPA,
            passes: CLOSEST_SMOOTHING_PASSES,
        }
    } else if altitude_km < CLOSER_ISOBARS_KM {
        Detail {
            step_pa: 2.0 * PA_PER_HPA,
            passes: CLOSER_SMOOTHING_PASSES,
        }
    } else {
        Detail {
            step_pa: ISOBAR_STEP_PA,
            passes: ISOBAR_SMOOTHING_PASSES,
        }
    }
}

/// What the pressure shows in a view.
struct PressureView {
    smooth: Arc<ScalarField>,
    lines: Arc<Vec<IsobarSegment>>,
    centres: Arc<Vec<PressureCentre>>,
    detail: Detail,
}

/// A point on the pressure scale, for the legend's bar (960 to 1050 hPa).
pub(super) fn pressure_legend_colour(share: f32) -> Color32 {
    let [r, g, b] = pressure_colour((960.0 + share * 90.0) * PA_PER_HPA);
    Color32::from_rgb(r, g, b)
}

/// A point on the precipitation's scale, for the legend's bar (0.2 to 50 mm an
/// hour, spaced by the logarithm as rain is), over the legend's dark ground.
pub(super) fn precipitation_legend_colour(share: f32) -> Color32 {
    let mm_per_hour = 0.2 * 250f32.powf(share);
    let [r, g, b, a] = precipitation_colour(mm_per_hour / 3600.0);
    Color32::from_rgba_unmultiplied(r, g, b, a.max(120))
}

/// A point on the temperature scale, for the legend's bar (−40 to 40 °C).
pub(super) fn legend_colour(share: f32) -> Color32 {
    let [r, g, b] = temperature_colour(-40.0 + share * 80.0);
    Color32::from_rgb(r, g, b)
}

impl App {
    /// The pressure's smoothed field, for its colour, while its layer shows.
    pub(super) fn pressure_field(&mut self) -> Option<Arc<ScalarField>> {
        self.pressure_lines().map(|view| view.smooth)
    }

    /// The pressure's smoothed field, isobars and highs and lows for this view's
    /// detail, while its layer shows (found again when the field or detail changes).
    fn pressure_lines(&mut self) -> Option<PressureView> {
        let shown =
            self.layer(MapLayer::Pressure) && self.explorer.on_earth() && !self.flat_earth.open;
        let unix = self.scene_unix();
        let field = shown.then(|| self.live.pressure.field(unix)).flatten();
        let overlay = &mut self.live.surface_weather;
        let Some(field) = field else {
            overlay.pressure_for = None;
            return None;
        };
        let detail = detail(self.cam.alt);
        let kept = overlay
            .pressure_for
            .as_ref()
            .filter(|kept| Arc::ptr_eq(&kept.field, &field) && kept.detail == detail);
        if kept.is_none() {
            let Pressure(values) = field.as_ref();
            let smooth = Arc::new(smoothed(values, detail.passes));
            overlay.pressure_for = Some(PressureLines {
                field: field.clone(),
                detail,
                lines: Arc::new(isobars(&smooth, detail.step_pa)),
                centres: Arc::new(pressure_centres(&smooth)),
                smooth,
            });
        }
        overlay.pressure_for.as_ref().map(|kept| PressureView {
            smooth: kept.smooth.clone(),
            lines: kept.lines.clone(),
            centres: kept.centres.clone(),
            detail: kept.detail,
        })
    }

    /// The isobars, and H and L at the highs and lows, while the pressure shows: on
    /// the relief when it is drawn, and hidden where it stands in front of them.
    pub(super) fn paint_pressure(
        &mut self,
        painter: &egui::Painter,
        basis: &globecraft_core::camera::Basis,
        rect: Rect,
    ) {
        let Some(PressureView {
            lines,
            centres,
            detail,
            ..
        }) = self.pressure_lines()
        else {
            return;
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
            let bold = (segment.pa % BOLD_ISOBAR_PA).abs() < 1.0 && detail.step_pa < BOLD_ISOBAR_PA;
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
