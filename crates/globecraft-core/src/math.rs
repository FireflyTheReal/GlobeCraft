use crate::EARTH_RADIUS_KM;
use crate::METERS_PER_KM;
use glam::DVec3;
use std::time::{SystemTime, UNIX_EPOCH};
const ANTIPODAL_CROSS_EPSILON: f64 = 16.0 * f64::EPSILON;
const SECONDS_PER_DAY: f64 = 86400.0;
const UNIX_EPOCH_TO_J2000_DAYS: f64 = 10957.5;
// Coefficients of the approximate solar-position model, in degrees and days.
const MEAN_LONGITUDE_AT_J2000_DEG: f64 = 280.460;
const MEAN_LONGITUDE_RATE_DEG_PER_DAY: f64 = 0.9856474;
const MEAN_ANOMALY_AT_J2000_DEG: f64 = 357.528;
const MEAN_ANOMALY_RATE_DEG_PER_DAY: f64 = 0.9856003;
const LONGITUDE_FIRST_HARMONIC_DEG: f64 = 1.915;
const LONGITUDE_SECOND_HARMONIC_DEG: f64 = 0.020;
const OBLIQUITY_AT_J2000_DEG: f64 = 23.439;
const OBLIQUITY_RATE_DEG_PER_DAY: f64 = 0.0000004;
const SIDEREAL_ANGLE_AT_J2000_DEG: f64 = 280.46061837;
const SIDEREAL_RATE_DEG_PER_DAY: f64 = 360.98564736629;

// ───────────────────────────── Math ─────────────────────────────

pub fn ll_to_v3(lat: f64, lon: f64) -> DVec3 {
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    DVec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin())
}
pub fn v3_to_ll(p: DVec3) -> (f64, f64) {
    (
        p.z.clamp(-1.0, 1.0).asin().to_degrees(),
        p.y.atan2(p.x).to_degrees(),
    )
}
pub fn wrap_lon(l: f64) -> f64 {
    (l + 180.0).rem_euclid(360.0) - 180.0
}
pub fn haversine_km(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (la1, la2) = (a.0.to_radians(), b.0.to_radians());
    let dlat = la2 - la1;
    let dlon = (b.1 - a.1).to_radians();
    let h = (dlat / 2.0).sin().powi(2) + la1.cos() * la2.cos() * (dlon / 2.0).sin().powi(2);
    // Haversine preserves short baselines, but asin(sqrt(h)) loses the
    // complement of the angle as h approaches one. Use vector atan2 there.
    if h > 0.5 {
        let (pa, pb) = (ll_to_v3(a.0, a.1), ll_to_v3(b.0, b.1));
        return EARTH_RADIUS_KM * pa.cross(pb).length().atan2(pa.dot(pb));
    }
    2.0 * EARTH_RADIUS_KM * h.sqrt().min(1.0).asin()
}
pub fn great_circle(a: (f64, f64), b: (f64, f64), n: usize) -> Vec<DVec3> {
    let (pa, pb) = (ll_to_v3(a.0, a.1), ll_to_v3(b.0, b.1));
    if n == 0 {
        return vec![pa];
    }
    let cross = pa.cross(pb);
    let sine = cross.length();
    let cosine = pa.dot(pb);
    let angle = sine.atan2(cosine);
    // Exact antipodes have no unique shortest arc. Choose a deterministic plane;
    // otherwise the cross product defines the arc, including tiny baselines.
    let tangent = if sine <= ANTIPODAL_CROSS_EPSILON && cosine < 0.0 {
        pa.any_orthonormal_vector()
    } else if sine > 0.0 {
        (cross / sine).cross(pa)
    } else {
        return vec![pa; n + 1];
    };
    (0..=n)
        .map(|i| {
            if i == 0 {
                pa
            } else if i == n {
                pb
            } else {
                let (sine, cosine) = (angle * i as f64 / n as f64).sin_cos();
                pa * cosine + tangent * sine
            }
        })
        .collect()
}
/// Below this a distance rounds to fewer than 1,000 m and shows in metres; from it, in
/// kilometres (999.6 m reads 1.00 km, not 1000 m).
const METRES_DISPLAY_LIMIT_KM: f64 = 0.9995;
pub fn fmt_dist(km: f64) -> String {
    if km < METRES_DISPLAY_LIMIT_KM {
        format!("{:.0} m", km * METERS_PER_KM)
    } else {
        format!("{:.2} km", km)
    }
}
pub fn fmt_alt(km: f64) -> String {
    if km < METRES_DISPLAY_LIMIT_KM {
        format!("{:.0} m", km * METERS_PER_KM)
    } else {
        format!("{:.0} km", km)
    }
}

