//! Earth-fixed directions to the NASA map's ICRF/J2000 frame.
use glam::{DMat3, DVec2, DVec3};
use std::f64::consts::{PI, TAU};
const UNIX_EPOCH_JULIAN_DATE: f64 = 2_440_587.5;
const SECONDS_PER_DAY: f64 = 86_400.0;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CelestialFrame {
    celestial_from_earth_fixed: DMat3,
    /// Its moment in Terrestrial Time (a two-part Julian date), for the ephemerides.
    tt: (f64, f64),
    /// Seen from another world: the Sun's direction and the Earth's place there.
    elsewhere: Option<Elsewhere>,
}
/// What stands in another world's sky, on its own axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Elsewhere {
    pub sun: DVec3,
    pub earth_km: Option<DVec3>,
}
#[derive(Clone, Copy, Debug)]
pub struct CelestialTimeError(pub i32);
impl std::fmt::Display for CelestialTimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "Celestial UTC conversion failed (SOFA status {})",
            self.0
        )
    }
}
impl std::error::Error for CelestialTimeError {}
impl CelestialFrame {
    /// UTC is used as UT1 and polar motion is zero: suitable for a 4K backdrop,
    /// not an astrometric observation. TT uses SOFA's embedded leap-second table.
    pub fn at_unix(unix_secs: f64) -> Result<Self, CelestialTimeError> {
        if !unix_secs.is_finite() {
            return Err(CelestialTimeError(-1));
        }
        let days = unix_secs / SECONDS_PER_DAY;
        let (tai1, tai2) =
            sofars::ts::utctai(UNIX_EPOCH_JULIAN_DATE, days).map_err(CelestialTimeError)?;
        let (tt1, tt2) = sofars::ts::taitt(tai1, tai2).map_err(CelestialTimeError)?;
        Ok(Self::from_times(tt1, tt2, UNIX_EPOCH_JULIAN_DATE, days))
    }
    fn from_times(tt1: f64, tt2: f64, ut1: f64, ut2: f64) -> Self {
        let rows = sofars::pnp::c2t06a(tt1, tt2, ut1, ut2, 0.0, 0.0);
        // SOFA returns rows of celestial-to-terrestrial. Interpreting those rows
        // as glam columns gives its transpose, terrestrial-to-celestial.
        Self {
            celestial_from_earth_fixed: DMat3::from_cols_array_2d(&rows),
            tt: (tt1, tt2),
            elsewhere: None,
        }
    }
    /// The same moment on another world: directions are those of its own axes.
    pub fn on_world(self, sky: &crate::body::WorldSky) -> Self {
        Self {
            celestial_from_earth_fixed: sky.celestial_from_fixed(),
            elsewhere: Some(Elsewhere {
                sun: sky.sun,
                earth_km: sky.earth_km,
            }),
            ..self
        }
    }
    /// What stands in the sky of another world; `None` on the Earth.
    pub fn elsewhere(self) -> Option<Elsewhere> {
        self.elsewhere
    }
    /// Days in Terrestrial Time since J2000, for how the planets turn ([`crate::planets`]).
    pub fn days(self) -> f64 {
        self.tt.0 - 2_451_545.0 + self.tt.1
    }
    pub fn direction(self, earth_fixed: DVec3) -> DVec3 {
        self.celestial_from_earth_fixed * earth_fixed
    }
    /// [`Self::direction`] backwards: the Earth-fixed direction of a celestial one.
    pub fn earth_fixed(self, celestial: DVec3) -> DVec3 {
        self.celestial_from_earth_fixed.transpose() * celestial
    }
}
const KM_PER_AU: f64 = 149_597_870.7;
/// The Moon's mean radius (km).
pub const MOON_RADIUS_KM: f64 = 1_737.4;

/// A body of the solar system in the sky (F4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkyBodyKind {
    Moon,
    Mercury,
    Venus,
    Mars,
    Jupiter,
    Saturn,
    Uranus,
    Neptune,
}

/// Where a body of the solar system is, seen from the Earth's centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyBody {
    pub kind: SkyBodyKind,
    /// Its place from the Earth's centre, celestial (J2000) frame, km.
    pub position_km: DVec3,
    /// Its visual magnitude from the Earth.
    pub magnitude: f64,
}

