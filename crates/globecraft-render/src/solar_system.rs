//! What there is in the solar system: the Sun, the planets, their moons, asteroids and
//! comets, and where each of them stands at a moment; what is told of them is in `facts`.
pub mod facts;

use crate::shape_view;
use crate::space_view::KM_PER_AU;
use glam::{DMat3, DVec3};
use globecraft_core::body::{self, Body, WorldSky};
use globecraft_core::celestial::{CelestialFrame, SkyBodyKind};
use globecraft_core::language::Lang;
use globecraft_core::orbits::{Conic, day_of_unix, ecliptic_from_celestial, unix_of_day};
use globecraft_core::planets::{self, MOONS};
use globecraft_data::shapes;
use globecraft_data::small_bodies::{self, SmallBody};
use std::collections::HashMap;
use std::sync::LazyLock;

/// The planets from the Sun out, the Earth among them.
pub const PLANETS: [&str; 8] = [
    "mercury", "venus", "earth", "mars", "jupiter", "saturn", "uranus", "neptune",
];
pub const EARTH: usize = 2;
pub const SATURN: usize = 5;
pub const SUN_RADIUS_KM: f64 = 695_700.0;

/// One of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Thing {
    #[default]
    Sun,
    Planet(usize),
    /// The Earth's.
    Moon,
    /// Another planet's, by its place in `MOONS`.
    MoonOf(usize),
    /// A moon of a small body, by its place in `COMPANIONS`.
    Companion(usize),
    /// An asteroid, a dwarf planet or a comet, by its designation.
    Small(String),
}

pub const PLUTO: &str = "134340";
const DIDYMOS: &str = "65803";

/// A moon of a dwarf planet or an asteroid, always over the same side of it.
pub struct Companion {
    id: &'static str,
    host: &'static str,
    /// The texts of its name and of its article's title.
    texts: [&'static str; 2],
    radius_km: f64,
    period_days: f64,
}

pub const CHARON: usize = 0;
pub const COMPANIONS: [Companion; 2] = [
    Companion {
        id: "charon",
        host: PLUTO,
        texts: ["world-charon", "world-article-charon"],
        radius_km: 606.0,
        period_days: 6.387,
    },
    // As DART left it.
    Companion {
        id: "dimorphos",
        host: DIDYMOS,
        texts: ["space-dimorphos", "space-article-dimorphos"],
        radius_km: 0.075,
        period_days: 0.473_7,
    },
];

fn sky_kind(planet: usize) -> Option<SkyBodyKind> {
    use SkyBodyKind::*;
    [
        Some(Mercury),
        Some(Venus),
        None,
        Some(Mars),
        Some(Jupiter),
        Some(Saturn),
        Some(Uranus),
        Some(Neptune),
    ][planet]
}

/// The planet a moon goes round.
pub fn planet_of(moon: usize) -> usize {
    let of = MOONS[moon].planet;
    (0..PLANETS.len())
        .find(|planet| sky_kind(*planet) == Some(of))
        .unwrap_or(EARTH)
}

impl Thing {
    /// Its name in commands.
    pub fn id(&self) -> String {
        match self {
            Self::Sun => "sun".into(),
            Self::Planet(planet) => PLANETS[*planet].into(),
            Self::Moon => "moon".into(),
            Self::MoonOf(moon) => MOONS[*moon].name.to_lowercase(),
            Self::Companion(index) => COMPANIONS[*index].id.into(),
            Self::Small(designation) => format!("small:{designation}"),
        }
    }

