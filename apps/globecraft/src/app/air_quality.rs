//! The Air quality layer (roadmap F10): every OpenAQ station's newest PM2.5 reading as
//! a dot in the US EPA's colours (2024 breakpoints), with its value written beside it
//! from close up.
use super::App;
use eframe::egui::{self, Align2, Color32, FontId, Rect, Stroke};
use globecraft_core::{camera::Basis, layers::MapLayer};

const DOT_POINTS: f32 = 3.5;
const OUTLINE: Color32 = Color32::from_rgba_premultiplied(10, 12, 18, 200);
/// Values are written beside the dots below this camera altitude.
const LABELS_BELOW_KM: f64 = 400.0;
const LABEL_POINTS: f32 = 11.0;

/// The EPA's PM2.5 categories (µg/m³, upper bounds): good, moderate, unhealthy for
/// sensitive groups, unhealthy, very unhealthy, hazardous.
pub(super) const PM25_BANDS: [(f32, Color32); 6] = [
    (9.0, Color32::from_rgb(0, 228, 0)),
    (35.4, Color32::from_rgb(255, 255, 0)),
    (55.4, Color32::from_rgb(255, 126, 0)),
    (125.4, Color32::from_rgb(255, 0, 0)),
    (225.4, Color32::from_rgb(143, 63, 151)),
    (f32::INFINITY, Color32::from_rgb(126, 0, 35)),
];

pub(super) fn pm25_colour(ug_m3: f32) -> Color32 {
    PM25_BANDS
        .iter()
        .find(|(upper, _)| ug_m3 <= *upper)
        .map_or(PM25_BANDS[5].1, |(_, colour)| *colour)
}

impl App {
    /// The stations over the globe.
    pub(super) fn paint_air_quality(&self, painter: &egui::Painter, basis: &Basis, rect: Rect) {
        if !self.layer(MapLayer::AirQuality) || !self.explorer.on_earth() {
            return;
        }
        let Some(readings) = self.live.air_quality.readings() else {
            return;
        };
        let scale = self.settings.map_scale;
        let labels = self.cam.alt < LABELS_BELOW_KM;
        for reading in &readings.readings {
            let Some(at) = basis.project(basis.surface_position(reading.lat, reading.lon), rect)
            else {
                continue;
            };
            painter.circle(
                at,
                DOT_POINTS * scale,
                pm25_colour(reading.ug_m3),
                Stroke::new(1.0 * scale, OUTLINE),
            );
            if labels {
                painter.text(
                    at + egui::vec2((DOT_POINTS + 2.0) * scale, 0.0),
                    Align2::LEFT_CENTER,
                    format!("{:.0}", reading.ug_m3),
                    FontId::proportional(LABEL_POINTS * scale),
                    Color32::WHITE,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_take_the_epa_colours() {
        assert_eq!(pm25_colour(4.0), PM25_BANDS[0].1);
        assert_eq!(pm25_colour(9.0), PM25_BANDS[0].1);
        assert_eq!(pm25_colour(30.0), PM25_BANDS[1].1);
        assert_eq!(pm25_colour(150.0), PM25_BANDS[4].1);
        assert_eq!(pm25_colour(900.0), PM25_BANDS[5].1);
    }
}
