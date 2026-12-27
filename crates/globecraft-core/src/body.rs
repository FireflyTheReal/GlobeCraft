//! The worlds a globe can show, how large they are and how they stand in their sky.
//!
//! Every world is drawn as a globe of the Earth's size, so the camera, the relief and the
//! overlays need to know only one: distances on it are [`Body::scale`] times as long as
//! on that globe, and its heights are handed to the renderer divided by it
//! ([`shown`], set by the frontend, tells the tile loaders which world's they are).
use crate::EARTH_RADIUS_KM;
use crate::celestial::{CelestialFrame, SkyBodyKind};
use crate::planets::{MOONS, Moon, body_from_celestial};
use glam::{DMat3, DVec3};
use std::sync::atomic::{AtomicU8, Ordering};

/// A world, or a texture of the user's own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Body {
    #[default]
    Earth,
    Moon,
    Mercury,
    Venus,
    Mars,
    Ceres,
    Vesta,
    Jupiter,
    Io,
    Europa,
    Ganymede,
    Callisto,
    Saturn,
    Mimas,
    Enceladus,
    Tethys,
    Dione,
    Rhea,
    Titan,
    Iapetus,
    Uranus,
    Miranda,
    Ariel,
    Umbriel,
    Titania,
    Oberon,
    Neptune,
    Triton,
    Pluto,
    Charon,
    Custom,
}

impl Body {
    /// The worlds, from the Sun outwards, each planet's moons after it.
    pub const WORLDS: [Self; 30] = [
        Self::Mercury,
        Self::Venus,
        Self::Earth,
        Self::Moon,
        Self::Mars,
        Self::Vesta,
        Self::Ceres,
        Self::Jupiter,
        Self::Io,
        Self::Europa,
        Self::Ganymede,
        Self::Callisto,
        Self::Saturn,
        Self::Mimas,
        Self::Enceladus,
        Self::Tethys,
        Self::Dione,
        Self::Rhea,
        Self::Titan,
        Self::Iapetus,
        Self::Uranus,
        Self::Miranda,
        Self::Ariel,
        Self::Umbriel,
        Self::Titania,
        Self::Oberon,
        Self::Neptune,
        Self::Triton,
        Self::Pluto,
        Self::Charon,
    ];

    /// The worlds as they are offered: the Earth and those nearest to it first.
    pub const WORLDS_BY_NEARNESS: [Self; 30] = [
        Self::Earth,
        Self::Moon,
        Self::Mars,
        Self::Venus,
        Self::Mercury,
        Self::Vesta,
        Self::Ceres,
        Self::Jupiter,
        Self::Io,
        Self::Europa,
        Self::Ganymede,
        Self::Callisto,
        Self::Saturn,
        Self::Mimas,
        Self::Enceladus,
        Self::Tethys,
        Self::Dione,
        Self::Rhea,
        Self::Titan,
        Self::Iapetus,
        Self::Uranus,
        Self::Miranda,
        Self::Ariel,
        Self::Umbriel,
        Self::Titania,
        Self::Oberon,
        Self::Neptune,
        Self::Triton,
        Self::Pluto,
        Self::Charon,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Earth => "earth",
            Self::Moon => "moon",
            Self::Mercury => "mercury",
            Self::Venus => "venus",
            Self::Mars => "mars",
            Self::Ceres => "ceres",
            Self::Vesta => "vesta",
            Self::Jupiter => "jupiter",
            Self::Io => "io",
            Self::Europa => "europa",
            Self::Ganymede => "ganymede",
            Self::Callisto => "callisto",
            Self::Saturn => "saturn",
            Self::Mimas => "mimas",
            Self::Enceladus => "enceladus",
            Self::Tethys => "tethys",
            Self::Dione => "dione",
            Self::Rhea => "rhea",
            Self::Titan => "titan",
            Self::Iapetus => "iapetus",
            Self::Uranus => "uranus",
            Self::Miranda => "miranda",
            Self::Ariel => "ariel",
            Self::Umbriel => "umbriel",
            Self::Titania => "titania",
            Self::Oberon => "oberon",
            Self::Neptune => "neptune",
            Self::Triton => "triton",
            Self::Pluto => "pluto",
            Self::Charon => "charon",
            Self::Custom => "custom",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let all = Self::WORLDS.into_iter().chain([Self::Custom]);
        all.into_iter().find(|body| body.code() == code)
    }

