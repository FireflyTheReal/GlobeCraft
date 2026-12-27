//! What the solar system looks like: stars, dust and globes in the frame's pixels; orbits,
//! dots, comets' tails and names over them.
use super::{Map, Space};
use crate::mesh::{Mesh, Rgba, faded};
use crate::scene::{Drawn, Hand, Hit, Name};
use emath::{Pos2, Rect, vec2};
use glam::DVec3;
use globecraft_core::language::Lang;
use globecraft_core::orbits::ecliptic_from_celestial;
use globecraft_core::planets::MOONS;
use globecraft_data::small_bodies::bodies;
use globecraft_render::shape_view::{Placed, shape_corners};
use globecraft_render::solar_system::{
    COMPANIONS, EARTH, Heavens, PLANETS, PLUTO, SATURN, SUN_RADIUS_KM, Thing, comets_now,
    moon_path, planet_of, planet_orbits,
};
use globecraft_render::space_paint::{Painted, paint_globes};
use globecraft_render::space_view::{Globe, KM_PER_AU, SpaceView};
use std::sync::{Arc, OnceLock};

/// Points along half an orbit, and how many of its pieces are of one strength.
const ORBIT_STEPS: usize = 110;
const OF_ONE_STRENGTH: usize = 6;
/// Open orbits are drawn to this far from the Sun, au.
const FAR_AU: f64 = 60.0;
/// From half this wide on a globe is drawn, not a dot, points.
const GLOBE_FROM: f32 = 2.6;
/// Half as wide as a globe looks that counts as large, points.
const LARGE: f32 = 14.0;
/// The orbit of what is picked is drawn when the eye is farther from it than this.
const ORBIT_FROM_AU: f64 = 1e-4;
/// A moon is drawn this far from its planet on the screen, and named this far, points.
const MOON_APART: f32 = 5.0;
const MOON_NAMED_APART: f32 = 24.0;
/// Comets are drawn to this magnitude (seen from the Earth), and named to the other.
const COMET_FAINTEST: f64 = 16.0;
const COMET_NAMED: f64 = 12.5;
/// Asteroids are named when the view reaches no farther than this, au.
const ASTEROIDS_NAMED_WITHIN: f64 = 9.0;
/// ...nor nearer: beside a planet they are but a few of the dots behind it.
const ASTEROIDS_NAMED_FROM: f64 = 0.05;
/// The belt is worked out again when the time has gone on by this much, days; the moons'
/// ways after this much.
const BELT_STEP_DAYS: f64 = 0.4;
const PATHS_STEP_DAYS: f64 = 0.02;
/// A tail's length at 1 au from the Sun, au.
const TAIL_AU: f64 = 0.22;
const STAR_FAINTEST: f32 = 5.6;
const NIGHT_SHARE: f32 = 0.035;
/// A globe half as wide as this share of the view has its name at the top already.
const NAMED_TO_SHARE: f32 = 0.28;
const PICKED: Rgba = [255, 196, 84, 255];
const COMET: Rgba = [140, 236, 206, 255];
const ASTEROID: Rgba = [206, 178, 132, 255];
const GREY: Rgba = [170, 170, 170, 255];
const SUN_GLOW: [f32; 3] = [255.0, 214.0, 140.0];

/// A globe or dot that is seen: its place, half as wide as it is, how far away.
struct Seen {
    thing: Thing,
    place: DVec3,
    at: Pos2,
    half: f32,
    far: f64,
}

fn tone(thing: &Thing) -> [f32; 3] {
    thing.colour().map(|channel| f32::from(channel) / 255.0)
}

fn dot_colour(thing: &Thing) -> Rgba {
    let [red, green, blue] = thing.colour();
    [red, green, blue, 255]
}

