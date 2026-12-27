//! The solar system from outside, as on the desktop (`app/space.rs`): the Sun, the planets
//! and their moons, asteroids and comets where they stand at the time shown. A finger turns
//! the view round what it looks at, two draw it nearer; going down to a world with a map
//! lands on its globe. The globes are painted into the frame, lines and names lie over it.
mod draw;

use crate::worlds::Away;
use crate::{Frame, Globe, Shown};
use emath::Rect;
use glam::DVec3;
use globecraft_core::body::Body;
use globecraft_core::math::ll_to_v3;
use globecraft_core::orbits::Conic;
use globecraft_core::tour::SpaceCam;
use globecraft_data::small_bodies;
use globecraft_render::solar_system::{
    EARTH, Extra, Heavens, PLANETS, SATURN, Thing, facts, search,
};
use globecraft_render::space_paint::GlobeMap;
use globecraft_render::space_view::{KM_PER_AU, SpaceView};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};

/// Its name among the worlds.
pub(crate) const SPACE: &str = "space";
const TURN_DEG_PER_POINT: f64 = 0.3;
const FARTHEST_AU: f64 = 420.0;
const MOST_OVER_DEG: f64 = 89.0;
const FLIGHT_SECS: f64 = 1.8;
/// Something with a disc is seen from so many times its radius when flown to.
const FROM_RADII: f64 = 7.0;
/// Going nearer than so many radii lands on the globe of a world.
const LAND_AT_RADII: f64 = 3.0;
/// An asteroid that is but a dot is seen from this far, au.
const DOT_FROM_AU: f64 = 0.6;
/// The view opened from the Earth takes in the Moon's way.
const EARTH_AND_MOON_AU: f64 = 0.009;
/// Views of the whole: how far from the Sun, au.
const WHOLES_AU: [(f64, &str); 2] = [(5.2, "space-inner"), (82.0, "space-all")];
const MOST_FOUND: usize = 12;
/// While it moves the globes are painted with so many times fewer pixels a side.
const MOVING_SHARE: usize = 2;
const CREDIT: &str = "NASA/JPL Horizons, Small-Body Database; maps: NASA, USGS, ESA, CNSA; \
    shapes: NASA, ESA, JAXA; stars: HYG Database (CC BY-SA 4.0)";

/// A world's map: there once it is read, and none if it cannot be.
type Map = Arc<OnceLock<Option<GlobeMap>>>;

/// On the way from one thing, or distance, to another.
struct Flight {
    gone_secs: f64,
    from: Thing,
    distance: (f64, f64),
    /// Round and over the ecliptic, from and to.
    turns: Option<[(f64, f64); 2]>,
}

/// The view is this high over the ecliptic at first, degrees.
const FIRST_OVER_DEG: f64 = 25.0;

#[derive(Clone, Copy)]
struct Shows {
    orbits: bool,
    names: bool,
    asteroids: bool,
    comets: bool,
}

pub(crate) struct Space {
    /// What the view turns round.
    focus: Thing,
    picked: Option<Thing>,
    /// Where the eye is from there: degrees round the ecliptic and over it, au away.
    along: f64,
    over: f64,
    distance: f64,
    flight: Option<Flight>,
    /// A tour's way from one thing to another: what it leaves, and how far it has come.
    leaving: Option<(Thing, f64)>,
    shows: Shows,
    extra: Extra,
    /// How many comets of these weeks `extra` has.
    comets: usize,
    /// The worlds' maps, read when they are first seen near.
    maps: HashMap<String, Map>,
    /// The planets' and the Moon's orbits of a day; the moons' ways; the asteroids' places.
    orbits: Option<(f64, [Conic; 8], Conic)>,
    paths: Option<(f64, Vec<Vec<DVec3>>)>,
    belt: Option<(f64, Vec<DVec3>)>,
    heavens: Option<(f64, Heavens)>,
    /// What stands on the frame, by `scene::Hit::Thing`'s number.
    drawn: Vec<Thing>,
}

impl Default for Space {
    fn default() -> Self {
        Self {
            focus: Thing::Sun,
            picked: None,
            along: 0.0,
            over: FIRST_OVER_DEG,
            distance: 3.0,
            flight: None,
            leaving: None,
            shows: Shows {
                orbits: true,
                names: true,
                asteroids: true,
                comets: true,
            },
            extra: Extra::default(),
            comets: 0,
            maps: HashMap::new(),
            orbits: None,
            paths: None,
            belt: None,
            heavens: None,
            drawn: Vec::new(),
        }
    }
}

