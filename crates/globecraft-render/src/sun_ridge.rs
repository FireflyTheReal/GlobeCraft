//! The skyline toward the sun as the camera sees it. Mountains between the camera and the
//! sun shade the air before them; the air's tables know only the smooth globe, and drew
//! the sun's glow onto the mountain it had set behind (Mars, Julien, 28 Dec 2026).
use crate::TerrainCfg;
use glam::{DVec3, Vec3};
use globecraft_core::{EARTH_RADIUS_KM, camera::Basis};
use globecraft_data::tiles::{LoadedElevation, TileCache};

/// Directions looked along, evenly over this many degrees to either side of the sun.
pub(crate) const DIRECTIONS: usize = 17;
pub(crate) const HALF_WIDTH_DEG: f32 = 48.0;
/// The nearest ground looked at (km, in the globe's measure), and each step outward as
/// a share of the distance.
const NEAREST_KM: f64 = 0.15;
const STEP_SHARE: f64 = 0.04;
/// Ground this far past the camera's sea-level horizon still stands over it.
const BEYOND_KM: f64 = 500.0;
/// The sun matters between these heights over the camera's level (sines): lower, no
/// glow is left; higher, no skyline hides it.
const SUN_RANGE: std::ops::Range<f64> = -0.3..0.5;
/// A skyline this far over the smooth globe's horizon (radians) begins to shade the
/// air, and does so wholly from the second on: the tables hold the globe's own shadow.
pub(crate) const RAISED: (f32, f32) = (0.002, 0.03);
/// The glow is whole once the sun stands this far over the skyline (radians). It ends as
/// the sun sets there, and in between by this alone: worked out from how far away the
/// skyline is, too, the shade had fingers over smooth slopes, where that jumps.
pub(crate) const COMES_IN: f32 = 0.05;

/// How strongly haze and dust throw light forward (Henyey-Greenstein's asymmetry), about
/// as the Earth's and Mars' do.
pub(crate) const FORWARD: f32 = 0.78;

/// The cosine to the sun at which the air shines as much more than `beside` the sun as
/// `lit` of the glow at `nu` does. The glow itself is mixed, not the angle: a hundredth
/// of the angle already took the light next to the sun away, along a sharp edge.
pub(crate) fn dimmed(nu: f32, beside: f32, lit: f32) -> f32 {
    let base = |cosine: f32| 1.0 + FORWARD * FORWARD - 2.0 * FORWARD * cosine;
    let glow = |cosine: f32| base(cosine).powf(-1.5);
    let left = glow(beside) + (glow(nu) - glow(beside)) * lit;
    (1.0 + FORWARD * FORWARD - left.powf(-2.0 / 3.0)) / (2.0 * FORWARD)
}

/// How high the ground stands toward the sun, seen from the camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunRidge {
    /// Level at the camera: toward the sun, and to its right.
    pub(crate) ahead: Vec3,
    pub(crate) right: Vec3,
    /// The heights of the sun and of the smooth globe's horizon over the camera's level
    /// (radians).
    pub(crate) sun: f32,
    pub(crate) horizon: f32,
    /// The skyline's height (radians), from left to right.
    pub(crate) tops: [f32; DIRECTIONS],
}

impl SunRidge {
    /// The skyline `relief` makes in the loaded elevation; `None` where nothing stands
    /// over the globe's own horizon or the sun is too high or too low to matter.
    pub fn seen(
        basis: &Basis,
        sun: DVec3,
        relief: Option<TerrainCfg>,
        cache: &TileCache,
    ) -> Option<Self> {
        let relief = relief.filter(|relief| !relief.faded_out())?;
        // One reader for each elevation level: a direction's points share tiles.
        let mut levels: Vec<Option<LoadedElevation>> =
            (0..=relief.finest().max(0)).map(|_| None).collect();
        let finest = levels.len() - 1;
        Self::over(basis, sun, |lat, lon, step_km| {
            let zoom = usize::from(crate::sight::elevation_zoom(step_km * 1000.0, lat));
            let zoom = zoom.min(finest);
            let metres = levels[zoom]
                .get_or_insert_with(|| LoadedElevation::new(cache, zoom as u8))
                .height_m(lat, lon)?;
            Some(f64::from(metres) * relief.exaggeration() / 1000.0)
        })
    }

