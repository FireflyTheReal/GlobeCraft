//! Space stations and bright satellites in the night sky: where each stands now, whether
//! it shows, and when it next passes over.
use crate::Globe;
use globecraft_data::satellites::SatelliteGroup;
use globecraft_render::night_sky::Watcher;
use globecraft_render::sky_craft::{CraftPass, craft_over, is_bright, name_of, next_pass};
use serde_json::{Value, json};

/// What [`Globe::sky_craft`] tells of each.
pub(crate) const CRAFT_FIELDS: usize = 10;
/// Far too faint: in the Earth's shadow.
const UNLIT: f64 = -99.0;

impl Globe {
    /// Every bright satellite over the watcher's horizon or under it: its catalogue
    /// number, bearing and height, how many magnitudes it is over the faintest seen (far
    /// under it in the Earth's shadow), its magnitude, its distance (km), whether the Sun
    /// lights it (1 or 0), its bearing and height some seconds before, and the number of
    /// what it is picked as: itself, or the middle one of the train it flies in. Loads
    /// the orbits when they are not there yet or old.
    pub fn sky_craft(&mut self, watcher: &Watcher) -> Vec<f32> {
        self.extras.satellites.update(&self.runtime, true, || {});
        let craft = craft_over(self.extras.satellites.snapshot(), watcher);
        let mut told = Vec::with_capacity(craft.len() * CRAFT_FIELDS);
        for one in &craft {
            let (Ok(number), Ok(picked_as)) =
                (one.norad.parse::<u32>(), one.picked_as().parse::<u32>())
            else {
                continue;
            };
            let seen = &one.seen;
            let over = if seen.lit { seen.over_faintest } else { UNLIT };
            told.extend([
                number as f32,
                seen.at.bearing,
                seen.at.up,
                over as f32,
                seen.magnitude as f32,
                seen.distance_km as f32,
                f32::from(u8::from(seen.lit)),
                one.was.bearing,
                one.was.up,
                picked_as as f32,
            ]);
        }
        told
    }

    /// The names of the bright satellites loaded: `[number, name, "station", "satellite"
    /// or "train"]`; a train has one, under the number of its middle satellite.
    pub(crate) fn craft_names(&self) -> Value {
        let all = self.extras.satellites.snapshot().iter();
        let named = (all.filter(|sat| is_bright(sat) && sat.stands_alone())).map(|sat| {
            let (name, kind) = match &sat.train {
                Some(train) => {
                    let count = [("count", train.count.into())];
                    (self.lang.format("night-train", &count), "train")
                }
                None if sat.group == SatelliteGroup::Station => {
                    (name_of(sat).to_owned(), "station")
                }
                None => (name_of(sat).to_owned(), "satellite"),
            };
            json!([sat.norad.parse::<u32>().ok(), name, kind])
        });
        named.collect()
    }

    /// The next pass of a satellite over a place within a day that the eye can see, or if
    /// there is none the next one at all: when and how high, and its way over the sky
    /// (`points`: bearing, height, 1 where it shows). Null without any.
    pub(crate) fn craft_pass(&self, norad: &str, watcher: &Watcher) -> Option<Value> {
        let all = self.extras.satellites.snapshot();
        let sat = all.iter().find(|sat| sat.norad == norad)?;
        Some(match next_pass(sat, watcher) {
            Some(pass) => told_pass(&pass),
            None => json!({ "none": true }),
        })
    }
}

fn told_pass(pass: &CraftPass) -> Value {
    let points: Vec<Value> = (pass.way.iter())
        .map(|(at, shows)| json!([at.bearing, at.up, u8::from(*shows)]))
        .collect();
    json!({
        "rise": pass.rise, "set": pass.set,
        "peak_deg": pass.highest.up, "peak_bearing": pass.highest.bearing,
        // From when to when it shows, by its brightness against the sky.
        "from": pass.shows.map(|(from, _)| from), "to": pass.shows.map(|(_, to)| to),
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
        let high = pass["peak_deg"].as_f64().unwrap();
        // The moment it is highest, by its way.
        let way = pass["points"].as_array().unwrap();
        let up = |step: usize| way[step][1].as_f64().unwrap();
        let top = (0..way.len()).find(|step| (up(*step) - high).abs() < 1e-6);
        let share = top.unwrap() as f64 / (way.len() - 1) as f64;
        let time = |key: &str| pass[key].as_f64().unwrap();
        let peak = time("rise") + (time("set") - time("rise")) * share;
        // Where the pass says it is highest it stands on its way, not under it.
        let bearing = pass["peak_bearing"].as_f64().unwrap();
        assert!((0.0..360.0).contains(&bearing) && high > 0.0 && high < 90.5);
        let there = globe.sky_craft(&watcher(peak));
        assert!(f64::from(there[2]) > high - 0.6, "{} {high}", there[2]);
        assert_eq!((way.len(), there[9]), (61, 25544.0));
        // It moves: its trail is behind it.
        assert!((there[7] - there[1]).abs() + (there[8] - there[2]).abs() > 0.5);
        assert!(globe.craft_pass("1", &watcher(from)).is_none());
    }
}