impl Space {
    /// The Sun, the planets, their moons and the shapes known, the farthest first.
    fn seen(&self, view: &SpaceView, heavens: &Heavens) -> Vec<Seen> {
        let things = std::iter::once(Thing::Sun)
            .chain((0..PLANETS.len()).map(Thing::Planet))
            .chain([Thing::Moon])
            .chain((0..MOONS.len()).map(Thing::MoonOf))
            .chain(["1", "4", PLUTO].map(|small| Thing::Small(small.to_owned())))
            .chain((0..COMPANIONS.len()).map(Thing::Companion))
            .chain(Thing::with_shapes().filter(|thing| matches!(thing, Thing::Small(_))));
        let mut seen: Vec<Seen> = things
            .filter_map(|thing| {
                let place = heavens.place(&thing, &self.extra);
                let (at, far) = view.find(place)?;
                let radius = thing.radius_km(&self.extra) / KM_PER_AU;
                let half = view.half_width(radius, far);
                // Asteroids with a shape are dots like the others from far off.
                (half >= GLOBE_FROM || !matches!(thing, Thing::Small(_))).then_some(Seen {
                    thing,
                    place,
                    at,
                    half,
                    far,
                })
            })
            .collect();
        seen.sort_by(|a, b| b.far.total_cmp(&a.far));
        seen
    }

    /// The frame's pixels: stars, the asteroids as dust, the Sun's glow and the globes.
    /// `read` fetches a world's map, which is there at a later frame.
    pub(super) fn paint(
        &mut self,
        view: &SpaceView,
        heavens: &Heavens,
        (width, height): (usize, usize),
        read: impl Fn(String, Map),
    ) -> Vec<u8> {
        let mut pixels = [0, 0, 0, 255].repeat(width * height);
        let rect = view.rect();
        let scale = width as f32 / rect.width();
        let mut canvas = Canvas {
            pixels: &mut pixels,
            width,
            height,
            corner: rect.min,
            scale,
        };
        canvas.stars(view);
        if self.shows.asteroids {
            let old = |of: f64| (of - heavens.day).abs() > BELT_STEP_DAYS;
            if self.belt.as_ref().is_none_or(|(of, _)| old(*of)) {
                let places = (bodies().iter().filter(|body| !body.comet))
                    .map(|body| body.orbit.position_au(heavens.day));
                self.belt = Some((heavens.day, places.collect()));
            }
            // Near a planet the dust says nothing.
            let share = ((self.distance - 0.03) / 0.5).clamp(0.0, 1.0) as f32;
            if let Some((_, places)) = self.belt.as_ref().filter(|_| share > 0.0) {
                canvas.belt(view, places, share);
            }
        }
        let seen = self.seen(view, heavens);
        if let Some(sun) = seen.iter().find(|one| one.thing == Thing::Sun) {
            canvas.glow(sun.at, sun.half.max(4.5));
        }
        let unix = globecraft_core::orbits::unix_of_day(heavens.day);
        let globes: Vec<(Globe, Option<Map>, bool)> = (seen.iter())
            .filter(|one| one.half >= GLOBE_FROM && one.thing.shape().is_none())
            .map(|one| {
                let thing = &one.thing;
                let is_sun = *thing == Thing::Sun;
                let world = thing.world().filter(|_| !is_sun);
                let map = world.map(|world| {
                    let code = world.code().to_owned();
                    let map = self.maps.entry(code.clone()).or_insert_with(|| {
                        let map = Arc::new(OnceLock::new());
                        read(code, map.clone());
                        map
                    });
                    map.clone()
                });
                let mapped = map
                    .as_ref()
                    .is_some_and(|map| matches!(map.get(), Some(Some(_))));
                let radius_km = if is_sun {
                    SUN_RADIUS_KM
                } else {
                    thing.radius_km(&self.extra)
                };
                let globe = Globe {
                    middle: one.place,
                    radius: radius_km / KM_PER_AU,
                    flattening: thing.flattening(),
                    fixed_from_ecliptic: thing.fixed_from_ecliptic(unix),
                    sun: (!is_sun).then(|| -one.place.normalize()),
                    tone: match (is_sun, mapped) {
                        (true, _) => [1.0, 0.93, 0.76],
                        (_, true) => [1.0; 3],
                        _ => tone(thing),
                    },
                    night: if is_sun { 1.0 } else { NIGHT_SHARE },
                };
                (globe, map, *thing == Thing::Planet(SATURN))
            })
            .collect();
        let painted: Vec<Painted<'_>> = globes
            .iter()
            .map(|(globe, map, has_rings)| Painted {
                globe: *globe,
                map: map.as_ref().and_then(|map| map.get()?.as_ref()),
                has_rings: *has_rings,
            })
            .collect();
        paint_globes(view, &painted, width, scale, &mut pixels);
        pixels
    }