/// Approximate subsolar point (lat, lon) for the given Unix time.
pub fn subsolar(unix: f64) -> (f64, f64) {
    let n = unix / SECONDS_PER_DAY - UNIX_EPOCH_TO_J2000_DAYS; // Days since J2000
    let l = (MEAN_LONGITUDE_AT_J2000_DEG + MEAN_LONGITUDE_RATE_DEG_PER_DAY * n).rem_euclid(360.0);
    let g = (MEAN_ANOMALY_AT_J2000_DEG + MEAN_ANOMALY_RATE_DEG_PER_DAY * n)
        .rem_euclid(360.0)
        .to_radians();
    let lam = (l
        + LONGITUDE_FIRST_HARMONIC_DEG * g.sin()
        + LONGITUDE_SECOND_HARMONIC_DEG * (2.0 * g).sin())
    .to_radians();
    let eps = (OBLIQUITY_AT_J2000_DEG - OBLIQUITY_RATE_DEG_PER_DAY * n).to_radians();
    let dec = (eps.sin() * lam.sin()).asin();
    let ra = (eps.cos() * lam.sin()).atan2(lam.cos()).to_degrees();
    let gmst = (SIDEREAL_ANGLE_AT_J2000_DEG + SIDEREAL_RATE_DEG_PER_DAY * n).rem_euclid(360.0);
    (dec.to_degrees(), wrap_lon(ra - gmst))
}

/// Whether a point `altitude_km` over `(lat, lon)` lies in the Earth's shadow at `unix`:
/// on the night side and within the cylinder the Earth casts away from the sun (a
/// sphere; the penumbra, a few seconds of a low orbit, is ignored).
pub fn in_earths_shadow(lat: f64, lon: f64, altitude_km: f64, unix: f64) -> bool {
    let (sun_lat, sun_lon) = subsolar(unix);
    let sun = ll_to_v3(sun_lat, sun_lon);
    let point = ll_to_v3(lat, lon) * (1.0 + altitude_km / crate::EARTH_RADIUS_KM);
    let along = point.dot(sun);
    along < 0.0 && (point - sun * along).length() < 1.0
}

/// How high above the horizon (degrees) a point `altitude_km` over `(lat, lon)` stands
/// for someone on the ground at `(from_lat, from_lon)` (a sphere).
pub fn elevation_deg(from_lat: f64, from_lon: f64, lat: f64, lon: f64, altitude_km: f64) -> f64 {
    let up = ll_to_v3(from_lat, from_lon);
    let point = ll_to_v3(lat, lon) * (1.0 + altitude_km / EARTH_RADIUS_KM);
    above_horizon_deg(up, point - up)
}

/// The angle (degrees) of direction `to` above the plane square to `up` (a unit vector).
fn above_horizon_deg(up: DVec3, to: DVec3) -> f64 {
    let along = to.dot(up);
    along.atan2((to - up * along).length()).to_degrees()
}

/// How high the sun stands above the horizon at `(lat, lon)` at `unix`, degrees.
pub fn sun_elevation_deg(lat: f64, lon: f64, unix: f64) -> f64 {
    let (sun_lat, sun_lon) = subsolar(unix);
    above_horizon_deg(ll_to_v3(lat, lon), ll_to_v3(sun_lat, sun_lon))
}

/// The radius (km, along the ground) of the circle a satellite `altitude_km` up sees
/// down to its horizon: where it stands above the horizon.
pub fn footprint_radius_km(altitude_km: f64) -> f64 {
    let r = crate::EARTH_RADIUS_KM;
    r * (r / (r + altitude_km.max(0.0))).acos()
}
pub fn now_unix() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// Destination on the current spherical Earth model, in degrees and kilometers.
#[inline]
pub fn destination(lat_deg: f64, lon_deg: f64, heading_deg: f64, km: f64) -> (f64, f64) {
    let delta = km / EARTH_RADIUS_KM;
    let lat = lat_deg.to_radians();
    let lon = lon_deg.to_radians();
    let heading = heading_deg.to_radians();
    let next_lat = (lat.sin() * delta.cos() + lat.cos() * delta.sin() * heading.cos())
        .clamp(-1.0, 1.0)
        .asin();
    let next_lon = lon
        + (heading.sin() * delta.sin() * lat.cos()).atan2(delta.cos() - lat.sin() * next_lat.sin());
    (
        next_lat.to_degrees(),
        (next_lon.to_degrees() + 180.0).rem_euclid(360.0) - 180.0,
    )
}