/// The planets' SOFA numbers, absolute magnitudes (at 1 au from the sun and the
/// Earth, full phase) and how much they dim a degree of phase angle (Meeus, Astronomical
/// Algorithms ch. 41; Saturn's rings left out). Venus has its own curve.
const PLANETS: [(SkyBodyKind, i32, f64, f64); 7] = [
    (SkyBodyKind::Mercury, 1, -0.42, 0.038),
    (SkyBodyKind::Venus, 2, -4.40, 0.0),
    (SkyBodyKind::Mars, 4, -1.52, 0.016),
    (SkyBodyKind::Jupiter, 5, -9.40, 0.005),
    (SkyBodyKind::Saturn, 6, -8.88, 0.044),
    (SkyBodyKind::Uranus, 7, -7.19, 0.0),
    (SkyBodyKind::Neptune, 8, -6.87, 0.0),
];

/// How much Venus dims at phase angle `degrees` (Mallama and Hilton 2018, under 163.7°).
fn venus_phase_mag(degrees: f64) -> f64 {
    -1.044e-3 * degrees + 3.687e-4 * degrees.powi(2) - 2.814e-6 * degrees.powi(3)
        + 8.938e-9 * degrees.powi(4)
        + 0.016
}

impl CelestialFrame {
    /// The sun's place from the Earth's centre, celestial (J2000) frame, km (SOFA's
    /// VSOP2000 extract, within ~10 km).
    pub fn sun_km(self) -> Option<DVec3> {
        let (heliocentric, _) = sofars::eph::epv00(self.tt.0, self.tt.1)?;
        Some(-DVec3::from_array(heliocentric[0]) * KM_PER_AU)
    }

    /// The Moon's place from the Earth's centre, celestial (J2000) frame, km.
    pub fn moon_km(self) -> DVec3 {
        let (tt1, tt2) = self.tt;
        DVec3::from_array(sofars::eph::moon98(tt1, tt2)[0]) * KM_PER_AU
    }

    /// The Moon and the planets, from the Earth's centre: the
    /// Moon from SOFA's `moon98` (to some 10″), the planets from `plan94` (to under
    /// 1′). TT stands in for TDB (they differ by under 2 ms).
    pub fn sky_bodies(self) -> Vec<SkyBody> {
        let Some(sun) = self.sun_km() else {
            return Vec::new();
        };
        let (tt1, tt2) = self.tt;
        let moon = self.moon_km();
        let mut bodies = vec![SkyBody {
            kind: SkyBodyKind::Moon,
            position_km: moon,
            magnitude: moon_magnitude(phase_angle_deg(moon, sun)),
        }];
        for (kind, number, absolute, per_deg) in PLANETS {
            let Ok((heliocentric, _)) = sofars::eph::plan94(tt1, tt2, number) else {
                continue;
            };
            let from_sun = DVec3::from_array(heliocentric[0]) * KM_PER_AU;
            let position_km = sun + from_sun;
            let (r, delta) = (
                from_sun.length() / KM_PER_AU,
                position_km.length() / KM_PER_AU,
            );
            bodies.push(SkyBody {
                kind,
                position_km,
                magnitude: absolute
                    + 5.0 * (r * delta).log10()
                    + match kind {
                        SkyBodyKind::Venus => venus_phase_mag(phase_angle_deg(position_km, sun)),
                        _ => per_deg * phase_angle_deg(position_km, sun),
                    },
            });
        }
        bodies
    }
}

/// The angle at a body between the sun and the Earth (0: full), degrees.
fn phase_angle_deg(body: DVec3, sun: DVec3) -> f64 {
    (sun - body).angle_between(-body).to_degrees()
}

/// The Moon's magnitude at phase angle `degrees` (Allen's formula: −12.7 full).
fn moon_magnitude(degrees: f64) -> f64 {
    -12.73 + 0.026 * degrees + 4e-9 * degrees.powi(4)
}