    /// What a moon goes round, and how long it takes, days.
    pub fn goes_round(&self) -> Option<(Self, f64)> {
        match self {
            Self::Moon => Some((Self::Planet(EARTH), 27.32)),
            Self::MoonOf(moon) => {
                Some((Self::Planet(planet_of(*moon)), MOONS[*moon].period_days()))
            }
            Self::Companion(index) => {
                let moon = &COMPANIONS[*index];
                Some((Self::Small(moon.host.into()), moon.period_days))
            }
            _ => None,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        if let Some(designation) = id.strip_prefix("small:") {
            return Some(Self::Small(designation.to_owned()));
        }
        let planet = PLANETS.iter().position(|planet| *planet == id);
        let moon = || {
            MOONS
                .iter()
                .position(|moon| moon.name.eq_ignore_ascii_case(id))
        };
        match id {
            "sun" => Some(Self::Sun),
            "moon" => Some(Self::Moon),
            _ => (planet.map(Self::Planet))
                .or_else(|| moon().map(Self::MoonOf))
                .or_else(|| {
                    let mut all = COMPANIONS.iter();
                    all.position(|moon| moon.id == id).map(Self::Companion)
                }),
        }
    }

    pub fn of_world(body: Body) -> Self {
        match body {
            Body::Ceres => Self::Small("1".into()),
            Body::Vesta => Self::Small("4".into()),
            Body::Pluto => Self::Small(PLUTO.into()),
            _ => Self::from_id(body.code()).unwrap_or(Self::Planet(EARTH)),
        }
    }

    /// The world it can be flown over as.
    pub fn world(&self) -> Option<Body> {
        let body = match self {
            Self::Small(designation) => match designation.as_str() {
                "1" => Body::Ceres,
                "4" => Body::Vesta,
                PLUTO => Body::Pluto,
                _ => return None,
            },
            _ => Body::from_code(&self.id())?,
        };
        (body == Body::Earth || globecraft_data::tiles::worlds::has_map(body)).then_some(body)
    }

    pub fn name(&self, lang: Lang, extra: &Extra) -> String {
        let key = match self {
            Self::Small(designation) => {
                if let Some(world) = self.world() {
                    return globecraft_core::world_facts::name(lang, world);
                }
                let body = extra.small(designation);
                return body.map_or(designation.clone(), |body| body.title().to_owned());
            }
            Self::Planet(EARTH) => "top-earth".to_owned(),
            Self::MoonOf(moon) => format!("night-moon-name-{moon}"),
            Self::Companion(index) => COMPANIONS[*index].texts[0].to_owned(),
            _ => format!("night-body-{}", self.id()),
        };
        lang.text(&key).to_owned()
    }

    /// The title of its Wikipedia article.
    pub fn article(&self, lang: Lang, extra: &Extra) -> Option<String> {
        let key = match self {
            Self::Small(designation) => {
                return extra.small(designation)?.article(lang).map(str::to_owned);
            }
            Self::Planet(EARTH) => "space-article-earth".to_owned(),
            Self::MoonOf(moon) => format!("night-moon-article-{moon}"),
            Self::Companion(index) => COMPANIONS[*index].texts[1].to_owned(),
            _ => format!("night-article-{}", self.id()),
        };
        Some(lang.text(&key).to_owned())
    }

    /// Half as wide as it is, km.
    pub fn radius_km(&self, extra: &Extra) -> f64 {
        const UNKNOWN_KM: f64 = 1.0;
        if let Some(shape) = self.shape() {
            return shape.reach_km;
        }
        match self {
            Self::Sun => SUN_RADIUS_KM,
            Self::Planet(EARTH) => globecraft_core::EARTH_RADIUS_KM,
            Self::Planet(planet) => {
                sky_kind(*planet).map_or(UNKNOWN_KM, |kind| planets::radii_km(kind).0)
            }
            Self::Moon => globecraft_core::celestial::MOON_RADIUS_KM,
            Self::MoonOf(moon) => MOONS[*moon].radius_km,
            Self::Companion(index) => COMPANIONS[*index].radius_km,
            Self::Small(designation) => (extra.small(designation))
                .and_then(SmallBody::size_km)
                .map_or(UNKNOWN_KM, |(km, _)| km / 2.0),
        }
    }

    /// Its true shape, if it is no ball and was measured.
    pub fn shape(&self) -> Option<&'static shapes::Shape> {
        match self {
            Self::Small(designation) => shapes::of(designation),
            Self::MoonOf(_) | Self::Companion(_) => shapes::of(&self.id()),
            _ => None,
        }
    }

    /// Those whose true shapes are known, the better known first.
    pub fn with_shapes() -> impl Iterator<Item = Self> {
        (shapes::NAMES.iter())
            .map(|name| Self::from_id(name).unwrap_or_else(|| Self::Small((*name).to_owned())))
    }

    /// How much shorter it is from pole to pole than across its equator, as a share.
    pub fn flattening(&self) -> f64 {
        match self {
            Self::Planet(planet) => sky_kind(*planet).map_or(0.0, |kind| {
                let (wide, high) = planets::radii_km(kind);
                1.0 - high / wide
            }),
            _ => 0.0,
        }
    }

    /// The colour of its dot, and of its globe without a map.
    pub fn colour(&self) -> [u8; 3] {
        if let Some(colour) = self
            .shape()
            .and_then(|_| shape_view::tone(self.id().trim_start_matches("small:")))
        {
            return colour;
        }
        match self {
            Self::Sun => [255, 236, 190],
            Self::Planet(planet) => [
                [176, 165, 152],
                [240, 224, 186],
                [118, 172, 246],
                [226, 128, 88],
                [222, 188, 148],
                [232, 212, 160],
                [164, 222, 228],
                [96, 142, 242],
            ][*planet],
            Self::Moon | Self::MoonOf(_) | Self::Companion(_) => [190, 188, 184],
            Self::Small(_) => [196, 172, 134],
        }
    }