/// Between two far things the view first draws back.
fn draws_back(apart: f64, eased: f64) -> f64 {
    apart * 0.7 * (std::f64::consts::PI * eased).sin().powi(2)
}

impl Space {
    /// What it looks at and from where, as tours keep it.
    pub(crate) fn cam(&self) -> SpaceCam {
        SpaceCam {
            center: self.focus.id(),
            along: self.along,
            over: self.over,
            distance_au: self.distance,
        }
    }

    /// A tour's view, between two things as far as it has come from the one it leaves.
    pub(crate) fn show_view(&mut self, cam: &SpaceCam, leaving: Option<(String, f64)>) {
        (self.flight, self.picked) = (None, None);
        self.focus = Thing::from_id(&cam.center).unwrap_or(Thing::Sun);
        (self.along, self.over) = (cam.along, cam.over);
        self.distance = (cam.distance_au).clamp(self.nearest(&self.focus), FARTHEST_AU);
        self.leaving = leaving.and_then(|(from, u)| Some((Thing::from_id(&from)?, u)));
    }

    /// The nearest the eye may come to something, au.
    fn nearest(&self, thing: &Thing) -> f64 {
        let radius = thing.radius_km(&self.extra) / KM_PER_AU;
        let least = if thing.shape().is_some() { 0.0 } else { 2e-8 };
        (radius * 1.6).max(least)
    }

    /// From how far something is seen well, au; Saturn with its rings, `room` times as far
    /// in a narrow view.
    fn fits(&self, thing: &Thing, room: f64) -> f64 {
        const RINGS_FROM_RADII: f64 = 6.2;
        match thing {
            Thing::Planet(SATURN) => {
                let radii = FROM_RADII.max(RINGS_FROM_RADII * room);
                thing.radius_km(&self.extra) / KM_PER_AU * radii
            }
            Thing::Small(_) if thing.world().is_none() && thing.shape().is_none() => DOT_FROM_AU,
            _ => thing.radius_km(&self.extra) / KM_PER_AU * FROM_RADII,
        }
    }

    fn fly_to(&mut self, thing: Thing, distance: f64) {
        self.leaving = None;
        let from = std::mem::replace(&mut self.focus, thing);
        let nearest = self.nearest(&self.focus);
        self.flight = Some(Flight {
            gone_secs: 0.0,
            from,
            distance: (self.distance, distance.clamp(nearest, FARTHEST_AU)),
            turns: None,
        });
    }

    fn heavens(&mut self, unix: f64) -> Option<Heavens> {
        if self.heavens.as_ref().is_none_or(|(of, _)| *of != unix) {
            self.heavens = Heavens::at(unix).map(|heavens| (unix, heavens));
        }
        self.heavens.as_ref().map(|(_, heavens)| heavens.clone())
    }

    /// Flies to something to see it well: a globe from the side the Sun lights.
    fn visit(&mut self, thing: Thing, unix: f64, room: f64) {
        const BESIDE_SUN_DEG: f64 = 38.0;
        const OVER_DEG: f64 = 14.0;
        let distance = self.fits(&thing, room);
        let place = (self.heavens(unix)).map(|heavens| heavens.place(&thing, &self.extra));
        let shown_near = thing.world().is_some() || thing.shape().is_some();
        let globe = thing != Thing::Sun && (shown_near || !matches!(thing, Thing::Small(_)));
        let north = thing.fixed_from_ecliptic(unix).transpose().z_axis;
        let saturn = thing == Thing::Planet(SATURN);
        self.fly_to(thing, distance);
        let (from_along, from_over) = (self.along, self.over);
        if let (Some(place), true, Some(flight)) = (place, globe, &mut self.flight) {
            let sun = (-place.y).atan2(-place.x).to_degrees();
            // The shorter way round.
            let round = (sun - BESIDE_SUN_DEG - from_along + 540.0).rem_euclid(360.0) - 180.0;
            let along = from_along + round;
            // Saturn from where its rings are lit, and not from their edge.
            let shows = |over: &f64| {
                const LEAST: f64 = 0.22;
                let ((sin, cos), (up, flat)) =
                    (along.to_radians().sin_cos(), over.to_radians().sin_cos());
                let eye = DVec3::new(cos * flat, sin * flat, up).dot(north);
                !saturn || eye * north.dot(-place).signum() > LEAST
            };
            let over = [OVER_DEG, -OVER_DEG, 26.0, -26.0, 40.0, -40.0, 55.0, -55.0];
            let over = over.into_iter().find(shows).unwrap_or(OVER_DEG);
            flight.turns = Some([(from_along, from_over), (along, over)]);
        }
    }

