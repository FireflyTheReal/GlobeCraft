//! The Cyclones layer (roadmap F7): each active storm's track, coloured by its
//! Saffir-Simpson category (solid where observed, dashed where forecast), its forecast
//! cone, and, at the app's time, where it is with the ground its 34, 50 and 64 kt winds
//! reach. Everything follows the timeline.
use super::App;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke};
use globecraft_core::{camera::Basis, layers::MapLayer};
use globecraft_data::cyclones::{Storm, category};

/// Track widths, dashes and markers (points).
const TRACK_POINTS: f32 = 2.5;
const FORECAST_POINTS: f32 = 2.0;
const DASH_POINTS: f32 = 7.0;
const GAP_POINTS: f32 = 5.0;
const TRACK_DOT_POINTS: f32 = 3.0;
const STORM_SYMBOL_POINTS: f32 = 9.0;
const CONE_POINTS: f32 = 1.5;
const RADII_POINTS: f32 = 1.5;
const LABEL_POINTS: f32 = 12.0;
const LABEL_OFFSET_POINTS: f32 = 14.0;
/// The forecast cone's outline.
pub(super) const CONE_COLOUR: Color32 = Color32::from_rgba_premultiplied(230, 230, 230, 170);
/// The 34, 50 and 64 kt wind radii.
pub(super) const RADII_COLOURS: [(u8, Color32); 3] = [
    (34, Color32::from_rgb(250, 220, 80)),
    (50, Color32::from_rgb(250, 150, 50)),
    (64, Color32::from_rgb(235, 60, 50)),
];
const CASING: Color32 = Color32::from_rgba_premultiplied(10, 12, 18, 200);

/// A storm's colour by category, as the NHC draws them: depression, storm, then
/// categories 1 to 5.
pub(super) fn category_colour(wind_kmh: f64) -> Color32 {
    match category(wind_kmh) {
        ..=-1 => Color32::from_rgb(94, 186, 255),
        0 => Color32::from_rgb(0, 230, 225),
        1 => Color32::from_rgb(255, 255, 204),
        2 => Color32::from_rgb(255, 231, 117),
        3 => Color32::from_rgb(255, 193, 64),
        4 => Color32::from_rgb(255, 143, 32),
        _ => Color32::from_rgb(255, 96, 96),
    }
}

/// Points of a line on the ground, in runs that stay in front of the globe.
fn runs(basis: &Basis, rect: Rect, points: &[(f64, f64)]) -> Vec<Vec<Pos2>> {
    let mut runs = Vec::new();
    let mut run = Vec::new();
    for &(lat, lon) in points {
        match basis.project(basis.surface_position(lat, lon), rect) {
            Some(at) => run.push(at),
            None if run.len() > 1 => runs.push(std::mem::take(&mut run)),
            None => run.clear(),
        }
    }
    if run.len() > 1 {
        runs.push(run);
    }
    runs
}

impl App {
    /// The storms over the globe.
    pub(super) fn paint_cyclones(&self, painter: &egui::Painter, basis: &Basis, rect: Rect) {
        if !self.layer(MapLayer::Cyclones) || !self.explorer.on_earth() {
            return;
        }
        let Some(storms) = self.live.cyclones.storms() else {
            return;
        };
        let unix = self.scene_unix();
        let scale = self.settings.map_scale;
        for storm in &storms.storms {
            self.paint_storm(painter, basis, rect, storm, unix, scale);
        }
    }

    fn paint_storm(
        &self,
        painter: &egui::Painter,
        basis: &Basis,
        rect: Rect,
        storm: &Storm,
        unix: f64,
        scale: f32,
    ) {
        let mut shapes = Vec::new();
        for ring in &storm.cone {
            for run in runs(basis, rect, ring) {
                shapes.extend(Shape::dashed_line(
                    &run,
                    Stroke::new(CONE_POINTS * scale, CONE_COLOUR),
                    DASH_POINTS * scale,
                    GAP_POINTS * scale,
                ));
            }
        }
        // The track, a piece at a time in the colour of where it leads.
        for pair in storm.track.windows(2) {
            let colour = category_colour(pair[1].wind_kmh);
            let line = [(pair[0].lat, pair[0].lon), (pair[1].lat, pair[1].lon)];
            for run in runs(basis, rect, &line) {
                if pair[1].forecast {
                    shapes.extend(Shape::dashed_line(
                        &run,
                        Stroke::new(FORECAST_POINTS * scale, colour),
                        DASH_POINTS * scale,
                        GAP_POINTS * scale,
                    ));
                } else {
                    shapes.push(Shape::line(
                        run.clone(),
                        Stroke::new((TRACK_POINTS + 2.0) * scale, CASING),
                    ));
                    shapes.push(Shape::line(run, Stroke::new(TRACK_POINTS * scale, colour)));
                }
            }
        }
        for point in &storm.track {
            if let Some(at) = basis.project(basis.surface_position(point.lat, point.lon), rect) {
                shapes.push(Shape::circle_filled(
                    at,
                    TRACK_DOT_POINTS * scale,
                    category_colour(point.wind_kmh),
                ));
            }
        }
        // At the app's time: the winds' reach and the storm itself.
        for radii in storm.radii_at(unix) {
            let colour = RADII_COLOURS
                .iter()
                .find(|(knots, _)| *knots == radii.knots)
                .map_or(CONE_COLOUR, |(_, colour)| *colour);
            for ring in &radii.rings {
                for run in runs(basis, rect, ring) {
                    shapes.push(Shape::line(run, Stroke::new(RADII_POINTS * scale, colour)));
                }
            }
        }
        if let Some(now) = storm.at(unix)
            && let Some(at) = basis.project(basis.surface_position(now.lat, now.lon), rect)
        {
            let colour = category_colour(now.wind_kmh);
            let radius = STORM_SYMBOL_POINTS * scale;
            shapes.push(Shape::circle_filled(at, radius * 0.45, CASING));
            shapes.push(Shape::circle_stroke(
                at,
                radius * 0.45,
                Stroke::new(2.0 * scale, colour),
            ));
            // Two arms curling out of the eye, turning as storms do in its hemisphere.
            let turn = if now.lat >= 0.0 { 1.0 } else { -1.0 };
            for start in [0.0, std::f32::consts::PI] {
                let arm: Vec<Pos2> = (0..=10)
                    .map(|step| {
                        let t = step as f32 / 10.0;
                        let angle = start + turn * t * 1.3 * std::f32::consts::PI;
                        let r = radius * (0.45 + 0.75 * t);
                        at + egui::vec2(angle.cos(), -angle.sin()) * r
                    })
                    .collect();
                shapes.push(Shape::line(arm, Stroke::new(2.5 * scale, colour)));
            }
            let text = self.lang.format(
                "cyclones-label",
                &[
                    ("name", storm.name.as_str().into()),
                    ("wind", self.distance_units().speed(now.wind_kmh).into()),
                ],
            );
            painter.extend(std::mem::take(&mut shapes));
            painter.text(
                at + egui::vec2(LABEL_OFFSET_POINTS * scale, 0.0),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(LABEL_POINTS * scale),
                colour,
            );
        }
        painter.extend(shapes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storms_are_coloured_by_category() {
        assert_eq!(category_colour(50.0), Color32::from_rgb(94, 186, 255));
        assert_eq!(category_colour(100.0), Color32::from_rgb(0, 230, 225));
        assert_eq!(category_colour(300.0), Color32::from_rgb(255, 96, 96));
    }
}
