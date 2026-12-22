//! The welcome of the first start (roadmap 6.5): how to move, the language, and places
//! to begin with. One dialog, closed by any of its buttons; `ui.welcome` (Help) brings
//! it back.
use super::surface::{Surface, Width};
use crate::app::App;
use eframe::egui::{self, RichText};
use globecraft_core::layers::MapLayer;
use serde_json::{Value, json};

const TITLE_POINTS: f32 = 20.0;
const LOGO_POINTS: f32 = 56.0;
/// The sun lower than this (sine of its height, 7°) leaves a landscape dark.
const LOW_SUN_SINE: f64 = 0.12;
const GESTURE_COLUMN_POINTS: f32 = 150.0;

/// How to move: what to do, and what it does.
const GESTURES: [(&str, &str); 5] = [
    ("welcome-drag", "welcome-drag-does"),
    ("welcome-scroll", "welcome-scroll-does"),
    ("welcome-tilt", "welcome-tilt-does"),
    ("welcome-search", "welcome-search-does"),
    ("welcome-click", "welcome-click-does"),
];

/// A place to begin with: its label, the layers it turns on, and its view (latitude,
/// longitude, altitude in km, heading and tilt).
struct Start {
    label: &'static str,
    layers: &'static [MapLayer],
    view: [f64; 5],
}

const STARTS: [Start; 5] = [
    Start {
        label: "welcome-start-matterhorn",
        layers: &[MapLayer::Terrain],
        view: [45.9890, 7.6880, 3.0, 215.0, 80.0],
    },
    Start {
        label: "welcome-start-canyon",
        layers: &[MapLayer::Terrain],
        view: [36.0800, -112.1200, 4.0, 20.0, 65.0],
    },
    Start {
        label: "welcome-start-zurich",
        layers: &[MapLayer::Terrain, MapLayer::Buildings],
        view: [47.3700, 8.5430, 0.7, 340.0, 58.0],
    },
    Start {
        label: "welcome-start-flights",
        layers: &[MapLayer::Flights],
        view: [50.0, 9.0, 1_400.0, 0.0, 0.0],
    },
    Start {
        label: "welcome-start-wind",
        layers: &[MapLayer::Wind],
        view: [30.0, -40.0, 11_000.0, 0.0, 0.0],
    },
];

/// The last solar noon at a place (Unix seconds) when its sun is too low to see by.
fn midday_when_dark(lat: f64, lon: f64, now: f64) -> Option<f64> {
    let (sun_lat, sun_lon) = globecraft_core::math::subsolar(now);
    let place = globecraft_core::math::ll_to_v3(lat, lon);
    let height = place.dot(globecraft_core::math::ll_to_v3(sun_lat, sun_lon));
    if height >= LOW_SUN_SINE {
        return None;
    }
    // The sun goes west over the place; how far it is past it is how long ago noon was.
    let past_deg = (lon - sun_lon).rem_euclid(360.0);
    Some(now - past_deg / 360.0 * globecraft_core::time::DAY_SECS)
}

impl App {
    /// Shows the welcome when `first_run`.
    pub(crate) fn welcome(&mut self, first_run: bool) {
        self.windows.welcome = first_run;
    }

    pub(in crate::app) fn welcome_window(&mut self, ctx: &egui::Context) {
        if !self.windows.welcome {
            return;
        }
        let lang = self.lang;
        let mut language = self.locale.preference;
        let mut chosen: Option<&Start> = None;
        let mut done = false;
        let (open, _) = Surface::dialog("welcome", lang.text("cmd-ui-welcome"), Width::Medium)
            .show(ctx, lang, |ui| {
                ui.horizontal(|ui| {
                    let (logo, _) = ui
                        .allocate_exact_size(egui::Vec2::splat(LOGO_POINTS), egui::Sense::hover());
                    super::brand::paint_bloom(
                        ui.painter(),
                        logo,
                        super::brand::logo_ink(ui.visuals().dark_mode),
                    );
                    ui.vertical(|ui| {
                        ui.label(RichText::new("GlobeCraft").size(TITLE_POINTS).strong());
                        ui.label(lang.text("welcome-intro"));
                    });
                });
                ui.add_space(8.0);
                self.language_row(ui, &mut language);
                ui.separator();
                for (what, does) in GESTURES {
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui(egui::vec2(GESTURE_COLUMN_POINTS, 0.0), |ui| {
                            ui.set_min_width(GESTURE_COLUMN_POINTS);
                            ui.add(
                                egui::Label::new(RichText::new(lang.text(what)).strong()).wrap(),
                            );
                        });
                        ui.add(egui::Label::new(lang.text(does)).wrap());
                    });
                }
                ui.separator();
                ui.strong(lang.text("welcome-begin"));
                ui.horizontal_wrapped(|ui| {
                    for start in STARTS
                        .iter()
                        .filter(|start| start.layers.iter().all(|&layer| Self::offers(layer)))
                    {
                        if ui.button(lang.text(start.label)).clicked() {
                            chosen = Some(start);
                        }
                    }
                });
                ui.add_space(6.0);
                ui.weak(lang.text("welcome-downloads"));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    done = ui.button(lang.text("welcome-done")).clicked();
                    if ui.button(lang.text("cmd-ui-add-data")).clicked() {
                        done = true;
                        self.run_reporting("ui.addData", Value::Null);
                    }
                });
            });
        if language != self.locale.preference {
            self.set_language_preference(language);
        }
        if let Some(start) = chosen {
            for layer in start.layers {
                self.run_reporting(
                    "layer.show",
                    json!({"layer": layer.code(), "visible": true}),
                );
            }
            let [lat, lon, altitude_km, heading, tilt] = start.view;
            // A landscape in the dark shows nothing: its last midday instead.
            if start.layers.contains(&MapLayer::Terrain)
                && let Some(noon) = midday_when_dark(lat, lon, globecraft_core::math::now_unix())
            {
                self.run_reporting("time.set", json!({"time": noon}));
            }
            self.fly_to_with_orientation(lat, lon, altitude_km, Some(heading), Some(tilt));
        }
        self.windows.welcome = open && chosen.is_none() && !done;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_in_the_dark_is_shown_at_its_last_midday() {
        // 2026-12-22 12:05 UTC: day in Zurich, before dawn in Arizona.
        let now = 1_797_941_100.0;
        assert_eq!(midday_when_dark(47.37, 8.54, now), None);
        let noon = midday_when_dark(36.08, -112.12, now).unwrap();
        assert!((0.0..globecraft_core::time::DAY_SECS).contains(&(now - noon)));
        let (_, sun_lon) = globecraft_core::math::subsolar(noon);
        assert!((sun_lon + 112.12).abs() < 0.5, "{sun_lon}");
    }
}