    /// What the view looks at now and from how far; a flight goes on by `dt` seconds.
    fn stand(&mut self, heavens: &Heavens, dt: f64) -> (DVec3, f64) {
        let to = heavens.place(&self.focus, &self.extra);
        let Some(flight) = &mut self.flight else {
            let Some((from, eased)) = &self.leaving else {
                return (to, self.distance);
            };
            let from = heavens.place(from, &self.extra);
            let back = draws_back(from.distance(to), *eased);
            return (from.lerp(to, *eased), self.distance + back);
        };
        flight.gone_secs += dt;
        let part = (flight.gone_secs / FLIGHT_SECS).min(1.0);
        let eased = part * part * part * (part * (part * 6.0 - 15.0) + 10.0);
        if let Some([(along, over), (to_along, to_over)]) = flight.turns {
            let mix = |from: f64, to: f64| from + (to - from) * eased;
            self.along = mix(along, to_along).rem_euclid(360.0);
            self.over = mix(over, to_over);
        }
        let (from_distance, to_distance) = flight.distance;
        if part >= 1.0 {
            self.distance = to_distance;
            self.flight = None;
            return (to, self.distance);
        }
        let from = heavens.place(&flight.from, &self.extra);
        self.distance = from_distance * (to_distance / from_distance).powf(eased)
            + draws_back(from.distance(to), eased);
        (from.lerp(to, eased), self.distance)
    }

    /// The direction from what is looked at to the eye.
    fn out(&self) -> DVec3 {
        let (sin, cos) = self.along.to_radians().sin_cos();
        let (up, flat) = self.over.to_radians().sin_cos();
        DVec3::new(cos * flat, sin * flat, up)
    }
}

impl Globe {
    pub(crate) fn in_space(&self) -> bool {
        self.away() == Some(Away::Space)
    }

    /// Opens the solar system at the world left (`from`), as it was seen, and draws back.
    pub(crate) fn enter_space(&mut self, from: Option<Away>) {
        let thing = match from {
            Some(Away::Globe(world)) => Thing::of_world(world),
            Some(Away::Shape(name)) => {
                Thing::from_id(name).unwrap_or_else(|| Thing::Small(name.to_owned()))
            }
            Some(Away::Space) | None => Thing::Planet(EARTH),
        };
        let unix = self.scene_unix();
        // The view is the narrower the higher the phone is held.
        let room = self.room();
        // The eye stays over the point it is over.
        let turned = thing.fixed_from_ecliptic(unix).transpose();
        let out = turned * ll_to_v3(self.cam.lat, self.cam.lon);
        let radii = 1.0 + self.cam.alt / globecraft_core::EARTH_RADIUS_KM;
        let space = &mut self.space;
        space.along = out.y.atan2(out.x).to_degrees().rem_euclid(360.0);
        space.over = out
            .z
            .clamp(-1.0, 1.0)
            .asin()
            .to_degrees()
            .clamp(-60.0, 60.0);
        space.distance = thing.radius_km(&space.extra) / KM_PER_AU * radii.max(2.0);
        let away = match &thing {
            Thing::Planet(EARTH) | Thing::Moon => EARTH_AND_MOON_AU * room,
            Thing::MoonOf(_) | Thing::Companion(_) => {
                // What it goes round comes into view.
                let host = thing.goes_round().map(|(host, _)| host).unwrap_or_default();
                host.radius_km(&space.extra) / KM_PER_AU * 14.0 * room
            }
            Thing::Planet(_) => space.distance * 9.0,
            _ => space.distance * 4.0,
        };
        space.focus = thing.clone();
        space.picked = Some(thing.clone());
        space.fly_to(thing, away);
    }

    /// How much farther off a view as wide as a square one is.
    fn room(&self) -> f64 {
        (1.0 / self.aspect()).max(1.0)
    }

    /// Leaves for the globe of a world, over the point the eye is over.
    fn land(&mut self, world: Body) {
        let out = self.space.out();
        let over = Thing::of_world(world).fixed_from_ecliptic(self.scene_unix()) * out;
        self.go_to_world(world.code());
        self.cam.lat = over.z.clamp(-1.0, 1.0).asin().to_degrees().clamp(
            -globecraft_core::MAX_CAMERA_LATITUDE_DEG,
            globecraft_core::MAX_CAMERA_LATITUDE_DEG,
        );
        self.cam.lon = over.y.atan2(over.x).to_degrees();
        (self.cam.heading, self.cam.tilt, self.cam.look_up) = (0.0, 0.0, 0.0);
        self.cam.alt = self.first_altitude_km(self.away());
        self.moved();
    }

