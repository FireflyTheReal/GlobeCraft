//! Draws the solar system: stars, orbits, the asteroids' belt, globes lit by the Sun,
//! comets with their tails, and names.
use super::rings::{RingPicture, ring_mesh};
use super::things::{
    COMPANIONS, EARTH, Extra, Heavens, PLANETS, PLUTO, SATURN, Thing, moon_path, planet_of,
    planet_orbits,
};
use crate::app::night::draw::{SHADE, glow};
use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{
    self, Align2, Color32, ColorImage, Painter, Pos2, Rect, Shape, Stroke, TextureHandle,
    TextureId, TextureOptions, vec2,
};
use glam::DVec3;
use globecraft_core::language::Lang;
use globecraft_core::orbits::{Conic, ecliptic_from_celestial};
use globecraft_core::planets::MOONS;
use globecraft_core::rings;
use globecraft_data::small_bodies::{SmallBody, bodies};
use globecraft_render::shape_view::{Placed, shape_corners};
use globecraft_render::space_view::{
    Corner, Globe, KM_PER_AU, SpaceView, globe_corners, ring_corners, sun_map, sun_tilt, sun_turned,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Points along half an orbit.
const ORBIT_STEPS: usize = 110;
/// Open orbits are drawn to this far from the Sun, au.
const FAR_AU: f64 = 60.0;
/// From half this wide on a globe is drawn, not a dot, points.
const GLOBE_FROM: f32 = 2.6;
/// The orbit of what is picked is drawn when the eye is farther from it than this.
const ORBIT_FROM_AU: f64 = 1e-4;
/// A moon is drawn this far from its planet on the screen, and named this far, points.
const MOON_APART: f32 = 5.0;
const MOON_NAMED_APART: f32 = 22.0;
/// Comets are drawn to this magnitude (seen from the Earth), and named to the other.
const COMET_FAINTEST: f64 = 16.0;
const COMET_NAMED: f64 = 12.5;
/// Asteroids are named when the view reaches no farther than this, au.
const ASTEROIDS_NAMED_WITHIN: f64 = 9.0;
/// The belt is worked out again when the time has gone on by this much, days.
const BELT_STEP_DAYS: f64 = 0.4;
/// A tail's length at 1 au from the Sun, au.
const TAIL_AU: f64 = 0.22;
pub(super) const PICKED: Color32 = Color32::from_rgb(255, 196, 84);
pub(super) const COMET: Color32 = Color32::from_rgb(140, 236, 206);
pub(super) const ASTEROID: Color32 = Color32::from_rgb(206, 178, 132);
const STAR_FAINTEST: f32 = 5.6;
/// Half as wide as a globe looks that counts as large, points.
const LARGE: f32 = 14.0;
/// The widest map a globe is drawn with, pixels.
const MOST_ACROSS: u32 = 2_048;

/// Something drawn, to be picked.
struct Drawn {
    thing: Thing,
    at: Pos2,
    half: f32,
}

/// What is shown beside the planets.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shows {
    pub orbits: bool,
    pub names: bool,
    pub asteroids: bool,
    pub comets: bool,
}

#[derive(Default)]
pub(super) struct SpacePainter {
    textures: HashMap<String, Option<TextureHandle>>,
    /// The planets' and the Moon's orbits, and the moons', of a day.
    orbits: Option<(f64, [Conic; 8], Conic)>,
    paths: Option<(f64, Vec<Vec<DVec3>>)>,
    /// Where the asteroids of the table stood on a day.
    belt: Option<(f64, Vec<DVec3>)>,
    /// The Sun's map: of the picture of when, and where the Earth was then.
    sun_map: Option<(f64, TextureHandle, DVec3)>,
    rings: RingPicture,
    drawn: Vec<Drawn>,
    /// The globes drawn: where, half as wide as they are, how far. They hide what is
    /// behind them.
    globes: Vec<(Pos2, f32, f64)>,
    taken: Vec<Rect>,
}

