//! What lies over street view's photo: the names of streets, shops and sights, the place
//! one came to look at, and a measurement.
use super::{Seen, Shown, Street};
use crate::Globe;
use emath::{Pos2, Rect};
use globecraft_core::held::Held;
use globecraft_data::buildings::BuildingTile;
use globecraft_data::poi::PoiSnapshot;
use globecraft_data::street_photos::Photo;
use globecraft_data::street_photos::coverage::{Coverage, Network};
use globecraft_render::panorama::around::Around;
use globecraft_render::panorama::measure::{Ruler, Toward};
use globecraft_render::panorama::names::{self, Nearby, View};
use serde_json::{Value, json};
use std::sync::Arc;

/// The place one looks for is marked this high over the street (metres).
const TARGET_OVER_M: f64 = 5.0;

/// A place one came to look at.
pub(super) struct Target {
    pub(super) place: (f64, f64),
    pub(super) name: String,
}

/// Measuring: the points touched, as directions in the photo.
#[derive(Default)]
pub(super) struct Measuring {
    from: Option<Toward>,
    to: Option<Toward>,
    /// The last touch met nothing that is known.
    missed: bool,
}

impl Measuring {
    fn touch(&mut self, ruler: &Ruler<'_>, at: Toward) {
        match (self.from, self.to) {
            (Some(from), None) => {
                self.missed = ruler.between(from, at).is_none();
                if !self.missed {
                    self.to = Some(at);
                }
            }
            _ => {
                self.missed = !ruler.known(at);
                (self.from, self.to) = ((!self.missed).then_some(at), None);
            }
        }
    }
}

/// What the surroundings were gathered for.
type For = (
    Arc<str>,
    usize,
    Option<Held<Network>>,
    Option<Held<PoiSnapshot>>,
);

/// What stands around the photo, gathered again when it or the map's data change.
#[derive(Default)]
pub(super) struct Surroundings {
    made: Option<For>,
    pub(super) around: Option<Around>,
    nearby: Nearby,
    /// How often they were: the host draws the names again.
    pub(super) revision: u32,
}

impl Surroundings {
    pub(super) fn gather(
        &mut self,
        photo: &Photo,
        facing_deg: Option<f64>,
        houses: &[Arc<BuildingTile>],
        coverage: &Coverage,
        places: Option<&Arc<PoiSnapshot>>,
    ) {
        let network = coverage.network().as_ref().map(Held::of);
        let wanted = Some((
            photo.id.clone(),
            houses.len(),
            network,
            places.map(Held::of),
        ));
        if self.made == wanted {
            return;
        }
        let at = (photo.lat, photo.lon);
        self.around = Some(Around::new(houses, at, facing_deg.unwrap_or_default()));
        let tiles = places.map_or(&[][..], |places| &places.tiles);
        self.nearby = Nearby::new(at, coverage.roads(), tiles);
        self.made = wanted;
        self.revision += 1;
    }
}

/// The photo shown, where its middle looks, and what stands around it.
fn known(street: &Street) -> Option<(&Shown, f64, &Around)> {
    let shown = street.shown.as_ref()?;
    Some((shown, shown.facing()?, street.surroundings.around.as_ref()?))
}

impl Globe {
    /// What to write over the photo as `seen` shows it; labels `scale` times as large as
    /// on a desk: `{"streets": [{"name", "letter", "m": nine numbers}], "places":
    /// [{"name", "x", "y", "sight"}], "target": {"name", "x", "y"}, "measure": {…}}`.
    pub fn street_labels(&self, seen: Seen, scale: f32) -> Option<Value> {
        let street = self.street.as_ref()?;
        let (shown, facing_deg, around) = known(street)?;
        let photo = shown.photo();
        let (look, rect) = shown.laid(seen);
        let view = View {
            at: (photo.lat, photo.lon),
            facing_deg,
            look,
            rect,
            seen: seen.rect(),
            around,
        };
        let (mut streets, mut places) = (Vec::new(), Vec::new());
        if self.street_view.names {
            let nearby = &street.surroundings.nearby;
            streets = (nearby.streets(&view).into_iter())
                .map(
                    |name| json!({"name": name.name, "letter": name.letter_m, "m": name.to_screen}),
                )
                .collect();
            places = (nearby.places(&view, scale).into_iter())
                .map(|name| {
                    json!({"name": name.name, "x": name.at.x, "y": name.at.y, "sight": name.sight})
                })
                .collect();
        }
        let target = street.target.as_ref().and_then(|target| {
            let at = names::spot(&view, target.place, TARGET_OVER_M)?;
            Some(json!({"name": target.name, "x": at.x, "y": at.y}))
        });
        let on_screen = |(yaw_deg, pitch_deg): Toward| {
            let at = look.spot(rect, yaw_deg, pitch_deg)?;
            Some([at.x, at.y])
        };
        let measure = street.measuring.as_ref().map(|measuring| {
            let measured = measuring.from.zip(measuring.to).and_then(|(from, to)| {
                let ruler = Ruler { around, facing_deg };
                ruler.between(from, to)
            });
            json!({
                "missed": measuring.missed,
                "begun": measuring.from.is_some(),
                "from": measuring.from.and_then(on_screen),
                "to": measuring.to.and_then(on_screen),
                "metres": measured.map(|measured| measured.metres),
                "within": measured.map(|measured| measured.within_m),
                "upright": measured.is_some_and(|measured| measured.upright),
            })
        });
        Some(json!({
            "streets": streets, "places": places, "target": target, "measure": measure,
        }))
    }

    /// Begins to measure in the photo, or ends it.
    pub fn measure_street(&mut self, on: bool) {
        if let Some(street) = &mut self.street {
            street.measuring = on.then(Measuring::default);
        }
    }

    /// A touch while one measures: the first point, the second, or a new first one.
    pub(super) fn touch_measuring(&mut self, seen: Seen, at: Pos2) -> bool {
        let Some(street) = &mut self.street else {
            return false;
        };
        let Some(mut measuring) = street.measuring.take() else {
            return false;
        };
        if let Some((shown, facing_deg, around)) = known(street) {
            let (look, rect): (_, Rect) = shown.laid(seen);
            if rect.contains(at) {
                measuring.touch(&Ruler { around, facing_deg }, look.toward(rect, at));
            }
        }
        street.measuring = Some(measuring);
        true
    }
}