    /// Back to where the view is over the ecliptic at first.
    pub(crate) fn level_space(&mut self) {
        let space = &mut self.space;
        let distance = space.distance;
        space.fly_to(space.focus.clone(), distance);
        if let Some(flight) = &mut space.flight {
            flight.turns = Some([(space.along, space.over), (space.along, FIRST_OVER_DEG)]);
        }
        self.changed = true;
    }

    /// A finger moved by (`dx`, `dy`) points turns the view.
    pub(crate) fn space_pan(&mut self, dx: f32, dy: f32) {
        let space = &mut self.space;
        space.leaving = None;
        if let Some(flight) = &mut space.flight {
            // The hand has it now.
            flight.turns = None;
        }
        space.along = (space.along - f64::from(dx) * TURN_DEG_PER_POINT).rem_euclid(360.0);
        space.over =
            (space.over + f64::from(dy) * TURN_DEG_PER_POINT).clamp(-MOST_OVER_DEG, MOST_OVER_DEG);
        self.moved();
    }

    /// Two fingers `scale` times farther apart draw it nearer, down to a world's globe.
    pub(crate) fn space_pinch(&mut self, scale: f32) {
        let space = &mut self.space;
        space.leaving = None;
        if let Some(flight) = space.flight.take() {
            space.distance = flight.distance.1;
        }
        let nearest = space.nearest(&space.focus);
        space.distance = (space.distance / f64::from(scale)).clamp(nearest, FARTHEST_AU);
        let radius = space.focus.radius_km(&space.extra) / KM_PER_AU;
        let lands = scale > 1.0 && space.distance < radius * LAND_AT_RADII;
        let world = space.focus.world().filter(|_| lands);
        self.moved();
        if let Some(world) = world {
            self.momentum = None;
            self.land(world);
        }
    }

    /// Sets what the solar system shows (`orbits`, `names`, `asteroids`, `comets`), and
    /// tells it.
    pub(crate) fn space_layers(&mut self, args: &Value) -> Value {
        let shows = &mut self.space.shows;
        for (key, on) in [
            ("orbits", &mut shows.orbits),
            ("names", &mut shows.names),
            ("asteroids", &mut shows.asteroids),
            ("comets", &mut shows.comets),
        ] {
            *on = args[key].as_bool().unwrap_or(*on);
        }
        let shows = *shows;
        self.changed = true;
        json!({
            "orbits": shows.orbits, "names": shows.names,
            "asteroids": shows.asteroids, "comets": shows.comets,
        })
    }

    /// What there is to go to first: `[{"id","name"}]`, the views of the whole, the Sun
    /// and the planets.
    pub(crate) fn space_places(&self) -> Value {
        let wholes = WHOLES_AU
            .iter()
            .map(|(_, key)| json!({ "id": *key, "name": self.lang.text(key) }));
        let planets = (0..PLANETS.len()).map(Thing::Planet);
        let things = std::iter::once(Thing::Sun)
            .chain(planets)
            .chain([Thing::Moon]);
        let named = |thing: Thing| {
            let name = thing.name(self.lang, &self.space.extra);
            json!({ "id": thing.id(), "name": name })
        };
        wholes.chain(things.map(named)).collect()
    }

    /// Picks something of the solar system by its id, or a view of the whole; flies there
    /// if asked to. Without an id what is picked is let go of. Answers what is known of it.
    pub(crate) fn space_go(&mut self, id: &str, fly: bool) -> Option<Value> {
        self.changed = true;
        let room = self.room();
        if let Some((distance, _)) = WHOLES_AU.iter().find(|(_, key)| *key == id) {
            // From above, as maps of it are drawn.
            self.space.over = self.space.over.max(35.0);
            self.space.fly_to(Thing::Sun, distance * room);
            self.space.picked = None;
            return None;
        }
        let known = Thing::from_id(id).filter(|thing| match thing {
            Thing::Small(designation) => self.space.extra.small(designation).is_some(),
            _ => true,
        });
        self.space.picked.clone_from(&known);
        let thing = known?;
        let unix = self.scene_unix();
        if fly {
            self.space.visit(thing.clone(), unix, room);
        }
        self.space_card(&thing, unix)
    }

    /// `{"k":"space","id","title","sub","lines","article","world"}`; `world` can be flown
    /// over.
    pub(crate) fn space_card(&mut self, thing: &Thing, unix: f64) -> Option<Value> {
        let heavens = self.space.heavens(unix)?;
        let (lang, extra) = (self.lang, &self.space.extra);
        let day = |unix: f64| globecraft_core::time::date_utc(unix);
        Some(json!({
            "k": "space", "id": thing.id(), "title": thing.name(lang, extra),
            "sub": facts::kind(thing, lang, extra),
            "lines": facts::lines(thing, lang, (&heavens, extra), None, day),
            "article": thing.article(lang, extra),
            "world": thing.world().map(Body::code),
        }))
    }

