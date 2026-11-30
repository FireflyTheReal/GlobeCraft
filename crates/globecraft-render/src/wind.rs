//! Wind particles (D6): short-lived particles carried by the wind over the part of the
//! globe in view, each leaving a fading trail. They move at a speed on screen that
//! follows the wind's and not the zoom, so a breeze crawls and a storm races at any
//! height. The app draws their trails.
use emath::{Pos2, Rect, Vec2};
use globecraft_core::camera::Basis;
use globecraft_data::wind::WindField;

const METRES_PER_DEGREE: f64 = 111_320.0;
/// One particle for this many square points of the view, at most `MAX_PARTICLES`.
const POINTS_PER_PARTICLE: f32 = 420.0;
pub const MAX_PARTICLES: usize = 6_000;
/// Points a second a particle moves on screen per metre a second of wind.
const POINTS_PER_SECOND_PER_MPS: f64 = 3.0;
/// The positions a trail keeps (one per step).
pub const TRAIL: usize = 10;
/// A particle lives this long (seconds), its life drawn between the two.
const LIFE_SECS: (f32, f32) = (2.0, 6.0);
/// The longest step taken at once (seconds): a slow frame does not fling them.
const MAX_STEP_SECS: f32 = 0.1;
/// How far apart on screen the view's scale is measured (points).
const SCALE_PROBE_POINTS: f32 = 24.0;
/// Seeds tried per particle before it waits a step (the view may show sky).
const SEED_TRIES: usize = 4;

/// One particle: where it has been (newest last), its age and its life.
#[derive(Clone, Debug)]
struct Particle {
    trail: [(f64, f64); TRAIL],
    /// Where each of `trail` was on screen in the view last stepped.
    seen: [Option<Pos2>; TRAIL],
    len: usize,
    age_s: f32,
    life_s: f32,
}

/// A trail's piece on screen: from, to, the wind's speed there (m/s), and how far
/// along its trail and life it is (1 newest and youngest, toward 0 fading out).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindStroke {
    pub from: Pos2,
    pub to: Pos2,
    pub speed_mps: f32,
    pub fade: f32,
}

/// The particles over the view, carried from frame to frame.
#[derive(Clone, Debug)]
pub struct WindParticles {
    particles: Vec<Particle>,
    /// The view last stepped: while it holds, trails are not projected again.
    view: Option<(Basis, Rect)>,
    /// The random sequence (xorshift): where and how long each particle lives.
    state: u64,
}

impl Default for WindParticles {
    fn default() -> Self {
        Self {
            particles: Vec::new(),
            view: None,
            state: 0x9E37_79B9_7F4A_7C15,
        }
    }
}