    /// What lies over the frame, for a screen of so many pixels a point.
    pub(super) fn draw(
        &mut self,
        view: &SpaceView,
        heavens: &Heavens,
        (scale, lang): (f32, Lang),
    ) -> Drawn {
        self.update_ways(heavens.day);
        let seen = self.seen(view, heavens);
        self.drawn.clear();
        let mut pen = Pen {
            view,
            rect: view.rect(),
            globes: (seen.iter())
                .filter(|one| one.half >= GLOBE_FROM)
                .map(|one| (one.at, one.half, one.far))
                .collect(),
            out: Drawn {
                mesh: Mesh::new(scale),
                ..Drawn::default()
            },
        };
        if self.shows.orbits {
            self.planet_ways(&mut pen, heavens);
            self.moon_ways(&mut pen, heavens);
        }
        if let Some(Thing::Small(designation)) = &self.picked
            && let Some(body) = self.extra.small(designation)
            && self.distance > ORBIT_FROM_AU
        {
            let line = body.orbit.line(heavens.day, 2 * ORBIT_STEPS, FAR_AU);
            pen.way(&line, DVec3::ZERO, PICKED, 1.7);
        }
        self.globes(&mut pen, heavens, seen, lang);
        if self.shows.comets {
            self.comets(&mut pen, heavens);
        }
        if self.shows.asteroids {
            self.asteroids(&mut pen, heavens, lang);
        }
        // What is picked is always there, whatever is switched off.
        if let Some(thing) = self.picked.clone()
            && let Thing::Small(designation) = &thing
            && !self.drawn.contains(&thing)
            && let Some(body) = self.extra.small(designation)
        {
            let (place, name) = (body.orbit.position_au(heavens.day), body.title().to_owned());
            self.dot(&mut pen, (thing, name), place, (3.4, ASTEROID), true);
        }
        pen.out
    }

    /// The orbits of the day shown.
    fn update_ways(&mut self, day: f64) {
        if self.orbits.as_ref().is_none_or(|(of, ..)| *of != day) {
            self.orbits = planet_orbits(day).map(|(planets, moon)| (day, planets, moon));
        }
        let old = |of: f64| (of - day).abs() > PATHS_STEP_DAYS;
        if self.paths.as_ref().is_none_or(|(of, _)| old(*of)) {
            let paths = (0..MOONS.len()).map(|moon| moon_path(moon, day));
            self.paths = Some((day, paths.collect()));
        }
    }

    fn planet_ways(&self, pen: &mut Pen<'_>, heavens: &Heavens) {
        let Some((day, planets, moon)) = &self.orbits else {
            return;
        };
        for (planet, orbit) in planets.iter().enumerate() {
            let thing = Thing::Planet(planet);
            // Its way would run through the globe one looks at.
            let radius = thing.radius_km(&self.extra) / KM_PER_AU;
            let near = heavens.planets[planet].distance(pen.view.eye);
            if pen.view.half_width(radius, near) > LARGE {
                continue;
            }
            let line = orbit.line(*day, ORBIT_STEPS, FAR_AU);
            let picked = self.picked.as_ref() == Some(&thing);
            let look = if picked {
                (PICKED, 1.7)
            } else {
                (dot_colour(&thing), 1.2)
            };
            pen.way(&line, DVec3::ZERO, look.0, look.1);
        }
        let line = moon.line(*day, ORBIT_STEPS / 2, FAR_AU);
        pen.way(&line, heavens.planets[EARTH], GREY, 1.1);
    }

    fn moon_ways(&self, pen: &mut Pen<'_>, heavens: &Heavens) {
        let Some((_, paths)) = &self.paths else {
            return;
        };
        for (moon, path) in paths.iter().enumerate() {
            let planet = heavens.planets[planet_of(moon)];
            // Seen from afar it would be a knot of lines.
            if path[0].length() / (pen.view.eye - planet).length() < 0.004 {
                continue;
            }
            let places = path.iter().map(|place| planet + *place);
            pen.line(places, 1.0, [255, 255, 255, 70]);
        }
    }