/// Everything a drawing function needs.
pub(super) struct Scene<'a> {
    pub painter: &'a Painter,
    pub view: &'a SpaceView,
    pub heavens: &'a Heavens,
    pub unix: f64,
    pub extra: &'a Extra,
    pub lang: Lang,
    pub shows: Shows,
    /// The Sun's newest picture and when it was taken.
    pub sun: Option<&'a (f64, Arc<image::RgbImage>)>,
    pub picked: Option<&'a Thing>,
    /// How far the eye is from what it looks at, au.
    pub distance: f64,
}

fn mesh_of(corners: &[Corner], texture: Option<TextureId>) -> Shape {
    let mut mesh = texture.map_or_else(Mesh::default, Mesh::with_texture);
    mesh.vertices = (corners.iter())
        .map(|corner| {
            let [red, green, blue, covers] = corner.colour;
            Vertex {
                pos: corner.at,
                uv: if texture.is_some() {
                    Pos2::new(corner.on_map[0], corner.on_map[1])
                } else {
                    egui::epaint::WHITE_UV
                },
                color: Color32::from_rgba_unmultiplied(red, green, blue, covers),
            }
        })
        .collect();
    mesh.indices = (0..mesh.vertices.len() as u32).collect();
    Shape::mesh(mesh)
}

impl SpacePainter {
    /// What a click at `at` means.
    pub(super) fn at(&self, at: Pos2, reach: f32) -> Option<Thing> {
        let near = |one: &Drawn| one.at.distance(at) - one.half;
        // On a globe only what stands on it is nearer than the globe itself.
        (self.drawn.iter())
            .filter(|one| near(one) < reach)
            .min_by(|a, b| {
                let rank = |one: &Drawn| (one.at.distance(at) - reach).max(0.0) + one.half * 0.1;
                rank(a).total_cmp(&rank(b))
            })
            .map(|one| one.thing.clone())
    }

    /// Where something was drawn last, and half as wide as it was.
    pub(super) fn found(&self, thing: &Thing) -> Option<(Pos2, f32)> {
        let one = self.drawn.iter().find(|one| one.thing == *thing)?;
        Some((one.at, one.half))
    }

    pub(super) fn paint(&mut self, scene: &Scene<'_>) {
        self.drawn.clear();
        self.globes.clear();
        self.taken.clear();
        stars(scene);
        self.update(scene);
        if scene.shows.orbits {
            self.planet_lines(scene);
        }
        if scene.shows.asteroids {
            self.belt(scene);
        }
        if let Some(Thing::Small(designation)) = scene.picked
            && let Some(body) = scene.extra.small(designation)
            // From near by its way is too coarse a line, and in the way.
            && scene.distance > ORBIT_FROM_AU
        {
            let line = body.orbit.line(scene.heavens.day, 2 * ORBIT_STEPS, FAR_AU);
            way(scene, &line, DVec3::ZERO, PICKED, 1.7);
        }
        self.globes(scene);
        if scene.shows.comets {
            self.comets(scene);
        }
        if scene.shows.asteroids {
            self.known_asteroids(scene);
        }
        // What is picked is always there, whatever is switched off.
        if let Some(thing @ Thing::Small(designation)) = scene.picked
            && self.found(thing).is_none()
            && let Some(body) = scene.extra.small(designation)
        {
            let place = body.orbit.position_au(scene.heavens.day);
            self.dot(scene, thing, place, 3.4, ASTEROID, true);
        }
        // A globe drawn large needs no ring to be found.
        let picked = scene.picked.and_then(|picked| self.found(picked));
        if let Some((at, half)) = picked.filter(|(_, half)| *half < LARGE) {
            let half = half.max(4.0) + 5.0;
            scene
                .painter
                .circle_stroke(at, half, Stroke::new(1.6, PICKED));
        }
    }