    /// Whether it has air that is drawn (`globecraft-render` `atmosphere::medium`): a glow
    /// round it and a sky on its ground. The thin gases of the others do not show, and the
    /// giants are all air, without a ground to stand on.
    pub fn has_air(self) -> bool {
        matches!(
            self,
            Self::Earth | Self::Venus | Self::Mars | Self::Titan | Self::Pluto
        )
    }

    /// Its mean radius (km), as its maps are made for.
    pub fn radius_km(self) -> f64 {
        match self {
            Self::Earth | Self::Custom => EARTH_RADIUS_KM,
            Self::Moon => 1_737.4,
            Self::Mercury => 2_439.4,
            Self::Venus => 6_051.8,
            Self::Mars => 3_389.5,
            Self::Ceres => 470.0,
            Self::Vesta => 261.0,
            Self::Jupiter => 69_911.0,
            Self::Io => 1_821.5,
            Self::Europa => 1_560.8,
            Self::Ganymede => 2_631.2,
            Self::Callisto => 2_410.3,
            Self::Saturn => 58_232.0,
            Self::Mimas => 198.2,
            Self::Enceladus => 252.1,
            Self::Tethys => 531.1,
            Self::Dione => 561.4,
            Self::Rhea => 763.5,
            Self::Titan => 2_574.7,
            Self::Iapetus => 734.3,
            Self::Uranus => 25_362.0,
            Self::Miranda => 235.8,
            Self::Ariel => 578.9,
            Self::Umbriel => 584.7,
            Self::Titania => 788.9,
            Self::Oberon => 761.4,
            Self::Neptune => 24_622.0,
            Self::Triton => 1_353.4,
            Self::Pluto => 1_188.3,
            Self::Charon => 606.0,
        }
    }

    /// How long a kilometre of the globe drawn is on it, km.
    pub fn scale(self) -> f64 {
        self.radius_km() / EARTH_RADIUS_KM
    }

    /// How far down and up its ground goes from its mean radius, metres; `None` where no
    /// heights are known.
    pub fn relief_m(self) -> Option<(f64, f64)> {
        Some(match self {
            Self::Moon => (-9_200.0, 10_900.0),
            Self::Mars => (-8_400.0, 21_400.0),
            Self::Mercury => (-5_800.0, 4_800.0),
            Self::Venus => (-3_100.0, 11_800.0),
            Self::Ceres => (-7_600.0, 9_700.0),
            Self::Vesta => (-22_600.0, 19_800.0),
            Self::Enceladus => (-2_200.0, 1_700.0),
            Self::Pluto => (-4_300.0, 6_700.0),
            Self::Charon => (-14_400.0, 7_100.0),
            _ => return None,
        })
    }

    /// Its place in tile keys (the Earth's tiles keep 0).
    pub fn index(self) -> u16 {
        u16::from(self as u8)
    }

    pub fn from_index(index: u16) -> Option<Self> {
        (Self::WORLDS.into_iter()).find(|body| body.index() == index)
    }

    fn planet(self) -> Option<SkyBodyKind> {
        Some(match self {
            Self::Moon => SkyBodyKind::Moon,
            Self::Mercury => SkyBodyKind::Mercury,
            Self::Venus => SkyBodyKind::Venus,
            Self::Mars => SkyBodyKind::Mars,
            Self::Jupiter => SkyBodyKind::Jupiter,
            Self::Saturn => SkyBodyKind::Saturn,
            Self::Uranus => SkyBodyKind::Uranus,
            Self::Neptune => SkyBodyKind::Neptune,
            _ => return None,
        })
    }

    /// A planet's moon in the table of their orbits.
    fn moon(self) -> Option<&'static Moon> {
        let code = self.code();
        MOONS
            .iter()
            .find(|moon| moon.name.eq_ignore_ascii_case(code))
    }

    /// The turn from the celestial axes to its own: x through its prime meridian on the
    /// equator, z through its north pole. `None` for the Earth, which `CelestialFrame`
    /// turns itself.
    fn turned_at(self, days: f64) -> Option<DMat3> {
        if let Some(planet) = self.planet() {
            return Some(body_from_celestial(planet, days));
        }
        if let Some(moon) = self.moon() {
            return Some(facing_its_planet(moon, days));
        }
        // The IAU's poles and turns (Archinal et al. 2018).
        let (ascension, declination, turned): (f64, f64, f64) = match self {
            Self::Ceres => (291.418, 66.764, 170.650 + 952.153_2 * days),
            Self::Vesta => (309.031, 42.235, 285.39 + 1_617.333_116_9 * days),
            // Each keeps its face to the other.
            Self::Pluto => (132.993, -6.163, 302.695 + 56.362_522_5 * days),
            Self::Charon => (132.993, -6.163, 122.695 + 56.362_522_5 * days),
            _ => return None,
        };
        Some(turned_by(ascension, declination, turned))
    }

    /// Where it is from the Earth's middle, km on the celestial axes; for the asteroids
    /// unknown.
    fn place_km(self, frame: CelestialFrame) -> Option<DVec3> {
        let of = |kind: SkyBodyKind| {
            let bodies = frame.sky_bodies();
            bodies
                .iter()
                .find(|body| body.kind == kind)
                .map(|body| body.position_km)
        };
        if let Some(planet) = self.planet() {
            return of(planet);
        }
        if matches!(self, Self::Pluto | Self::Charon) {
            return Some(frame.sun_km()? + pluto_from_the_sun_km(frame.days()));
        }
        let moon = self.moon()?;
        Some(of(moon.planet)? + moon.position_km(frame.days()))
    }
}