    fn globes(&mut self, pen: &mut Pen<'_>, heavens: &Heavens, seen: Vec<Seen>, lang: Lang) {
        let unix = globecraft_core::orbits::unix_of_day(heavens.day);
        // The planets are named before their moons, what is picked first of all.
        let mut names: Vec<(u8, String, Pos2, f32)> = Vec::new();
        for one in seen {
            let Seen {
                thing,
                place,
                at,
                half,
                far,
            } = one;
            let apart = (thing.goes_round())
                .and_then(|(host, _)| pen.view.find(heavens.place(&host, &self.extra)))
                .map(|(host, _)| host.distance(at));
            if apart.is_some_and(|apart| apart < MOON_APART) && half < GLOBE_FROM {
                continue;
            }
            if pen.hidden(at, far) || !pen.rect.expand(half).contains(at) {
                continue;
            }
            if let Some(shape) = thing.shape().filter(|_| half >= GLOBE_FROM) {
                let placed = Placed {
                    middle: place,
                    fixed_from_ecliptic: thing.fixed_from_ecliptic(unix),
                    tone: tone(&thing),
                    night: NIGHT_SHARE,
                };
                pen.triangles(&shape_corners(pen.view, shape, &placed));
            } else if half < GLOBE_FROM {
                let size = match thing {
                    Thing::Sun => 4.5,
                    Thing::Planet(_) => 3.2,
                    _ => 2.1,
                };
                let colour = if thing == Thing::Sun {
                    [255, 250, 236, 255]
                } else {
                    dot_colour(&thing)
                };
                pen.out.mesh.disc(at, size, colour);
            }
            let is_picked = self.picked.as_ref() == Some(&thing);
            let rank = match thing {
                _ if is_picked => 0,
                Thing::Sun | Thing::Planet(_) => 1,
                _ => 2,
            };
            if is_picked && half < LARGE {
                pen.ring(at, half.max(4.0) + 5.0);
            }
            let wanted = self.shows.names || is_picked;
            let small = half < pen.rect.size().min_elem() * NAMED_TO_SHARE;
            if wanted && small && apart.is_none_or(|apart| apart > MOON_NAMED_APART) {
                names.push((rank, thing.name(lang, &self.extra), at, half));
            }
            pen.hit(at, self.drawn.len());
            // The whole of a large globe can be touched.
            if half > LARGE {
                for turn in 0..8 {
                    let out = emath::Vec2::angled(turn as f32 * std::f32::consts::FRAC_PI_4);
                    pen.hit(at + out * half * 0.6, self.drawn.len());
                }
            }
            self.drawn.push(thing);
        }
        names.sort_by_key(|name| name.0);
        for (rank, name, at, half) in names {
            pen.name(name, at, half, rank == 0);
        }
    }

    /// The comets that are bright enough, with their tails away from the Sun.
    fn comets(&mut self, pen: &mut Pen<'_>, heavens: &Heavens) {
        let comets: Vec<_> = comets_now(heavens, &self.extra)
            .into_iter()
            .map(|(body, magnitude)| {
                let thing = Thing::Small(body.designation.clone());
                let place = body.orbit.position_au(heavens.day);
                (thing, body.title().to_owned(), place, magnitude)
            })
            .collect();
        for (thing, name, place, magnitude) in comets {
            let picked = self.picked.as_ref() == Some(&thing);
            // Its true shape may be there already.
            if magnitude > COMET_FAINTEST && !picked || self.drawn.contains(&thing) {
                continue;
            }
            pen.tail(place, magnitude);
            let named = picked || magnitude < COMET_NAMED && self.shows.names;
            self.dot(pen, (thing, name), place, (2.4, COMET), named);
        }
    }

    /// The asteroids and dwarf planets people know.
    fn asteroids(&mut self, pen: &mut Pen<'_>, heavens: &Heavens, lang: Lang) {
        let known =
            (bodies().iter()).filter(|body| !body.comet && body.article(Lang::En).is_some());
        for body in known {
            let thing = Thing::Small(body.designation.clone());
            if self.drawn.contains(&thing) {
                continue;
            }
            let place = body.orbit.position_au(heavens.day);
            let named = if place.length() > 6.0 {
                self.distance > ASTEROIDS_NAMED_WITHIN
            } else {
                (ASTEROIDS_NAMED_FROM..ASTEROIDS_NAMED_WITHIN).contains(&self.distance)
            };
            let picked = self.picked.as_ref() == Some(&thing);
            let named = picked || named && self.shows.names;
            let name = thing.name(lang, &self.extra);
            self.dot(pen, (thing, name), place, (1.9, ASTEROID), named);
        }
    }

