//! Follow mode (E9): the camera rides with the selected plane, ship or satellite,
//! from behind it or (a plane or ship) from its cockpit or bridge, turning with it. Zooming and tilting keep
//! following; a drag, Escape or the craft going away leaves.
use super::App;
use eframe::egui;
use globecraft_core::commands::params::Follow;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// Frames a second while following (the craft moves between position reports).
const FOLLOW_FRAME: Duration = Duration::from_millis(33);
/// The view's lean behind a craft when following begins (degrees).
const BEHIND_TILT_DEG: f64 = 60.0;
/// Following begins this many times the craft's height away, at least
/// [`MIN_BEHIND_RANGE_KM`].
const BEHIND_RANGE_PER_HEIGHT: f64 = 3.0;
const MIN_BEHIND_RANGE_KM: f64 = 15.0;
/// From the cockpit the view leans this far toward the horizon (degrees).
const COCKPIT_TILT_DEG: f64 = 80.0;
/// A plane without a reported altitude is taken to fly this high (km).
const UNKNOWN_FLIGHT_ALTITUDE_KM: f64 = 10.0;
/// A ship's bridge stands this high over the sea (km).
const SHIP_BRIDGE_KM: f64 = 0.03;
/// A satellite's heading is taken over this time (seconds).
const HEADING_SPAN_SECS: f64 = 1.0;

#[derive(Clone, Copy, PartialEq)]
enum Craft {
    Flight,
    Satellite,
    Vessel,
}

/// The craft followed, how, and when the camera was last put behind it.
pub(super) struct Following {
    craft: Craft,
    cockpit: bool,
    moved: Instant,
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
    /// Where the craft is now: ground point, height (km) and heading (degrees).
    fn craft_now(&self, craft: Craft) -> Option<((f64, f64), f64, f64)> {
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
                Some((at, height, heading))
            }
            Craft::Vessel => {
                let ship = self.selected_vessel_now()?;
                let at =
                    super::selected_vessel::sailed_on(&ship, globecraft_core::math::now_unix());
                Some((at, SHIP_BRIDGE_KM, ship.course))
            }
            Craft::Satellite => {
                let satellite = self.selected_satellite()?;
                let now = self.scene_unix();
                let here = satellite.position(now)?;
                let next = satellite.position(now + HEADING_SPAN_SECS)?;
                let heading = bearing_deg((here.lat, here.lon), (next.lat, next.lon));
                Some(((here.lat, here.lon), here.altitude_km, heading))
            }
        }
    }

    /// Puts the camera with the followed craft, or stops following.
    pub(super) fn update_follow(&mut self, ctx: &egui::Context) {
        let Some(following) = &self.motion.follow else {
            return;
        };
        let (craft, cockpit, moved) = (following.craft, following.cockpit, following.moved);
        let (escape, dragging) = ctx.input(|input| {
            (
                input.key_pressed(egui::Key::Escape),
                input.pointer.primary_down() || input.pointer.secondary_down(),
            )
        });
        let touched = self.frame.last_input > moved;
        let Some(((lat, lon), height, heading)) = self.craft_now(craft) else {
            self.motion.follow = None;
            return;
        };
        if escape || (touched && dragging) {
            self.motion.follow = None;
            return;
        }
        let mut cam = self.cam;
        if cockpit {
            // The camera at the craft's height over its ground point, looking ahead.
            let tilt = COCKPIT_TILT_DEG.to_radians();
            cam.alt = height.max(MIN_COCKPIT_HEIGHT_KM) / tilt.cos();
            let ahead = globecraft_core::math::destination(lat, lon, heading, cam.alt * tilt.sin());
            (cam.lat, cam.lon, cam.tilt) = (ahead.0, ahead.1, COCKPIT_TILT_DEG);
        } else {
            // Behind it, the user's zoom and lean kept: the view looks at the ground
            // ahead of the craft where the line through the craft meets it, so the
            // craft stands at the middle, the camera always above and behind it.
            cam.tilt = cam.tilt.min(cam.max_tilt());
            let tilt = cam.tilt.to_radians();
            cam.alt = cam.alt.max(height / tilt.cos() * MIN_RANGE_OVER_CRAFT);
            let ahead = globecraft_core::math::destination(lat, lon, heading, height * tilt.tan());
            (cam.lat, cam.lon) = ahead;
        }
        cam.heading = heading;
        cam.look_up = 0.0;
        self.cam = cam;
        self.motion.fly = None;
        self.touch();
        if let Some(following) = &mut self.motion.follow {
            following.moved = Instant::now();
        }
        ctx.request_repaint_after(FOLLOW_FRAME);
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
        let Some((_, height, _)) = self.craft_now(craft) else {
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

    #[test]
    fn the_bearing_points_the_way_of_travel() {
        assert!((bearing_deg((0.0, 0.0), (1.0, 0.0)) - 0.0).abs() < 1e-9);
        assert!((bearing_deg((0.0, 0.0), (0.0, 1.0)) - 90.0).abs() < 1e-9);
        assert!((bearing_deg((0.0, 1.0), (0.0, 0.0)) - 270.0).abs() < 1e-9);
        // Over the antimeridian, still east.
        assert!((bearing_deg((0.0, 179.9), (0.0, -179.9)) - 90.0).abs() < 1e-6);
    }
}
