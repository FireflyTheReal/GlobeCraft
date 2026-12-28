//! The Moon, Mars and the other worlds instead of the Earth, as on the desktop
//! (`app/worlds.rs`): the same globe, camera and gestures, drawn from their own maps at
//! the Earth's size (`globecraft_core::body`); and small worlds in their true shapes,
//! which the same camera goes round. Heights are told to the host in km there.
use crate::scene::world::Seen;
use crate::space::SPACE;
use crate::{Frame, Globe, Layers, Shown, scene};
use globecraft_core::body::{Body, WorldSky};
use globecraft_core::camera::Cam;
use globecraft_core::celestial::CelestialFrame;
use globecraft_core::language::Lang;
use globecraft_core::numbers::{decimal, size, whole};
use globecraft_core::planets::MOONS;
use globecraft_core::sunset::next_sunset;
use globecraft_core::world_facts::{self, FIRST_ALTITUDE_KM, GROUPS};
use globecraft_core::{
    EARTH_RADIUS_KM, MAX_CAMERA_ALTITUDE_KM, fov, math::haversine_km, math::wrap_lon,
};
use globecraft_data::tiles::{Provider, worlds as maps};
use globecraft_data::{shapes, small_bodies, world_names};
use globecraft_render::shape_view::towards_sun;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::Ordering;

/// How far from the ground in the middle of the view a sunset is seen, and how far the
/// view leans to it (as on the desktop).
const SUNSET_DISTANCE_KM: f64 = 4.0;
const SUNSET_TILT_DEG: f64 = 82.0;
/// A place found fills this much of the view.
const FILLS: f64 = 0.55;
/// A landing site is seen from this high, km there.
const LANDING_ALTITUDE_KM: f64 = 60.0;
/// Nothing is flown to so near that the view has fewer pixels of the maps in its height,
/// nor nearer than this, km there.
const LEAST_PIXELS: f64 = 260.0;
const LEAST_ALTITUDE_KM: f64 = 5.0;
/// The camera's distance from a small world, km over a ball of the Earth's size that
/// holds it: nearer, it would be inside.
const SHAPE_ALTITUDES_KM: (f64, f64) = (1_200.0, 60_000.0);
/// The black frame under a small world: this many times fewer pixels a side.
const SHAPE_FRAME_SHARE: usize = 4;
const SHAPE_FIRST: (f64, f64) = (18.0, 35.0);
const MOST_FOUND: usize = 12;
/// A world is first seen with this much room round it, Saturn's rings so many of its radii
/// across; and from no farther than the height scale tells.
const FIRST_ROOM: f64 = 1.08;
const RINGS_ACROSS: f64 = 2.3;
const FARTHEST_FIRST_KM: f64 = MAX_CAMERA_ALTITUDE_KM;
/// The mountains of small worlds are high for their size: they show from farther off.
const RELIEF_FARTHER: f64 = 2.0;

/// What is shown instead of the Earth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Away {
    Globe(Body),
    /// A small world, by its name in `shapes::NAMES`.
    Shape(&'static str),
    /// The solar system from outside.
    Space,
}

const SHAPE: &str = "shape:";

impl Away {
    fn parse(id: &str) -> Option<Self> {
        if id == SPACE {
            return Some(Self::Space);
        }
        if let Some(name) = id.strip_prefix(SHAPE) {
            return (shapes::NAMES.iter())
                .find(|one| **one == name)
                .map(|name| Self::Shape(name));
        }
        Body::from_code(id)
            .filter(|body| *body != Body::Earth && maps::has_map(*body))
            .map(Self::Globe)
    }

    fn id(self) -> String {
        match self {
            Self::Globe(body) => body.code().to_owned(),
            Self::Shape(name) => format!("{SHAPE}{name}"),
            Self::Space => SPACE.to_owned(),
        }
    }

    /// How long a km of the globe drawn is there, km.
    fn scale(self) -> f64 {
        match self {
            Self::Globe(body) => body.scale(),
            Self::Space => 1.0,
            Self::Shape(name) => {
                shapes::of(name).map_or(1.0, |shape| shape.reach_km / EARTH_RADIUS_KM)
            }
        }
    }

