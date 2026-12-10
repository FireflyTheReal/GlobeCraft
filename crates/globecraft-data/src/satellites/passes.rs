//! Passes over a place (F3): when a satellite rises above the horizon there, how high it
//! climbs and when it sets, and whether it can be seen with the eye (it is in sunlight
//! while the sky there is dark). Predicted from the elements already loaded.
use super::Satellite;
use globecraft_core::math::{elevation_deg, in_earths_shadow, sun_elevation_deg};

/// How far ahead passes are looked for.
const PASS_SPAN_SECS: f64 = 24.0 * 3600.0;
/// The step the horizon is watched with: shorter than any low orbit's pass (~4 min at
/// the shortest that counts).
const STEP_SECS: f64 = 30.0;
/// How far back the rise of a pass already under way is looked for.
const MAX_PASS_SECS: f64 = 3.0 * 3600.0;
/// Rise, set and the highest point are found to within this.
const PRECISION_SECS: f64 = 1.0;
/// The sky is dark enough to see a satellite when the sun is this far below the
/// horizon (civil twilight's end).
const DARK_SKY_SUN_DEG: f64 = -6.0;
/// Below this a satellite is lost in the haze of the horizon.
const VISIBLE_MIN_DEG: f64 = 10.0;

/// One pass over a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pass {
    pub rise_unix: f64,
    pub peak_unix: f64,
    /// Its highest point above the horizon, degrees.
    pub peak_deg: f64,
    pub set_unix: f64,
    /// Seen with the eye at some moment: sunlit, at least 10° up, the sky dark.
    pub visible: bool,
}

impl Satellite {
    /// How high above the horizon at `(lat, lon)` it stands at `unix`, degrees (`None`
    /// where its elements give no position).
    pub fn elevation_deg(&self, lat: f64, lon: f64, unix: f64) -> Option<f64> {
        let at = self.position(unix)?;
        Some(elevation_deg(lat, lon, at.lat, at.lon, at.altitude_km))
    }

    /// Its next passes over `(lat, lon)` after `from` (one under way first), at most
    /// `max`, within [`PASS_SPAN_SECS`]. None for a satellite that never sets there
    /// (a geostationary one above the horizon) or never rises.
    pub fn passes(&self, lat: f64, lon: f64, from: f64, max: usize) -> Vec<Pass> {
        let up = |unix: f64| self.elevation_deg(lat, lon, unix).unwrap_or(-90.0);
        let mut passes = Vec::new();
        let mut t = from;
        let mut rise = None;
        if up(from) > 0.0 {
            // Under way: its rise, unless it has been up all along.
            let mut back = from;
            while up(back) > 0.0 {
                back -= STEP_SECS;
                if from - back > MAX_PASS_SECS {
                    return Vec::new();
                }
            }
            rise = Some(edge(&up, back, back + STEP_SECS));
        }
        while passes.len() < max && t < from + PASS_SPAN_SECS {
            let next = t + STEP_SECS;
            match rise {
                None if up(next) > 0.0 => rise = Some(edge(&up, t, next)),
                Some(rise_unix) if up(next) <= 0.0 => {
                    let set_unix = edge(&up, t, next);
                    passes.push(self.pass(lat, lon, rise_unix, set_unix));
                    rise = None;
                }
                Some(rise_unix) if next - rise_unix > MAX_PASS_SECS => return passes,
                _ => {}
            }
            t = next;
        }
        passes
    }

    fn pass(&self, lat: f64, lon: f64, rise_unix: f64, set_unix: f64) -> Pass {
        let up = |unix: f64| self.elevation_deg(lat, lon, unix).unwrap_or(-90.0);
        // The highest point: golden-section search (one hump between rise and set).
        let (mut a, mut b) = (rise_unix, set_unix);
        let ratio = (5f64.sqrt() - 1.0) / 2.0;
        while b - a > PRECISION_SECS {
            let (c, d) = (b - (b - a) * ratio, a + (b - a) * ratio);
            if up(c) > up(d) { b = d } else { a = c }
        }
        let peak_unix = (a + b) / 2.0;
        let seen = |unix: f64| {
            self.position(unix).is_some_and(|at| {
                elevation_deg(lat, lon, at.lat, at.lon, at.altitude_km) >= VISIBLE_MIN_DEG
                    && !in_earths_shadow(at.lat, at.lon, at.altitude_km, unix)
                    && sun_elevation_deg(lat, lon, unix) < DARK_SKY_SUN_DEG
            })
        };
        let samples = ((set_unix - rise_unix) / STEP_SECS).ceil().max(1.0) as usize;
        let visible = seen(peak_unix)
            || (0..=samples)
                .any(|i| seen(rise_unix + (set_unix - rise_unix) * i as f64 / samples as f64));
        Pass {
            rise_unix,
            peak_unix,
            peak_deg: up(peak_unix),
            set_unix,
            visible,
        }
    }
}

/// The moment within `[below, above]` (or `[above, below]`) where `up` crosses the
/// horizon, to [`PRECISION_SECS`].
fn edge(up: &impl Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    let rising = up(a) <= 0.0;
    while b - a > PRECISION_SECS {
        let middle = (a + b) / 2.0;
        if (up(middle) > 0.0) == rising {
            b = middle;
        } else {
            a = middle;
        }
    }
    (a + b) / 2.0
}

#[cfg(test)]
mod tests {
    use super::super::decode::parse_omm;

    /// The ISS's elements of 2026-11-08 (CelesTrak OMM).
    const ISS: &str = r#"[{"OBJECT_NAME":"ISS (ZARYA)","OBJECT_ID":"1998-067A","EPOCH":"2026-11-08T12:00:00.000000","MEAN_MOTION":15.49,"ECCENTRICITY":0.0004,"INCLINATION":51.63,"RA_OF_ASC_NODE":120.0,"ARG_OF_PERICENTER":80.0,"MEAN_ANOMALY":280.0,"EPHEMERIS_TYPE":0,"CLASSIFICATION_TYPE":"U","NORAD_CAT_ID":25544,"ELEMENT_SET_NO":999,"REV_AT_EPOCH":50000,"BSTAR":0.0002,"MEAN_MOTION_DOT":0.0001,"MEAN_MOTION_DDOT":0}]"#;

    #[test]
    fn the_iss_passes_over_berlin_a_few_times_a_day() {
        let json: serde_json::Value = serde_json::from_str(ISS).unwrap();
        let epoch = 1_794_139_200.0; // 2026-11-08 12:00 UTC
        let iss = parse_omm(&json, epoch, super::super::SatelliteGroup::Station)
            .into_iter()
            .next()
            .expect("the ISS");
        assert!(iss.sgp4.is_some());
        let from = iss.orbit.epoch_unix_secs;
        let passes = iss.passes(52.52, 13.40, from, 20);
        // Berlin lies under the ISS's 51.6° orbit's edge: a handful of passes a day.
        assert!((3..=10).contains(&passes.len()), "{passes:?}");
        for pass in &passes {
            assert!(pass.rise_unix < pass.peak_unix && pass.peak_unix < pass.set_unix);
            assert!(pass.peak_deg > 0.0 && pass.peak_deg <= 90.0);
            // Under 15 minutes each, and on the horizon at both ends.
            assert!(pass.set_unix - pass.rise_unix < 15.0 * 60.0);
            for edge in [pass.rise_unix, pass.set_unix] {
                let height = iss.elevation_deg(52.52, 13.40, edge).unwrap();
                assert!(height.abs() < 0.2, "{height}");
            }
        }
        // Far south of the orbit it never rises.
        assert!(iss.passes(-75.0, 0.0, from, 5).is_empty());
    }
}
