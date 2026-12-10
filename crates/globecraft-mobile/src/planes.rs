//! Live aircraft (the desktop's ADSB.lol and OpenSky feed) as markers: each plane flown
//! on from its last report along its heading at its speed, so it moves between reports.

use globecraft_core::{camera::Cam, math::destination};
use globecraft_data::{
    aircraft::{Aircraft, AircraftClass, AircraftQuery, LiveAircraft},
    runtime::ServiceRuntime,
};
use std::sync::Arc;

/// The feed is asked for half the view's diagonal on the ground (desktop's factor).
const VIEW_HALF_DIAGONAL_FACTOR: f64 = 1.89;
/// The tilt at which the feed looks twice as far.
const TILT_DOUBLE_REACH_DEG: f64 = 45.0;
/// Asked for no more than this round the view's centre (the desktop's limit).
const MAX_RADIUS_KM: f64 = 2_500.0;
/// Above this the feed is not asked: planes would be dots on a whole hemisphere.
const MAX_ALTITUDE_KM: f64 = 6_000.0;
/// A plane is not flown on for longer than this past its report.
const MAX_FLY_ON_SECS: f64 = 60.0;
/// Planes drawn at most (the nearest to the view's centre first).
pub(crate) const MAX_SHOWN: usize = 600;
const KNOT_KM_PER_SEC: f64 = 1.852 / 3600.0;

/// Where a plane is now, by its index in the feed's snapshot.
pub(crate) struct PlaneAt {
    pub(crate) lat: f64,
    pub(crate) lon: f64,
    pub(crate) index: usize,
}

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

    /// The planes, and where each is now (flown on from its report) by its index,
    /// nearest to (`lat`, `lon`) first, at most `MAX_SHOWN`.
    pub(crate) fn now(&self, unix: f64, lat: f64, lon: f64) -> (Arc<[Aircraft]>, Vec<PlaneAt>) {
        let snapshot = self.live.snapshot();
        let aircraft = snapshot.aircraft.clone();
        let mut placed: Vec<PlaneAt> = aircraft
            .iter()
            .enumerate()
            .map(|(index, plane)| {
                let (lat, lon) = fly_on(plane, unix);
                PlaneAt { lat, lon, index }
            })
            .collect();
        let far = |p: &PlaneAt| {
            let dlat = p.lat - lat;
            let dlon = (p.lon - lon + 540.0).rem_euclid(360.0) - 180.0;
            dlat * dlat + dlon * dlon * lat.to_radians().cos().powi(2)
        };
        placed.sort_by(|a, b| far(a).total_cmp(&far(b)));
        placed.truncate(MAX_SHOWN);
        (aircraft, placed)
    }

    /// The planes of the latest report.
    pub(crate) fn aircraft(&self) -> Arc<[Aircraft]> {
        self.live.snapshot().aircraft.clone()
    }

    /// Where the plane `hex` is now, flown on from its report.
    pub(crate) fn position(&self, hex: &str, unix: f64) -> Option<(f64, f64)> {
        let snapshot = self.live.snapshot();
        let plane = snapshot.aircraft.iter().find(|plane| &*plane.hex == hex)?;
        Some(fly_on(plane, unix))
    }

    /// The feed's error, if its last answer failed.
    pub(crate) fn error(&self) -> Option<String> {
        self.live.snapshot().error.as_ref().map(|e| e.to_string())
    }
}

/// Where `plane` is at `unix`: its report flown on along its heading.
fn fly_on(plane: &Aircraft, unix: f64) -> (f64, f64) {
    let secs = (unix - plane.observed_unix).clamp(0.0, MAX_FLY_ON_SECS);
    match plane.speed_knots {
        Some(knots) if knots > 0.0 && secs > 0.0 => destination(
            plane.latitude,
            plane.longitude,
            plane.heading_deg,
            knots * KNOT_KM_PER_SEC * secs,
        ),
        _ => (plane.latitude, plane.longitude),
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
    fn planes_fly_on_from_their_reports_for_a_minute_at_most() {
        let p = plane(Some(450.0));
        assert_eq!(fly_on(&p, 1_000.0), (50.0, 8.0));
        let (lat, lon) = fly_on(&p, 1_010.0);
        // 450 kt for 10 s: 2.3 km east.
        assert!(
            (lat - 50.0).abs() < 0.001 && lon > 8.03 && lon < 8.034,
            "{lat} {lon}"
        );
        assert_eq!(fly_on(&p, 2_000.0), fly_on(&p, 1_060.0));
        assert_eq!(fly_on(&plane(None), 1_010.0), (50.0, 8.0));
        assert_eq!(details(&p)["callsign"], "DLH4X");
    }
}