    /// From the ecliptic's axes to its own.
    pub fn fixed_from_ecliptic(&self, unix: f64) -> DMat3 {
        let celestial_from_ecliptic = ecliptic_from_celestial().transpose();
        let Ok(frame) = CelestialFrame::at_unix(unix) else {
            return DMat3::IDENTITY;
        };
        let fixed_from_celestial = match self {
            Self::Planet(EARTH) => DMat3::from_cols(
                frame.earth_fixed(DVec3::X),
                frame.earth_fixed(DVec3::Y),
                frame.earth_fixed(DVec3::Z),
            ),
            Self::Planet(planet) => match sky_kind(*planet) {
                Some(kind) => planets::body_from_celestial(kind, frame.days()),
                None => DMat3::IDENTITY,
            },
            _ => self.turned(unix, frame.days()),
        };
        fixed_from_celestial * celestial_from_ecliptic
    }

    /// From the celestial axes to its own, for what is no planet.
    fn turned(&self, unix: f64, days: f64) -> DMat3 {
        if let Some(sky) = (self.world()).and_then(|world| WorldSky::over(world, unix)) {
            return sky.celestial_from_fixed().transpose();
        }
        let spin = match self {
            Self::MoonOf(moon) => match shape_view::spin(&self.id()) {
                Some(spin) => Some(spin),
                None => return body::facing_its_planet(&MOONS[*moon], days),
            },
            Self::Small(designation) => shape_view::spin(designation),
            Self::Companion(_) => shape_view::spin(&self.id()),
            _ => None,
        };
        spin.map_or(DMat3::IDENTITY, |[ascension, declination, start, a_day]| {
            body::turned_by(ascension, declination, start + a_day * days)
        })
    }
}

/// What was asked for beside the bodies that come with the app: the comets of now, and
/// asteroids picked among those that pass. The newer orbit is used.
#[derive(Default)]
pub struct Extra {
    bodies: Vec<SmallBody>,
    places: HashMap<String, usize>,
}

static BUNDLED: LazyLock<HashMap<&'static str, usize>> = LazyLock::new(|| {
    let bodies = small_bodies::bodies().iter().enumerate();
    bodies
        .map(|(index, body)| (body.designation.as_str(), index))
        .collect()
});

impl Extra {
    pub fn bodies(&self) -> &[SmallBody] {
        &self.bodies
    }

    pub fn add(&mut self, bodies: Vec<SmallBody>) {
        for body in bodies {
            if let Some(at) = self.places.get(&body.designation) {
                self.bodies[*at] = body;
            } else {
                self.places
                    .insert(body.designation.clone(), self.bodies.len());
                self.bodies.push(body);
            }
        }
    }

    pub fn small(&self, designation: &str) -> Option<&SmallBody> {
        let bundled = || {
            BUNDLED
                .get(designation)
                .map(|index| &small_bodies::bodies()[*index])
        };
        // The bundled orbits of what people know are those of today; an article tells them.
        let known = bundled().filter(|body| body.article(Lang::En).is_some());
        known
            .or_else(|| self.places.get(designation).map(|at| &self.bodies[*at]))
            .or_else(bundled)
    }
}

/// Where the Sun's family stands at a moment: au from the Sun, on the ecliptic's axes.
#[derive(Clone, Debug)]
pub struct Heavens {
    pub day: f64,
    pub planets: [DVec3; 8],
    pub moon: DVec3,
    pub moons: [DVec3; MOONS.len()],
}

/// The planets and the Moon.
pub fn planets_at(unix: f64) -> Option<([DVec3; 8], DVec3)> {
    let frame = CelestialFrame::at_unix(unix).ok()?;
    let sun = frame.sun_km()?;
    let turned = ecliptic_from_celestial();
    let place = |from_earth: DVec3| turned * (from_earth - sun) / KM_PER_AU;
    let mut planets = [DVec3::ZERO; 8];
    planets[EARTH] = place(DVec3::ZERO);
    let mut moon = planets[EARTH];
    for body in frame.sky_bodies() {
        match (0..8).find(|planet| sky_kind(*planet) == Some(body.kind)) {
            Some(planet) => planets[planet] = place(body.position_km),
            None => moon = place(body.position_km),
        }
    }
    Some((planets, moon))
}