/// The turn from the celestial axes to a moon's own, which keeps the same face to its
/// planet: its prime meridian.
pub fn facing_its_planet(moon: &Moon, days: f64) -> DMat3 {
    const STEP_DAYS: f64 = 0.001;
    let at = moon.position_km(days);
    let to_planet = -at.normalize();
    let mut pole = at.cross(moon.position_km(days + STEP_DAYS)).normalize();
    // North is its planet's: round Uranus and for Triton the way goes backwards.
    if pole.dot(body_from_celestial(moon.planet, days).row(2)) < 0.0 {
        pole = -pole;
    }
    let east = pole.cross(to_planet).normalize();
    let prime = east.cross(pole);
    DMat3::from_cols(prime, east, pole).transpose()
}

/// The turn from the celestial axes to a body's own whose north pole is at that right
/// ascension and declination and whose prime meridian has turned so far, degrees, as the
/// IAU tells them.
pub fn turned_by(ascension: f64, declination: f64, turned: f64) -> DMat3 {
    DMat3::from_rotation_z(-turned.to_radians())
        * DMat3::from_rotation_x(-(90.0 - declination).to_radians())
        * DMat3::from_rotation_z(-(90.0 + ascension).to_radians())
}

/// Where Pluto is from the Sun, km on the celestial axes: on the ellipse JPL gives for
/// 1800 to 2050, good to some minutes of arc.
fn pluto_from_the_sun_km(days: f64) -> DVec3 {
    const KM_PER_AU: f64 = 149_597_870.7;
    let t = days / 36_525.0;
    let wide = (39.482_116_75 - 0.000_315_96 * t) * KM_PER_AU;
    let e = 0.248_827_30 + 0.000_051_70 * t;
    let tilt = (17.140_012_06 + 0.000_048_18 * t).to_radians();
    let periapsis = (224.068_916_29 - 0.040_629_42 * t).to_radians();
    let node = (110.303_936_84 - 0.011_834_82 * t).to_radians();
    let mean = (238.929_038_33 + 145.207_805_15 * t).to_radians() - periapsis;
    let mut eccentric = mean + e * mean.sin();
    for _ in 0..8 {
        eccentric -= (eccentric - e * eccentric.sin() - mean) / (1.0 - e * eccentric.cos());
    }
    let (sin, cos) = eccentric.sin_cos();
    let in_plane = DVec3::new(wide * (cos - e), wide * (1.0 - e * e).sqrt() * sin, 0.0);
    let on_the_ecliptic = DMat3::from_rotation_z(node)
        * DMat3::from_rotation_x(tilt)
        * DMat3::from_rotation_z(periapsis - node)
        * in_plane;
    crate::orbits::ecliptic_from_celestial().transpose() * on_the_ecliptic
}

/// Where Charon is from Pluto's middle, km on the celestial axes: always over its prime
/// meridian.
pub fn charon_from_pluto_km(days: f64) -> DVec3 {
    const FAR_KM: f64 = 19_596.0;
    (Body::Pluto.turned_at(days)).map_or(DVec3::ZERO, |turned| turned.row(0) * FAR_KM)
}

/// The sky of a world other than the Earth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldSky {
    /// From the celestial axes to its own.
    turned: DMat3,
    /// The Sun's and the Earth's directions on its own axes.
    pub sun: DVec3,
    /// Where the Earth is from its middle, on its own axes, km, if that is known.
    pub earth_km: Option<DVec3>,
}