impl WindParticles {
    fn random(&mut self) -> f32 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        (self.state >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A place on the globe under a random point of the view, if it shows ground.
    fn seed(&mut self, basis: &Basis, rect: Rect) -> Option<(f64, f64)> {
        (0..SEED_TRIES).find_map(|_| {
            let at = Pos2::new(
                rect.left() + self.random() * rect.width(),
                rect.top() + self.random() * rect.height(),
            );
            basis.pick(rect, at)
        })
    }

    /// Moves the particles `dt_s` seconds on, born again where they died or left the
    /// view, and returns their trails on screen.
    pub fn step(
        &mut self,
        field: &WindField,
        basis: &Basis,
        rect: Rect,
        dt_s: f32,
    ) -> Vec<WindStroke> {
        let wanted = ((rect.area() / POINTS_PER_PARTICLE) as usize).min(MAX_PARTICLES);
        self.particles.truncate(wanted);
        while self.particles.len() < wanted {
            let life_s = LIFE_SECS.0 + self.random() * (LIFE_SECS.1 - LIFE_SECS.0);
            // Born at random ages, so they do not all die together.
            let age_s = self.random() * life_s;
            self.particles.push(Particle {
                trail: [(0.0, 0.0); TRAIL],
                seen: [None; TRAIL],
                len: 0,
                age_s,
                life_s,
            });
        }
        // Metres on the ground per point on screen, at the view's middle.
        let centre = rect.center();
        let metres_per_point = basis
            .pick(rect, centre)
            .zip(basis.pick(rect, centre + Vec2::new(SCALE_PROBE_POINTS, 0.0)))
            .map(|(a, b)| distance_m(a, b) / f64::from(SCALE_PROBE_POINTS));
        let Some(metres_per_point) = metres_per_point.filter(|m| *m > 0.0) else {
            return Vec::new();
        };
        let seconds = f64::from(dt_s.clamp(0.0, MAX_STEP_SECS));
        // Metres a particle moves per metre a second of wind this step.
        let carried = seconds * POINTS_PER_SECOND_PER_MPS * metres_per_point;
        let camera = basis.c;
        let on_screen = |(lat, lon): (f64, f64)| {
            let point = basis.surface_position(lat, lon);
            // The far side of the globe is hidden.
            if (point - camera).dot(point) >= 0.0 {
                return None;
            }
            let at = basis.project_precise(point, rect)?;
            let at = Pos2::new(at.x as f32, at.y as f32);
            rect.contains(at).then_some(at)
        };
        // A view moved: every trail is projected again; else only each new place.
        let same_view = self.view == Some((*basis, rect));
        self.view = Some((*basis, rect));
        let mut strokes = Vec::with_capacity(self.particles.len() * (TRAIL - 1));
        for index in 0..self.particles.len() {
            let mut particle = self.particles[index].clone();
            particle.age_s += seconds as f32;
            let head = (particle.len > 0).then(|| particle.trail[particle.len - 1]);
            if !same_view {
                for piece in 0..particle.len {
                    particle.seen[piece] = on_screen(particle.trail[piece]);
                }
            }
            let moved = head.and_then(|(lat, lon)| {
                let (east, north) = field.at(lat, lon);
                let lat2 = lat + f64::from(north) * carried / METRES_PER_DEGREE;
                let lon2 = lon
                    + f64::from(east) * carried
                        / (METRES_PER_DEGREE * lat.to_radians().cos().max(1e-3));
                let lat2 = lat2.clamp(-89.9, 89.9);
                on_screen((lat2, lon2)).map(|at| ((lat2, lon2), at))
            });
            match moved {
                Some((place, at)) if particle.age_s < particle.life_s => {
                    if particle.len == TRAIL {
                        particle.trail.rotate_left(1);
                        particle.seen.rotate_left(1);
                        particle.trail[TRAIL - 1] = place;
                        particle.seen[TRAIL - 1] = Some(at);
                    } else {
                        particle.trail[particle.len] = place;
                        particle.seen[particle.len] = Some(at);
                        particle.len += 1;
                    }
                }
                // Dead, gone from the view, or not yet born: born again.
                _ => {
                    particle.len = 0;
                    particle.age_s = 0.0;
                    particle.life_s = LIFE_SECS.0 + self.random() * (LIFE_SECS.1 - LIFE_SECS.0);
                    if let Some(place) = self.seed(basis, rect) {
                        particle.trail[0] = place;
                        particle.seen[0] = on_screen(place);
                        particle.len = 1;
                    }
                }
            }
            // Fades in after birth and out before death.
            let life = (particle.age_s / particle.life_s).clamp(0.0, 1.0);
            let alive = (life * 4.0).min((1.0 - life) * 4.0).min(1.0);
            for piece in 1..particle.len {
                if let (Some(from), Some(to)) = (particle.seen[piece - 1], particle.seen[piece]) {
                    let (lat, lon) = particle.trail[piece];
                    let (east, north) = field.at(lat, lon);
                    strokes.push(WindStroke {
                        from,
                        to,
                        speed_mps: east.hypot(north),
                        fade: alive * piece as f32 / (TRAIL - 1) as f32,
                    });
                }
            }
            self.particles[index] = particle;
        }
        strokes
    }
}

/// The distance between two places (metres), along the sphere.
fn distance_m((lat1, lon1): (f64, f64), (lat2, lon2): (f64, f64)) -> f64 {
    let (phi1, phi2) = (lat1.to_radians(), lat2.to_radians());
    let half_lat = (phi2 - phi1) / 2.0;
    let half_lon = (lon2 - lon1).to_radians() / 2.0;
    let a = half_lat.sin().powi(2) + phi1.cos() * phi2.cos() * half_lon.sin().powi(2);
    2.0 * globecraft_core::EARTH_RADIUS_M * a.sqrt().asin()
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_core::camera::Cam;
    use globecraft_data::wind::{LATITUDES, LONGITUDES};

    fn field(east: f32, north: f32) -> WindField {
        let nodes = LONGITUDES * LATITUDES;
        WindField::new(0.0, vec![east; nodes], vec![north; nodes]).unwrap()
    }

    fn view() -> (Basis, Rect) {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let camera = Cam {
            lat: 48.0,
            lon: 11.0,
            heading: 0.0,
            alt: 2_000.0,
            tilt: 0.0,
            look_up: 0.0,
        };
        (
            camera.basis_for_model(800.0 / 600.0, Default::default()),
            rect,
        )
    }

    #[test]
    fn particles_drift_with_the_wind_at_its_speed_on_screen() {
        let (basis, rect) = view();
        let mut particles = WindParticles::default();
        let east = field(10.0, 0.0);
        let mut strokes = Vec::new();
        for _ in 0..30 {
            strokes = particles.step(&east, &basis, rect, 1.0 / 30.0);
        }
        assert_eq!(
            particles.particles.len(),
            (800.0 * 600.0 / POINTS_PER_PARTICLE) as usize
        );
        assert!(strokes.len() > 1_000, "{}", strokes.len());
        // An east wind of 10 m/s moves them right (north is up) at about 30 points a
        // second: a step of a thirtieth of a second is about a point.
        let moved: Vec<Vec2> = strokes
            .iter()
            .map(|stroke| stroke.to - stroke.from)
            .collect();
        let mean = moved.iter().fold(Vec2::ZERO, |sum, step| sum + *step) / moved.len() as f32;
        assert!(mean.x > 0.8 && mean.x < 1.2, "{mean:?}");
        assert!(mean.y.abs() < 0.1, "{mean:?}");
        assert!(
            strokes
                .iter()
                .all(|stroke| (stroke.speed_mps - 10.0).abs() < 1e-3)
        );
        assert!(
            strokes
                .iter()
                .all(|stroke| rect.contains(stroke.from) && stroke.fade <= 1.0)
        );
        // A north wind moves them up the screen.
        let north = field(0.0, 10.0);
        let mut particles = WindParticles::default();
        for _ in 0..30 {
            strokes = particles.step(&north, &basis, rect, 1.0 / 30.0);
        }
        let mean = strokes
            .iter()
            .fold(Vec2::ZERO, |sum, stroke| sum + (stroke.to - stroke.from))
            / strokes.len() as f32;
        assert!(mean.y < -0.8 && mean.x.abs() < 0.1, "{mean:?}");
    }

    #[test]
    fn a_slow_frame_does_not_fling_them_and_a_tiny_view_keeps_few() {
        let (basis, _) = view();
        let small = Rect::from_min_size(Pos2::new(390.0, 290.0), Vec2::new(20.0, 21.0));
        let mut particles = WindParticles::default();
        particles.step(&field(10.0, 0.0), &basis, small, 5.0);
        assert_eq!(particles.particles.len(), 1);
        // The distance on the sphere: a degree of latitude.
        assert!((distance_m((48.0, 11.0), (49.0, 11.0)) - 111_195.0).abs() < 50.0);
    }
}