    fn name(self, lang: Lang) -> String {
        match self {
            Self::Globe(body) => world_facts::name(lang, body),
            Self::Shape(name) => shape_name(lang, name),
            Self::Space => lang.text("space-title").to_owned(),
        }
    }
}

/// What the user has switched on for the other worlds, all of them alike.
#[derive(Clone, Copy)]
struct Look {
    relief: bool,
    /// The Sun lights them as it does at the time shown; else all of them is light.
    sunlight: bool,
    stars: bool,
    air: bool,
    names: bool,
    landings: bool,
}

pub(crate) struct Worlds {
    away: Option<Away>,
    /// Where one was, on the Earth too.
    left: HashMap<String, Cam>,
    /// The Earth's layers meanwhile.
    earth: Layers,
    look: Look,
    /// The place picked: its index in `world_names::places`.
    picked: Option<usize>,
}

impl Default for Worlds {
    fn default() -> Self {
        Self {
            away: None,
            left: HashMap::new(),
            earth: Layers::default(),
            look: Look {
                relief: true,
                sunlight: false,
                stars: true,
                air: true,
                names: true,
                landings: true,
            },
            picked: None,
        }
    }
}

/// As near as a place of a world is flown to, by how fine its maps are: km there; 0 on
/// the Earth.
pub(crate) fn near_km(world: Body) -> f64 {
    let Some(pixel_km) = maps::pixel_km(world).filter(|_| world != Body::Earth) else {
        return 0.0;
    };
    (pixel_km * LEAST_PIXELS / (2.0 * fov::half_tan())).max(LEAST_ALTITUDE_KM)
}

fn moon_index(name: &str) -> Option<usize> {
    MOONS
        .iter()
        .position(|moon| moon.name.eq_ignore_ascii_case(name))
}

fn small_body(name: &str) -> Option<&'static small_bodies::SmallBody> {
    (small_bodies::bodies().iter()).find(|body| body.designation == name)
}

fn shape_name(lang: Lang, name: &str) -> String {
    match (moon_index(name), small_body(name)) {
        (Some(moon), _) => lang.text(&format!("night-moon-name-{moon}")).to_owned(),
        (None, Some(body)) => body.title().to_owned(),
        (None, None) => lang.text("space-dimorphos").to_owned(),
    }
}

fn shape_article(lang: Lang, name: &str) -> Option<String> {
    match (moon_index(name), small_body(name)) {
        (Some(moon), _) => Some(lang.text(&format!("night-moon-article-{moon}")).to_owned()),
        (None, Some(body)) => body.article(lang).map(str::to_owned),
        (None, None) => Some(lang.text("space-article-dimorphos").to_owned()),
    }
}

/// What sort of thing a small world is.
fn shape_sort(lang: Lang, name: &str) -> String {
    let moon_of = |planet: String| lang.format("night-moon-of", &[("planet", planet.into())]);
    match (moon_index(name), small_body(name)) {
        (Some(moon), _) => {
            use globecraft_core::celestial::SkyBodyKind::*;
            let planet = match MOONS[moon].planet {
                Mars => "mars",
                Jupiter => "jupiter",
                Uranus => "uranus",
                Neptune => "neptune",
                _ => "saturn",
            };
            moon_of(lang.text(&format!("night-body-{planet}")).to_owned())
        }
        (None, Some(body)) => lang.text(body.sort()).to_owned(),
        (None, None) => moon_of(shape_name(lang, "65803")),
    }
}

/// Whose measurements a shape is from (CREDITS.md).
fn shape_credit(name: &str) -> &'static str {
    match name {
        "phobos" | "deimos" => "ESA/Mars Express (DLR), NASA/JPL-Caltech",
        "phoebe" => "NASA Cassini; Weirich, Gaskell et al. (PDS)",
        "433" => "NASA NEAR; Gaskell",
        "25143" => "JAXA Hayabusa; Gaskell",
        "101955" => "NASA OSIRIS-REx (UA)",
        "65803" | "dimorphos" => "NASA DART (JHUAPL)",
        "52246" => "NASA Lucy (SwRI)",
        "486958" => "NASA New Horizons; Porter et al. 2024",
        "21" | "2867" | "67P" => "ESA/Rosetta/MPS for OSIRIS Team",
        "9P" | "103P" => "NASA Deep Impact, EPOXI",
        "16" => "Shepard et al. 2021",
        "99942" => "NASA/JPL-Caltech",
        _ => "NASA Cassini; P. Thomas (PDS)",
    }
}

