//! The mountain view: the outlines of the mountains round a place and the names of the
//! summits that show, for the host to draw over the camera's picture. The host asks for
//! a place, then for the state until nothing loads; each time more of the ground or of
//! the names has arrived the view is worked out anew in the background.
use crate::{Globe, jobs::Slot};
use globecraft_data::summits::Summits;
use globecraft_render::horizon::{self, Land, Skyline, Summit};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// The eyes of someone standing there.
const EYE_OVER_GROUND_M: f64 = 2.0;
/// While tiles arrive it is worked out this often at most.
const ANEW_EVERY: Duration = Duration::from_millis(900);

pub(crate) struct Mountains {
    at: (f64, f64),
    tops: Summits,
    out: Slot<Skyline>,
    shown: Option<Skyline>,
    /// Counts what was shown: the host reads the outlines again when it changes.
    revision: u32,
    working: bool,
    /// The elevation and the names `shown` (or what is being worked out) knows of.
    from: Option<(u64, usize)>,
    began: Instant,
}

impl Mountains {
    fn new(at: (f64, f64)) -> Self {
        Self {
            at,
            tops: Summits::default(),
            out: Slot::default(),
            shown: None,
            revision: 0,
            working: false,
            from: None,
            began: Instant::now(),
        }
    }
}

impl Globe {
    /// The mountains round (`lat`, `lon`) from now on.
    pub fn show_mountains(&mut self, lat: f64, lon: f64) {
        if !(lat.abs() <= 85.0 && lon.is_finite()) {
            return;
        }
        horizon::request(&self.cache, lat, lon);
        match &mut self.mountains {
            Some(mountains) => {
                mountains.at = (lat, lon);
                mountains.from = None;
            }
            None => self.mountains = Some(Mountains::new((lat, lon))),
        }
    }

    pub fn end_mountains(&mut self) {
        self.mountains = None;
    }

    /// What is known by now: `{"revision", "loading", "ground_m", "summits": [{"name",
    /// "m", "km", "bearing", "up"}]}`; the outlines come by [`Self::outlines`].
    pub fn mountains_state(&mut self) -> Option<Value> {
        let elevation = self.cache.elevation_generation();
        let loading_ground = self.cache.inflight() > 0;
        let mountains = self.mountains.as_mut()?;
        mountains
            .tops
            .update(&self.runtime, mountains.at.0, mountains.at.1);
        if let Some(skyline) = mountains.out.take() {
            mountains.shown = Some(skyline);
            mountains.revision += 1;
            mountains.working = false;
        }
        let now = (elevation, mountains.tops.arrived());
        let due = mountains.from.is_none() || mountains.began.elapsed() > ANEW_EVERY;
        if !mountains.working && due && mountains.from != Some(now) {
            mountains.working = true;
            mountains.from = Some(now);
            mountains.began = Instant::now();
            let tops: Vec<Summit> = (mountains.tops.all().into_iter())
                .map(|top| Summit {
                    name: top.name,
                    lat: top.lat,
                    lon: top.lon,
                    elevation_m: top.elevation_m,
                })
                .collect();
            let (cache, at, out) = (self.cache.clone(), mountains.at, mountains.out.clone());
            horizon::skyline_in_background(cache, at, EYE_OVER_GROUND_M, tops, move |skyline| {
                out.put(skyline);
            });
        }
        let shown = mountains.shown.as_ref();
        let summits: Vec<Value> = shown.map_or_else(Vec::new, |skyline| {
            skyline
                .summits
                .iter()
                .map(|seen| {
                    json!({
                        "name": seen.summit.name,
                        "m": seen.summit.elevation_m,
                        "km": seen.at.distance_km,
                        "bearing": seen.at.bearing_deg,
                        "up": seen.at.height_deg,
                        "lat": seen.summit.lat,
                        "lon": seen.summit.lon,
                    })
                })
                .collect()
        });
        Some(json!({
            "revision": mountains.revision,
            "loading": mountains.working || loading_ground || mountains.tops.loading(),
            "ground_m": shown.and_then(|skyline| skyline.ground_m),
            "summits": summits,
        }))
    }

    /// The land's edge against the sky there; flat while nothing is known.
    pub fn land_edge(&self) -> Land {
        let shown = self.mountains.as_ref().and_then(|m| m.shown.as_ref());
        shown.map_or_else(Land::default, |skyline| skyline.land.clone())
    }

    /// The outlines, line after line: how many points, then for each its bearing and its
    /// height over the level (degrees) and its distance (km).
    pub fn outlines(&self) -> Vec<f32> {
        let shown = self.mountains.as_ref().and_then(|m| m.shown.as_ref());
        let mut flat = Vec::new();
        for line in shown.iter().flat_map(|skyline| &skyline.lines) {
            flat.push(line.len() as f32);
            for point in line {
                flat.extend([point.bearing_deg, point.height_deg, point.distance_km]);
            }
        }
        flat
    }
}
