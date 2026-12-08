//! Follow mode (E9): the camera rides with the selected plane, ship or satellite,
//! from behind it or (a plane or ship) from its cockpit or bridge, turning with it. Zooming and tilting keep
//! following; a drag, Escape or the craft going away leaves.
use super::App;
use eframe::egui;
use globecraft_core::commands::params::Follow;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// The time between frames while following (the craft moves between position
/// reports): as long as the ground takes to slide about a pixel under the craft, from
/// 30 a second for a low plane to 2 a second for a ship.
const MIN_FOLLOW_FRAME: Duration = Duration::from_millis(33);
const MAX_FOLLOW_FRAME: Duration = Duration::from_millis(500);
/// About a pixel's angle (radians) on a screen a thousand pixels high.
const PIXEL_ANGLE_RAD: f64 = 0.0008;
/// The view's lean behind a craft when following begins (degrees).
const BEHIND_TILT_DEG: f64 = 60.0;
/// Following begins this many times the craft's height away, at least
/// [`MIN_BEHIND_RANGE_KM`].
const BEHIND_RANGE_PER_HEIGHT: f64 = 3.0;
const MIN_BEHIND_RANGE_KM: f64 = 15.0;
/// From the cockpit the camera stands this far from the ground point it turns about
/// (its tilt, degrees), its view raised about the eye to look level, straight ahead.
const COCKPIT_TILT_DEG: f64 = 80.0;
/// A plane without a reported altitude is taken to fly this high (km).
const UNKNOWN_FLIGHT_ALTITUDE_KM: f64 = 10.0;
/// A ship's bridge stands this high over the sea (km).
const SHIP_BRIDGE_KM: f64 = 0.03;
/// A satellite's heading is taken over this time (seconds).
const HEADING_SPAN_SECS: f64 = 1.0;
/// A new position report moves the followed craft from where it was shown to where
/// the report puts it over the time between reports (Julien 2026-12-03: no choppy
/// jumps): the gap shrinks to 1/e every this share of that time (5 % left at the next).
const GLIDE_SHARE_OF_INTERVAL: f64 = 1.0 / 3.0;
/// The time between reports a glide takes, at least and at most (seconds), and before
/// two reports were seen.
const MIN_REPORT_INTERVAL_SECS: f64 = 1.0;
const MAX_REPORT_INTERVAL_SECS: f64 = 30.0;
const FIRST_REPORT_INTERVAL_SECS: f64 = 5.0;
/// A report farther than this from where the craft was shown is a jump to make at once
/// (km): a new track, not a correction.
const MAX_GLIDE_KM: f64 = 50.0;

#[derive(Clone, Copy, PartialEq)]
enum Craft {
    Flight,
    Satellite,
    Vessel,
}

/// Where a followed craft is now: its ground point, height (km), heading (degrees) and
/// the time of the position report that is from (none for a satellite, whose orbit
/// moves it smoothly).
struct CraftNow {
    at: (f64, f64),
    height_km: f64,
    heading: f64,
    report_unix: Option<f64>,
}

/// The craft followed, how, and when the camera was last put behind it.
pub(super) struct Following {
    craft: Craft,
    cockpit: bool,
    moved: Instant,
    /// Where the craft was shown at the last frame, and when: how fast the ground
    /// slides.
    last: Option<((f64, f64), Instant)>,
    /// The heading shown at the last frame.
    last_heading: f64,
    /// The gliding toward the latest position report.
    glide: Option<Glide>,
}

/// Where the craft was shown against where its latest report puts it, when that report
/// came, and how long reports take to come.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Glide {
    /// Shown minus reported at the report's arrival: latitude, longitude (degrees) and
    /// heading (degrees, −180 to 180).
    offset: [f64; 3],
    report_unix: f64,
    interval_secs: f64,
    arrived: Instant,
}

