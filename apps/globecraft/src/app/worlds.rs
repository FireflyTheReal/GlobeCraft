//! The Moon, Mars and the other worlds as globes (desktop plan, steps 2 and 6): the same
//! globe, camera and relief as the Earth's, drawn from their own maps
//! (`globecraft_data::tiles::worlds`) at the Earth's size (`globecraft_core::body`), with
//! their names, their landing sites and their Sun.
mod names;
mod pane;

use super::App;
use globecraft_core::body::{Body, WorldSky};
use globecraft_core::camera::Cam;
use globecraft_core::commands::WorldCommand;
use globecraft_core::language::Lang;
use globecraft_core::layers::MapLayer;
use globecraft_core::ruler::Ruler;
use globecraft_data::settings::workspace::PaneTab;
use globecraft_data::world_names::{self, Kind, Place};
use serde_json::{Value, json};
use std::collections::HashMap;

/// A world is first seen whole, from this high over a globe of the Earth's size, km.
const FIRST_ALTITUDE_KM: f64 = 14_000.0;
/// A place found fills this much of the view.
const FILLS: f64 = 0.55;
/// A landing site is seen from this high, km there.
const LANDING_ALTITUDE_KM: f64 = 60.0;
/// Nothing is flown to so near that the view has fewer pixels of the maps in its height.
const LEAST_PIXELS: f64 = 260.0;
/// Nothing is flown to nearer than this, km there.
const LEAST_ALTITUDE_KM: f64 = 5.0;

/// What is kept of the worlds beside the one shown.
#[derive(Default)]
pub(super) struct Worlds {
    /// Where one was on each world, and what was measured there.
    left: HashMap<Body, (Cam, Ruler)>,
    /// The place picked: its index in `world_names::places`.
    picked: Option<usize>,
    /// The Sun lights the world as it does at the time shown; else all of it is light, as
    /// one looks at a map. The Earth has its own switch, for its nights have their lights.
    pub(super) sunlit: bool,
    rings: super::space::rings::RingPicture,
    query: String,
    /// The names drawn last and where, to pick them.
    drawn: Vec<(eframe::egui::Rect, usize)>,
}

impl Worlds {
    /// The place picked on `world`.
    fn place(&self, world: Body) -> Option<&'static Place> {
        world_names::places(world).get(self.picked?)
    }
}

/// Whether a layer of the map belongs to every world, not to the Earth alone.
pub(super) fn shows(layer: MapLayer) -> bool {
    use MapLayer::*;
    matches!(
        layer,
        Terrain | Grid | GridLabels | Sunlight | Stars | MilkyWay
    )
}

/// The middle of the side of a world seen first: the side with the best known places.
fn first_look(world: Body) -> (f64, f64) {
    match world {
        Body::Moon => (-4.0, 2.0),
        // Valles Marineris and the volcanoes of Tharsis.
        Body::Mars => (4.0, -88.0),
        Body::Mercury => (20.0, 150.0),
        Body::Venus => (15.0, 20.0),
        Body::Ceres => (12.0, -120.0),
        Body::Vesta => (-10.0, 60.0),
        // The Great Red Spot.
        Body::Jupiter => (-10.0, -20.0),
        Body::Europa => (0.0, 180.0),
        Body::Mimas => (0.0, -104.0),
        // Where Voyager 2 saw them, and the heart of Pluto.
        Body::Miranda | Body::Ariel | Body::Umbriel | Body::Titania | Body::Oberon => (-55.0, 0.0),
        Body::Triton => (-25.0, 0.0),
        Body::Pluto => (22.0, 178.0),
        Body::Charon => (25.0, 0.0),
        _ => (10.0, 0.0),
    }
}

impl App {
    /// The world shown, if it is not the Earth or a picture of one's own.
    pub(super) fn world(&self) -> Option<Body> {
        self.explorer.world()
    }

    /// How long a kilometre of the globe drawn is on the world shown, km.
    pub(super) fn world_scale(&self) -> f64 {
        self.world().map_or(1.0, Body::scale)
    }

    /// The sky over the world shown at `unix`.
    pub(super) fn world_sky(&self, unix: f64) -> Option<WorldSky> {
        WorldSky::over(self.world()?, unix)
    }

    /// Where the Sun is at the zenith on the world shown.
    pub(super) fn subsolar(&self, unix: f64) -> (f64, f64) {
        self.world_sky(unix).map_or_else(
            || globecraft_core::math::subsolar(unix),
            |sky| sky.subsolar(),
        )
    }

    /// The name of a world in the app's language.
    pub(super) fn world_name(&self, body: Body) -> String {
        world_name(self.lang, body)
    }

    /// Shows another world, or the Earth again, where one left it.
    pub(super) fn go_to_world(&mut self, body: Body) {
        let from = self.explorer.active;
        self.flat_earth.open = false;
        self.night.close();
        self.space.close();
        if from == body {
            return;
        }
        self.motion.fly = None;
        self.motion.glide = None;
        self.motion.ground_km = 0.0;
        self.measure.paths.end_move();
        self.measure.drag = None;
        self.measure.sight = None;
        self.worlds.picked = None;
        self.worlds.query.clear();
        self.worlds.drawn.clear();
        self.search.suggestions.clear();
        self.search.suggestions_open = false;
        self.pointer.menu_pick = None;
        self.pointer.cursor = None;
        let first = {
            let (lat, lon) = first_look(body);
            let camera = Cam {
                lat,
                lon,
                alt: FIRST_ALTITUDE_KM,
                heading: 0.0,
                tilt: 0.0,
                look_up: 0.0,
            };
            (camera, Ruler::default())
        };
        let (camera, paths) = self.worlds.left.remove(&body).unwrap_or(first);
        let paths = std::mem::replace(&mut self.measure.paths, paths);
        self.worlds.left.insert(from, (self.cam, paths));
        self.cam = camera;
        self.explorer.choose(body);
        globecraft_core::body::show(body);
        if globecraft_data::tiles::worlds::has_heights(body) {
            globecraft_data::tiles::global_heights::ensure_on(self.runtime.handle());
        }
        // The frame of the world left is not faded into this one's.
        self.frame.texture = None;
        self.frame.fade_from = None;
        if self.world().is_some() {
            self.settings.workspace.open_right(PaneTab::World);
        } else {
            self.settings.workspace.close_right(PaneTab::World);
        }
        self.touch_by_user();
    }