/// The colours of a track, from orange (0) through green and blue to violet (1); grey
/// where there is nothing to tell. Red, green, blue (sRGB).
pub fn track_rgb(share: Option<f64>) -> [u8; 3] {
    const SATURATION: f64 = 0.8;
    const VALUE: f64 = 0.95;
    let Some(share) = share else {
        return [150; 3];
    };
    let hue = (30.0 + share.clamp(0.0, 1.0) * 250.0) / 60.0;
    // A channel is full within 60° of its hue and gone past 120°.
    [0.0, 2.0, 4.0].map(|middle: f64| {
        let away = (hue - middle).abs().min(6.0 - (hue - middle).abs());
        let linear = VALUE * (1.0 - SATURATION * (1.0 - (2.0 - away).clamp(0.0, 1.0)));
        let encoded = if linear <= 0.003_130_8 {
            12.92 * linear
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        };
        (encoded * 255.0).round() as u8
    })
}

#[cfg(test)]
mod destination_tests {
    use super::*;
    #[test]
    fn destination_keeps_distance_and_coordinate_bounds_at_poles_and_dateline() {
        for (lat, lon) in [(0.0, 179.9), (89.9, -150.0), (-90.0, 0.0)] {
            for heading in [0.0, 90.0, 180.0, 270.0] {
                let next = destination(lat, lon, heading, 100.0);
                assert!(crate::coordinates::validate_coordinates(next.0, next.1).is_ok());
                assert!((haversine_km((lat, lon), next) - 100.0).abs() < 0.000001);
            }
        }
    }
}

#[cfg(test)]
mod shadow_tests {
    #[test]
    fn heights_above_the_horizon() {
        // Straight overhead, and on the horizon from where its footprint ends.
        assert!((elevation_deg(10.0, 20.0, 10.0, 20.0, 400.0) - 90.0).abs() < 1e-9);
        let edge_deg = (footprint_radius_km(400.0) / EARTH_RADIUS_KM).to_degrees();
        assert!(elevation_deg(0.0, 0.0, 0.0, edge_deg, 400.0).abs() < 1e-6);
        assert!(elevation_deg(0.0, 0.0, 0.0, edge_deg + 1.0, 400.0) < 0.0);
        // The sun at the subsolar point is overhead, and below the horizon opposite.
        let unix = 1_781_870_400.0;
        let (lat, lon) = subsolar(unix);
        assert!((sun_elevation_deg(lat, lon, unix) - 90.0).abs() < 1e-6);
        assert!((sun_elevation_deg(-lat, wrap_lon(lon + 180.0), unix) + 90.0).abs() < 1e-6);
    }

    use super::*;

    #[test]
    fn a_satellite_behind_the_earth_from_the_sun_is_in_its_shadow() {
        let unix = 1_766_000_000.0;
        let (lat, lon) = subsolar(unix);
        // Over the subsolar point: lit; over its antipode, low or high: in the shadow.
        assert!(!in_earths_shadow(lat, lon, 400.0, unix));
        assert!(in_earths_shadow(-lat, lon + 180.0, 400.0, unix));
        assert!(in_earths_shadow(-lat, lon + 180.0, 36_000.0, unix));
        // Over the terminator, high up: beside the shadow, in the sun.
        let (side_lat, side_lon) = destination(lat, lon, 90.0, 90.0 * 111.195);
        assert!(!in_earths_shadow(side_lat, side_lon, 2_000.0, unix));
        // The ISS (408 km) sees the ground about 2,250 km around it.
        let radius = footprint_radius_km(408.0);
        assert!((2_200.0..2_300.0).contains(&radius), "{radius}");
        assert_eq!(footprint_radius_km(0.0), 0.0);
    }
}
