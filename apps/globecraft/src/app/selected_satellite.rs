//! The satellite picked on the globe (user, 2026-11-07): one full revolution of its
//! orbit at its height, the half it has flown solid and the half to come dashed, the
//! orbit as it lies in space now (user, 2026-11-08: drawn fixed to the turning Earth,
//! a 12-hour orbit came out as an open, twisted loop, since the Earth turns half a
//! round under it),
//! satellite itself enlarged, and a card with what it is and how it moves. The orbit
//! is predicted with SGP4 from the elements already loaded: nothing is downloaded.
use super::App;
use super::live_layers::{lit_satellite_symbol, satellite_colour};
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke};
use globecraft_core::{camera::Basis, commands::SatelliteCommand};
use globecraft_data::satellites::{Pass, Satellite, SatellitePosition};
use serde_json::{Value, json};

/// Points along one revolution: enough for a smooth curve at any zoom.
const ORBIT_SAMPLES: usize = 360;
/// Points around the selected satellite's footprint (F2): the ground it stands above
/// the horizon of.
const FOOTPRINT_SAMPLES: usize = 120;
const FOOTPRINT_POINTS: f32 = 1.5;
const FOOTPRINT_ALPHA: f32 = 0.7;
const ORBIT_POINTS: f32 = 2.0;
const CASING_POINTS: f32 = 2.0;
const CASING: Color32 = Color32::from_rgba_premultiplied(8, 10, 16, 200);
const DASH_POINTS: f32 = 8.0;
const GAP_POINTS: f32 = 6.0;
/// The selected satellite's symbol, this much larger than the others.
const SELECTED_SCALE: f32 = 1.8;
const SYMBOL_POINTS: f32 = 5.0;
/// Clicks this close to a satellite pick it.
const PICK_RADIUS_POINTS: f32 = 13.0;
const SECONDS_PER_DAY: f64 = 86_400.0;
/// Passes listed (F3), and how far the view's centre moves or the time runs before
/// they are predicted again (a pass's times shift by seconds over 0.25°).
const PASSES_SHOWN: usize = 3;
const PASS_PLACE_DEG: f64 = 0.25;
const PASS_REFRESH_SECS: f64 = 600.0;
const KM_PER_MILE: f64 = 1.609_344;
/// The Earth's turn relative to the stars, degrees a second (one sidereal day).
const EARTH_TURN_DEG_PER_SEC: f64 = 360.0 / 86_164.090_5;

/// Where the orbit's point at `at` lies under the Earth as it is `now`: the Earth
/// turns east under the orbit, so a point `at - now` seconds later is that much
/// further east of the ground it is over then.
fn in_space(at: f64, now: f64, position: &SatellitePosition) -> SatellitePosition {
    let lon = position.lon + EARTH_TURN_DEG_PER_SEC * (at - now);
    SatellitePosition {
        lon: (lon + 180.0).rem_euclid(360.0) - 180.0,
        ..*position
    }
}

/// Which satellite is selected, and where the satellites were drawn last (to pick).
#[derive(Default)]
pub(super) struct SatelliteSelection {
    norad: Option<String>,
    drawn: Vec<(Pos2, String)>,
    /// The selected one's next passes over the view's centre (F3), and what they were
    /// predicted for.
    passes: Option<(PassesFor, Vec<Pass>)>,
}

/// What passes were predicted for: the satellite, the place (to [`PASS_PLACE_DEG`])
/// and the time (to [`PASS_REFRESH_SECS`]).
#[derive(Clone, PartialEq)]
struct PassesFor {
    norad: String,
    place: (i64, i64),
    slot: i64,
}

impl SatelliteSelection {
    pub(super) fn selected(&self) -> Option<&str> {
        self.norad.as_deref()
    }

    pub(super) fn clear(&mut self) {
        self.norad = None;
    }

    /// Where the satellites are drawn this frame (replaces the last frame's).
    pub(super) fn set_drawn(&mut self, drawn: impl IntoIterator<Item = (Pos2, String)>) {
        self.drawn.clear();
        self.drawn.extend(drawn);
    }

    /// The satellite drawn nearest `point`, within reach.
    pub(super) fn at(&self, point: Pos2, map_scale: f32) -> Option<&str> {
        let reach = (PICK_RADIUS_POINTS * map_scale).powi(2);
        self.drawn
            .iter()
            .map(|(at, norad)| ((point - *at).length_sq(), norad))
            .filter(|(distance, _)| *distance < reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, norad)| norad.as_str())
    }
}

