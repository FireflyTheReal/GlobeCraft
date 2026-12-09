//! The Lightning layer (roadmap F9): the flashes NOAA's GOES lightning mappers saw in
//! the five minutes before the app's time, as dots that start white and cool to
//! orange and red as they age, sized by their light. Only near the present: the
//! timeline in the past shows none (the feed keeps no history).
use super::App;
use eframe::egui::{self, Color32, Rect, Stroke};
use globecraft_core::{camera::Basis, layers::MapLayer};
use globecraft_data::lightning::WINDOW_SECS;

/// A flash's dot: radius by its energy (points), between these.
const MIN_RADIUS_POINTS: f32 = 1.5;
const MAX_RADIUS_POINTS: f32 = 4.5;
/// Points more per tenfold energy (femtojoules; most flashes are 10 to 1,000 fJ).
const RADIUS_POINTS_PER_DECADE: f32 = 1.0;
/// Flashes younger than this get a ring: they just struck.
const NEW_SECS: f64 = 20.0;
const NEW_RING_POINTS: f32 = 3.0;

/// A flash's colour at `share` of the window's age (0 new, 1 about to go).
pub(super) fn colour(share: f32) -> Color32 {
    let (r, g, b) = if share < 0.15 {
        (255.0, 255.0, 240.0)
    } else {
        let t = (share - 0.15) / 0.85;
        (255.0, 230.0 - 170.0 * t, 90.0 - 70.0 * t)
    };
    let alpha = 1.0 - 0.7 * share;
    Color32::from_rgba_unmultiplied(r as u8, g as u8, b as u8, (alpha * 255.0) as u8)
}

impl App {
    /// The flashes over the globe.
    pub(super) fn paint_lightning(&self, painter: &egui::Painter, basis: &Basis, rect: Rect) {
        if !self.layer(MapLayer::Lightning) || !self.explorer.on_earth() {
            return;
        }
        let Some(flashes) = self.live.lightning.flashes() else {
            return;
        };
        let now = self.scene_unix();
        let scale = self.settings.map_scale;
        for flash in &flashes.flashes {
            let age = now - flash.unix;
            if !(0.0..WINDOW_SECS).contains(&age) {
                continue;
            }
            let surface = basis.surface_position(f64::from(flash.lat), f64::from(flash.lon));
            let Some(at) = basis.project(surface, rect) else {
                continue;
            };
            let share = (age / WINDOW_SECS) as f32;
            let radius = (MIN_RADIUS_POINTS
                + RADIUS_POINTS_PER_DECADE * flash.energy_fj.max(1.0).log10())
            .clamp(MIN_RADIUS_POINTS, MAX_RADIUS_POINTS)
                * scale;
            painter.circle_filled(at, radius, colour(share));
            if age < NEW_SECS {
                painter.circle_stroke(
                    at,
                    radius + NEW_RING_POINTS * scale,
                    Stroke::new(1.0 * scale, colour(0.0)),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flashes_cool_and_fade_as_they_age() {
        let (new, old) = (colour(0.0), colour(0.99));
        assert!(new.a() > old.a());
        assert!(new.g() > old.g() && new.b() > old.b());
    }
}