impl Heavens {
    pub fn at(unix: f64) -> Option<Self> {
        let day = day_of_unix(unix);
        let (planets, moon) = planets_at(unix)?;
        let turned = ecliptic_from_celestial();
        Some(Self {
            day,
            planets,
            moon,
            moons: std::array::from_fn(|moon| {
                planets[planet_of(moon)] + turned * MOONS[moon].position_km(day) / KM_PER_AU
            }),
        })
    }

    pub fn place(&self, thing: &Thing, extra: &Extra) -> DVec3 {
        match thing {
            Thing::Sun => DVec3::ZERO,
            Thing::Planet(planet) => self.planets[*planet],
            Thing::Moon => self.moon,
            Thing::MoonOf(moon) => self.moons[*moon],
            Thing::Companion(index) => {
                const DIMORPHOS_KM: f64 = 1.19;
                let host = Thing::Small(COMPANIONS[*index].host.into());
                let beside = if *index == CHARON {
                    body::charon_from_pluto_km(self.day)
                } else {
                    // Its prime meridian looks at its host.
                    thing.turned(unix_of_day(self.day), self.day).row(0) * -DIMORPHOS_KM
                };
                self.place(&host, extra) + ecliptic_from_celestial() * beside / KM_PER_AU
            }
            Thing::Small(designation) => (extra.small(designation))
                .map_or(DVec3::ZERO, |body| body.orbit.position_au(self.day)),
        }
    }
}