    /// What a finger picks by its number on the frame.
    pub(crate) fn space_thing(&self, index: usize) -> Option<&Thing> {
        self.space.drawn.get(index)
    }

    /// The things of the solar system by a name, answered as a search is.
    pub(crate) fn search_space(&mut self, typed: &str) {
        let (lang, extra) = (self.lang, &self.space.extra);
        let found: Vec<Value> = search(typed, lang, extra)
            .into_iter()
            .take(MOST_FOUND)
            .map(|thing| {
                let words = [thing.name(lang, extra), facts::kind(&thing, lang, extra)];
                json!({
                    "name": words.join(", "), "lat": 0.0, "lon": 0.0, "alt": 0.0,
                    "thing": thing.id(),
                })
            })
            .collect();
        let answer = json!({ "query": typed, "results": found });
        self.messages.push(answer.to_string());
    }

    /// What the view is named after: what it turns round, seen near; else the whole.
    pub(crate) fn space_name(&self) -> String {
        const NEAR_RADII: f64 = 40.0;
        let space = &self.space;
        let radius = space.focus.radius_km(&space.extra) / KM_PER_AU;
        if space.distance < radius * NEAR_RADII {
            return space.focus.name(self.lang, &space.extra);
        }
        self.lang.text("space-title").to_owned()
    }

    /// Whether a map is still being read.
    pub(crate) fn space_reads(&self) -> bool {
        self.in_space() && self.space.maps.values().any(|map| map.get().is_none())
    }

    pub(crate) fn space_credit() -> String {
        CREDIT.to_owned()
    }

    /// The view as it stands, after `dt` more seconds of a flight.
    fn space_view(&mut self, dt: f64) -> Option<(SpaceView, Heavens)> {
        let heavens = self.space.heavens(self.scene_unix())?;
        let (target, distance) = self.space.stand(&heavens, dt);
        let (along, over) = (self.space.along, self.space.over);
        let view = SpaceView::new(target, distance, along, over, self.rect());
        Some((view, heavens))
    }

    /// Lines, dots and names over the frame, as the view stands.
    pub(crate) fn draw_space(&mut self) {
        if let Some((view, heavens)) = self.space_view(0.0) {
            self.drawn = self.space.draw(&view, &heavens, (self.scale, self.lang));
        }
    }

    /// The host's tick while the solar system is shown.
    pub(crate) fn tick_space(&mut self, dt: f64) -> bool {
        let comets = small_bodies::last_comets();
        if comets.len() != self.space.comets {
            self.space.comets = comets.len();
            self.space.extra.add(comets.to_vec());
            self.changed = true;
        }
        self.ask_for_comets();
        // A map that was read, or the comets.
        self.changed |= self.tiles_arrived.swap(false, Ordering::AcqRel);
        let moving = self.moving(std::time::Instant::now()) || self.space.flight.is_some();
        if !(self.changed || self.motion_frame && !moving) {
            return false;
        }
        self.changed = false;
        self.motion_frame = moving;
        // With less motion a flight is over at once.
        let dt = if self.jumps { FLIGHT_SECS } else { dt };
        let Some((view, heavens)) = self.space_view(dt) else {
            return false;
        };
        // The way of a flight, frame by frame.
        self.changed = self.space.flight.is_some();
        let share = if moving { MOVING_SHARE } else { 1 };
        let (width, height) = (self.width.div_ceil(share), self.height.div_ceil(share));
        let runtime = &self.runtime;
        let arrived = &self.tiles_arrived;
        let pixels = (self.space).paint(&view, &heavens, (width, height), |code, map| {
            let arrived = arrived.clone();
            runtime.handle().spawn_blocking(move || {
                let bytes = globecraft_render::space_view::world_picture(&code);
                let picture = bytes.and_then(|bytes| image::load_from_memory(bytes).ok());
                map.get_or_init(|| picture.map(|picture| GlobeMap::new(picture.into_rgb8())));
                arrived.store(true, Ordering::Release);
            });
        });
        self.drawn = (self.space).draw(&view, &heavens, (self.scale, self.lang));
        self.frame = Frame {
            width,
            height,
            pixels,
        };
        let rect: Rect = self.rect();
        self.shown = Some(Shown {
            basis: self.cam.basis(self.aspect()),
            rect,
            alt_km: self.cam.alt,
        });
        true
    }
}