    /// The orbits of the day shown.
    fn update(&mut self, scene: &Scene<'_>) {
        let day = scene.heavens.day;
        if self.orbits.as_ref().is_none_or(|(of, ..)| *of != day) {
            self.orbits = planet_orbits(day).map(|(planets, moon)| (day, planets, moon));
        }
        const PATHS_FOR_DAYS: f64 = 0.02;
        let old = |of: f64| (of - day).abs() > PATHS_FOR_DAYS;
        if self.paths.as_ref().is_none_or(|(of, _)| old(*of)) {
            let paths = (0..MOONS.len()).map(|moon| moon_path(moon, day));
            self.paths = Some((day, paths.collect()));
        }
        let old = |of: f64| (of - day).abs() > BELT_STEP_DAYS;
        if scene.shows.asteroids && self.belt.as_ref().is_none_or(|(of, _)| old(*of)) {
            let places = (bodies().iter().filter(|body| !body.comet))
                .map(|body| body.orbit.position_au(day));
            self.belt = Some((day, places.collect()));
        }
    }

    fn planet_lines(&self, scene: &Scene<'_>) {
        let Some((day, planets, moon)) = &self.orbits else {
            return;
        };
        for (planet, orbit) in planets.iter().enumerate() {
            let thing = Thing::Planet(planet);
            // Its way would run through the globe one looks at.
            let radius = thing.radius_km(scene.extra) / KM_PER_AU;
            let near = scene.heavens.planets[planet].distance(scene.view.eye);
            if scene.view.half_width(radius, near) > LARGE {
                continue;
            }
            let line = orbit.line(*day, ORBIT_STEPS, FAR_AU);
            let [red, green, blue] = thing.colour();
            let picked = scene.picked == Some(&thing);
            let colour = if picked {
                PICKED
            } else {
                Color32::from_rgb(red, green, blue)
            };
            way(
                scene,
                &line,
                DVec3::ZERO,
                colour,
                if picked { 1.7 } else { 1.2 },
            );
        }
        let earth = scene.heavens.planets[EARTH];
        let line = moon.line(*day, ORBIT_STEPS / 2, FAR_AU);
        way(scene, &line, earth, Color32::from_gray(170), 1.1);
    }

    /// The asteroids as dust.
    fn belt(&self, scene: &Scene<'_>) {
        let Some((_, places)) = &self.belt else {
            return;
        };
        // Near a planet the dust says nothing.
        let share = ((scene.distance - 0.03) / 0.5).clamp(0.0, 1.0) as f32;
        if share <= 0.0 {
            return;
        }
        let clip = scene.painter.clip_rect();
        let mut mesh = Mesh::default();
        for (index, place) in places.iter().enumerate() {
            let Some((at, _)) = scene.view.find(*place).filter(|(at, _)| clip.contains(*at)) else {
                continue;
            };
            // The larger ones first in the table.
            let (half, bright) = match index {
                0..200 => (0.9, 0.95),
                200..2_000 => (0.65, 0.7),
                _ => (0.5, 0.5),
            };
            let colour = ASTEROID.gamma_multiply(bright * share);
            mesh.add_colored_rect(Rect::from_center_size(at, vec2(2.0, 2.0) * half), colour);
        }
        scene.painter.add(Shape::mesh(mesh));
    }

