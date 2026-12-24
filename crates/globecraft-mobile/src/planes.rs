//! Live aircraft (the desktop's ADSB.lol and OpenSky feed) as markers: each plane flown
//! on from its last report along its heading at its speed, so it moves between reports.

use globecraft_core::{camera::Cam, earth_model::EarthModel};
use globecraft_data::{
    aircraft::{Aircraft, AircraftClass, AircraftQuery, LiveAircraft},
    runtime::ServiceRuntime,
};
use globecraft_render::aircraft::reckoned;
use std::sync::Arc;

/// The feed is asked for half the view's diagonal on the ground (desktop's factor).
const VIEW_HALF_DIAGONAL_FACTOR: f64 = 1.89;
/// The tilt at which the feed looks twice as far.
const TILT_DOUBLE_REACH_DEG: f64 = 45.0;
/// Asked for no more than this round the view's centre (the desktop's limit).
const MAX_RADIUS_KM: f64 = 2_500.0;
/// Above this the feed is not asked: planes would be dots on a whole hemisphere.
const MAX_ALTITUDE_KM: f64 = 6_000.0;
/// Planes drawn at most (the nearest to the view's centre first).
pub(crate) const MAX_SHOWN: usize = 1_500;

pub(crate) struct Planes {
    live: LiveAircraft,
}

impl Planes {
    pub(crate) fn new(runtime: &ServiceRuntime) -> Self {
        Self {
            // The host refreshes the markers on a timer while planes show: nothing to wake.
            live: LiveAircraft::new(runtime.handle(), || {}),
        }
    }

    /// Asks the feed for the planes round the view while `shown`.
    pub(crate) fn update(&mut self, cam: &Cam, shown: bool) {
        let radius = cam.alt
            * globecraft_core::VERTICAL_FOV_HALF_TAN
            * VIEW_HALF_DIAGONAL_FACTOR
            * (1.0 + cam.tilt.max(0.0) / TILT_DOUBLE_REACH_DEG);
        self.live.update(AircraftQuery {
            enabled: shown && cam.alt < MAX_ALTITUDE_KM,
            latitude: cam.lat,
            longitude: cam.lon,
            altitude_km: cam.alt,
            radius_km: radius.min(MAX_RADIUS_KM),
        });
    }

    /// The planes, and those to draw: the nearest to (`lat`, `lon`), at most
    /// `MAX_SHOWN`, nearest first.
    pub(crate) fn drawn(&self, lat: f64, lon: f64) -> (Arc<[Aircraft]>, Vec<u32>) {
        let aircraft = self.aircraft();
        let far = |index: &u32| {
            let plane = &aircraft[*index as usize];
            let north = plane.latitude - lat;
            let east = (plane.longitude - lon + 540.0).rem_euclid(360.0) - 180.0;
            north * north + east * east * lat.to_radians().cos().powi(2)
        };
        let mut chosen: Vec<u32> = (0..aircraft.len() as u32).collect();
        chosen.sort_by(|a, b| far(a).total_cmp(&far(b)));
        chosen.truncate(MAX_SHOWN);
        (aircraft, chosen)
    }

    /// The planes of the latest report.
    pub(crate) fn aircraft(&self) -> Arc<[Aircraft]> {
        self.live.snapshot().aircraft.clone()
    }

    /// Where the plane `hex` is now, flown on from its report.
    pub(crate) fn position(&self, hex: &str, unix: f64) -> Option<(f64, f64)> {
        let snapshot = self.live.snapshot();
        let plane = snapshot.aircraft.iter().find(|plane| &*plane.hex == hex)?;
        let is = reckoned(EarthModel::default(), plane, unix);
        Some((is.lat, is.lon))
    }

    /// The feed's error, if its last answer failed.
    pub(crate) fn error(&self) -> Option<String> {
        self.live.snapshot().error.as_ref().map(|e| e.to_string())
    }
}

/// A short name for the plane's kind, for the hosts' symbols.
pub(crate) fn kind(class: AircraftClass) -> &'static str {
    match class {
        AircraftClass::Helicopter => "helicopter",
        AircraftClass::Light | AircraftClass::Ultralight | AircraftClass::Glider => "light",
        AircraftClass::Heavy => "heavy",
        AircraftClass::Balloon => "balloon",
        AircraftClass::Drone => "drone",
        AircraftClass::Fast => "fast",
        AircraftClass::Unknown | AircraftClass::Airliner => "airliner",
    }
}

/// What the host shows about a plane: callsign, type, registration, altitude, speed.
pub(crate) fn details(plane: &Aircraft) -> serde_json::Value {
    let details = plane.details.as_deref();
    serde_json::json!({
        "callsign": plane.callsign.trim(),
        "hex": &*plane.hex,
        "type": details.and_then(|d| d.type_code.as_deref()),
        "registration": details.and_then(|d| d.registration.as_deref()),
        "altitude_ft": plane.altitude_feet,
        "speed_kt": plane.speed_knots,
        "heading": plane.heading_deg,
        "vertical_fpm": plane.vertical_rate_fpm,
        "squawk": details.and_then(|d| d.squawk.as_deref()),
        "kind": kind(plane.class),
        "follow": format!("plane:{}", plane.hex),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(knots: Option<f64>) -> Aircraft {
        Aircraft {
            hex: "abc123".into(),
            callsign: "DLH4X ".into(),
            latitude: 50.0,
            longitude: 8.0,
            heading_deg: 90.0,
            speed_knots: knots,
            altitude_feet: Some(36_000.0),
            vertical_rate_fpm: None,
            turn_rate_deg_s: None,
            observed_unix: 1_000.0,
            details: None,
            class: AircraftClass::Airliner,
        }
    }

    #[test]
    fn a_plane_s_details_leave_out_the_blanks_of_its_callsign() {
        assert_eq!(details(&plane(Some(450.0)))["callsign"], "DLH4X");
    }
}
