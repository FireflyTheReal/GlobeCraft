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
    Custom,
}

impl Body {
    /// The worlds, from the Sun outwards, each planet's moons after it.
    pub const WORLDS: [Self; 20] = [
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
    ];

    /// The worlds as they are offered: the Earth and those nearest to it first.
    pub const WORLDS_BY_NEARNESS: [Self; 20] = [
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
            Self::Custom => "custom",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let all = Self::WORLDS.into_iter().chain([Self::Custom]);
        all.into_iter().find(|body| body.code() == code)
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
        }
    }

    /// How long a kilometre of the globe drawn is on it, km.
    pub fn scale(self) -> f64 {
        self.radius_km() / EARTH_RADIUS_KM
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
            // It keeps the same face to its planet: its prime meridian.
            const STEP_DAYS: f64 = 0.01;
            let at = moon.position_km(days);
            let to_planet = -at.normalize();
            let pole = at.cross(moon.position_km(days + STEP_DAYS)).normalize();
            let east = pole.cross(to_planet).normalize();
            let prime = east.cross(pole);
            return Some(DMat3::from_cols(prime, east, pole).transpose());
        }
        // The IAU's poles and turns (Archinal et al. 2018).
        let (ascension, declination, turned): (f64, f64, f64) = match self {
            Self::Ceres => (291.418, 66.764, 170.650 + 952.153_2 * days),
            Self::Vesta => (309.031, 42.235, 285.39 + 1_617.333_116_9 * days),
            _ => return None,
        };
        let right = |degrees: f64| (90.0 + degrees).to_radians();
        Some(
            DMat3::from_rotation_z(-turned.to_radians())
                * DMat3::from_rotation_x(-(90.0 - declination).to_radians())
                * DMat3::from_rotation_z(-right(ascension)),
        )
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
        let moon = self.moon()?;
        Some(of(moon.planet)? + moon.position_km(frame.days()))
    }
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