    /// The Sun, the planets and their moons, the farther ones first.
    fn globes(&mut self, scene: &Scene<'_>) {
        let things = std::iter::once(Thing::Sun)
            .chain((0..PLANETS.len()).map(Thing::Planet))
            .chain([Thing::Moon])
            .chain((0..MOONS.len()).map(Thing::MoonOf))
            .chain(["1", "4", PLUTO].map(|small| Thing::Small(small.to_owned())))
            .chain((0..COMPANIONS.len()).map(Thing::Companion))
            .chain(Thing::with_shapes().filter(|thing| matches!(thing, Thing::Small(_))));
        let mut there: Vec<(Thing, DVec3, Pos2, f64)> = things
            .filter_map(|thing| {
                let place = scene.heavens.place(&thing, scene.extra);
                let (at, far) = scene.view.find(place)?;
                Some((thing, place, at, far))
            })
            .collect();
        there.sort_by(|a, b| b.3.total_cmp(&a.3));
        // The names of the planets are written before those of their moons.
        let mut names: Vec<(u8, Thing, Pos2, f32)> = Vec::new();
        for (thing, place, at, far) in there {
            let radius = thing.radius_km(scene.extra) / KM_PER_AU;
            let half = scene.view.half_width(radius, far);
            let apart = (thing.goes_round())
                .and_then(|(host, _)| scene.view.find(scene.heavens.place(&host, scene.extra)))
                .map(|(host, _)| host.distance(at));
            if apart.is_some_and(|apart| apart < MOON_APART) && half < GLOBE_FROM {
                continue;
            }
            let small = matches!(thing, Thing::Small(_));
            if small && half < GLOBE_FROM {
                continue;
            }
            if let Thing::MoonOf(moon) = thing {
                self.moon_line(scene, moon, false);
            }
            if half >= GLOBE_FROM {
                self.globes.push((at, half, far));
            }
            if thing == Thing::Sun {
                self.sun(scene, place, at, half);
            } else if half >= GLOBE_FROM {
                self.globe(scene, &thing, place, radius);
            } else {
                let [red, green, blue] = thing.colour();
                let size = match thing {
                    Thing::Planet(_) => 3.2,
                    _ => 2.1,
                };
                let colour = Color32::from_rgb(red, green, blue);
                scene.painter.circle_filled(at, size, colour);
            }
            if let Thing::Planet(planet) = thing {
                for moon in (0..MOONS.len()).filter(|moon| planet_of(*moon) == planet) {
                    self.moon_line(scene, moon, true);
                }
            }
            let rank = match thing {
                _ if Some(&thing) == scene.picked => 0,
                Thing::Sun | Thing::Planet(_) => 1,
                _ => 2,
            };
            if apart.is_none_or(|apart| apart > MOON_NAMED_APART) {
                names.push((rank, thing.clone(), at, half));
            }
            self.drawn.push(Drawn { thing, at, half });
        }
        names.sort_by_key(|name| name.0);
        for (rank, thing, at, half) in names {
            let (size, colour) = if rank == 2 {
                (12.5, Color32::from_gray(205))
            } else {
                (14.0, Color32::WHITE)
            };
            self.name(scene, &thing, at, half, (size, colour));
        }
    }

    /// The half of a moon's way that lies behind its planet, or the one before it.
    fn moon_line(&self, scene: &Scene<'_>, moon: usize, before: bool) {
        if !scene.shows.orbits {
            return;
        }
        let Some((_, paths)) = &self.paths else {
            return;
        };
        let planet = scene.heavens.planets[planet_of(moon)];
        let to_eye = scene.view.eye - planet;
        let reaches = paths[moon][0].length() / to_eye.length();
        // Seen from afar it would be a knot of lines.
        if reaches < 0.004 {
            return;
        }
        let half = paths[moon].split(|place| (place.dot(to_eye) > 0.0) != before);
        for part in half {
            let line: Vec<Pos2> = (part.iter())
                .filter_map(|place| Some(scene.view.find(planet + *place)?.0))
                .collect();
            if line.len() > 1 {
                let stroke = Stroke::new(1.0, Color32::from_white_alpha(62));
                scene.painter.add(Shape::line(line, stroke));
            }
        }
    }

    /// The Sun's map from its newest picture, and how it has turned since.
    fn sun_picture(&mut self, scene: &Scene<'_>) -> Option<(TextureId, glam::DMat3)> {
        // Spots last some weeks.
        const GOOD_FOR_DAYS: f64 = 20.0;
        let (taken, picture) = scene.sun?;
        let days = (scene.unix - taken) / globecraft_core::time::DAY_SECS;
        if days.abs() > GOOD_FOR_DAYS {
            return None;
        }
        if self.sun_map.as_ref().is_none_or(|(of, ..)| of != taken) {
            let (planets, _) = super::things::planets_at(*taken)?;
            let earth = planets[EARTH];
            let map = sun_map(picture, globecraft_data::solar::DISC_SHARE, sun_tilt(earth));
            let size = [map.width() as usize, map.height() as usize];
            let options = TextureOptions {
                wrap_mode: egui::TextureWrapMode::Repeat,
                ..TextureOptions::LINEAR
            };
            let colours = ColorImage::from_rgb(size, map.as_raw());
            let texture = (scene.painter.ctx()).load_texture("space-sun", colours, options);
            self.sun_map = Some((*taken, texture, earth));
        }
        let (_, texture, earth) = self.sun_map.as_ref()?;
        Some((texture.id(), sun_turned(*earth, days)))
    }

