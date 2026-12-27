//! Space stations and bright satellites in the night sky: where each stands now, whether
//! it shows, and when it next passes over.
use crate::night_sky::{CraftSky, Direction, SeenCraft, Watcher};
use globecraft_data::satellites::{Satellite, SatelliteGroup, together};

/// Those known by a name of their own, by catalogue number: what they are called and how
/// bright they are 1,000 km away with their half lit (magnitudes, as observers give it).
const KNOWN: [(&str, &str, f64); 3] = [
    ("25544", "ISS", -1.8),
    ("48274", "Tiangong", -0.3),
    ("20580", "Hubble", 2.2),
];
/// Any other bright satellite, most of them old rocket stages: a rough mean.
const OTHERS_MAGNITUDE: f64 = 4.0;
/// Starlink satellites on their way up, by observers' reports.
const TRAIN_MAGNITUDE: f64 = 5.0;
/// A craft's trail is this long.
const TRAIL_SECONDS: f64 = 6.0;
/// Passes looked through for one that can be seen, and points along the one shown.
const PASSES: usize = 8;
const PASS_POINTS: usize = 60;

/// A satellite in the sky.
#[derive(Clone, Debug)]
pub struct Craft {
    pub norad: String,
    pub name: String,
    pub is_station: bool,
    /// The one that stands for the train it flies in, by its catalogue number.
    pub train: Option<std::sync::Arc<str>>,
    pub seen: SeenCraft,
    /// Where it was some seconds before.
    pub was: Direction,
}

impl Craft {
    pub fn shows(&self) -> bool {
        self.seen.lit && self.seen.over_faintest > 0.0 && self.seen.at.up > 0.0
    }

    /// The catalogue number of what it is picked as: itself, or its train.
    pub fn picked_as(&self) -> &str {
        self.train.as_deref().unwrap_or(&self.norad)
    }
}

/// A satellite's next way over the sky.
#[derive(Clone, Debug)]
pub struct CraftPass {
    pub rise: f64,
    pub set: f64,
    /// From when to when the eye sees it, if it does.
    pub shows: Option<(f64, f64)>,
    /// The highest it gets (while it shows, if it does).
    pub highest: Direction,
    /// Its way, and whether it shows there.
    pub way: Vec<(Direction, bool)>,
}

fn known(norad: &str) -> Option<&'static (&'static str, &'static str, f64)> {
    KNOWN.iter().find(|(number, ..)| *number == norad)
}

/// What it is called: people know some by a name of their own.
pub fn name_of(satellite: &Satellite) -> &str {
    known(&satellite.norad).map_or(&satellite.name, |(_, name, _)| name)
}

fn standard_magnitude(satellite: &Satellite) -> f64 {
    let usual = if satellite.train.is_some() {
        TRAIN_MAGNITUDE
    } else {
        OTHERS_MAGNITUDE
    };
    known(&satellite.norad).map_or(usual, |(.., magnitude)| *magnitude)
}

/// The eye sees only these groups' satellites.
pub fn is_bright(satellite: &Satellite) -> bool {
    matches!(
        satellite.group,
        SatelliteGroup::Station | SatelliteGroup::Bright | SatelliteGroup::Train
    )
}

/// The bright satellites of `all`, over the watcher's horizon or under it.
pub fn craft_over(all: &[Satellite], watcher: &Watcher) -> Vec<Craft> {
    let before = Watcher {
        unix: watcher.unix - TRAIL_SECONDS,
        ..*watcher
    };
    let (Ok(sky), Ok(sky_before)) = (CraftSky::over(watcher), CraftSky::over(&before)) else {
        return Vec::new();
    };
    let at: Vec<_> = (all.iter().filter(|satellite| is_bright(satellite)))
        .filter_map(|satellite| Some((satellite, satellite.position(watcher.unix)?)))
        .collect();
    // Craft docked to a station are the station.
    let positions: Vec<_> = at.iter().map(|(_, at)| *at).collect();
    let norads: Vec<&str> = (at.iter())
        .map(|(satellite, _)| satellite.norad.as_str())
        .collect();
    let leaders = together(&positions, &norads);
    (at.iter().enumerate())
        .filter(|(index, (satellite, _))| satellite.train.is_some() || leaders[*index] == *index)
        .filter_map(|(_, (satellite, at))| {
            let was = satellite.position(before.unix)?;
            let magnitude = standard_magnitude(satellite);
            let look = |sky: &CraftSky, at: &globecraft_data::satellites::SatellitePosition| {
                sky.craft((at.lat, at.lon, at.altitude_km), magnitude)
            };
            Some(Craft {
                norad: satellite.norad.clone(),
                name: name_of(satellite).to_owned(),
                is_station: satellite.group == SatelliteGroup::Station,
                train: satellite.train.as_ref().map(|train| train.middle.clone()),
                seen: look(&sky, at),
                was: look(&sky_before, &was).at,
            })
        })
        .collect()
}

/// The next pass of a satellite within a day that the eye can see, or if there is none
/// the next one at all.
pub fn next_pass(satellite: &Satellite, watcher: &Watcher) -> Option<CraftPass> {
    let passes = satellite.passes(watcher.lat, watcher.lon, watcher.unix, PASSES);
    let pass = passes.iter().find(|pass| pass.visible).or(passes.first())?;
    let mut way = Vec::with_capacity(PASS_POINTS + 1);
    let mut shows: Option<(f64, f64)> = None;
    let mut highest: Option<(Direction, bool)> = None;
    for step in 0..=PASS_POINTS {
        let share = step as f64 / PASS_POINTS as f64;
        let unix = pass.rise_unix + (pass.set_unix - pass.rise_unix) * share;
        let Ok(sky) = CraftSky::over(&Watcher { unix, ..*watcher }) else {
            continue;
        };
        let Some(at) = satellite.position(unix) else {
            continue;
        };
        let seen = sky.craft(
            (at.lat, at.lon, at.altitude_km),
            standard_magnitude(satellite),
        );
        let visible = seen.lit && seen.over_faintest > 0.0;
        way.push((seen.at, visible));
        if visible {
            shows = Some((shows.map_or(unix, |(from, _)| from), unix));
        }
        // Where it shows counts before where it is only higher.
        if highest.is_none_or(|(known, seen_there)| (visible, seen.at.up) > (seen_there, known.up))
        {
            highest = Some((seen.at, visible));
        }
    }
    Some(CraftPass {
        rise: pass.rise_unix,
        set: pass.set_unix,
        shows,
        highest: highest?.0,
        way,
    })
}