/// The published map centers RA 0h and increases RA leftward; declination is up.
pub fn equatorial_uv(direction: DVec3) -> DVec2 {
    let ra = direction.y.atan2(direction.x);
    let dec = direction.z.atan2(direction.x.hypot(direction.y));
    DVec2::new(
        (0.5 - ra / TAU).rem_euclid(1.0),
        (0.5 - dec / PI).clamp(0.0, 1.0),
    )
}
/// [`equatorial_uv`] backwards: the unit direction a point of the map shows.
pub fn equatorial_direction(uv: DVec2) -> DVec3 {
    let (ra, dec) = ((0.5 - uv.x) * TAU, (0.5 - uv.y) * PI);
    DVec3::new(dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_map_point_and_its_direction_agree_both_ways() {
        for uv in [
            DVec2::new(0.1, 0.2),
            DVec2::new(0.75, 0.5),
            DVec2::new(0.4, 0.9),
        ] {
            assert!(equatorial_uv(equatorial_direction(uv)).abs_diff_eq(uv, 1e-12));
        }
        let frame = CelestialFrame::at_unix(1.7e9).unwrap();
        let d = DVec3::new(0.3, -0.4, 0.5).normalize();
        assert!(frame.earth_fixed(frame.direction(d)).abs_diff_eq(d, 1e-12));
    }
    #[test]
    fn the_moon_and_planets_are_where_and_as_bright_as_they_should_be() {
        // Full moon of 2026-03-03 11:38 UTC (a total lunar eclipse): opposite the sun.
        let frame = CelestialFrame::at_unix(1_772_537_880.0).unwrap();
        let (sun, bodies) = (frame.sun_km().unwrap(), frame.sky_bodies());
        let moon = bodies[0];
        assert_eq!(moon.kind, SkyBodyKind::Moon);
        assert!(moon.position_km.angle_between(-sun).to_degrees() < 1.0);
        assert!((356_000.0..407_000.0).contains(&moon.position_km.length()));
        assert!((moon.magnitude + 12.7).abs() < 0.1);
        // The sun about 1 au away; Venus never more than 47° from it, and the brightest.
        assert!((sun.length() / KM_PER_AU - 1.0).abs() < 0.02);
        let venus = bodies
            .iter()
            .find(|b| b.kind == SkyBodyKind::Venus)
            .unwrap();
        assert!(venus.position_km.angle_between(sun).to_degrees() < 48.0);
        assert!(
            (-4.9..-3.7).contains(&venus.magnitude),
            "{}",
            venus.magnitude
        );
        let jupiter = bodies
            .iter()
            .find(|b| b.kind == SkyBodyKind::Jupiter)
            .unwrap();
        assert!(
            (-3.0..-1.5).contains(&jupiter.magnitude),
            "{}",
            jupiter.magnitude
        );
        // Uranus and Neptune where PyEphem (VSOP87) has them, and as bright.
        let outer = |kind| bodies.iter().find(|b| b.kind == kind).unwrap();
        for (kind, ascension_deg, magnitude) in [
            (SkyBodyKind::Uranus, 55.19, 5.74),
            (SkyBodyKind::Neptune, 1.23, 7.95),
        ] {
            let body = outer(kind);
            let at = body.position_km;
            let off = at.y.atan2(at.x).to_degrees() - ascension_deg;
            assert!(off.abs() < 0.05, "{kind:?}: {off}");
            assert!((body.magnitude - magnitude).abs() < 0.15, "{kind:?}");
        }
        assert_eq!(bodies.len(), 8);
    }
    #[test]
    fn map_ra_is_leftward_and_poles_are_not_mirrored() {
        assert_eq!(equatorial_uv(DVec3::X), DVec2::new(0.5, 0.5));
        assert_eq!(equatorial_uv(DVec3::Y), DVec2::new(0.25, 0.5));
        assert_eq!(equatorial_uv(-DVec3::Y), DVec2::new(0.75, 0.5));
        assert_eq!(equatorial_uv(DVec3::Z).y, 0.0);
        assert_eq!(equatorial_uv(-DVec3::Z).y, 1.0);
        let left = equatorial_uv(DVec3::new(-1.0, 1e-12, 0.0));
        let right = equatorial_uv(DVec3::new(-1.0, -1e-12, 0.0));
        assert!((left.x + 1.0 - right.x).abs() < 1e-10);
    }
    #[test]
    fn sofa_reference_orientation_and_inertial_directions() {
        // SOFA c2t06a reference epoch, TT=UT1=MJD 53736, no polar motion.
        let frame = CelestialFrame::from_times(2_400_000.5, 53736.0, 2_400_000.5, 53736.0);
        let x = frame.direction(DVec3::X);
        assert!((x.x - -0.18103321283058973).abs() < 1e-8);
        assert!((x.y - 0.9834769806938592).abs() < 1e-8);
        let now = CelestialFrame::at_unix(1_760_000_000.0).unwrap();
        let later = CelestialFrame::at_unix(1_760_021_600.0).unwrap();
        assert!(now.direction(DVec3::X).dot(later.direction(DVec3::X)).abs() < 0.01);
        let inertial = DVec3::new(0.2, 0.5, 0.8).normalize();
        let earth_ray = now.celestial_from_earth_fixed.transpose() * inertial;
        assert!(now.direction(earth_ray).abs_diff_eq(inertial, 1e-12));
        assert!(CelestialFrame::at_unix(f64::NAN).is_err());
    }
}