    /// Runs `world.find` and `world.select`.
    pub(super) fn run_place_of_world(&mut self, command: WorldCommand) -> Result<Value, String> {
        match command {
            WorldCommand::Find(p) => {
                let asked = match p.body.as_deref() {
                    Some(code) => Some(Body::from_code(code).ok_or("no such world")?),
                    None => None,
                };
                let first = |body: Body| Some((body, *world_names::search(body, &p.name).first()?));
                // The world named, else the one shown, else the first that has it.
                let found = match asked {
                    Some(body) => first(body),
                    None => (self.world().into_iter())
                        .chain(Body::WORLDS)
                        .find_map(first),
                };
                let (body, index) = found.ok_or("no place of that name")?;
                self.go_to_world(body);
                self.pick_place(Some(index), true);
                Ok(self.place_json(body, index))
            }
            WorldCommand::Select(p) => {
                let Some(name) = p.name else {
                    self.pick_place(None, false);
                    return Ok(json!({}));
                };
                let body = self.world().ok_or("the Earth is shown")?;
                let index = *(world_names::search(body, &name).first()).ok_or("no such place")?;
                self.pick_place(Some(index), false);
                Ok(self.place_json(body, index))
            }
            WorldCommand::Show(p) => {
                let shown = match p.what.as_str() {
                    "names" => &mut self.settings.layers.world_names,
                    "landings" => &mut self.settings.layers.world_landings,
                    _ => return Err("what: names or landings".into()),
                };
                *shown = p.on.unwrap_or(!*shown);
                Ok(json!({"what": p.what, "on": *shown}))
            }
            _ => Err("not a place's command".into()),
        }
    }

    fn place_json(&self, body: Body, index: usize) -> Value {
        let place = &world_names::places(body)[index];
        json!({
            "body": body.code(),
            "name": place.name,
            "kind": place.kind.code(),
            "lat": place.lat,
            "lon": place.lon,
            "across_km": place.across_km,
            "named_after_or_day": place.origin,
        })
    }

    /// Picks a place of the world shown, and flies there.
    fn pick_place(&mut self, index: Option<usize>, fly: bool) {
        self.worlds.picked = index;
        let Some(place) = self.world().and_then(|world| self.worlds.place(world)) else {
            return;
        };
        self.settings.workspace.open_right(PaneTab::World);
        if fly {
            let half_tan = globecraft_core::fov::half_tan();
            let altitude = if place.kind.is_landing() {
                LANDING_ALTITUDE_KM
            } else {
                f64::from(place.across_km) / FILLS / (2.0 * half_tan)
            };
            let world = self.explorer.active;
            let pixel_km = globecraft_data::tiles::worlds::pixel_km(world).unwrap_or_default();
            let least = (pixel_km * LEAST_PIXELS / (2.0 * half_tan)).max(LEAST_ALTITUDE_KM);
            let altitude = altitude.max(least) / self.world_scale();
            self.fly_to(place.lat, place.lon, altitude.min(FIRST_ALTITUDE_KM));
        }
    }

    /// The suggestions of the search box on another world: its own places.
    pub(super) fn world_suggestions(
        &self,
        world: Body,
    ) -> Vec<globecraft_data::search::Suggestion> {
        const MOST: usize = 8;
        let places = world_names::places(world);
        let found = world_names::search(world, &self.search.query);
        (found.into_iter().take(MOST))
            .map(|index| globecraft_data::search::Suggestion {
                label: places[index].name.to_owned(),
                lat: places[index].lat,
                lon: places[index].lon,
                alt: FIRST_ALTITUDE_KM,
            })
            .collect()
    }
}

/// The icon of a world's command.
pub(super) fn icon(body: Body) -> &'static str {
    match body {
        Body::Earth => "earth",
        Body::Moon => "moon",
        _ => "planet",
    }
}

/// The name of a world.
pub(super) fn world_name(lang: Lang, body: Body) -> String {
    let key = match body {
        Body::Earth => "top-earth".to_owned(),
        Body::Custom => "top-custom-planet".to_owned(),
        Body::Ceres => "world-ceres".to_owned(),
        Body::Vesta => "world-vesta".to_owned(),
        Body::Pluto => "world-pluto".to_owned(),
        Body::Charon => "world-charon".to_owned(),
        _ => match moon_index(body) {
            Some(index) => format!("night-moon-name-{index}"),
            None => format!("night-body-{}", body.code()),
        },
    };
    lang.text(&key).to_owned()
}

/// A planet's moon's place in the table of moons, which its texts are named by.
fn moon_index(body: Body) -> Option<usize> {
    let mut moons = globecraft_core::planets::MOONS.iter();
    moons.position(|moon| moon.name.eq_ignore_ascii_case(body.code()))
}

/// A sort of place in words.
fn kind_words(lang: Lang, kind: Kind) -> String {
    lang.text(&format!("world-kind-{}", kind.code())).to_owned()
}
