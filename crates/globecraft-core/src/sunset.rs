//! When the sun next sets on a place of any world, and where to look then.
use crate::math::ll_to_v3;
use glam::DVec3;

/// The sun is taken as setting while it still stands this high: its glow is brightest
/// just before it is gone.
const SETS_AT_DEG: f64 = 0.8;
/// How finely the time is searched: a fifteenth of the shortest day among the worlds
/// (Vesta turns in a little over five hours).
const STEP_SECS: f64 = 1_200.0;
/// Longer than the longest day and the longest polar day and night but those of the
/// outer planets' moons.
const SEARCHED_SECS: f64 = 400.0 * 86_400.0;

/// A sunset to come.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sunset {
    pub unix: f64,
    /// Which way to look for it, clockwise from north.
    pub heading_deg: f64,
}

/// The next sunset at a place after `from`, with where the sun is overhead at a time
/// (latitude, longitude); `None` if it does not set there for a long time.
pub fn next_sunset(
    lat: f64,
    lon: f64,
    from: f64,
    subsolar: impl Fn(f64) -> (f64, f64),
) -> Option<Sunset> {
    let up = ll_to_v3(lat, lon);
    let sun = |unix: f64| {
        let (lat, lon) = subsolar(unix);
        ll_to_v3(lat, lon)
    };
    let low = SETS_AT_DEG.to_radians().sin();
    let is_up = |unix: f64| up.dot(sun(unix)) > low;
    let mut was_up = is_up(from);
    let mut before = from;
    while before < from + SEARCHED_SECS {
        let after = before + STEP_SECS;
        let still_up = is_up(after);
        if was_up && !still_up {
            let (mut day, mut night) = (before, after);
            while night - day > 1.0 {
                let middle = 0.5 * (day + night);
                if is_up(middle) {
                    day = middle;
                } else {
                    night = middle;
                }
            }
            return Some(Sunset {
                unix: day,
                heading_deg: heading(up, sun(day)),
            });
        }
        (was_up, before) = (still_up, after);
    }
    None
}

/// The direction of `to` over the ground at `up`, clockwise from north (0 to 360).
fn heading(up: DVec3, to: DVec3) -> f64 {
    let east = DVec3::Z.cross(up).normalize_or(DVec3::Y);
    let north = up.cross(east);
    to.dot(east)
        .atan2(to.dot(north))
        .to_degrees()
        .rem_euclid(360.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{Body, WorldSky};

    const NOON_UTC: f64 = 1_798_372_800.0; // 2026-12-27 12:00

    #[test]
    fn the_sun_sets_in_the_west_in_the_evening() {
        // Jena, 27 December 2026: about 15:10 UTC, in the south-west.
        let sunset = next_sunset(50.93, 11.59, NOON_UTC, crate::math::subsolar).unwrap();
        let hours = (sunset.unix - NOON_UTC) / 3_600.0;
        assert!((2.6..3.4).contains(&hours), "{hours}");
        assert!((215.0..235.0).contains(&sunset.heading_deg), "{sunset:?}");
    }

    #[test]
    fn it_sets_on_mars_within_a_day_there_and_on_every_world() {
        for body in Body::WORLDS {
            let Some(_) = WorldSky::over(body, NOON_UTC) else {
                continue;
            };
            let sunset = next_sunset(4.0, 137.0, NOON_UTC, |unix| {
                WorldSky::over(body, unix).unwrap().subsolar()
            })
            .unwrap_or_else(|| panic!("{}", body.code()));
            let sky = WorldSky::over(body, sunset.unix).unwrap();
            let height = ll_to_v3(4.0, 137.0).dot(sky.sun).asin().to_degrees();
            assert!(
                (height - SETS_AT_DEG).abs() < 0.1,
                "{} {height}",
                body.code()
            );
            if body == Body::Mars {
                assert!(sunset.unix - NOON_UTC < 25.0 * 3_600.0);
                assert!((230.0..310.0).contains(&sunset.heading_deg), "{sunset:?}");
            }
        }
    }

    #[test]
    fn there_is_none_where_the_sun_stays() {
        assert_eq!(next_sunset(0.0, 0.0, 0.0, |_| (0.0, 0.0)), None);
        assert_eq!(next_sunset(0.0, 180.0, 0.0, |_| (0.0, 0.0)), None);
    }
}
