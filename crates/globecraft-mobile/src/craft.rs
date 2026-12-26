//! Space stations and bright satellites in the night sky: where each stands now, whether
//! it shows, and when it next passes over.
use crate::Globe;
use globecraft_data::satellites::{Pass, Satellite, SatelliteGroup, together};
use globecraft_render::night_sky::{CraftSky, SeenCraft, Watcher};
use serde_json::{Value, json};

/// Those known by a name of their own, by catalogue number: what they are called and how
/// bright they are 1,000 km away with their half lit (magnitudes, as observers give it).
const KNOWN: [(&str, &str, f64); 3] = [
    ("25544", "ISS", -1.8),
    ("48274", "Tiangong", -0.3),
    ("20580", "Hubble", 2.2),
];
/// Any other bright satellite, most of them old rocket stages: a rough mean.
const OTHERS_MAGNITUDE: f64 = 4.0;
/// A craft's trail is this long.
const TRAIL_SECONDS: f64 = 6.0;
/// Passes looked through for one that can be seen, and points along the one shown.
const PASSES: usize = 8;
const PASS_POINTS: usize = 60;
/// What [`Globe::sky_craft`] tells of each.
pub(crate) const CRAFT_FIELDS: usize = 9;

fn known(norad: &str) -> Option<&'static (&'static str, &'static str, f64)> {
    KNOWN.iter().find(|(number, ..)| *number == norad)
}

fn standard_magnitude(sat: &Satellite) -> f64 {
    known(&sat.norad).map_or(OTHERS_MAGNITUDE, |(.., magnitude)| *magnitude)
}

fn name(sat: &Satellite) -> &str {
    known(&sat.norad).map_or(&sat.name, |(_, name, _)| name)
}

/// The eye sees only these groups' satellites.
fn is_bright(sat: &Satellite) -> bool {
    matches!(sat.group, SatelliteGroup::Station | SatelliteGroup::Bright)
}

impl Globe {
    /// Every bright satellite over the watcher's horizon or under it: its catalogue
    /// number, bearing and height, how many magnitudes it is over the faintest seen (far
    /// under it in the Earth's shadow), its magnitude, its distance (km), whether the Sun
    /// lights it (1 or 0), and its bearing and height some seconds before. Loads the
    /// orbits when they are not there yet or old.
    pub fn sky_craft(&mut self, watcher: &Watcher) -> Vec<f32> {
        self.extras.satellites.update(&self.runtime, true, || {});
        let before = Watcher {
            through_ground: false,
            unix: watcher.unix - TRAIL_SECONDS,
            ..*watcher
        };
        let (Ok(sky), Ok(sky_before)) = (CraftSky::over(watcher), CraftSky::over(&before)) else {
            return Vec::new();
        };
        let all = self.extras.satellites.snapshot().iter();
        let at: Vec<_> = all
            .filter(|sat| is_bright(sat))
            .filter_map(|sat| Some((sat, sat.position(watcher.unix)?)))
            .collect();
        // Craft docked to a station are the station.
        let positions: Vec<_> = at.iter().map(|(_, at)| *at).collect();
        let norads: Vec<&str> = at.iter().map(|(sat, _)| sat.norad.as_str()).collect();
        let leaders = together(&positions, &norads);
        let mut told = Vec::with_capacity(at.len() * CRAFT_FIELDS);
        for (index, (sat, at)) in at.iter().enumerate() {
            let Ok(number) = sat.norad.parse::<u32>() else {
                continue;
            };
            let Some(was) = sat.position(before.unix) else {
                continue;
            };
            if leaders[index] != index {
                continue;
            }
            let magnitude = standard_magnitude(sat);
            let seen = sky.craft((at.lat, at.lon, at.altitude_km), magnitude);
            let was = sky_before.craft((was.lat, was.lon, was.altitude_km), magnitude);
            let over = if seen.lit { seen.over_faintest } else { UNLIT };
            told.extend([
                number as f32,
                seen.at.bearing,
                seen.at.up,
                over as f32,
                seen.magnitude as f32,
                seen.distance_km as f32,
                f32::from(u8::from(seen.lit)),
                was.at.bearing,
                was.at.up,
            ]);
        }
        told
    }

    /// The names of the bright satellites loaded: `[number, name, "station" or "satellite"]`.
    pub(crate) fn craft_names(&self) -> Value {
        let all = self.extras.satellites.snapshot().iter();
        let named = all.filter(|sat| is_bright(sat)).map(|sat| {
            let kind = match sat.group {
                SatelliteGroup::Station => "station",
                _ => "satellite",
            };
            json!([sat.norad.parse::<u32>().ok(), name(sat), kind])
        });
        named.collect()
    }

    /// The next pass of a satellite over a place within a day that the eye can see, or if
    /// there is none the next one at all: when and how high, and its way over the sky
    /// (`points`: bearing, height, 1 where it shows). Null without any.
    pub(crate) fn craft_pass(&self, norad: &str, watcher: &Watcher) -> Option<Value> {
        let all = self.extras.satellites.snapshot();
        let sat = all.iter().find(|sat| sat.norad == norad)?;
        let passes = sat.passes(watcher.lat, watcher.lon, watcher.unix, PASSES);
        let pass = passes.iter().find(|pass| pass.visible).or(passes.first());
        let Some(pass) = pass else {
            return Some(json!({ "none": true }));
        };
        Some(told_pass(sat, pass, watcher))
    }
}