impl Glide {
    /// The glide after this frame's report `report_unix` with the craft reported at
    /// `reported` and shown at `shown` last frame (both position and heading).
    fn next(
        previous: Option<Glide>,
        report_unix: f64,
        reported: ((f64, f64), f64),
        shown: Option<((f64, f64), f64)>,
        now: Instant,
    ) -> Glide {
        match previous {
            Some(glide) if glide.report_unix == report_unix => glide,
            _ => {
                let interval_secs = previous.map_or(FIRST_REPORT_INTERVAL_SECS, |glide| {
                    (report_unix - glide.report_unix)
                        .clamp(MIN_REPORT_INTERVAL_SECS, MAX_REPORT_INTERVAL_SECS)
                });
                let offset = match shown {
                    Some(((lat, lon), heading))
                        if globecraft_core::math::haversine_km((lat, lon), reported.0)
                            <= MAX_GLIDE_KM =>
                    {
                        [
                            lat - reported.0.0,
                            (lon - reported.0.1 + 540.0).rem_euclid(360.0) - 180.0,
                            (heading - reported.1 + 540.0).rem_euclid(360.0) - 180.0,
                        ]
                    }
                    _ => [0.0; 3],
                };
                Glide {
                    offset,
                    report_unix,
                    interval_secs,
                    arrived: now,
                }
            }
        }
    }

    /// Where to show the craft reported at `reported`, at `now`.
    fn shown(&self, reported: ((f64, f64), f64), now: Instant) -> ((f64, f64), f64) {
        let elapsed = now.duration_since(self.arrived).as_secs_f64();
        let left = (-elapsed / (self.interval_secs * GLIDE_SHARE_OF_INTERVAL)).exp();
        let [lat, lon, heading] = self.offset.map(|part| part * left);
        let ((reported_lat, reported_lon), reported_heading) = reported;
        (
            (
                (reported_lat + lat).clamp(-90.0, 90.0),
                (reported_lon + lon + 540.0).rem_euclid(360.0) - 180.0,
            ),
            (reported_heading + heading).rem_euclid(360.0),
        )
    }
}