/// A point of the orbit on screen, at its height or (flat) on the ground below.
fn orbit_point(basis: &Basis, rect: Rect, at: &SatellitePosition, heights: bool) -> Option<Pos2> {
    if heights {
        basis.project_above(basis.raised_position(at.lat, at.lon, at.altitude_km), rect)
    } else {
        basis.project(basis.surface_position(at.lat, at.lon), rect)
    }
}

/// Runs of screen points, cut where the orbit goes behind the Earth or the camera.
fn runs(points: impl Iterator<Item = Option<Pos2>>) -> Vec<Vec<Pos2>> {
    let mut runs: Vec<Vec<Pos2>> = vec![Vec::new()];
    for point in points {
        match point {
            Some(at) => runs.last_mut().expect("one run at least").push(at),
            None if runs.last().is_some_and(|run| !run.is_empty()) => runs.push(Vec::new()),
            None => {}
        }
    }
    runs.retain(|run| run.len() >= 2);
    runs
}

impl App {
    pub(super) fn run_satellite(&mut self, command: SatelliteCommand) -> Result<Value, String> {
        match command {
            SatelliteCommand::Select(p) => {
                let norad = p.norad.0;
                let Some(satellite) = self
                    .live
                    .satellites
                    .snapshot()
                    .iter()
                    .find(|satellite| satellite.norad == norad)
                else {
                    return Err(format!("no satellite {norad} is loaded"));
                };
                let name = satellite.name.clone();
                self.close_other_cards(super::here::Card::Satellite);
                self.picked.satellite.norad = Some(norad.clone());
                Ok(json!({"norad": norad, "name": name}))
            }
            SatelliteCommand::Clear => {
                self.picked.satellite.norad = None;
                Ok(json!({"cleared": true}))
            }
        }
    }

    pub(super) fn selected_satellite(&self) -> Option<&Satellite> {
        let norad = self.picked.satellite.selected()?;
        self.live
            .satellites
            .snapshot()
            .iter()
            .find(|satellite| satellite.norad == norad)
    }

    /// The selected satellite's orbit and enlarged symbol, above the others.
    pub(super) fn paint_selected_satellite(
        &self,
        painter: &egui::Painter,
        basis: &Basis,
        rect: Rect,
        heights: bool,
    ) {
        let Some(satellite) = self.selected_satellite() else {
            return;
        };
        let scale = self.settings.map_scale;
        // The app's time: the timeline moves the satellite along its orbit.
        let now = self.scene_unix();
        let path: Vec<_> = satellite
            .orbit_path(now, ORBIT_SAMPLES)
            .into_iter()
            .map(|(at, position)| (at, in_space(at, now, &position)))
            .collect();
        let colour = satellite_colour(satellite.group);
        let width = ORBIT_POINTS * scale;
        let casing = Stroke::new(width + CASING_POINTS * scale, CASING);
        let stroke = Stroke::new(width, colour);
        let (flown, coming): (Vec<_>, Vec<_>) = path.iter().partition(|(at, _)| *at <= now);
        let mut shapes = Vec::new();
        // The half to come, dashed, from where it is now.
        let ahead = flown.last().into_iter().chain(coming.iter());
        for run in runs(ahead.map(|(_, at)| orbit_point(basis, rect, at, heights))) {
            let (dash, gap) = (DASH_POINTS * scale, GAP_POINTS * scale);
            shapes.extend(Shape::dashed_line(&run, casing, dash, gap));
            shapes.extend(Shape::dashed_line(&run, stroke, dash, gap));
        }
        for run in runs(
            flown
                .iter()
                .map(|(_, at)| orbit_point(basis, rect, at, heights)),
        ) {
            shapes.push(Shape::line(run.clone(), casing));
            shapes.push(Shape::line(run, stroke));
        }
        if let Some(here) = satellite.position(now) {
            // The circle of ground that sees it above the horizon.
            let radius_km = globecraft_core::math::footprint_radius_km(here.altitude_km);
            let ring = (0..=FOOTPRINT_SAMPLES).map(|i| {
                let bearing = i as f64 * 360.0 / FOOTPRINT_SAMPLES as f64;
                let (lat, lon) =
                    globecraft_core::math::destination(here.lat, here.lon, bearing, radius_km);
                basis.project(basis.surface_position(lat, lon), rect)
            });
            let ring_stroke = Stroke::new(
                FOOTPRINT_POINTS * scale,
                colour.gamma_multiply(FOOTPRINT_ALPHA),
            );
            for run in runs(ring) {
                shapes.push(Shape::line(run, ring_stroke));
            }
            if let Some(at) = orbit_point(basis, rect, &here, heights) {
                let size = SYMBOL_POINTS * SELECTED_SCALE * scale;
                let lit = !globecraft_core::math::in_earths_shadow(
                    here.lat,
                    here.lon,
                    here.altitude_km,
                    now,
                );
                shapes.extend(lit_satellite_symbol(satellite.group, at, size, scale, lit));
            }
        }
        painter.extend(shapes);
    }

