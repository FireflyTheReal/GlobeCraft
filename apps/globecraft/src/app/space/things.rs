//! What there is in the solar system: the Sun, the planets, their moons, asteroids and
//! comets, and where each of them stands at a moment.
use glam::{DMat3, DVec3};
use globecraft_core::body::{Body, WorldSky};
use globecraft_core::celestial::{CelestialFrame, SkyBodyKind};
use globecraft_core::language::Lang;
use globecraft_core::orbits::{Conic, day_of_unix, ecliptic_from_celestial, unix_of_day};
use globecraft_core::planets::{self, MOONS};
use globecraft_data::small_bodies::{self, SmallBody};
use globecraft_render::space_view::KM_PER_AU;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The planets from the Sun out, the Earth among them.
pub(super) const PLANETS: [&str; 8] = [
    "mercury", "venus", "earth", "mars", "jupiter", "saturn", "uranus", "neptune",
];
pub(super) const EARTH: usize = 2;
pub(super) const SATURN: usize = 5;
pub(super) const SUN_RADIUS_KM: f64 = 695_700.0;

/// One of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Thing {
    #[default]
    Sun,
    Planet(usize),
    /// The Earth's.
    Moon,
    /// Another planet's, by its place in `MOONS`.
    MoonOf(usize),
    /// An asteroid, a dwarf planet or a comet, by its designation.
    Small(String),
}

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
pub(super) fn planet_of(moon: usize) -> usize {
    let of = MOONS[moon].planet;
    (0..PLANETS.len())
        .find(|planet| sky_kind(*planet) == Some(of))
        .unwrap_or(EARTH)
}

impl Thing {
    /// Its name in commands.
    pub(super) fn id(&self) -> String {
        match self {
            Self::Sun => "sun".into(),
            Self::Planet(planet) => PLANETS[*planet].into(),
            Self::Moon => "moon".into(),
            Self::MoonOf(moon) => MOONS[*moon].name.to_lowercase(),
            Self::Small(designation) => format!("small:{designation}"),
        }
    }

    pub(super) fn from_id(id: &str) -> Option<Self> {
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
            _ => planet
                .map(Self::Planet)
                .or_else(|| moon().map(Self::MoonOf)),
        }
    }

    pub(super) fn of_world(body: Body) -> Self {
        match body {
            Body::Ceres => Self::Small("1".into()),
            Body::Vesta => Self::Small("4".into()),
            _ => Self::from_id(body.code()).unwrap_or(Self::Planet(EARTH)),
        }
    }

    /// The world it can be flown over as.
    pub(super) fn world(&self) -> Option<Body> {
        let body = match self {
            Self::Small(designation) => match designation.as_str() {
                "1" => Body::Ceres,
                "4" => Body::Vesta,
                _ => return None,
            },
            _ => Body::from_code(&self.id())?,
        };
        (body == Body::Earth || globecraft_data::tiles::worlds::has_map(body)).then_some(body)
    }

    pub(super) fn name(&self, lang: Lang, extra: &Extra) -> String {
        let key = match self {
            Self::Small(designation) => {
                if let Some(world) = self.world() {
                    return super::super::worlds::world_name(lang, world);
                }
                let body = extra.small(designation);
                return body.map_or(designation.clone(), |body| body.title().to_owned());
            }
            Self::Planet(EARTH) => "top-earth".to_owned(),
            Self::MoonOf(moon) => format!("night-moon-name-{moon}"),
            _ => format!("night-body-{}", self.id()),
        };
        lang.text(&key).to_owned()
    }

    /// The title of its Wikipedia article.
    pub(super) fn article(&self, lang: Lang, extra: &Extra) -> Option<String> {
        let key = match self {
            Self::Small(designation) => {
                return extra.small(designation)?.article(lang).map(str::to_owned);
            }
            Self::Planet(EARTH) => "space-article-earth".to_owned(),
            Self::MoonOf(moon) => format!("night-moon-article-{moon}"),
            _ => format!("night-article-{}", self.id()),
        };
        Some(lang.text(&key).to_owned())
    }

    /// Half as wide as it is, km.
    pub(super) fn radius_km(&self, extra: &Extra) -> f64 {
        const UNKNOWN_KM: f64 = 1.0;
        match self {
            Self::Sun => SUN_RADIUS_KM,
            Self::Planet(EARTH) => globecraft_core::EARTH_RADIUS_KM,
            Self::Planet(planet) => {
                sky_kind(*planet).map_or(UNKNOWN_KM, |kind| planets::radii_km(kind).0)
            }
            Self::Moon => globecraft_core::celestial::MOON_RADIUS_KM,
            Self::MoonOf(moon) => MOONS[*moon].radius_km,
            Self::Small(designation) => (extra.small(designation))
                .and_then(SmallBody::size_km)
                .map_or(UNKNOWN_KM, |(km, _)| km / 2.0),
        }
    }

    /// How much shorter it is from pole to pole than across its equator, as a share.
    pub(super) fn flattening(&self) -> f64 {
        match self {
            Self::Planet(planet) => sky_kind(*planet).map_or(0.0, |kind| {
                let (wide, high) = planets::radii_km(kind);
                1.0 - high / wide
            }),
            _ => 0.0,
        }
    }

    /// The colour of its dot, and of its globe without a map.
    pub(super) fn colour(&self) -> [u8; 3] {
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
            Self::Moon | Self::MoonOf(_) => [190, 188, 184],
            Self::Small(_) => [196, 172, 134],
        }
    }

    /// From the ecliptic's axes to its own.
    pub(super) fn fixed_from_ecliptic(&self, unix: f64) -> DMat3 {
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
            _ => (self.world())
                .and_then(|world| WorldSky::over(world, unix))
                .map_or(DMat3::IDENTITY, |sky| {
                    sky.celestial_from_fixed().transpose()
                }),
        };
        fixed_from_celestial * celestial_from_ecliptic
    }
}