impl WorldSky {
    /// The sky of `body` at `unix`; `None` for the Earth and for a texture of one's own.
    pub fn over(body: Body, unix: f64) -> Option<Self> {
        let frame = CelestialFrame::at_unix(unix).ok()?;
        let turned = body.turned_at(frame.days())?;
        let sun = frame.sun_km()?;
        let place = body.place_km(frame);
        // An asteroid's way is not in the tables: its Sun is over its equator and goes
        // round as it turns.
        let to_sun = match place {
            Some(place) => turned * (sun - place),
            None => {
                let far = turned * sun;
                DVec3::new(far.x, far.y, 0.0)
            }
        };
        Some(Self {
            turned,
            sun: to_sun.normalize(),
            earth_km: place.map(|place| turned * -place),
        })
    }

    /// Where the Sun stands at the zenith: latitude and longitude.
    pub fn subsolar(&self) -> (f64, f64) {
        let sun = self.sun;
        (sun.z.asin().to_degrees(), sun.y.atan2(sun.x).to_degrees())
    }

    /// The turn from its own axes to the celestial ones.
    pub fn celestial_from_fixed(&self) -> DMat3 {
        self.turned.transpose()
    }
}

static SHOWN: AtomicU8 = AtomicU8::new(0);

/// The world whose heights and imagery are drawn. Only the frontend changes it
/// ([`show`]).
pub fn shown() -> Body {
    Body::from_index(u16::from(SHOWN.load(Ordering::Relaxed))).unwrap_or_default()
}

/// Shows another world; a texture of one's own has no tiles, the Earth's stay.
pub fn show(body: Body) {
    let body = if body == Body::Custom {
        Body::Earth
    } else {
        body
    };
    SHOWN.store(body as u8, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worlds_are_found_by_their_codes_and_indices() {
        for body in Body::WORLDS {
            assert_eq!(Body::from_code(body.code()), Some(body));
            assert_eq!(Body::from_index(body.index()), Some(body));
        }
        assert_eq!(Body::from_code("custom"), Some(Body::Custom));
        assert_eq!(Body::from_index(Body::Custom.index()), None);
        assert_eq!(Body::Earth.index(), 0);
        assert!((Body::Moon.scale() - 0.2727).abs() < 1e-3);
    }

    #[test]
    fn the_sun_and_the_earth_stand_where_almanacs_have_them() {
        // The full Moon of 3 March 2026, 11:38 UTC: the Sun over the middle of its near
        // side, and the Earth there always, within its nodding.
        let moon = WorldSky::over(Body::Moon, 1_772_537_880.0).unwrap();
        let (lat, lon) = moon.subsolar();
        assert!(lat.abs() < 1.6 && lon.abs() < 8.0, "{lat} {lon}");
        let earth = moon.earth_km.unwrap().normalize();
        assert!(earth.angle_between(DVec3::X).to_degrees() < 8.5, "{earth}");
        // Mars at its northern summer solstice (Ls 90, 28 May 2025): the Sun 25.2
        // degrees north.
        let mars = WorldSky::over(Body::Mars, 1_748_390_400.0).unwrap();
        assert!(
            (mars.subsolar().0 - 25.2).abs() < 0.3,
            "{:?}",
            mars.subsolar()
        );
        // As the spacecraft found them: Voyager 2 at Uranus (January 1986) and at Triton
        // (August 1989) had the south lit, New Horizons at Pluto (July 2015) the north.
        for (body, unix, lat) in [
            (Body::Uranus, 506_800_000.0, -82.0),
            (Body::Miranda, 506_800_000.0, -82.0),
            (Body::Oberon, 506_800_000.0, -82.0),
            (Body::Triton, 619_920_000.0, -45.5),
            (Body::Pluto, 1_436_874_600.0, 51.6),
            (Body::Charon, 1_436_874_600.0, 51.6),
        ] {
            let sun = WorldSky::over(body, unix).unwrap().subsolar().0;
            assert!((sun - lat).abs() < 4.5, "{body:?} {sun}");
        }
        // New Horizons came nearest over Sputnik Planitia: Pluto's side away from Charon.
        let day = (1_436_874_600.0 - 946_728_000.0) / 86_400.0;
        assert!((charon_from_pluto_km(day).length() - 19_596.0).abs() < 1.0);
        // A moon of Jupiter's turns once on its way round: its Sun goes on.
        let sun = |hours: f64| {
            let sky = WorldSky::over(Body::Io, 1_772_537_880.0 + hours * 3_600.0).unwrap();
            sky.subsolar().1
        };
        let went = (sun(0.0) - sun(1.0)).rem_euclid(360.0);
        assert!((went - 360.0 / 42.46).abs() < 0.3, "{went}");
        assert!(WorldSky::over(Body::Earth, 0.0).is_none());
        assert!(WorldSky::over(Body::Vesta, 0.0).is_some());
    }
}