    fn sun(&mut self, scene: &Scene<'_>, place: DVec3, at: Pos2, half: f32) {
        let shown = half.max(4.5);
        let reach = shown * 3.2 + 26.0;
        // It dims as it fills the view, or its glow would hide everything.
        let strength = (140.0 / shown).clamp(0.12, 0.85);
        glow(
            scene.painter,
            at,
            (reach, reach),
            0.0,
            ([255, 214, 140], strength),
            &[
                (0.0, 1.0),
                (shown / reach, 0.8),
                (0.55, 0.2),
                (0.75, 0.07),
                (1.0, 0.0),
            ],
        );
        if half < GLOBE_FROM {
            let white = Color32::from_rgb(255, 250, 236);
            scene.painter.circle_filled(at, shown, white);
            return;
        }
        let pictured = self.sun_picture(scene);
        let globe = Globe {
            middle: place,
            radius: super::things::SUN_RADIUS_KM / KM_PER_AU,
            fixed_from_ecliptic: pictured.map_or(glam::DMat3::IDENTITY, |(_, turned)| turned),
            sun: None,
            tone: if pictured.is_some() {
                [1.0; 3]
            } else {
                [1.0, 0.93, 0.76]
            },
            night: 1.0,
            flattening: 0.0,
        };
        let corners = globe_corners(scene.view, &globe);
        let texture = pictured.map(|(texture, _)| texture);
        scene.painter.add(mesh_of(&corners, texture));
    }

    fn globe(&mut self, scene: &Scene<'_>, thing: &Thing, place: DVec3, radius: f64) {
        if let Some(shape) = thing.shape() {
            let placed = Placed {
                middle: place,
                fixed_from_ecliptic: thing.fixed_from_ecliptic(scene.unix),
                tone: thing.colour().map(|channel| f32::from(channel) / 255.0),
                night: 0.035,
            };
            let corners = shape_corners(scene.view, shape, &placed);
            scene.painter.add(mesh_of(&corners, None));
            return;
        }
        let ctx = scene.painter.ctx();
        let texture = (thing.world().or_else(|| {
            // The Earth is drawn by its own map, too.
            (*thing == Thing::Planet(EARTH)).then_some(globecraft_core::body::Body::Earth)
        }))
        .and_then(|world| self.texture(ctx, world.code()));
        let tone = if texture.is_some() {
            [1.0; 3]
        } else {
            thing.colour().map(|channel| f32::from(channel) / 255.0)
        };
        let globe = Globe {
            middle: place,
            radius,
            fixed_from_ecliptic: thing.fixed_from_ecliptic(scene.unix),
            sun: Some(-place.normalize()),
            tone,
            night: 0.035,
            flattening: thing.flattening(),
        };
        let rings = (*thing == Thing::Planet(SATURN)).then(|| {
            let over = |to: DVec3| (globe.fixed_from_ecliptic * to).normalize().z;
            let (eye, sun) = (over(scene.view.eye - place), over(-place));
            let km = rings::TO_KM - rings::FROM_KM;
            let far = (scene.view.eye - place).length();
            let width = scene.view.half_width(km / KM_PER_AU, far);
            let picture = self.rings.of(scene.painter.ctx(), (eye, sun), width);
            ring_corners(scene.view, &globe).map(|corners| ring_mesh(&corners, picture))
        });
        let [behind, before] = rings.map_or([None, None], |rings| rings.map(Some));
        if let Some(behind) = behind {
            scene.painter.add(behind);
        }
        let corners = globe_corners(scene.view, &globe);
        scene.painter.add(mesh_of(&corners, texture));
        if let Some(before) = before {
            scene.painter.add(before);
        }
    }