/// Far too faint: in the Earth's shadow.
const UNLIT: f64 = -99.0;

fn told_pass(sat: &Satellite, pass: &Pass, watcher: &Watcher) -> Value {
    let look = |unix: f64| {
        let sky = CraftSky::over(&Watcher { unix, ..*watcher }).ok()?;
        let at = sat.position(unix)?;
        let seen = sky.craft((at.lat, at.lon, at.altitude_km), standard_magnitude(sat));
        Some((seen, seen.lit && seen.over_faintest > 0.0))
    };
    let mut points = Vec::with_capacity(PASS_POINTS * 3);
    let mut shows: Option<(f64, f64)> = None;
    let mut highest: Option<SeenCraft> = None;
    for step in 0..=PASS_POINTS {
        let share = step as f64 / PASS_POINTS as f64;
        let unix = pass.rise_unix + (pass.set_unix - pass.rise_unix) * share;
        let Some((seen, visible)) = look(unix) else {
            continue;
        };
        points.push(json!([seen.at.bearing, seen.at.up, u8::from(visible)]));
        if visible {
            shows = Some((shows.map_or(unix, |(from, _)| from), unix));
            if highest.is_none_or(|known| known.at.up < seen.at.up) {
                highest = Some(seen);
            }
        }
    }
    // As high as it shows: its peak may lie in the shadow. If it never shows, its peak.
    let at_peak = look(pass.peak_unix);
    let peak = match (at_peak, highest) {
        (Some((peak, true)), _) => Some(peak),
        (_, Some(highest)) => Some(highest),
        (peak, None) => peak.map(|(peak, _)| peak),
    };
    json!({
        "rise": pass.rise_unix, "peak": pass.peak_unix, "set": pass.set_unix,
        "peak_deg": peak.map_or(pass.peak_deg, |seen| f64::from(seen.at.up)),
        "peak_bearing": peak.map(|seen| seen.at.bearing),
        "magnitude": peak.map(|seen| seen.magnitude),
        // From when to when it shows, by its brightness against the sky.
        "from": shows.map(|(from, _)| from), "to": shows.map(|(_, to)| to),
        "points": points,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ISS and a craft docked to it, with the elements of the satellites' own tests.
    #[test]
    fn the_iss_is_in_the_sky_once_and_its_pass_leads_over_it() {
        // Orbits are good for two weeks: these are of today.
        let now = globecraft_core::math::now_unix();
        let epoch = format!("{}T00:00:00.000000", globecraft_core::time::date_utc(now));
        let craft = |name: &str, norad: u32, anomaly: f64| {
            json!({"OBJECT_NAME": name, "OBJECT_ID": "1998-067A",
                "EPOCH": epoch, "MEAN_MOTION": 15.49,
                "ECCENTRICITY": 0.0004, "INCLINATION": 51.63, "RA_OF_ASC_NODE": 120.0,
                "ARG_OF_PERICENTER": 80.0, "MEAN_ANOMALY": anomaly, "EPHEMERIS_TYPE": 0,
                "CLASSIFICATION_TYPE": "U", "NORAD_CAT_ID": norad, "ELEMENT_SET_NO": 999,
                "REV_AT_EPOCH": 50000, "BSTAR": 0.0002, "MEAN_MOTION_DOT": 0.0001,
                "MEAN_MOTION_DDOT": 0})
        };
        let mut globe = crate::tests::globe();
        let stations = json!([
            craft("ISS (ZARYA)", 25544, 280.0),
            craft("SOYUZ-MS", 63204, 280.001),
        ]);
        let recorded = [(SatelliteGroup::Station, stations)];
        globe.extras.satellites.show_recorded(&recorded);
        let from = now;
        let watcher = |unix: f64| Watcher {
            through_ground: false,
            lat: 52.52,
            lon: 13.405,
            height_m: 40.0,
            unix,
            city_mcd: 6.0,
            gain: 0.0,
        };
        let told = globe.sky_craft(&watcher(from));
        assert_eq!(told.len(), CRAFT_FIELDS);
        assert_eq!(told[0], 25544.0);
        assert_eq!(globe.craft_names()[0], json!([25544, "ISS", "station"]));
        let pass = globe.craft_pass("25544", &watcher(from)).unwrap();
        let (peak, high) = (
            pass["peak"].as_f64().unwrap(),
            pass["peak_deg"].as_f64().unwrap(),
        );
        // Where the pass says it is highest it stands on its way, not under it.
        let bearing = pass["peak_bearing"].as_f64().unwrap();
        assert!((0.0..360.0).contains(&bearing) && high > 0.0 && high < 90.5);
        let there = globe.sky_craft(&watcher(peak));
        assert!(f64::from(there[2]) > high - 0.6, "{} {high}", there[2]);
        assert_eq!(pass["points"].as_array().unwrap().len(), PASS_POINTS + 1);
        // It moves: its trail is behind it.
        assert!((there[7] - there[1]).abs() + (there[8] - there[2]).abs() > 0.5);
        assert!(globe.craft_pass("1", &watcher(from)).is_none());
    }
}
