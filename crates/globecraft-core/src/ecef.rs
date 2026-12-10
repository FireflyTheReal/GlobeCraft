//! Earth-centred, Earth-fixed coordinates on the WGS 84 ellipsoid (metres), as 3D Tiles
//! and GPS give them: to and from latitude, longitude and height over the ellipsoid.
use glam::DVec3;

/// WGS 84's semi-major axis (metres) and flattening.
pub const WGS84_A_M: f64 = 6_378_137.0;
pub const WGS84_F: f64 = 1.0 / 298.257_223_563;
/// The square of the first eccentricity.
const E2: f64 = WGS84_F * (2.0 - WGS84_F);

/// The point at `lat`, `lon` (degrees) and `height_m` over the ellipsoid.
pub fn from_geodetic(lat: f64, lon: f64, height_m: f64) -> DVec3 {
    let (sin_lat, cos_lat) = lat.to_radians().sin_cos();
    let (sin_lon, cos_lon) = lon.to_radians().sin_cos();
    let n = WGS84_A_M / (1.0 - E2 * sin_lat * sin_lat).sqrt();
    DVec3::new(
        (n + height_m) * cos_lat * cos_lon,
        (n + height_m) * cos_lat * sin_lon,
        (n * (1.0 - E2) + height_m) * sin_lat,
    )
}

/// Latitude, longitude (degrees) and height over the ellipsoid (metres) of `point`.
/// Bowring's formula, then one correction: well under a millimetre for points within
/// a few hundred kilometres of the surface.
pub fn to_geodetic(point: DVec3) -> (f64, f64, f64) {
    let b = WGS84_A_M * (1.0 - WGS84_F);
    let ep2 = (WGS84_A_M * WGS84_A_M - b * b) / (b * b);
    let p = point.x.hypot(point.y);
    let lon = point.y.atan2(point.x);
    if p < 1e-9 {
        let lat = if point.z >= 0.0 { 90.0 } else { -90.0 };
        return (lat, lon.to_degrees(), point.z.abs() - b);
    }
    let theta = (point.z * WGS84_A_M).atan2(p * b);
    let (sin_t, cos_t) = theta.sin_cos();
    let mut lat = (point.z + ep2 * b * sin_t.powi(3)).atan2(p - E2 * WGS84_A_M * cos_t.powi(3));
    let height = |lat: f64| {
        let (sin_lat, cos_lat) = lat.sin_cos();
        let n = WGS84_A_M / (1.0 - E2 * sin_lat * sin_lat).sqrt();
        (
            n,
            p * cos_lat + point.z * sin_lat - WGS84_A_M * WGS84_A_M / n,
        )
    };
    let (n, h) = height(lat);
    lat = point.z.atan2(p * (1.0 - E2 * n / (n + h)));
    let (_, h) = height(lat);
    (lat.to_degrees(), lon.to_degrees(), h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_go_there_and_back() {
        for (lat, lon, h) in [
            (52.37, 4.89, 43.0),
            (-33.9, 151.2, 2_000.0),
            (89.99, -45.0, -30.0),
            (0.0, 180.0, 8_000.0),
        ] {
            let (back_lat, back_lon, back_h) = to_geodetic(from_geodetic(lat, lon, h));
            assert!((back_lat - lat).abs() < 1e-9, "{lat} {back_lat}");
            assert!((back_lon - lon).abs() < 1e-9 || (back_lon + lon).abs() < 1e-9);
            assert!((back_h - h).abs() < 1e-4, "{h} {back_h}");
        }
        // The equator at the prime meridian is the semi-major axis out on x.
        assert_eq!(
            from_geodetic(0.0, 0.0, 0.0),
            DVec3::new(WGS84_A_M, 0.0, 0.0)
        );
    }
}