/// The comets that have a brightness, with their magnitudes from the Earth at the moment.
pub fn comets_now<'a>(heavens: &Heavens, extra: &'a Extra) -> Vec<(&'a SmallBody, f64)> {
    // Of two orbits of one comet the one in use counts.
    let used = |body: &&SmallBody| {
        let used = extra.small(&body.designation);
        body.comet && used.is_some_and(|used| std::ptr::eq(used, *body))
    };
    let earth = heavens.planets[EARTH];
    let mut comets: Vec<(&SmallBody, f64)> = (small_bodies::bodies().iter())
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

/// The orbits of the planets and of the Moon as they are on a day.
pub fn planet_orbits(day: f64) -> Option<([Conic; 8], Conic)> {
    const STEP_DAYS: f64 = 0.25;
    let at = |day: f64| planets_at(unix_of_day(day));
    let (before, now, after) = (at(day - STEP_DAYS)?, at(day)?, at(day + STEP_DAYS)?);
    let speed = |before: DVec3, after: DVec3| (after - before) / (2.0 * STEP_DAYS);
    let planets = std::array::from_fn(|planet| {
        let speed = speed(before.0[planet], after.0[planet]);
        Conic::through(now.0[planet], speed, day)
    });
    let from_earth = |(planets, moon): ([DVec3; 8], DVec3)| moon - planets[EARTH];
    let speed = speed(from_earth(before), from_earth(after));
    Some((planets, Conic::round_the_earth(from_earth(now), speed, day)))
}

/// A planet's moon's way round it, from its middle, au.
pub fn moon_path(moon: usize, day: f64) -> Vec<DVec3> {
    const STEPS: i32 = 72;
    let period = MOONS[moon].period_days();
    let turned = ecliptic_from_celestial();
    let place = |step: i32| {
        let day = day + period * f64::from(step) / f64::from(2 * STEPS);
        turned * MOONS[moon].position_km(day) / KM_PER_AU
    };
    (-STEPS..=STEPS).map(place).collect()
}

/// Things by what is typed: worlds first, then asteroids and comets.
pub fn search(typed: &str, lang: Lang, extra: &Extra) -> Vec<Thing> {
    const MOST_SMALL: usize = 12;
    let fold = globecraft_core::language::fold_name;
    let wanted = fold(typed);
    if wanted.is_empty() {
        return Vec::new();
    }
    let worlds = std::iter::once(Thing::Sun)
        .chain((0..PLANETS.len()).map(Thing::Planet))
        .chain([Thing::Moon])
        .chain((0..MOONS.len()).map(Thing::MoonOf))
        .chain((0..COMPANIONS.len()).map(Thing::Companion));
    let mut found: Vec<Thing> = worlds
        .filter(|thing| {
            let names = [thing.name(lang, extra), thing.name(Lang::En, extra)];
            names.iter().any(|name| fold(name).starts_with(&wanted))
        })
        .collect();
    let live = small_bodies::search(extra.bodies(), typed).into_iter();
    let bundled = small_bodies::search(small_bodies::bodies(), typed).into_iter();
    let small = (bundled.map(|index| &small_bodies::bodies()[index]))
        .chain(live.map(|index| &extra.bodies()[index]));
    for body in small.take(2 * MOST_SMALL) {
        let thing = Thing::Small(body.designation.clone());
        if !found.contains(&thing) {
            found.push(thing);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 26 December 2026, 0:00 UTC.
    const UNIX: f64 = 1_798_243_200.0;

    #[test]
    fn what_has_a_shape_is_known_and_turns() {
        let extra = Extra::default();
        for thing in Thing::with_shapes() {
            let name = thing.name(Lang::En, &extra);
            assert_ne!(
                thing.id(),
                format!("small:{name}"),
                "not among the small bodies"
            );
            assert!(thing.radius_km(&extra) > 0.05);
            let turned = |unix| thing.fixed_from_ecliptic(unix).x_axis;
            let hour = turned(1.8e9).distance(turned(1.8e9 + 3_600.0));
            assert!(hour > 1e-3, "{name} {hour}");
        }
        // Phobos and Dimorphos keep to their hosts.
        let heavens = Heavens::at(1.8e9).unwrap();
        for (id, km) in [
            ("phobos", 9_375.0),
            ("charon", 19_596.0),
            ("dimorphos", 1.19),
        ] {
            let thing = Thing::from_id(id).unwrap();
            let (host, _) = thing.goes_round().unwrap();
            let far = heavens
                .place(&thing, &extra)
                .distance(heavens.place(&host, &extra));
            assert!(
                (far * KM_PER_AU / km - 1.0).abs() < 0.03,
                "{id} {}",
                far * KM_PER_AU
            );
        }
    }

    #[test]
    fn the_planets_stand_where_jpl_has_them() {
        let heavens = Heavens::at(UNIX).unwrap();
        let earth = heavens.planets[EARTH];
        assert!(
            (earth.x + 0.065_732).abs() < 1e-4 && earth.z.abs() < 1e-4,
            "{earth}"
        );
        let jupiter = DVec3::new(-3.960_615, 3.572_015, 0.073_776);
        assert!(
            heavens.planets[4].distance(jupiter) < 2e-3,
            "{}",
            heavens.planets[4]
        );
        // The Moon is 0.0024 to 0.0027 au away.
        assert!((0.0023..0.0028).contains(&heavens.moon.distance(earth)));
        let io = heavens.moons[0].distance(heavens.planets[4]) * KM_PER_AU;
        assert!((io - 421_800.0).abs() < 3_000.0, "{io}");
    }

    #[test]
    fn orbits_are_as_long_as_their_years() {
        let (planets, moon) = planet_orbits(day_of_unix(UNIX)).unwrap();
        for (planet, years) in [(0, 0.2408), (2, 1.0), (4, 11.86), (7, 164.8)] {
            let days = planets[planet].period_days().unwrap() / 365.25;
            assert!((days / years - 1.0).abs() < 0.02, "{planet}: {days}");
        }
        let month = moon.period_days().unwrap();
        assert!((25.5..30.0).contains(&month), "{month}");
        // A moon comes back to where it was.
        let path = moon_path(3, 9_000.0);
        assert!(path[0].distance(path[path.len() - 1]) * KM_PER_AU < 40_000.0);
    }

    #[test]
    fn things_are_told_by_their_ids_and_found_by_their_names() {
        let extra = Extra::default();
        for id in [
            "sun",
            "earth",
            "moon",
            "titan",
            "triton",
            "neptune",
            "small:99942",
        ] {
            assert_eq!(Thing::from_id(id).unwrap().id(), id);
        }
        assert!(Thing::from_id("vulcan").is_none());
        assert_eq!(search("saturn", Lang::De, &extra)[0], Thing::Planet(SATURN));
        assert_eq!(search("Erde", Lang::De, &extra)[0], Thing::Planet(EARTH));
        assert_eq!(search("apophis", Lang::En, &extra)[0].id(), "small:99942");
        assert_eq!(Thing::of_world(Body::Vesta).world(), Some(Body::Vesta));
        for body in [Body::Uranus, Body::Pluto, Body::Charon, Body::Triton] {
            assert_eq!(Thing::of_world(body).world(), Some(body));
        }
        assert_eq!(Thing::Small("433".into()).world(), None);
        assert!((Thing::Small("4".into()).radius_km(&extra) - 261.0).abs() < 2.0);
    }

    #[test]
    fn the_earths_noon_is_under_the_sun() {
        let heavens = Heavens::at(UNIX).unwrap();
        let earth = Thing::Planet(EARTH);
        let sun = earth.fixed_from_ecliptic(UNIX) * -heavens.planets[EARTH].normalize();
        let (lat, lon) = globecraft_core::math::subsolar(UNIX);
        let expected = globecraft_core::math::ll_to_v3(lat, lon);
        assert!(
            sun.angle_between(expected).to_degrees() < 0.3,
            "{sun} {expected}"
        );
    }
}