    fn dot(
        &mut self,
        pen: &mut Pen<'_>,
        (thing, name): (Thing, String),
        place: DVec3,
        (size, colour): (f32, Rgba),
        named: bool,
    ) {
        let seen = pen.view.find(place);
        let Some((at, far)) = seen.filter(|(at, _)| pen.rect.contains(*at)) else {
            return;
        };
        if pen.hidden(at, far) {
            return;
        }
        pen.out.mesh.disc(at, size, colour);
        let picked = self.picked.as_ref() == Some(&thing);
        if picked {
            pen.ring(at, 9.0);
        }
        if named {
            pen.name(name, at, size, picked);
        }
        pen.hit(at, self.drawn.len());
        self.drawn.push(thing);
    }
}

/// Draws lines, dots and names of a view.
struct Pen<'a> {
    view: &'a SpaceView,
    rect: Rect,
    /// The globes: where, half as wide as they are, how far. They hide what is behind them.
    globes: Vec<(Pos2, f32, f64)>,
    out: Drawn,
}

impl Pen<'_> {
    fn hidden(&self, at: Pos2, far: f64) -> bool {
        (self.globes.iter()).any(|(globe, half, near)| globe.distance(at) < *half && *near < far)
    }

    fn hit(&mut self, at: Pos2, index: usize) {
        self.out.hits.push((at, Hit::Thing(index)));
    }

    /// Its name stands beside a globe's upper right edge.
    fn name(&mut self, text: String, at: Pos2, half: f32, picked: bool) {
        let at = at + vec2(half * 0.72, half * -0.72);
        let reach = if half > LARGE { 4.0 } else { 6.0 };
        self.out.names.push(Name {
            x: at.x,
            y: at.y,
            text,
            hand: if picked {
                Hand::Picked(reach)
            } else {
                Hand::Beside(reach)
            },
        });
    }

    fn ring(&mut self, at: Pos2, radius: f32) {
        const CORNERS: usize = 40;
        let turn = |corner: usize| corner as f32 / CORNERS as f32 * std::f32::consts::TAU;
        let ring: Vec<Pos2> = (0..=CORNERS)
            .map(|corner| at + emath::Vec2::angled(turn(corner)) * radius)
            .collect();
        self.out.mesh.line(&ring, self.rect, 1.6, PICKED, false);
    }

    fn triangles(&mut self, corners: &[globecraft_render::space_view::Corner]) {
        const AT_ONCE: usize = 60_000;
        for some in corners.chunks(AT_ONCE) {
            let places: Vec<(Pos2, Rgba)> = some.iter().map(|one| (one.at, one.colour)).collect();
            let triangles: Vec<[u16; 3]> = (0..some.len() / 3)
                .map(|three| [0, 1, 2].map(|corner| (three * 3 + corner) as u16))
                .collect();
            self.out.mesh.shaded(&places, &triangles);
        }
    }

    /// A line through places, without what a globe hides; its ends lie on the globe's edge.
    fn line(&mut self, places: impl Iterator<Item = DVec3>, width: f32, colour: Rgba) {
        let mut run: Vec<Pos2> = Vec::new();
        let mut before: Option<(DVec3, Option<Pos2>)> = None;
        let show = |pen: &Self, place: DVec3| {
            let (at, far) = pen.view.find(place)?;
            (!pen.hidden(at, far)).then_some(at)
        };
        for place in places {
            let at = show(self, place);
            if let Some((last, was)) = before
                && was.is_some() != at.is_some()
                && !self.globes.is_empty()
            {
                // Half the way again and again to where it goes out of sight.
                let (mut open, mut shut) = if was.is_some() {
                    (last, place)
                } else {
                    (place, last)
                };
                for _ in 0..8 {
                    let middle = (open + shut) / 2.0;
                    if show(self, middle).is_some() {
                        open = middle;
                    } else {
                        shut = middle;
                    }
                }
                run.extend(show(self, open));
            }
            match at {
                Some(at) => run.push(at),
                None => {
                    self.out.mesh.line(&run, self.rect, width, colour, false);
                    run.clear();
                }
            }
            before = Some((place, at));
        }
        self.out.mesh.line(&run, self.rect, width, colour, false);
    }

    /// A line of places round `middle`; it is stronger where its body has just been.
    fn way(&mut self, places: &[DVec3], middle: DVec3, colour: Rgba, width: f32) {
        let half = (places.len() / 2) as f32;
        let mut from = 0;
        while from + 1 < places.len() {
            let to = (from + OF_ONE_STRENGTH).min(places.len() - 1);
            // From 1 just behind the body to 0 on the far side and then on ahead of it.
            let along = (from + to) as f32 / 2.0 / half;
            let behind = if to as f32 <= half {
                along
            } else {
                (along - 1.0).max(0.0) * 0.35
            };
            let piece = places[from..=to].iter().map(|place| middle + *place);
            self.line(piece, width, faded(colour, 0.25 + 0.55 * behind));
            from = to;
        }
    }

    fn tail(&mut self, place: DVec3, magnitude: f64) {
        let from_sun = place.length();
        if from_sun > 4.0 {
            return;
        }
        let bright = ((13.0 - magnitude) / 9.0).clamp(0.15, 1.0);
        let long = TAIL_AU * bright / from_sun.max(0.3);
        let end = place * (1.0 + long / from_sun);
        let (Some((at, far)), Some((tip, _))) = (self.view.find(place), self.view.find(end)) else {
            return;
        };
        if self.hidden(at, far) {
            return;
        }
        let along = tip - at;
        let across = vec2(-along.y, along.x) * 0.09;
        let strong = faded(COMET, 0.5 * bright as f32 + 0.15);
        let none = faded(COMET, 0.0);
        let corners = [(at, strong), (tip + across, none), (tip - across, none)];
        self.out.mesh.shaded(&corners, &[[0, 1, 2]]);
    }
}