/// The initial bearing from `a` to `b` (degrees clockwise from north).
fn bearing_deg(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (la1, la2) = (a.0.to_radians(), b.0.to_radians());
    let dlon = (b.1 - a.1).to_radians();
    let y = dlon.sin() * la2.cos();
    let x = la1.cos() * la2.sin() - la1.sin() * la2.cos() * dlon.cos();
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

impl App {
    /// Where the craft is now.
    fn craft_now(&self, craft: Craft) -> Option<CraftNow> {
        match craft {
            Craft::Flight => {
                let aircraft = self.picked.flight.selected()?.position.as_ref()?;
                let unix = self
                    .aircraft_replay_time()
                    .unwrap_or_else(globecraft_core::math::now_unix);
                let (at, heading) = super::selected_flight::flown_on_heading(
                    aircraft,
                    self.active_earth_model(),
                    unix,
                );
                let height = aircraft
                    .altitude_feet
                    .map_or(UNKNOWN_FLIGHT_ALTITUDE_KM, |feet| {
                        feet.max(0.0) * super::selected_flight::KM_PER_FOOT
                    });
                Some(CraftNow {
                    at,
                    height_km: height,
                    heading,
                    report_unix: Some(aircraft.observed_unix),
                })
            }
            Craft::Vessel => {
                let ship = self.selected_vessel_now()?;
                let at =
                    super::selected_vessel::sailed_on(&ship, globecraft_core::math::now_unix());
                Some(CraftNow {
                    at,
                    height_km: SHIP_BRIDGE_KM,
                    heading: ship.course,
                    report_unix: Some(ship.observed_unix),
                })
            }
            Craft::Satellite => {
                let satellite = self.selected_satellite()?;
                let now = self.scene_unix();
                let here = satellite.position(now)?;
                let next = satellite.position(now + HEADING_SPAN_SECS)?;
                let heading = bearing_deg((here.lat, here.lon), (next.lat, next.lon));
                Some(CraftNow {
                    at: (here.lat, here.lon),
                    height_km: here.altitude_km,
                    heading,
                    report_unix: None,
                })
            }
        }
    }

    /// Puts the camera with the followed craft, or stops following.
    pub(super) fn update_follow(&mut self, ctx: &egui::Context) {
        let Some(following) = &self.motion.follow else {
            return;
        };
        let (craft, cockpit, moved, last, last_heading, glide) = (
            following.craft,
            following.cockpit,
            following.moved,
            following.last,
            following.last_heading,
            following.glide,
        );
        let (escape, dragging) = ctx.input(|input| {
            (
                input.key_pressed(egui::Key::Escape),
                input.pointer.primary_down() || input.pointer.secondary_down(),
            )
        });
        let touched = self.frame.last_input > moved;
        let Some(CraftNow {
            at: reported_at,
            height_km: height,
            heading: reported_heading,
            report_unix: report,
        }) = self.craft_now(craft)
        else {
            self.motion.follow = None;
            return;
        };
        if escape || (touched && dragging) {
            self.motion.follow = None;
            return;
        }
        let now = Instant::now();
        let reported = (reported_at, reported_heading);
        let glide = report.map(|report_unix| {
            let shown = last.map(|(at, _)| (at, last_heading));
            Glide::next(glide, report_unix, reported, shown, now)
        });
        let ((lat, lon), heading) = glide.map_or(reported, |glide| glide.shown(reported, now));
        let mut cam = self.cam;
        if cockpit {
            // The camera at the craft's height over its ground point, looking ahead.
            let tilt = COCKPIT_TILT_DEG.to_radians();
            cam.alt = height.max(MIN_COCKPIT_HEIGHT_KM) / tilt.cos();
            let along_km = cam.alt * tilt.sin();
            let ahead = globecraft_core::math::destination(lat, lon, heading, along_km);
            (cam.lat, cam.lon, cam.tilt) = (ahead.0, ahead.1, COCKPIT_TILT_DEG);
            // Raised about the eye to the level: the tilt's lean short of it, and the
            // ground's curve between the eye and the point turned about.
            let curve_deg = (along_km / globecraft_core::EARTH_RADIUS_KM).to_degrees();
            cam.look_up = (90.0 - COCKPIT_TILT_DEG - curve_deg).clamp(0.0, cam.max_look_up());
        } else {
            // Behind it, the user's zoom and lean kept: the view looks at the ground
            // ahead of the craft where the line through the craft meets it, so the
            // craft stands at the middle, the camera always above and behind it.
            cam.tilt = cam.tilt.min(cam.max_tilt());
            let tilt = cam.tilt.to_radians();
            cam.alt = cam.alt.max(height / tilt.cos() * MIN_RANGE_OVER_CRAFT);
            let ahead = globecraft_core::math::destination(lat, lon, heading, height * tilt.tan());
            (cam.lat, cam.lon) = ahead;
            cam.look_up = 0.0;
        }
        cam.heading = heading;
        // The ground slides by the craft's speed over its nearest distance from the eye.
        let speed_km_s = last.map_or(0.0, |(at, when)| {
            globecraft_core::math::haversine_km(at, (lat, lon))
                / now
                    .duration_since(when)
                    .as_secs_f64()
                    .max(MIN_FOLLOW_FRAME.as_secs_f64())
        });
        let nearest_km = if cockpit {
            height.max(MIN_COCKPIT_HEIGHT_KM)
        } else {
            cam.alt
        };
        let wait = Duration::from_secs_f64(
            (nearest_km * PIXEL_ANGLE_RAD / speed_km_s.max(f64::MIN_POSITIVE))
                .min(MAX_FOLLOW_FRAME.as_secs_f64()),
        )
        .max(MIN_FOLLOW_FRAME);
        self.cam = cam;
        self.motion.fly = None;
        self.touch();
        if let Some(following) = &mut self.motion.follow {
            following.moved = now;
            following.last = Some(((lat, lon), now));
            following.last_heading = heading;
            following.glide = glide;
        }
        ctx.request_repaint_after(wait);
    }

    /// `camera.follow`: follows the selected plane (or else satellite), from behind or
    /// from a plane's cockpit; run again without settings, it stops.
    pub(super) fn follow_craft(&mut self, p: Follow) -> Result<Value, String> {
        if self.motion.follow.is_some() && p.target.is_none() && p.view.is_none() {
            self.motion.follow = None;
            return Ok(json!({"following": false}));
        }
        let craft = match p.target.as_deref() {
            Some("flight") => Craft::Flight,
            Some("satellite") => Craft::Satellite,
            Some("vessel") => Craft::Vessel,
            Some(other) => {
                return Err(format!(
                    "target: flight, vessel or satellite, not '{other}'"
                ));
            }
            None if self.picked.flight.selected().is_some() => Craft::Flight,
            None if self.picked.vessel.selected().is_some() => Craft::Vessel,
            None => Craft::Satellite,
        };
        let cockpit = match p.view.as_deref() {
            None | Some("behind") => false,
            Some("cockpit") if craft != Craft::Satellite => true,
            Some("cockpit") => return Err("a satellite is followed from behind".into()),
            Some(other) => return Err(format!("view: behind or cockpit, not '{other}'")),
        };
        let Some(CraftNow {
            height_km: height, ..
        }) = self.craft_now(craft)
        else {
            return Err(match craft {
                Craft::Flight => "select a plane with a position first".into(),
                Craft::Vessel => "select a ship first".into(),
                Craft::Satellite => "select a satellite first".into(),
            });
        };
        if !cockpit {
            self.cam.alt = (height * BEHIND_RANGE_PER_HEIGHT).max(MIN_BEHIND_RANGE_KM);
            self.cam.tilt = BEHIND_TILT_DEG.min(self.cam.max_tilt());
        }
        self.motion.follow = Some(Following {
            craft,
            cockpit,
            moved: Instant::now(),
            last: None,
            last_heading: 0.0,
            glide: None,
        });
        self.update_follow(&self.ctx.clone());
        Ok(json!({"following": true, "cockpit": cockpit}))
    }

    fn selected_vessel_now(&self) -> Option<globecraft_data::vessels::Vessel> {
        let mmsi = self.picked.vessel.selected()?;
        self.live
            .vessels
            .snapshot()
            .iter()
            .find(|ship| ship.mmsi == mmsi)
            .cloned()
    }

    pub(super) fn following(&self) -> bool {
        self.motion.follow.is_some()
    }
}

/// Behind a craft, the camera stays at least this many times farther than the craft
/// along the line of view.
const MIN_RANGE_OVER_CRAFT: f64 = 1.2;
/// A cockpit is put at least this high (km): a plane on the runway still looks ahead.
const MIN_COCKPIT_HEIGHT_KM: f64 = 0.05;

#[cfg(test)]
mod tests {
    use super::*;

    /// A new report glides the craft from where it was shown: at once nothing moves,
    /// a third of the time between reports later a third (1/e) of the gap is left,
    /// and at the next report hardly any; a far jump is made at once.
    #[test]
    fn a_new_report_glides_the_craft_over_the_time_between_reports() {
        let start = Instant::now();
        let first = Glide::next(None, 100.0, ((50.0, 8.0), 90.0), None, start);
        assert_eq!(first.offset, [0.0; 3]);
        // Ten seconds later a report puts it 0.01° north and 10° to the right of where
        // it was shown.
        let later = start + Duration::from_secs(10);
        let shown = Some(((50.0, 8.0), 90.0));
        let glide = Glide::next(Some(first), 110.0, ((49.99, 8.0), 80.0), shown, later);
        assert_eq!(glide.interval_secs, 10.0);
        let at =
            |secs: f64| glide.shown(((49.99, 8.0), 80.0), later + Duration::from_secs_f64(secs));
        let ((lat, _), heading) = at(0.0);
        assert!((lat - 50.0).abs() < 1e-9 && (heading - 90.0).abs() < 1e-9);
        let ((lat, _), _) = at(10.0 / 3.0);
        assert!(
            (lat - (49.99 + 0.01 / std::f64::consts::E)).abs() < 1e-6,
            "{lat}"
        );
        let ((lat, _), heading) = at(10.0);
        assert!((lat - 49.99).abs() < 0.001 && (heading - 80.0).abs() < 1.0);
        // The same report on the next frame keeps the glide.
        assert_eq!(
            Glide::next(Some(glide), 110.0, ((49.99, 8.0), 80.0), shown, later),
            glide
        );
        // Across the antimeridian the heading and longitude take the short way.
        let wrap = Glide::next(
            Some(glide),
            120.0,
            ((0.0, 179.99), 359.0),
            Some(((0.0, -179.99), 1.0)),
            later,
        );
        assert!((wrap.offset[1] - 0.02).abs() < 1e-9 && (wrap.offset[2] - 2.0).abs() < 1e-9);
        // A report 100 km away is a jump.
        let far = Glide::next(Some(glide), 130.0, ((51.0, 8.0), 80.0), shown, later);
        assert_eq!(far.offset, [0.0; 3]);
    }

    #[test]
    fn the_bearing_points_the_way_of_travel() {
        assert!((bearing_deg((0.0, 0.0), (1.0, 0.0)) - 0.0).abs() < 1e-9);
        assert!((bearing_deg((0.0, 0.0), (0.0, 1.0)) - 90.0).abs() < 1e-9);
        assert!((bearing_deg((0.0, 1.0), (0.0, 0.0)) - 270.0).abs() < 1e-9);
        // Over the antimeridian, still east.
        assert!((bearing_deg((0.0, 179.9), (0.0, -179.9)) - 90.0).abs() < 1e-6);
    }
}