/// What was asked for beside the bodies that come with the app: the comets of now, and
/// asteroids picked among those that pass. The newer orbit is used.
#[derive(Default)]
pub(super) struct Extra {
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
    pub(super) fn bodies(&self) -> &[SmallBody] {
        &self.bodies
    }

    pub(super) fn add(&mut self, bodies: Vec<SmallBody>) {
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

    pub(super) fn small(&self, designation: &str) -> Option<&SmallBody> {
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
pub(super) struct Heavens {
    pub day: f64,
    pub planets: [DVec3; 8],
    pub moon: DVec3,
    pub moons: [DVec3; MOONS.len()],
}

/// The planets and the Moon.
pub(super) fn planets_at(unix: f64) -> Option<([DVec3; 8], DVec3)> {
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
    pub(super) fn at(unix: f64) -> Option<Self> {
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

    pub(super) fn place(&self, thing: &Thing, extra: &Extra) -> DVec3 {
        match thing {
            Thing::Sun => DVec3::ZERO,
            Thing::Planet(planet) => self.planets[*planet],
            Thing::Moon => self.moon,
            Thing::MoonOf(moon) => self.moons[*moon],
            Thing::Small(designation) => (extra.small(designation))
                .map_or(DVec3::ZERO, |body| body.orbit.position_au(self.day)),
        }
    }
}

/// The orbits of the planets and of the Moon as they are on a day.
pub(super) fn planet_orbits(day: f64) -> Option<([Conic; 8], Conic)> {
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
pub(super) fn moon_path(moon: usize, day: f64) -> Vec<DVec3> {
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
pub(super) fn search(typed: &str, lang: Lang, extra: &Extra) -> Vec<Thing> {
    const MOST_SMALL: usize = 12;
    let fold = globecraft_core::language::fold_name;
    let wanted = fold(typed);
    if wanted.is_empty() {
        return Vec::new();
    }
    let worlds = std::iter::once(Thing::Sun)
        .chain((0..PLANETS.len()).map(Thing::Planet))
        .chain([Thing::Moon])
        .chain((0..MOONS.len()).map(Thing::MoonOf));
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
        assert_eq!(Thing::Planet(6).world(), None);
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