    /// The selected satellite's card, at the top left of the globe.
    /// The selected satellite's details, in its tab of the side pane.
    pub(super) fn satellite_details(&mut self, ui: &mut egui::Ui) {
        let Some(satellite) = self.selected_satellite() else {
            return;
        };
        let lang = self.lang;
        let now = self.scene_unix();
        let units = self.distance_units();
        let position = satellite.position(now);
        let mut lines = vec![lang.format(
            "satellite-card-catalogue",
            &[
                ("norad", satellite.norad.as_str().into()),
                ("group", lang.text(satellite.group.label_key()).into()),
            ],
        )];
        if let Some(at) = position {
            lines.push(lang.format(
                "satellite-card-height",
                &[("height", units.altitude(at.altitude_km).into())],
            ));
            if let Some(km_s) = satellite.speed_km_s(at.altitude_km) {
                let speed = match units {
                    globecraft_core::units::DistanceUnits::Metric => {
                        format!("{km_s:.2} km/s ({:.0} km/h)", km_s * 3600.0)
                    }
                    globecraft_core::units::DistanceUnits::Imperial => {
                        let mi_s = km_s / KM_PER_MILE;
                        format!("{mi_s:.2} mi/s ({:.0} mph)", mi_s * 3600.0)
                    }
                };
                lines.push(lang.format("satellite-card-speed", &[("speed", speed.into())]));
            }
            if let Ok(place) = self.settings.coordinate_display.format(at.lat, at.lon) {
                lines.push(lang.format("satellite-card-over", &[("place", place.into())]));
            }
            let shadow =
                globecraft_core::math::in_earths_shadow(at.lat, at.lon, at.altitude_km, now);
            lines.push(
                lang.text(if shadow {
                    "satellite-card-in-shadow"
                } else {
                    "satellite-card-sunlit"
                })
                .to_owned(),
            );
            lines.push(
                lang.format(
                    "satellite-card-footprint",
                    &[(
                        "radius",
                        units
                            .distance(globecraft_core::math::footprint_radius_km(at.altitude_km))
                            .into(),
                    )],
                ),
            );
        }
        // The craft docked to it (or flying with it), drawn as this one.
        if let Some(here) = position {
            let together: Vec<&str> = self
                .live
                .satellites
                .snapshot()
                .iter()
                .filter(|other| other.norad != satellite.norad)
                .filter(|other| {
                    other.position(now).is_some_and(|there| {
                        here.distance_km(&there) < globecraft_data::satellites::TOGETHER_KM
                    })
                })
                .map(|other| other.name.as_str())
                .collect();
            if !together.is_empty() {
                lines.push(crate::app::live_layers::together_with(lang, &together));
            }
        }
        if let Some(minutes) = satellite.orbit.period_minutes() {
            lines.push(lang.format(
                "satellite-card-orbit",
                &[
                    ("period", format!("{minutes:.1}").into()),
                    (
                        "inclination",
                        format!("{:.1}", satellite.orbit.inclination_deg).into(),
                    ),
                ],
            ));
        }
        let passes = self.pass_lines(now);
        let Some(satellite) = self.selected_satellite() else {
            return;
        };
        let age_days = (now - satellite.orbit.epoch_unix_secs) / SECONDS_PER_DAY;
        let source = lang.format(
            "satellite-card-source",
            &[
                (
                    "model",
                    if satellite.sgp4.is_some() {
                        "sgp4"
                    } else {
                        "simple"
                    }
                    .into(),
                ),
                ("days", format!("{age_days:.1}").into()),
            ],
        );
        let name = satellite.name.clone();
        super::selected_flight::details_heading(ui, &name, None);
        super::ui::widgets::small(ui, self, "camera.follow", serde_json::Value::Null);
        for line in &lines {
            ui.label(line);
        }
        ui.add_space(4.0);
        for line in &passes {
            ui.label(line);
        }
        ui.add_space(4.0);
        ui.small(source);
    }
}