/// A frame's pixels, painted by places in points.
struct Canvas<'a> {
    pixels: &'a mut [u8],
    width: usize,
    height: usize,
    corner: Pos2,
    /// Pixels a point.
    scale: f32,
}

impl Canvas<'_> {
    fn add(&mut self, x: i64, y: i64, colour: [f32; 3], share: f32) {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return;
        }
        let from = (y as usize * self.width + x as usize) * 4;
        for (channel, colour) in self.pixels[from..from + 3].iter_mut().zip(colour) {
            *channel = (f32::from(*channel) + colour * share).min(255.0) as u8;
        }
    }

    /// A soft spot `half` points wide.
    fn spot(&mut self, at: Pos2, half: f32, colour: [f32; 3], share: f32) {
        let at = (at - self.corner) * self.scale;
        let half = half * self.scale;
        // Smaller than a pixel it is as bright as it is large.
        let (radius, share) = (half.max(0.5), share * (half / 0.5).min(1.0).powi(2));
        let reach = (radius + 0.5).ceil() as i64;
        let (x, y) = (at.x.floor() as i64, at.y.floor() as i64);
        for row in y - reach..=y + reach {
            for column in x - reach..=x + reach {
                let away = vec2(column as f32 + 0.5 - at.x, row as f32 + 0.5 - at.y).length();
                let covers = (radius + 0.5 - away).clamp(0.0, 1.0);
                if covers > 0.0 {
                    self.add(column, row, colour, share * covers);
                }
            }
        }
    }

    fn stars(&mut self, view: &SpaceView) {
        let turned = ecliptic_from_celestial();
        let room = view.rect();
        for star in globecraft_data::night_sky::STARS.iter() {
            if star.magnitude > STAR_FAINTEST {
                continue;
            }
            let at = view.direction(turned * star.direction);
            let Some(at) = at.filter(|at| room.contains(*at)) else {
                continue;
            };
            let bright = ((STAR_FAINTEST - star.magnitude) / STAR_FAINTEST).clamp(0.0, 1.2);
            let light = 90.0 + 150.0 * bright.min(1.0);
            self.spot(at, 0.5 + 0.55 * bright, [light; 3], 1.0);
        }
    }

    fn belt(&mut self, view: &SpaceView, places: &[DVec3], share: f32) {
        let room = view.rect();
        let [red, green, blue, _] = ASTEROID.map(f32::from);
        for (index, place) in places.iter().enumerate() {
            let Some((at, _)) = view.find(*place).filter(|(at, _)| room.contains(*at)) else {
                continue;
            };
            // The larger ones first in the table.
            let (half, bright) = match index {
                0..200 => (0.8, 0.95),
                200..2_000 => (0.55, 0.7),
                _ => (0.42, 0.55),
            };
            self.spot(at, half, [red, green, blue], bright * share);
        }
    }

    /// The light about the Sun, `shown` points half wide.
    fn glow(&mut self, at: Pos2, shown: f32) {
        // It dims as it fills the view, or it would hide everything.
        let strength = (140.0 / shown).clamp(0.12, 0.85);
        let reach = shown * 3.2 + 26.0;
        let middle = (at - self.corner) * self.scale;
        let reach_px = reach * self.scale;
        let steps = [(shown / reach, 0.8), (0.55, 0.2), (0.75, 0.07), (1.0, 0.0)];
        let light = |share: f32| {
            let mut before: (f32, f32) = (0.0, 1.0);
            for step in steps {
                if share <= step.0 {
                    let part = (share - before.0) / (step.0 - before.0).max(1e-6);
                    return before.1 + (step.1 - before.1) * part;
                }
                before = step;
            }
            0.0
        };
        let rows = |from: f32, most: usize| {
            (from - reach_px).max(0.0) as i64..=((from + reach_px).min(most as f32)) as i64
        };
        for row in rows(middle.y, self.height) {
            for column in rows(middle.x, self.width) {
                let away = vec2(column as f32 + 0.5 - middle.x, row as f32 + 0.5 - middle.y);
                let share = away.length() / reach_px;
                if share < 1.0 {
                    self.add(column, row, SUN_GLOW, light(share) * strength);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::Globe;
    use serde_json::Value;

    fn answer(g: &mut Globe, name: &str, args: &str) -> Value {
        serde_json::from_str(&g.call(name, args).unwrap_or_default()).unwrap_or(Value::Null)
    }

    fn settle(g: &mut Globe) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        // The flight, the maps, and the last frame at full size.
        while std::time::Instant::now() < until {
            g.tick();
            let whole = g.frame().width == g.width;
            if g.space.flight.is_none() && whole && !g.changed && !g.motion_frame {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("it does not come to rest");
    }

    #[test]
    fn the_solar_system_is_seen_searched_and_landed_from() {
        let mut g = crate::tests::globe();
        g.set_size(360, 640, 1.0);
        assert_eq!(answer(&mut g, "world", r#"{"id":"space"}"#)["ok"], true);
        assert_eq!(answer(&mut g, "view", "")["world"], "space");
        settle(&mut g);
        // The Earth in the middle, the Moon somewhere, both to be touched.
        let hit = g.marker_at(180.0, 320.0).unwrap();
        assert!(hit.contains("\"earth\""), "{hit}");
        assert!(g.drawn.names.iter().any(|name| name.text == "Moon"));
        g.call("search", r#"{"q":"saturn"}"#);
        let found: Value = serde_json::from_str(&g.take_message().unwrap()).unwrap();
        assert_eq!(found["results"][0]["thing"], "saturn");
        let card = answer(&mut g, "space_go", r#"{"id":"saturn","fly":true}"#);
        assert_eq!(
            (&card["title"], &card["world"]),
            (&"Saturn".into(), &"saturn".into())
        );
        assert!(card["lines"].as_array().unwrap().len() > 3, "{card}");
        settle(&mut g);
        // It is painted, larger than a dot.
        let middle = &g.frame().pixels[(320 * 360 + 180) * 4..][..3];
        assert!(middle.iter().any(|channel| *channel > 60), "{middle:?}");
        // Drawn nearer and nearer one lands over it.
        for _ in 0..12 {
            g.pinch(1.3, 180.0, 320.0);
        }
        assert_eq!(answer(&mut g, "view", "")["world"], "saturn");
        assert!(g.go_to_world("space") && g.go_to_world("earth"));
        assert!(g.away().is_none());
    }

    #[test]
    fn the_whole_and_what_is_switched_off() {
        let mut g = crate::tests::globe();
        g.set_size(360, 640, 1.0);
        g.go_to_world("space");
        assert_eq!(g.call("space_go", r#"{"id":"space-all","fly":true}"#), None);
        settle(&mut g);
        let names = |g: &Globe| {
            let names = g.drawn.names.iter().map(|name| name.text.clone());
            names.collect::<Vec<_>>()
        };
        let all = names(&g);
        assert!(all.iter().any(|name| name == "Neptune"), "{all:?}");
        let shown = answer(&mut g, "space_layers", r#"{"names":false,"orbits":false}"#);
        assert_eq!(
            (&shown["names"], &shown["comets"]),
            (&false.into(), &true.into())
        );
        settle(&mut g);
        assert!(names(&g).is_empty(), "{:?}", names(&g));
    }
}