impl Globe {
    pub(crate) fn away(&self) -> Option<Away> {
        self.worlds.away
    }

    /// The world whose globe is shown instead of the Earth's.
    pub(crate) fn world(&self) -> Option<Body> {
        match self.worlds.away {
            Some(Away::Globe(body)) => Some(body),
            _ => None,
        }
    }

    pub(crate) fn shape(&self) -> Option<&'static str> {
        match self.worlds.away {
            Some(Away::Shape(name)) => Some(name),
            _ => None,
        }
    }

    /// How long a km of what is drawn is there, km.
    pub(crate) fn scale_there(&self) -> f64 {
        self.worlds.away.map_or(1.0, Away::scale)
    }

    /// The altitude that decides how much of the relief shows.
    pub(crate) fn relief_altitude_km(&self) -> f64 {
        match self.world() {
            Some(world) => self.cam.alt * world.scale() / RELIEF_FARTHER,
            None => self.cam.alt,
        }
    }

    /// Where the Sun is at the zenith.
    pub(crate) fn subsolar(&self, unix: f64) -> (f64, f64) {
        self.world()
            .and_then(|world| WorldSky::over(world, unix))
            .map_or_else(
                || globecraft_core::math::subsolar(unix),
                |sky| sky.subsolar(),
            )
    }

    /// The Sun over the world shown, for the time's ruler to draw its days: the time, the
    /// latitude and longitude where it is at the zenith then, and how far it goes from
    /// there in an hour, degrees eastward.
    pub(crate) fn sun_there(&self) -> Option<[f64; 4]> {
        const HOUR_SECS: f64 = 3_600.0;
        self.world()?;
        let unix = self.scene_unix();
        let ((lat, lon), (_, later)) = (self.subsolar(unix), self.subsolar(unix + HOUR_SECS));
        let hourly = (later - lon + 180.0).rem_euclid(360.0) - 180.0;
        Some([unix, lat, lon, hourly])
    }

    /// The stars over what is shown, in its own axes.
    pub(crate) fn stars_over(&self, unix: f64) -> Option<CelestialFrame> {
        let frame = CelestialFrame::at_unix(unix).ok()?;
        match self.world() {
            Some(world) => WorldSky::over(world, unix).map(|sky| frame.on_world(&sky)),
            None => Some(frame),
        }
    }

    /// The Earth's layers, also while another world is shown.
    pub(crate) fn earth_layers(&self) -> Layers {
        if self.worlds.away.is_some() {
            self.worlds.earth
        } else {
            self.layers
        }
    }

    pub(crate) fn set_earth_layers(&mut self, layers: Layers) {
        if self.worlds.away.is_some() {
            self.worlds.earth = layers;
        } else {
            self.set_layers(layers);
        }
    }

    /// The layers a world is drawn with: of the Earth's only those it has, too.
    fn layers_there(&self, away: Away) -> Layers {
        let look = self.worlds.look;
        let heights = matches!(away, Away::Globe(body) if maps::has_heights(body));
        Layers {
            basemap: Provider::Worlds,
            relief: look.relief && heights,
            sunlight: look.sunlight,
            stars: look.stars,
            borders: false,
            labels: false,
            night_lights: false,
            station: false,
            aircraft: false,
            clouds: false,
            radar: false,
            buildings: false,
            trees: false,
        }
    }

    /// So high that a world fits the narrower side of the view, Saturn with its rings; as
    /// far as the camera goes.
    pub(crate) fn first_altitude_km(&self, to: Option<Away>) -> f64 {
        let half_tan = fov::half_tan() * self.aspect().min(1.0);
        let across = match to {
            Some(Away::Globe(Body::Saturn)) => RINGS_ACROSS,
            _ => 1.0,
        };
        let far = (EARTH_RADIUS_KM * across * FIRST_ROOM) / half_tan.atan().sin();
        (far - EARTH_RADIUS_KM).clamp(FIRST_ALTITUDE_KM, FARTHEST_FIRST_KM)
    }

    /// Shows another world (`moon`, `mars`…, `shape:phobos`…), or the `earth` again,
    /// where one left it; false for one that is not known.
    pub fn go_to_world(&mut self, id: &str) -> bool {
        let to = Away::parse(id);
        if to.is_none() && id != Body::Earth.code() {
            return false;
        }
        let from = self.worlds.away;
        if from == to {
            return true;
        }
        let name = |away: Option<Away>| away.map_or_else(|| "earth".to_owned(), Away::id);
        globecraft_data::log_line!("World: {}", name(to));
        // What was picked, measured or followed stays behind.
        self.flight = None;
        self.momentum = None;
        self.tour = None;
        self.following = None;
        self.looking = None;
        self.roll_deg = 0.0;
        self.ground = Default::default();
        self.pin = None;
        self.measure_clear();
        self.clear_viewshed();
        self.select_satellite("");
        self.worlds.picked = None;
        if from != Some(Away::Space) {
            self.worlds.left.insert(name(from), self.cam);
        }
        if from.is_none() {
            self.worlds.earth = self.layers;
        }
        let (lat, lon) = match to {
            Some(Away::Globe(body)) => world_facts::first_look(body),
            Some(Away::Shape(_)) => SHAPE_FIRST,
            // Its eye is its own.
            Some(Away::Space) => (self.cam.lat, self.cam.lon),
            None => (self.cam.lat, self.cam.lon),
        };
        let first = Cam {
            lat,
            lon,
            alt: self.first_altitude_km(to),
            heading: 0.0,
            tilt: 0.0,
            look_up: 0.0,
        };
        if to == Some(Away::Space) {
            self.enter_space(from);
        } else {
            self.cam = self.worlds.left.remove(&name(to)).unwrap_or(first);
        }
        self.worlds.away = to;
        let body = self.world().unwrap_or(Body::Earth);
        globecraft_core::body::show(body);
        if maps::has_heights(body) {
            globecraft_data::tiles::global_heights::ensure_on(self.runtime.handle());
        }
        self.set_layers(match to {
            Some(away) => self.layers_there(away),
            None => self.worlds.earth,
        });
        // Nothing of the world left is shown again.
        self.presentation += 1;
        self.shown = None;
        self.overlay_frame = Default::default();
        self.geometry = None;
        self.gathered = None;
        self.changed = true;
        true
    }

    /// Whether the air of the world shown is drawn.
    pub(crate) fn air_there(&self) -> bool {
        self.worlds.look.air && self.world().is_some_and(Body::has_air)
    }

    /// Goes near the ground in the middle of the view, looking at the next sunset there:
    /// tells how many seconds from now it is, `None` if there is none within the time the
    /// timeline reaches. The host moves the time.
    pub(crate) fn go_to_sunset(&mut self) -> Option<f64> {
        self.world()?;
        let (lat, lon) = (self.cam.lat, self.cam.lon);
        let sunset = next_sunset(lat, lon, self.scene_unix(), |unix| self.subsolar(unix))?;
        let secs = sunset.unix - Self::now_unix();
        if secs.abs() > crate::MAX_TIME_OFFSET_SECS {
            return None;
        }
        (self.flight, self.momentum, self.looking) = (None, None, None);
        self.cam.alt = SUNSET_DISTANCE_KM;
        self.cam.heading = wrap_lon(sunset.heading_deg);
        self.cam.look_up = 0.0;
        self.cam.set_tilt(SUNSET_TILT_DEG);
        self.moved();
        Some(secs)
    }

    /// Sets what the other worlds show (`relief`, `sunlight`, `stars`, `air`, `names`,
    /// `landings`), and tells it with what the one shown has.
    pub(crate) fn world_layers(&mut self, args: &Value) -> Value {
        let look = &mut self.worlds.look;
        for (key, on) in [
            ("relief", &mut look.relief),
            ("sunlight", &mut look.sunlight),
            ("stars", &mut look.stars),
            ("air", &mut look.air),
            ("names", &mut look.names),
            ("landings", &mut look.landings),
        ] {
            *on = args[key].as_bool().unwrap_or(*on);
        }
        let look = *look;
        if let Some(away) = self.worlds.away {
            self.set_layers(self.layers_there(away));
            self.gathered = None;
            self.changed = true;
        }
        let places = self.world().map(world_names::places).unwrap_or_default();
        json!({
            "relief": look.relief, "sunlight": look.sunlight, "stars": look.stars,
            "air": look.air, "has_air": self.world().is_some_and(Body::has_air),
            "names": look.names, "landings": look.landings,
            "has_relief": self.world().is_some_and(maps::has_heights),
            "has_names": !places.is_empty(),
            "has_landings": places.iter().any(|place| place.kind.is_landing()),
        })
    }

    /// The worlds in their groups and the one shown:
    /// `{"now","groups":[{"title","worlds":[{"id","name"}]}]}`.
    pub(crate) fn worlds_json(&self) -> Value {
        let lang = self.lang;
        let one = |id: String, name: String| json!({ "id": id, "name": name });
        let whole = one(SPACE.to_owned(), lang.text("space-title").to_owned());
        let mut groups = vec![json!({ "title": lang.text("space-title"), "worlds": [whole] })];
        let of_worlds: Vec<Value> = GROUPS
            .iter()
            .map(|(title, bodies)| {
                let worlds: Vec<_> = bodies
                    .iter()
                    .map(|body| one(body.code().to_owned(), world_facts::name(lang, *body)))
                    .collect();
                json!({ "title": lang.text(title), "worlds": worlds })
            })
            .collect();
        groups.extend(of_worlds);
        let shapes: Vec<_> = shapes::NAMES
            .iter()
            .map(|name| one(format!("{SHAPE}{name}"), shape_name(lang, name)))
            .collect();
        groups.push(json!({ "title": lang.text("space-true-shapes"), "worlds": shapes }));
        let now = self.worlds.away.map_or_else(|| "earth".into(), Away::id);
        json!({ "now": now, "groups": groups })
    }

    /// The name of the world shown, none for the Earth.
    pub(crate) fn world_name(&self) -> Option<String> {
        self.worlds.away.map(|away| match away {
            Away::Space => self.space_name(),
            _ => away.name(self.lang),
        })
    }

    /// What is known of the world shown: `{"title","sub","lines","article"}`.
    pub(crate) fn world_facts(&self) -> Option<Value> {
        let lang = self.lang;
        let away = self.worlds.away?;
        let (mut lines, article) = match away {
            Away::Globe(body) => {
                let across = 2.0 * body.radius_km();
                let across = lang.format("space-km", &[("count", whole(across, lang).into())]);
                (
                    world_facts::lines(lang, body, across, self.scene_unix()),
                    Some(world_facts::article(lang, body)),
                )
            }
            Away::Shape(name) => {
                let across = 2.0 * shapes::of(name)?.radius_km;
                (
                    vec![shape_sort(lang, name), size(across, true, lang)],
                    shape_article(lang, name),
                )
            }
            Away::Space => return None,
        };
        let sub = lines.remove(0);
        Some(json!({
            "title": away.name(lang), "sub": sub, "lines": lines, "article": article,
        }))
    }

    /// What is known of a place of the world shown, the camera height it is seen well
    /// from with it (km there).
    pub(crate) fn world_place(&self, index: usize) -> Option<Value> {
        let lang = self.lang;
        let world = self.world()?;
        let place = world_names::places(world).get(index)?;
        let kind = lang
            .text(&format!("world-kind-{}", place.kind.code()))
            .to_owned();
        let mut lines = Vec::new();
        if place.kind.is_landing() {
            let day = world_facts::day(place.origin, lang);
            lines.push(lang.format("world-landed", &[("day", day.into())]));
        } else {
            let across = f64::from(place.across_km);
            let across = if across >= 10.0 {
                whole(across.round(), lang)
            } else {
                decimal(across, 1, lang)
            };
            let across = lang.format("space-km", &[("count", across.into())]);
            lines.push(lang.format("world-across", &[("distance", across.into())]));
            if !place.origin.is_empty() {
                lines.push(lang.format("world-named-after", &[("origin", place.origin.into())]));
            }
        }
        lines.push(format!("{:.2}, {:.2}", place.lat, place.lon));
        let half_tan = fov::half_tan();
        let altitude = if place.kind.is_landing() {
            LANDING_ALTITUDE_KM
        } else {
            f64::from(place.across_km) / FILLS / (2.0 * half_tan)
        };
        let altitude = altitude
            .max(near_km(world))
            .min(FIRST_ALTITUDE_KM * self.scale_there());
        Some(json!({
            "k": "world", "index": index, "title": place.name, "sub": kind, "lines": lines,
            "lat": place.lat, "lon": place.lon, "alt": altitude,
            "article": place.article(lang),
        }))
    }

    /// Picks a place of the world shown (its ring shows), and flies there if asked to; or
    /// lets go of it. Answers what is known of it.
    pub(crate) fn go_to_place(&mut self, index: Option<usize>, fly: bool) -> Option<Value> {
        // One found on another world may be picked after leaving it.
        let known = |index: &usize| {
            let world = self.world();
            world.is_some_and(|world| *index < world_names::places(world).len())
        };
        let index = index.filter(known);
        self.worlds.picked = index;
        self.gathered = None;
        self.changed = true;
        let place = self.world_place(index?)?;
        if fly {
            let at = |key: &str| place[key].as_f64();
            self.fly_to(at("lat")?, at("lon")?, at("alt")? / self.scale_there());
            self.pin = None;
        }
        Some(place)
    }

    /// The smallest named place round (`lat`, `lon`), landing sites aside.
    fn world_place_round(&self, lat: f64, lon: f64) -> Option<usize> {
        let world = self.world()?;
        let scale = world.scale();
        world_names::places(world)
            .iter()
            .enumerate()
            .filter(|(_, place)| {
                let away_km = haversine_km((lat, lon), (place.lat, place.lon)) * scale;
                !place.kind.is_landing() && away_km < f64::from(place.across_km) / 2.0
            })
            .min_by(|(_, a), (_, b)| a.across_km.total_cmp(&b.across_km))
            .map(|(index, _)| index)
    }

    /// What a finger held at (`lat`, `lon`) picks: the place it is in, and the ground's
    /// height there.
    pub(crate) fn world_pick(&mut self, lat: f64, lon: f64) -> Value {
        const ZOOM: u8 = 14;
        let metres = self.cache.loaded_elevation_m(lat, lon, ZOOM);
        let metres = metres
            .filter(|_| self.layers.relief)
            .map(|metres| f64::from(metres) * self.scale_there());
        json!({
            "world": true, "lat": lat, "lon": lon, "elevation_m": metres,
            "place": self.world_place_round(lat, lon),
        })
    }

    /// The places of the world shown by a name, answered as a search is.
    pub(crate) fn search_world(&mut self, typed: &str) {
        let found = self.world().map_or_else(Vec::new, |world| {
            let places = world_names::places(world);
            world_names::search(world, typed)
                .into_iter()
                .take(MOST_FOUND)
                .map(|index| {
                    let place = &places[index];
                    let kind = self
                        .lang
                        .text(&format!("world-kind-{}", place.kind.code()))
                        .to_owned();
                    json!({
                        "name": format!("{}, {kind}", place.name), "lat": place.lat,
                        "lon": place.lon, "alt": 0.0, "place": index,
                    })
                })
                .collect()
        });
        let answer = json!({ "query": typed, "results": found });
        self.messages.push(answer.to_string());
    }

    /// Whose maps, heights, names or shape the world shown is.
    pub(crate) fn world_credits(&self) -> Option<String> {
        Some(match self.worlds.away? {
            Away::Globe(body) => {
                [maps::credit(body).unwrap_or_default(), world_names::CREDIT].join("\n")
            }
            Away::Shape(name) => shape_credit(name).to_owned(),
            Away::Space => Self::space_credit(),
        })
    }

    /// What lies over the world shown, for the scene.
    pub(crate) fn seen_world(&self) -> Option<Seen> {
        let unix = self.scene_unix();
        Some(match self.worlds.away? {
            Away::Globe(body) => Seen::Globe {
                body,
                names: self.worlds.look.names,
                landings: self.worlds.look.landings,
                picked: self.worlds.picked,
                sun: (self.worlds.look.sunlight)
                    .then(|| WorldSky::over(body, unix).map(|sky| sky.sun))
                    .flatten(),
            },
            Away::Shape(name) => Seen::Shape {
                name,
                sun: (self.worlds.look.sunlight)
                    .then(|| towards_sun(name, unix))
                    .flatten(),
            },
            // It draws its own (`draw_space`).
            Away::Space => return None,
        })
    }

    /// The world shown and its heights for a link; none for the Earth.
    pub(crate) fn world_of_link(&self) -> Option<String> {
        self.worlds.away.map(Away::id)
    }

    /// The host's tick while a small world is shown: it is all triangles over a black
    /// frame, so the render worker has nothing to do.
    pub(crate) fn tick_shape(&mut self) -> bool {
        self.tiles_arrived.store(false, Ordering::Release);
        self.motion_frame = false;
        if !std::mem::take(&mut self.changed) {
            return false;
        }
        let (nearest, farthest) = SHAPE_ALTITUDES_KM;
        self.cam.alt = self.cam.alt.clamp(nearest, farthest);
        let scene = self.gather();
        let shown = Shown {
            basis: self.cam.basis(self.aspect()),
            rect: self.rect(),
            alt_km: self.cam.alt,
        };
        self.drawn = scene::draw(&scene, &shown.basis, shown.alt_km, &self.cache, None);
        self.shown = Some(shown);
        let side = |pixels: usize| pixels.div_ceil(SHAPE_FRAME_SHARE);
        let (width, height) = (side(self.width), side(self.height));
        self.frame = Frame {
            width,
            height,
            pixels: [0, 0, 0, 255].repeat(width * height),
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::globe;

    fn answer(g: &mut Globe, name: &str, args: &str) -> Value {
        serde_json::from_str(&g.call(name, args).unwrap_or_default()).unwrap_or(Value::Null)
    }

    /// Mars is shown from its own first look; the Earth's camera and layers wait.
    #[test]
    fn the_earth_waits_while_another_world_is_shown() {
        let mut g = globe();
        (g.cam.lat, g.cam.lon, g.cam.alt) = (46.6, 8.0, 30.0);
        g.call("set_layers", r#"{"aircraft":true}"#);
        assert_eq!(answer(&mut g, "world", r#"{"id":"mars"}"#)["ok"], true);
        assert_eq!(g.world(), Some(Body::Mars));
        assert_eq!(g.layers.basemap, Provider::Worlds);
        assert!(g.layers.relief && !g.layers.aircraft);
        // What is switched meanwhile is the Earth's.
        let layers = answer(&mut g, "set_layers", r#"{"aircraft":false,"radar":true}"#);
        assert_eq!(
            (&layers["radar"], &layers["aircraft"]),
            (&json!(true), &json!(false))
        );
        assert!(!g.layers.radar);
        // Heights are told in km there.
        let told = answer(&mut g, "camera", "")["alt"].as_f64().unwrap();
        assert!((told - g.cam.alt * Body::Mars.scale()).abs() < 1e-6);
        let view = answer(&mut g, "view", "");
        assert_eq!(
            (&view["name"], &view["world"]),
            (&json!("Mars"), &json!("mars"))
        );
        assert!(g.credits().contains("IAU"), "{}", g.credits());
        assert_eq!(answer(&mut g, "world", r#"{"id":"nowhere"}"#)["ok"], false);
        assert_eq!(answer(&mut g, "world", r#"{"id":"earth"}"#)["ok"], true);
        assert_eq!((g.cam.lat, g.cam.alt), (46.6, 30.0));
        assert!(g.layers.radar && g.layers.basemap == Provider::Satellite);
    }

    #[test]
    fn worlds_with_air_show_it_and_their_sunset() {
        let mut g = globe();
        assert!(g.go_to_world("moon") && !g.air_there());
        assert_eq!(answer(&mut g, "world_layers", "")["has_air"], false);
        assert!(g.go_to_world("mars") && g.air_there());
        assert_eq!(
            answer(&mut g, "world_layers", r#"{"air":false}"#)["air"],
            false
        );
        assert!(!g.air_there());
        // The Earth has its own switch.
        assert!(g.atmosphere);
        (g.cam.lat, g.cam.lon) = (-13.6, -59.0);
        let secs = answer(&mut g, "world_sunset", "")["secs"].as_f64().unwrap();
        assert!((0.0..90_000.0).contains(&secs), "{secs}");
        assert!(g.cam.tilt > 70.0 && g.cam.alt < 10.0);
        let (lat, lon) = g.subsolar(Globe::now_unix() + secs);
        let up = globecraft_core::math::ll_to_v3(g.cam.lat, g.cam.lon);
        let sun = globecraft_core::math::ll_to_v3(lat, lon);
        assert!((0.0..0.03).contains(&up.dot(sun)));
        assert!(g.go_to_world("earth"));
        assert_eq!(g.call("world_sunset", ""), None);
    }

    #[test]
    fn a_place_the_world_does_not_have_is_not_picked() {
        let mut g = globe();
        assert!(g.go_to_world("mars") && g.call("world_place", r#"{"index": 17}"#).is_some());
        assert!(g.go_to_world("saturn"));
        assert_eq!(g.call("world_place", r#"{"index": 17}"#), None);
        assert_eq!(g.worlds.picked, None);
        // The names are laid out with what is picked first: the app ended here.
        g.call("refresh", "{}");
    }

    #[test]
    fn a_place_there_is_found_picked_and_linked_to() {
        let mut g = globe();
        g.call("world", r#"{"id":"mars"}"#);
        g.call("search", r#"{"q":"gale"}"#);
        let found: Value = serde_json::from_str(&g.take_message().unwrap()).unwrap();
        let first = &found["results"][0];
        assert_eq!(first["name"], "Gale, Crater");
        let place = answer(
            &mut g,
            "world_place",
            &json!({"index": first["place"]}).to_string(),
        );
        assert_eq!(
            (&place["k"], &place["title"]),
            (&json!("world"), &json!("Gale"))
        );
        let (lat, lon) = (
            place["lat"].as_f64().unwrap(),
            place["lon"].as_f64().unwrap(),
        );
        // A finger on it picks the smallest place round it: here a mountain in the crater.
        let there = g.world_pick(lat, lon)["place"].as_u64().unwrap() as usize;
        let places = world_names::places(Body::Mars);
        let gale = first["place"].as_u64().unwrap() as usize;
        assert!(places[there].across_km <= places[gale].across_km);
        let link = g.share_text();
        assert!(link.contains("world=mars"), "{link}");
        let mut other = globe();
        assert!(other.open_link(link.lines().last().unwrap(), true));
        assert_eq!(other.world(), Some(Body::Mars));
    }

    /// Every small world is drawn, in the middle of the view and within it, and shared.
    #[test]
    fn small_worlds_are_drawn_in_their_shapes() {
        let mut g = globe();
        for name in shapes::NAMES {
            let id = format!("{SHAPE}{name}");
            assert!(g.go_to_world(&id), "{name}");
            assert!(g.tick(), "{name}");
            let part = &g.mesh().parts[0];
            let (mut least, mut most) = ([f32::MAX; 2], [f32::MIN; 2]);
            for at in part.positions.chunks_exact(2) {
                for side in 0..2 {
                    least[side] = least[side].min(at[side]);
                    most[side] = most[side].max(at[side]);
                }
            }
            // The view: 400 x 300 pixels.
            assert!(
                least[0] > 0.0 && most[0] < 400.0,
                "{name}: {least:?} {most:?}"
            );
            assert!(
                least[1] > 0.0 && most[1] < 300.0,
                "{name}: {least:?} {most:?}"
            );
            assert!(most[1] - least[1] > 40.0, "{name}: {least:?} {most:?}");
            let card = g.world_facts().unwrap();
            assert!(!card["sub"].as_str().unwrap().contains("space-"), "{card}");
            assert!(!shape_credit(name).is_empty());
        }
        assert!(!g.tick(), "nothing changed");
        g.pan(30.0, 10.0);
        assert!(g.tick());
        let mut other = globe();
        assert!(other.open_link(g.share_text().lines().last().unwrap(), true));
        assert_eq!(other.shape(), g.shape());
        assert!(g.pick(200.0, 150.0).is_none());
    }

    #[test]
    fn every_world_listed_can_be_shown() {
        let g = globe();
        let list = g.worlds_json();
        assert_eq!(list["now"], "earth");
        for group in list["groups"].as_array().unwrap() {
            assert!(!group["title"].as_str().unwrap().contains('-'), "{group}");
            for world in group["worlds"].as_array().unwrap() {
                let id = world["id"].as_str().unwrap();
                assert!(id == "earth" || Away::parse(id).is_some(), "{id}");
                assert!(!world["name"].as_str().unwrap().is_empty());
            }
        }
    }
}