impl App {
    /// The selected satellite's next passes over the view's centre (F3), as card lines:
    /// predicted again when the centre moves or time runs on.
    fn pass_lines(&mut self, now: f64) -> Vec<String> {
        let Some(satellite) = self.selected_satellite() else {
            return Vec::new();
        };
        let (lat, lon) = (self.cam.lat, self.cam.lon);
        let wanted = PassesFor {
            norad: satellite.norad.clone(),
            place: (
                (lat / PASS_PLACE_DEG).round() as i64,
                (lon / PASS_PLACE_DEG).round() as i64,
            ),
            slot: (now / PASS_REFRESH_SECS).floor() as i64,
        };
        let stale = self.picked.satellite.passes.as_ref().map(|(made, _)| made) != Some(&wanted);
        // From the slot's start, so the list holds still within it; two more than
        // shown, so it still has enough at the slot's end.
        let predicted = stale.then(|| {
            let from = wanted.slot as f64 * PASS_REFRESH_SECS;
            satellite.passes(lat, lon, from, PASSES_SHOWN + 2)
        });
        if let Some(passes) = predicted {
            self.picked.satellite.passes = Some((wanted, passes));
        }
        let Some(satellite) = self.selected_satellite() else {
            return Vec::new();
        };
        let lang = self.lang;
        let zone = self.time_zone_secs(now);
        let passes = self
            .picked
            .satellite
            .passes
            .as_ref()
            .map(|(_, passes)| passes.as_slice())
            .unwrap_or_default();
        let coming: Vec<&Pass> = passes
            .iter()
            .filter(|pass| pass.set_unix > now)
            .take(PASSES_SHOWN)
            .collect();
        let mut lines = vec![lang.text("satellite-card-passes").to_owned()];
        if coming.is_empty() {
            let height = satellite.elevation_deg(lat, lon, now).unwrap_or(-90.0);
            lines.push(if height > 0.0 {
                lang.format(
                    "satellite-card-always-up",
                    &[("height", format!("{height:.0}").into())],
                )
            } else {
                lang.text("satellite-card-no-passes").to_owned()
            });
        }
        for pass in coming {
            let rise = super::time::format_zoned(pass.rise_unix, zone);
            let set = super::time::format_zoned(pass.set_unix, zone);
            lines.push(lang.format(
                if pass.visible {
                    "satellite-card-pass-visible"
                } else {
                    "satellite-card-pass"
                },
                &[
                    ("rise", rise.into()),
                    ("set", set.get(11..16).unwrap_or_default().to_owned().into()),
                    ("height", format!("{:.0}", pass.peak_deg).into()),
                ],
            ));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbits_break_where_they_go_behind_the_earth() {
        let at = |x: f32| Some(Pos2::new(x, 0.0));
        let cut = runs(
            [
                at(0.0),
                at(1.0),
                None,
                None,
                at(2.0),
                at(3.0),
                at(4.0),
                None,
                at(5.0),
            ]
            .into_iter(),
        );
        assert_eq!(cut.len(), 2, "{cut:?}");
        assert_eq!(cut[1].len(), 3);
    }

    #[test]
    fn the_orbit_is_drawn_in_space_not_on_the_turning_earth() {
        let over = SatellitePosition {
            lat: 10.0,
            lon: 170.0,
            altitude_km: 20_000.0,
        };
        // Half a sidereal day later the Earth has turned half a round under it.
        let later = in_space(1000.0 + 43_082.045_25, 1000.0, &over);
        assert!((later.lon - -10.0).abs() < 1e-6, "{later:?}");
        assert_eq!(in_space(1000.0, 1000.0, &over).lon, 170.0);
        let earlier = in_space(0.0, 3_600.0, &over);
        assert!((earlier.lon - (170.0 - 15.041)).abs() < 0.01, "{earlier:?}");
    }

    #[test]
    fn a_click_picks_the_nearest_satellite_within_reach() {
        let mut selection = SatelliteSelection::default();
        selection.set_drawn([
            (Pos2::new(100.0, 100.0), "25544".to_owned()),
            (Pos2::new(108.0, 100.0), "48274".to_owned()),
        ]);
        assert_eq!(selection.at(Pos2::new(106.0, 101.0), 1.0), Some("48274"));
        assert_eq!(selection.at(Pos2::new(160.0, 100.0), 1.0), None);
    }
}