    fn texture(&mut self, ctx: &egui::Context, code: &str) -> Option<TextureId> {
        let load = || {
            // Radar's colours are not what one sees of Venus: its clouds are.
            let bytes = globecraft_render::space_view::world_picture(code)?;
            let picture = image::load_from_memory(bytes).ok()?;
            // Some graphics cards take no wider ones.
            let picture = if picture.width() > MOST_ACROSS {
                picture.thumbnail(MOST_ACROSS, MOST_ACROSS)
            } else {
                picture
            };
            let picture = picture.into_rgb8();
            let size = [picture.width() as usize, picture.height() as usize];
            let options = TextureOptions {
                wrap_mode: egui::TextureWrapMode::Repeat,
                ..TextureOptions::LINEAR
            };
            let picture = ColorImage::from_rgb(size, picture.as_raw());
            Some(ctx.load_texture(format!("space-{code}"), picture, options))
        };
        let kept = self.textures.entry(code.to_owned()).or_insert_with(load);
        kept.as_ref().map(TextureHandle::id)
    }

    /// The comets that are bright enough, with their tails away from the Sun.
    fn comets(&mut self, scene: &Scene<'_>) {
        for (body, magnitude) in comets_now(scene.heavens, scene.extra) {
            let thing = Thing::Small(body.designation.clone());
            let picked = scene.picked == Some(&thing);
            if magnitude > COMET_FAINTEST && !picked {
                continue;
            }
            let place = body.orbit.position_au(scene.heavens.day);
            if self.found(&thing).is_some() {
                // Its true shape is there.
                continue;
            }
            tail(scene, place, magnitude);
            let named = picked || magnitude < COMET_NAMED;
            self.dot(scene, &thing, place, 2.4, COMET, named);
        }
    }

    /// The asteroids and dwarf planets people know.
    fn known_asteroids(&mut self, scene: &Scene<'_>) {
        let known =
            (bodies().iter()).filter(|body| !body.comet && body.article(Lang::En).is_some());
        for body in known {
            let thing = Thing::Small(body.designation.clone());
            if self.found(&thing).is_some() {
                continue;
            }
            let place = body.orbit.position_au(scene.heavens.day);
            let far = place.length() > 6.0;
            let picked = scene.picked == Some(&thing);
            let named = if far {
                scene.distance > ASTEROIDS_NAMED_WITHIN
            } else {
                scene.distance < ASTEROIDS_NAMED_WITHIN
            };
            let named = picked || named;
            self.dot(scene, &thing, place, 1.9, ASTEROID, named);
        }
    }

    fn dot(
        &mut self,
        scene: &Scene<'_>,
        thing: &Thing,
        place: DVec3,
        size: f32,
        colour: Color32,
        named: bool,
    ) {
        let Some((at, far)) =
            (scene.view.find(place)).filter(|(at, _)| scene.painter.clip_rect().contains(*at))
        else {
            return;
        };
        let hides = |globe: &(Pos2, f32, f64)| globe.0.distance(at) < globe.1 && globe.2 < far;
        if self.globes.iter().any(hides) {
            return;
        }
        scene.painter.circle_filled(at, size, colour);
        if named {
            self.name(scene, thing, at, size, (12.0, colour));
        }
        self.drawn.push(Drawn {
            thing: thing.clone(),
            at,
            half: size,
        });
    }

