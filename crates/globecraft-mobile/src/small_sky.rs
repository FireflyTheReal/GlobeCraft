//! Asteroids and comets in the night sky: those that show, by eye or through a glass,
//! where they stand and what is told of them.
use crate::Globe;
use globecraft_data::small_bodies::{self, SmallBody};
use globecraft_render::night_sky::{CraftSky, Watcher, wanderer_direction};
use globecraft_render::solar_system::{Extra, Heavens, Thing, facts};
use serde_json::{Value, json};
use std::sync::LazyLock;

/// They are looked for down to this magnitude, however large the glass.
const FAINTEST: f64 = 12.0;
/// The sky's list is good for this long, seconds.
const KEPT_SECS: f64 = 120.0;
/// A place this near the last one has the same list, degrees.
const SAME_PLACE_DEG: f64 = 0.05;

/// The bodies that come with the app and may ever be bright enough, in opposition at
/// their nearest to the Sun.
static BRIGHT: LazyLock<Vec<&'static SmallBody>> = LazyLock::new(|| {
    let may_show = |body: &&SmallBody| {
        let from_sun = body.orbit.perihelion_au;
        let from_earth = (from_sun - 1.02).abs().max(0.02);
        let brightest = body.magnitude(from_sun.max(1.0), from_earth);
        brightest.is_some_and(|magnitude| magnitude < FAINTEST)
    };
    small_bodies::bodies().iter().filter(may_show).collect()
});

#[derive(Default)]
pub(crate) struct SmallSky {
    /// Every one told of so far, by its designation: its place is its number for the host.
    numbers: Vec<String>,
    /// The watcher of the last list, and how many comets were known then.
    told: Option<(Watcher, usize)>,
    comets_asked: bool,
}

impl SmallSky {
    fn number(&mut self, designation: &str) -> usize {
        let known = self.numbers.iter().position(|one| one == designation);
        known.unwrap_or_else(|| {
            self.numbers.push(designation.to_owned());
            self.numbers.len() - 1
        })
    }

    pub(crate) fn body(&self, number: usize) -> Option<SmallBody> {
        small_bodies::known(self.numbers.get(number)?)
    }
}

/// Whether two watchers have the same asteroids and comets before them.
fn alike(a: &Watcher, b: &Watcher) -> bool {
    (a.unix - b.unix).abs() < KEPT_SECS
        && (a.lat - b.lat).abs() < SAME_PLACE_DEG
        && (a.lon - b.lon).abs() < SAME_PLACE_DEG
        && a.city_mcd == b.city_mcd
        && a.gain == b.gain
        && a.through_ground == b.through_ground
}

impl Globe {
    /// Asks JPL once for the comets near the Sun these weeks.
    pub(crate) fn ask_for_comets(&mut self) {
        if self.small_sky.comets_asked || !small_bodies::last_comets().is_empty() {
            return;
        }
        self.small_sky.comets_asked = true;
        let arrived = self.tiles_arrived.clone();
        self.runtime.spawn(async move {
            match small_bodies::comets(Self::now_unix()).await {
                Ok(_) => arrived.store(true, std::sync::atomic::Ordering::Release),
                Err(error) => globecraft_data::log_line!("comets: {error}"),
            }
        });
    }

    /// The asteroids and comets `watcher` sees, the brightest first: `[{"n","name","comet",
    /// "bearing","up","over","magnitude","tail":[bearing,up]}]`; none while the last list
    /// still holds.
    pub(crate) fn sky_small(&mut self, watcher: &Watcher) -> Option<Value> {
        self.ask_for_comets();
        let comets = small_bodies::last_comets();
        let last = self.small_sky.told.as_ref();
        if last.is_some_and(|(of, known)| alike(of, watcher) && *known == comets.len()) {
            return None;
        }
        self.small_sky.told = Some((*watcher, comets.len()));
        let sky = CraftSky::over(watcher).ok()?;
        let anew = |body: &&SmallBody| comets.iter().all(|one| one.designation != body.designation);
        let own = BRIGHT.iter().copied().filter(anew);
        let mut seen: Vec<_> = (comets.iter().chain(own))
            .filter_map(|body| {
                let seen = sky.wanderer(body)?;
                let over = seen.over_faintest + watcher.gain;
                let up = seen.at.up >= 0.0 || watcher.through_ground;
                (up && over > -0.4 && seen.magnitude < FAINTEST).then_some((body, seen, over))
            })
            .collect();
        seen.sort_by(|a, b| a.1.magnitude.total_cmp(&b.1.magnitude));
        let told = seen.into_iter().map(|(body, seen, over)| {
            json!({
                "n": self.small_sky.number(&body.designation), "name": body.title(),
                "comet": body.comet, "bearing": seen.at.bearing, "up": seen.at.up,
                "over": over, "magnitude": seen.magnitude,
                "tail": [seen.away.bearing, seen.away.up],
            })
        });
        Some(told.collect())
    }

    /// What is told of one of them: `{"title","sub","lines","article"}`.
    pub(crate) fn sky_small_card(&self, number: usize, unix: f64) -> Option<Value> {
        let body = self.small_sky.body(number)?;
        let mut extra = Extra::default();
        extra.add(small_bodies::last_comets().to_vec());
        let thing = Thing::Small(body.designation.clone());
        let heavens = Heavens::at(unix)?;
        let day = |unix: f64| globecraft_core::time::date_utc(unix);
        Some(json!({
            "title": body.title(), "sub": facts::kind(&thing, self.lang, &extra),
            "lines": facts::lines(&thing, self.lang, (&heavens, &extra), None, day),
            "article": body.article(self.lang),
        }))
    }

    /// Where one of them stands on the stars' axes.
    pub(crate) fn sky_small_direction(&self, number: usize, unix: f64) -> Option<glam::DVec3> {
        wanderer_direction(&self.small_sky.body(number)?.orbit, unix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 10 December 2026, 0:00 UTC, when Vesta had magnitude 7.5: through binoculars, not by
    /// eye.
    #[test]
    fn vesta_shows_through_a_glass() {
        let mut g = crate::tests::globe();
        g.small_sky.comets_asked = true;
        let mut watcher = Watcher {
            lat: 50.0,
            lon: 10.0,
            height_m: 0.0,
            unix: 1_796_860_800.0,
            city_mcd: 0.0,
            gain: 0.0,
            through_ground: true,
        };
        let vesta = |list: &Value| {
            let list = list.as_array().unwrap();
            list.iter().find(|one| one["name"] == "Vesta").cloned()
        };
        let by_eye = g.sky_small(&watcher).unwrap();
        assert!(vesta(&by_eye).is_none(), "{by_eye}");
        assert!(g.sky_small(&watcher).is_none(), "the list still holds");
        watcher.gain = 4.3;
        let list = g.sky_small(&watcher).unwrap();
        let vesta = vesta(&list).unwrap();
        assert!((vesta["magnitude"].as_f64().unwrap() - 7.5).abs() < 0.3);
        let number = vesta["n"].as_u64().unwrap() as usize;
        let card = g.sky_small_card(number, watcher.unix).unwrap();
        assert_eq!(card["title"], "Vesta");
        assert!(card["lines"].as_array().unwrap().len() > 3, "{card}");
        assert!(g.sky_small_direction(number, watcher.unix).is_some());
        assert!(g.sky_small_card(9_999, watcher.unix).is_none());
        // What is left out as never bright enough is few hundred times ten thousand.
        assert!((20..2_000).contains(&BRIGHT.len()), "{}", BRIGHT.len());
    }
}
