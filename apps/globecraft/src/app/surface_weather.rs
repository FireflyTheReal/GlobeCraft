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
/// An isobar's value on its line: its size, the least distance between two values, and
/// how far from a high's or low's letter they stay.
const ISOBAR_LABEL_POINTS: f32 = 10.5;
const ISOBAR_LABEL_SPACING_POINTS: f32 = 150.0;
const ISOBAR_LABEL_CENTRE_GAP_POINTS: f32 = 34.0;
/// Half the stretch of line left out behind a value.
const ISOBAR_LABEL_GAP_POINTS: f32 = 15.0;
/// One piece of line in this many may carry a value: always the same ones, wherever the
/// view stands, so the values stay on their places while it moves.
const ISOBAR_LABEL_ONE_IN: u64 = 6;

/// A value written along its isobar: where, turned by how much (radians), and it.
struct IsobarLabel {
    at: Pos2,
    angle: f32,
    pa: f32,
}

/// The pieces' values to write, `pieces` being those on screen (as projected): spaced
/// out, clear of the `centres`' letters, chosen by their place on the globe.
fn isobar_labels(
    pieces: &[(&IsobarSegment, Pos2, Pos2)],
    centres: &[Pos2],
    rect: Rect,
    scale: f32,
) -> Vec<IsobarLabel> {
    let mut candidates: Vec<(u64, IsobarLabel)> = pieces
        .iter()
        .filter_map(|(segment, from, to)| {
            let order = place_order(segment);
            if !order.is_multiple_of(ISOBAR_LABEL_ONE_IN) {
                return None;
            }
            let at = from.lerp(*to, 0.5);
            let along = *to - *from;
            // Read from the left, never upside down.
            let along = if along.x < 0.0 { -along } else { along };
            rect.shrink(ISOBAR_LABEL_GAP_POINTS * scale)
                .contains(at)
                .then_some((
                    order,
                    IsobarLabel {
                        at,
                        angle: along.angle(),
                        pa: segment.pa,
                    },
                ))
        })
        .collect();
    candidates.sort_by_key(|(order, _)| *order);
    let mut placed: Vec<IsobarLabel> = Vec::new();
    for (_, label) in candidates {
        let free = placed
            .iter()
            .all(|other| other.at.distance(label.at) >= ISOBAR_LABEL_SPACING_POINTS * scale)
            && centres
                .iter()
                .all(|centre| centre.distance(label.at) >= ISOBAR_LABEL_CENTRE_GAP_POINTS * scale);
        if free {
            placed.push(label);
        }
    }
    placed
}

/// A piece's rank among the places for values, from where it lies on the globe.
fn place_order(segment: &IsobarSegment) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (
        segment.from.0.to_bits(),
        segment.from.1.to_bits(),
        segment.pa.to_bits(),
    )
        .hash(&mut hasher);
    hasher.finish()
}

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
        let pieces: Vec<(&IsobarSegment, Pos2, Pos2)> = lines
            .iter()
            .filter_map(|segment| {
                let (from, to) = (at(segment.from)?, at(segment.to)?);
                (near.contains(from) && rect.intersects(Rect::from_two_pos(from, to)))
                    .then_some((segment, from, to))
            })
            .collect();
        let letters: Vec<Pos2> = centres
            .iter()
            .filter_map(|centre| at((centre.lat, centre.lon)))
            .collect();
        let labels = isobar_labels(&pieces, &letters, rect, scale);
        for (segment, from, to) in pieces {
            // Left out behind its own value.
            let middle = from.lerp(to, 0.5);
            if labels.iter().any(|label| {
                label.pa == segment.pa
                    && label.at.distance(middle) < ISOBAR_LABEL_GAP_POINTS * scale
            }) {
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
        for label in &labels {
            let galley = painter.layout_no_wrap(
                format!("{:.0}", label.pa / PA_PER_HPA),
                FontId::proportional(ISOBAR_LABEL_POINTS * scale),
                ISOBAR_COLOUR,
            );
            // Its middle on the line, turned about it.
            let half = egui::emath::Rot2::from_angle(label.angle) * (galley.size() * 0.5);
            for (offset, ink) in [
                (egui::Vec2::splat(scale), Color32::from_black_alpha(190)),
                (egui::Vec2::ZERO, ISOBAR_COLOUR),
            ] {
                painter.add(
                    egui::epaint::TextShape::new(label.at - half + offset, galley.clone(), ink)
                        .with_override_text_color(ink)
                        .with_angle(label.angle),
                );
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Values keep their distance from each other and from the letters, read from the
    /// left, and stay on the same pieces of line when the view moves.
    #[test]
    fn isobar_values_are_spaced_and_stay_on_their_places() {
        let segments: Vec<IsobarSegment> = (0..400)
            .map(|i| IsobarSegment {
                pa: 101_200.0,
                from: (50.0, f64::from(i) * 0.1),
                to: (50.0, f64::from(i + 1) * 0.1),
            })
            .collect();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(2000.0, 400.0));
        let view = |shift: f32| -> Vec<(&IsobarSegment, Pos2, Pos2)> {
            segments
                .iter()
                .enumerate()
                .map(|(i, segment)| {
                    // Drawn from right to left: the values must turn round.
                    let x = |i: usize| 2000.0 - i as f32 * 5.0 + shift;
                    (segment, Pos2::new(x(i), 200.0), Pos2::new(x(i + 1), 200.0))
                })
                .collect()
        };
        let letter = Pos2::new(1000.0, 200.0);
        let labels = isobar_labels(&view(0.0), &[letter], rect, 1.0);
        assert!(labels.len() >= 5, "{}", labels.len());
        for (i, a) in labels.iter().enumerate() {
            assert!(a.angle.abs() < 1e-3);
            assert!(a.at.distance(letter) >= ISOBAR_LABEL_CENTRE_GAP_POINTS);
            for b in &labels[i + 1..] {
                assert!(a.at.distance(b.at) >= ISOBAR_LABEL_SPACING_POINTS);
            }
        }
        // Moved by 30 points, letter and all: most values moved with the line.
        let moved = isobar_labels(&view(30.0), &[letter + egui::vec2(30.0, 0.0)], rect, 1.0);
        let kept = labels
            .iter()
            .filter(|a| moved.iter().any(|b| (b.at.x - a.at.x - 30.0).abs() < 0.1))
            .count();
        assert!(kept * 3 >= labels.len() * 2, "{kept} of {}", labels.len());
    }
}