    fn name(
        &mut self,
        scene: &Scene<'_>,
        thing: &Thing,
        at: Pos2,
        half: f32,
        (size, colour): (f32, Color32),
    ) {
        let picked = scene.picked == Some(thing);
        // What fills the view needs no name; the pane has it.
        if !(scene.shows.names || picked) || half > 260.0 {
            return;
        }
        let colour = if picked { PICKED } else { colour };
        let painter = scene.painter;
        let font = crate::app::fonts::map_font(painter.ctx(), size);
        let words = thing.name(scene.lang, scene.extra);
        let galley = painter.layout_no_wrap(words.clone(), font.clone(), colour);
        let beside = at + vec2(half * 0.72 + 7.0, half * -0.72 - 5.0);
        let place = Align2::LEFT_CENTER.anchor_size(beside, galley.size());
        let room = place.expand2(vec2(4.0, 1.0));
        if !painter.clip_rect().intersects(place)
            || self.taken.iter().any(|taken| taken.intersects(room))
        {
            return;
        }
        self.taken.push(room);
        let shade = painter.layout_no_wrap(words, font, SHADE);
        for (x, y) in [(1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
            painter.galley(place.min + vec2(x, y), shade.clone(), SHADE);
        }
        painter.galley(place.min, galley, colour);
    }
}

/// The comets that have a brightness, with their magnitudes from the Earth at the moment.
pub(super) fn comets_now<'a>(heavens: &Heavens, extra: &'a Extra) -> Vec<(&'a SmallBody, f64)> {
    // Of two orbits of one comet the one in use counts.
    let used = |body: &&SmallBody| {
        let used = extra.small(&body.designation);
        body.comet && used.is_some_and(|used| std::ptr::eq(used, *body))
    };
    let earth = heavens.planets[EARTH];
    let mut comets: Vec<(&SmallBody, f64)> = (bodies().iter())
        .chain(extra.bodies())
        .filter(used)
        .filter_map(|body| {
            let place = body.orbit.position_au(heavens.day);
            Some((body, body.magnitude(place.length(), place.distance(earth))?))
        })
        .collect();
    comets.sort_by(|a, b| a.1.total_cmp(&b.1));
    comets
}

/// A line of places round `middle`; it is stronger where its body has just been.
fn way(scene: &Scene<'_>, places: &[DVec3], middle: DVec3, colour: Color32, width: f32) {
    let half = (places.len() / 2) as f32;
    let clip = scene.painter.clip_rect().expand(400.0);
    let mut before: Option<(Pos2, Color32)> = None;
    for (index, place) in places.iter().enumerate() {
        let here = scene.view.find(middle + *place).map(|(at, _)| {
            // From 1 just behind the body to 0 on the far side and then on ahead of it.
            let from = index as f32 / half;
            let behind = if from <= 1.0 {
                from
            } else {
                (from - 1.0) * 0.35
            };
            (at, colour.gamma_multiply(0.22 + 0.55 * behind))
        });
        if let (Some((from, was)), Some((to, _))) = (before, here)
            && clip.intersects(Rect::from_two_pos(from, to))
        {
            scene
                .painter
                .line_segment([from, to], Stroke::new(width, was));
        }
        before = here;
    }
}

fn tail(scene: &Scene<'_>, place: DVec3, magnitude: f64) {
    let from_sun = place.length();
    if from_sun > 4.0 {
        return;
    }
    let bright = ((13.0 - magnitude) / 9.0).clamp(0.15, 1.0);
    let long = TAIL_AU * bright / from_sun.max(0.3);
    let end = place * (1.0 + long / from_sun);
    let (Some((at, _)), Some((far, _))) = (scene.view.find(place), scene.view.find(end)) else {
        return;
    };
    let along = far - at;
    let across = vec2(-along.y, along.x) * 0.09;
    let mut mesh = Mesh::default();
    let strong = COMET.gamma_multiply(0.5 * bright as f32 + 0.15);
    let none = Color32::TRANSPARENT;
    mesh.colored_vertex(at, strong);
    mesh.colored_vertex(far + across, none);
    mesh.colored_vertex(far - across, none);
    mesh.add_triangle(0, 1, 2);
    scene.painter.add(Shape::mesh(mesh));
}

fn stars(scene: &Scene<'_>) {
    let turned = ecliptic_from_celestial();
    let clip = scene.painter.clip_rect();
    let mut mesh = Mesh::default();
    for star in globecraft_data::night_sky::STARS.iter() {
        if star.magnitude > STAR_FAINTEST {
            continue;
        }
        let Some(at) =
            (scene.view.direction(turned * star.direction)).filter(|at| clip.contains(*at))
        else {
            continue;
        };
        let bright = ((STAR_FAINTEST - star.magnitude) / STAR_FAINTEST).clamp(0.0, 1.2);
        let half = 0.45 + 0.6 * bright;
        let light = (70.0 + 130.0 * bright.min(1.0)) as u8;
        let square = Rect::from_center_size(at, vec2(2.0, 2.0) * half);
        mesh.add_colored_rect(square, Color32::from_gray(light));
    }
    scene.painter.add(Shape::mesh(mesh));
}