    /// `seen` with the ground's height (km) at a latitude and longitude, wanted about as
    /// fine as a step (km).
    pub(crate) fn over(
        basis: &Basis,
        sun: DVec3,
        mut height_km: impl FnMut(f64, f64, f64) -> Option<f64>,
    ) -> Option<Self> {
        let radius = basis.c.length();
        let up = basis.c / radius;
        let sine = up.dot(sun);
        if !SUN_RANGE.contains(&sine) || radius <= 1.0 {
            return None;
        }
        let ahead = (sun - up * sine).normalize_or_zero();
        let right = ahead.cross(up);
        let horizon = -(1.0 / radius).acos();
        let reach = horizon.abs() * EARTH_RADIUS_KM + BEYOND_KM;
        let geometry = basis.model.geometry();
        let tops: [f32; DIRECTIONS] = std::array::from_fn(|direction| {
            let share = direction as f64 / (DIRECTIONS - 1) as f64 * 2.0 - 1.0;
            let (across, along) = (share * f64::from(HALF_WIDTH_DEG)).to_radians().sin_cos();
            let level = ahead * along + right * across;
            let mut top = horizon as f32;
            let mut distance = NEAREST_KM;
            while distance < reach {
                let step = distance * STEP_SHARE;
                let (far, near) = (distance / EARTH_RADIUS_KM).sin_cos();
                let (lat, lon) = geometry.coordinates(up * near + level * far);
                if let Some(height) = height_km(lat, lon, step) {
                    let to = basis.raised_position(lat, lon, height) - basis.c;
                    top = top.max((to.normalize_or_zero().dot(up)).asin() as f32);
                }
                distance += step;
            }
            top
        });
        tops.iter()
            .any(|angle| angle - horizon as f32 > RAISED.0)
            .then(|| Self {
                ahead: ahead.as_vec3(),
                right: right.as_vec3(),
                sun: sine.asin() as f32,
                horizon: horizon as f32,
                tops,
            })
    }

    /// The share of the sun's glow left in the air before ground along `direction`, whose
    /// cosine to the camera's vertical is `mu`. The GPU's `sun_past_ridge`.
    pub(crate) fn lit(&self, direction: Vec3, mu: f32) -> f32 {
        let azimuth = direction.dot(self.right).atan2(direction.dot(self.ahead));
        let half = HALF_WIDTH_DEG.to_radians();
        let place = ((azimuth / half).clamp(-1.0, 1.0) + 1.0) * 0.5 * (DIRECTIONS - 1) as f32;
        let left = (place as usize).min(DIRECTIONS - 2);
        let across = place - left as f32;
        let [a, b] = [self.tops[left], self.tops[left + 1]];
        // The skyline between two directions; never under ground that is seen.
        let top = (a + (b - a) * across).max(mu.clamp(-1.0, 1.0).asin());
        let lit = crate::atmosphere::smoothstep((self.sun - top) / COMES_IN);
        let raised =
            crate::atmosphere::smoothstep((top - self.horizon - RAISED.0) / (RAISED.1 - RAISED.0));
        1.0 + (lit - 1.0) * raised
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_core::camera::Cam;

    /// A wall 5 km high 100 km toward the sun, seen from 1 km up.
    fn wall(sun_deg: f64) -> Option<SunRidge> {
        let mut basis = Cam {
            lat: 0.0,
            lon: 0.0,
            alt: 1.0,
            heading: 90.0,
            tilt: 0.0,
            look_up: 0.0,
        }
        .basis(1.0);
        basis.c = DVec3::X * (1.0 + 1.0 / EARTH_RADIUS_KM);
        let east = globecraft_core::math::ll_to_v3(0.0, 90.0);
        let up = globecraft_core::math::ll_to_v3(0.0, 0.0);
        basis.c = up * basis.c.length();
        let (sine, cosine) = sun_deg.to_radians().sin_cos();
        SunRidge::over(&basis, east * cosine + up * sine, |_, lon, _| {
            Some(if (0.88..0.92).contains(&lon) {
                5.0
            } else {
                0.0
            })
        })
    }

    fn lit(ridge: &SunRidge, view_deg: f32) -> f32 {
        let (sine, cosine) = view_deg.to_radians().sin_cos();
        let east = globecraft_core::math::ll_to_v3(0.0, 90.0).as_vec3();
        let up = globecraft_core::math::ll_to_v3(0.0, 0.0).as_vec3();
        ridge.lit(east * cosine + up * sine, sine)
    }

    /// Once the sun has set behind the wall it lights none of the air before it; a little
    /// over it some; high up all of it.
    #[test]
    fn a_mountain_before_the_sun_shades_the_air_before_it() {
        let set = wall(0.5).unwrap();
        let top = set.tops[DIRECTIONS / 2].to_degrees();
        assert!((1.6..2.1).contains(&top), "{set:?}");
        assert_eq!((lit(&set, 0.5), lit(&set, -20.0)), (0.0, 0.0));
        let over = lit(&wall(3.0).unwrap(), 0.0);
        assert!((0.1..0.6).contains(&over), "{over}");
        assert_eq!(lit(&wall(20.0).unwrap(), 0.0), 1.0);
    }

    #[test]
    fn half_the_glow_is_half_its_light() {
        assert!((dimmed(0.99, 0.1, 1.0) - 0.99).abs() < 1e-4);
        assert!((dimmed(0.99, 0.1, 0.0) - 0.1).abs() < 1e-4);
        let nearly = dimmed(0.999, 0.1, 0.97);
        assert!((0.995..0.999).contains(&nearly), "{nearly}");
    }

    /// Over level ground the globe's own shadow is all there is.
    #[test]
    fn level_ground_shades_no_air() {
        let basis = Cam {
            lat: 10.0,
            lon: 20.0,
            alt: 5.0,
            heading: 0.0,
            tilt: 60.0,
            look_up: 0.0,
        }
        .basis(1.0);
        let up = basis.c.normalize();
        let sun = up.any_orthonormal_vector();
        assert!(SunRidge::over(&basis, sun, |_, _, _| Some(0.0)).is_none());
        assert!(SunRidge::over(&basis, up, |_, _, _| Some(5.0)).is_none());
    }
}
