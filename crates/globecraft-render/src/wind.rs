//! Wind particles (D6): particles carried by the wind over the part of the globe in
//! view, each leaving a long fading trail, so the wind reads as streamlines, as
//! earth.nullschool.net draws it (Julien, 12 Dec 2026): thin light trails, dense and
//! all there at once, over the wind's speed in colour (`speed_sample`). They move at
//! a speed on screen that follows the wind's and not the zoom, so a breeze crawls and
//! a storm races at any height; even a calm draws a line. The app draws their trails.
use crate::overlays::{Ground, TerrainVisibility, pick_on_ground};
use emath::{Pos2, Rect, Vec2};
use glam::DVec3;
use globecraft_core::camera::Basis;
use globecraft_data::wind::WindField;

const METRES_PER_DEGREE: f64 = 111_320.0;
/// One particle for this many square points of the view, at most `MAX_PARTICLES`.
const POINTS_PER_PARTICLE: f32 = 650.0;
pub const MAX_PARTICLES: usize = 4_000;
/// A trail's oldest piece is drawn this bright against its newest.
const TRAIL_TAIL_SHARE: f32 = 0.35;
/// Points a second a particle moves on screen in a calm, and more per square root of
/// the wind's metres a second: 10 at 1 m/s, 23 at 10, 34 at 25. A trail as long as
/// the wind is fast left a breeze's invisible.
const CALM_POINTS_PER_SECOND: f64 = 4.0;
const POINTS_PER_SECOND_PER_ROOT_MPS: f64 = 6.0;
/// The positions a trail keeps, one every `TRAIL_EVERY` steps: about four seconds of
/// its way.
pub const TRAIL: usize = 40;
const TRAIL_EVERY: u8 = 3;
/// A particle lives this long (seconds), its life drawn between the two: longer than
/// its trail.
const LIFE_SECS: (f32, f32) = (5.0, 12.0);
/// The longest step taken at once (seconds): a slow frame does not fling them.
const MAX_STEP_SECS: f32 = 0.1;
/// Where down the view (share of its height) the ground is looked for to measure the
/// view's scale: the middle first.
const GROUND_PROBE_SHARES: [f32; 6] = [0.5, 0.6, 0.7, 0.8, 0.9, 0.97];
/// How far apart on screen the view's scale is measured (points).
const SCALE_PROBE_POINTS: f32 = 24.0;
/// Seeds tried per particle before it waits a step (the view may show sky).
const SEED_TRIES: usize = 4;

/// Where a particle was: on the ground (`height` raised by the relief, world units),
/// and whether the relief hid it from the view it was tested in.
#[derive(Clone, Copy, Debug, Default)]
struct Place {
    lat: f64,
    lon: f64,
    height: f64,
    hidden: bool,
}

/// One particle: where it has been (newest last), its age and its life.
#[derive(Clone, Debug)]
struct Particle {
    trail: [Place; TRAIL],
    /// Where each of `trail` was on screen in the view last stepped.
    seen: [Option<Pos2>; TRAIL],
    len: usize,
    /// Steps since the newest kept position (the head moves on until the next).
    since: u8,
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

/// The view the particles move in: with relief drawn, its ground and the test of
/// what the relief hides.
#[derive(Clone, Copy)]
pub struct WindView<'a> {
    pub basis: &'a Basis,
    pub rect: Rect,
    pub ground: Option<&'a dyn Ground>,
    pub visibility: Option<&'a TerrainVisibility<'a>>,
}

impl WindView<'_> {
    /// The ground under screen point `at`: on the relief when it is drawn.
    fn pick(&self, at: Pos2) -> Option<(f64, f64)> {
        match self.ground {
            Some(ground) => pick_on_ground(self.basis, self.rect, at, ground, ground.max_height()),
            None => self.basis.pick(self.rect, at),
        }
    }
    /// `(lat, lon)` on the ground, tested against the relief.
    fn place(&self, lat: f64, lon: f64) -> Place {
        let height = self.ground.map_or(0.0, |ground| ground.height(lat, lon));
        let mut place = Place {
            lat,
            lon,
            height,
            hidden: false,
        };
        place.hidden = self
            .visibility
            .is_some_and(|visibility| !visibility.visible_point(self.point(place)));
        place
    }
    fn point(&self, place: Place) -> DVec3 {
        self.basis.surface_position(place.lat, place.lon)
            + globecraft_core::math::ll_to_v3(place.lat, place.lon) * place.height
    }
    /// Where `place` shows in the view, if it is on the near side, unhidden and inside.
    fn on_screen(&self, place: Place) -> Option<Pos2> {
        if place.hidden {
            return None;
        }
        let point = self.point(place);
        // The far side of the globe is hidden.
        if (point - self.basis.c).dot(point) >= 0.0 {
            return None;
        }
        let at = self.basis.project_precise(point, self.rect)?;
        let at = Pos2::new(at.x as f32, at.y as f32);
        self.rect.contains(at).then_some(at)
    }
}

/// The particles over the view, carried from frame to frame.
#[derive(Clone, Debug)]
pub struct WindParticles {
    particles: Vec<Particle>,
    /// The view last stepped: while it holds, trails are not projected again.
    view: Option<(Basis, Rect)>,
    /// The scale of the view last stepped (metres a point) and the ground at its
    /// middle: how far the view moved since.
    scale: Option<(f64, (f64, f64))>,
    /// The random sequence (xorshift): where and how long each particle lives.
    state: u64,
}

impl Default for WindParticles {
    fn default() -> Self {
        Self {
            particles: Vec::new(),
            view: None,
            scale: None,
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

    /// Whether any particle is on its way (seen or hidden by the relief).
    pub fn any_alive(&self) -> bool {
        self.particles.iter().any(|particle| particle.len > 0)
    }

    /// A place on the ground under a random point of the view, if it shows ground:
    /// picked on the globe without its relief, which is quick (a random place needs
    /// no precision), so all are born at once over the relief too. Born a few at a
    /// time there, the wind filled a new view slowly (Julien, 12 Dec 2026: "how the
    /// streams load").
    fn seed(&mut self, view: &WindView<'_>) -> Option<(f64, f64)> {
        let rect = view.rect;
        (0..SEED_TRIES).find_map(|_| {
            let at = Pos2::new(
                rect.left() + self.random() * rect.width(),
                rect.top() + self.random() * rect.height(),
            );
            view.basis.pick(rect, at)
        })
    }

    /// Moves the particles `dt_s` seconds on, born again where they died or left the
    /// view, and returns their trails on screen. A particle the relief hides moves on
    /// unseen.
    pub fn step(&mut self, field: &WindField, view: &WindView<'_>, dt_s: f32) -> Vec<WindStroke> {
        let (basis, rect) = (view.basis, view.rect);
        let wanted = ((rect.area() / POINTS_PER_PARTICLE) as usize).min(MAX_PARTICLES);
        self.particles.truncate(wanted);
        while self.particles.len() < wanted {
            let life_s = LIFE_SECS.0 + self.random() * (LIFE_SECS.1 - LIFE_SECS.0);
            // Born at random ages, so they do not all die together.
            let age_s = self.random() * life_s;
            self.particles.push(Particle {
                trail: [Place::default(); TRAIL],
                seen: [None; TRAIL],
                len: 0,
                since: 0,
                age_s,
                life_s,
            });
        }
        // Metres on the ground per point on screen, at the view's middle or, where
        // that is sky (looking up, a steep tilt), lower down: measured at the middle
        // alone, the wind went blank with ground in the lower half (audit
        // 2026-12-01).
        let centre = GROUND_PROBE_SHARES
            .iter()
            .map(|share| Pos2::new(rect.center().x, rect.top() + share * rect.height()))
            .find(|at| view.pick(*at).is_some())
            .unwrap_or(rect.center());
        let metres_per_point = view
            .pick(centre)
            .zip(view.pick(centre + Vec2::new(SCALE_PROBE_POINTS, 0.0)))
            .map(|(a, b)| distance_m(a, b) / f64::from(SCALE_PROBE_POINTS));
        let Some(metres_per_point) = metres_per_point.filter(|m| *m > 0.0) else {
            return Vec::new();
        };
        let seconds = f64::from(dt_s.clamp(0.0, MAX_STEP_SECS));
        // Metres on the ground for a point on screen moved this step.
        let carried = seconds * metres_per_point;
        // A view moved: every trail is projected again; else only each new place. What
        // the relief hid stays hidden until the place leaves the trail.
        let same_view = self.view == Some((*basis, rect));
        self.view = Some((*basis, rect));
        // A view that zoomed out or moved has room the particles in it do not
        // reach: as large a share of them is born again over the whole view, at once
        // with whole trails. Zooming in, those that leave it did so already, but
        // zooming out or along, the new room stayed empty for their lives (Julien,
        // 2026-11-30).
        let centre_ground = view.pick(centre);
        let moved = match (self.scale, centre_ground) {
            (Some((was_m, was_centre)), Some(_)) if !same_view => {
                let zoomed_out = (metres_per_point / was_m).ln().max(0.0);
                let along = view
                    .on_screen(view.place(was_centre.0, was_centre.1))
                    .map_or(1.0, |at| {
                        f64::from((at - centre).length() / rect.width().min(rect.height()))
                    });
                (zoomed_out + along).min(1.0)
            }
            _ => 0.0,
        };
        self.scale = centre_ground.map(|ground| (metres_per_point, ground));
        let mut renewed = (moved * self.particles.len() as f64).ceil() as usize;
        // A trail made at once takes steps of a usual frame (30 a second), a position
        // kept every `TRAIL_EVERY`.
        let step_m = TRAIL_STEP_SECS * f64::from(TRAIL_EVERY) * metres_per_point;
        let mut strokes = Vec::with_capacity(self.particles.len() * (TRAIL - 1));
        // Worked on in place, taken out while the random sequence runs: each particle
        // (~1.8 KB with its trail) was copied out and back every frame (audit
        // 2026-12-01).
        let mut particles = std::mem::take(&mut self.particles);
        for particle in &mut particles {
            particle.age_s += seconds as f32;
            let head = (particle.len > 0).then(|| particle.trail[particle.len - 1]);
            if !same_view {
                for piece in 0..particle.len {
                    particle.seen[piece] = view.on_screen(particle.trail[piece]);
                }
            }
            // Spread over the particles by the random sequence.
            let renew = renewed > 0 && f64::from(self.random()) < moved.max(1e-9) && {
                renewed -= 1;
                true
            };
            let carried_to = (!renew)
                .then(|| head.and_then(|head| carry(field, view, head, carried)))
                .flatten();
            match carried_to {
                Some((place, at)) if particle.age_s < particle.life_s => {
                    if particle.since > 0 && particle.len > 1 {
                        // The head moves on to the next kept position.
                        particle.trail[particle.len - 1] = place;
                        particle.seen[particle.len - 1] = at;
                    } else if particle.len == TRAIL {
                        particle.trail.rotate_left(1);
                        particle.seen.rotate_left(1);
                        particle.trail[TRAIL - 1] = place;
                        particle.seen[TRAIL - 1] = at;
                    } else {
                        particle.trail[particle.len] = place;
                        particle.seen[particle.len] = at;
                        particle.len += 1;
                    }
                    particle.since = (particle.since + 1) % TRAIL_EVERY;
                }
                // Dead, gone from the view, or not yet born: born again. One that died
                // of age fades in from its birth; one that left the view or the view
                // left it (a new view) comes as the view's others are, at a random age
                // with its whole trail, so a new view shows the wind at once.
                _ => {
                    let aged = particle.len > 0 && particle.age_s >= particle.life_s;
                    particle.len = 0;
                    particle.since = 0;
                    particle.life_s = LIFE_SECS.0 + self.random() * (LIFE_SECS.1 - LIFE_SECS.0);
                    particle.age_s = if aged {
                        0.0
                    } else {
                        self.random() * particle.life_s
                    };
                    if let Some((lat, lon)) = self.seed(view) {
                        let place = view.place(lat, lon);
                        particle.trail[0] = place;
                        particle.seen[0] = view.on_screen(place);
                        particle.len = 1;
                        while !aged && particle.len < TRAIL {
                            let head = particle.trail[particle.len - 1];
                            let Some((place, at)) = carry(field, view, head, step_m) else {
                                break;
                            };
                            particle.trail[particle.len] = place;
                            particle.seen[particle.len] = at;
                            particle.len += 1;
                        }
                    }
                }
            }
            // Fades in after birth and out before death.
            let life = (particle.age_s / particle.life_s).clamp(0.0, 1.0);
            let alive = (life * 4.0).min((1.0 - life) * 4.0).min(1.0);
            for piece in 1..particle.len {
                if let (Some(from), Some(to)) = (particle.seen[piece - 1], particle.seen[piece]) {
                    let place = particle.trail[piece];
                    let (east, north) = field.at(place.lat, place.lon);
                    strokes.push(WindStroke {
                        from,
                        to,
                        speed_mps: east.hypot(north),
                        fade: alive
                            * (TRAIL_TAIL_SHARE
                                + (1.0 - TRAIL_TAIL_SHARE) * piece as f32 / (TRAIL - 1) as f32),
                    });
                }
            }
        }
        self.particles = particles;
        strokes
    }
}

/// A trail made at birth takes steps this long (seconds): a frame at 30 a second.
const TRAIL_STEP_SECS: f64 = 1.0 / 30.0;

/// Points a second a particle moves on screen in a wind of `speed_mps`.
fn screen_speed(speed_mps: f64) -> f64 {
    CALM_POINTS_PER_SECOND + POINTS_PER_SECOND_PER_ROOT_MPS * speed_mps.max(0.0).sqrt()
}

/// `head` carried along the wind there for `carried` metres on the ground per point
/// a second on screen (`screen_speed`): its new place and where it shows, unless it
/// left the view (a place the relief hides stays).
fn carry(
    field: &WindField,
    view: &WindView<'_>,
    head: Place,
    carried: f64,
) -> Option<(Place, Option<Pos2>)> {
    let (east, north) = field.at(head.lat, head.lon);
    let speed = f64::from(east).hypot(f64::from(north));
    // Metres moved per metre a second of wind; no way to go in a dead calm.
    let carried = if speed > 1e-6 {
        carried * screen_speed(speed) / speed
    } else {
        0.0
    };
    let lat = head.lat + f64::from(north) * carried / METRES_PER_DEGREE;
    let lon = head.lon
        + f64::from(east) * carried / (METRES_PER_DEGREE * head.lat.to_radians().cos().max(1e-3));
    let place = view.place(lat.clamp(-89.9, 89.9), lon);
    let at = view.on_screen(place);
    (place.hidden || at.is_some()).then_some((place, at))
}

/// The distance between two places (metres), along the sphere.
fn distance_m((lat1, lon1): (f64, f64), (lat2, lon2): (f64, f64)) -> f64 {
    let (phi1, phi2) = (lat1.to_radians(), lat2.to_radians());
    let half_lat = (phi2 - phi1) / 2.0;
    let half_lon = (lon2 - lon1).to_radians() / 2.0;
    let a = half_lat.sin().powi(2) + phi1.cos() * phi2.cos() * half_lon.sin().powi(2);
    2.0 * globecraft_core::EARTH_RADIUS_M * a.sqrt().asin()
}

/// The wind's speed over the ground in the colours `colour` gives it (m/s), at
/// `alpha`: the coloured map under the particles (`screen_raster`).
pub fn speed_sample(
    field: std::sync::Arc<WindField>,
    colour: impl Fn(f32) -> [u8; 3] + Send + Sync + 'static,
    alpha: f32,
) -> crate::screen_raster::Sample {
    let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    std::sync::Arc::new(move |lat, lon, pixel| {
        let (east, north) = field.at(lat, lon);
        let [r, g, b] = colour(east.hypot(north));
        pixel.copy_from_slice(&[r, g, b, alpha]);
    })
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

    fn flat(basis: &Basis, rect: Rect) -> WindView<'_> {
        WindView {
            basis,
            rect,
            ground: None,
            visibility: None,
        }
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
            strokes = particles.step(&east, &flat(&basis, rect), 1.0 / 30.0);
        }
        assert_eq!(
            particles.particles.len(),
            (800.0 * 600.0 / POINTS_PER_PARTICLE) as usize
        );
        assert!(strokes.len() > 1_000, "{}", strokes.len());
        // An east wind moves them right (north is up).
        let mean = strokes.iter().fold(Vec2::ZERO, |sum, stroke| {
            sum + (stroke.to - stroke.from).normalized()
        }) / strokes.len() as f32;
        assert!(mean.x > 0.95 && mean.y.abs() < 0.05, "{mean:?}");
        // At 10 m/s, 23 points a second: a step of a thirtieth of a second is 0.8.
        let view = flat(&basis, rect);
        let metres_per_point = distance_m(
            view.pick(rect.center()).unwrap(),
            view.pick(rect.center() + Vec2::new(SCALE_PROBE_POINTS, 0.0))
                .unwrap(),
        ) / f64::from(SCALE_PROBE_POINTS);
        let (lat, lon) = view.pick(rect.center()).unwrap();
        let start = view.place(lat, lon);
        let (_, at) = carry(&east, &view, start, metres_per_point / 30.0).unwrap();
        let moved = at.unwrap() - view.on_screen(start).unwrap();
        let expected = screen_speed(10.0) as f32 / 30.0;
        assert!(
            (moved.x / expected - 1.0).abs() < 0.05,
            "{moved:?} {expected}"
        );
        // A calm still draws a line: a tenth of the speed, more than a third as fast.
        assert!(screen_speed(1.0) > screen_speed(10.0) / 3.0);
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
            strokes = particles.step(&north, &flat(&basis, rect), 1.0 / 30.0);
        }
        let mean = strokes
            .iter()
            .fold(Vec2::ZERO, |sum, stroke| sum + (stroke.to - stroke.from))
            / strokes.len() as f32;
        assert!(mean.y < -0.8 && mean.x.abs() < 0.1, "{mean:?}");
    }

    /// A ridge 3 km high across the view, north of the equator.
    struct Ridge;
    impl Ground for Ridge {
        fn height(&self, lat: f64, _lon: f64) -> f64 {
            if (0.2..0.3).contains(&lat) {
                3.0 / globecraft_core::EARTH_RADIUS_KM
            } else {
                0.0
            }
        }
        fn max_height(&self) -> f64 {
            3.0 / globecraft_core::EARTH_RADIUS_KM
        }
    }

    /// Zooming out, the new room around the view before fills at once.
    #[test]
    fn zooming_out_fills_the_new_room() {
        let (basis, rect) = view();
        let mut particles = WindParticles::default();
        for _ in 0..30 {
            particles.step(&field(3.0, 0.0), &flat(&basis, rect), 1.0 / 30.0);
        }
        let out = Cam {
            lat: 48.0,
            lon: 11.0,
            heading: 0.0,
            alt: 4_000.0,
            tilt: 0.0,
            look_up: 0.0,
        }
        .basis_for_model(800.0 / 600.0, Default::default());
        let strokes = particles.step(&field(3.0, 0.0), &flat(&out, rect), 1.0 / 30.0);
        // The view before is about the middle half of the new one.
        let middle = Rect::from_center_size(rect.center(), rect.size() * 0.55);
        let outside = strokes
            .iter()
            .filter(|stroke| !middle.contains(stroke.to))
            .count();
        assert!(
            outside * 3 > strokes.len(),
            "{outside} of {} outside the middle",
            strokes.len()
        );
    }

    #[test]
    fn a_new_view_shows_the_wind_at_once() {
        let (basis, rect) = view();
        let mut particles = WindParticles::default();
        // The first step: every particle with its whole trail, at random ages.
        let strokes = particles.step(&field(10.0, 0.0), &flat(&basis, rect), 1.0 / 30.0);
        let wanted = ((rect.area() / POINTS_PER_PARTICLE) as usize).min(MAX_PARTICLES);
        assert!(
            strokes.len() as f32 > 0.7 * (wanted * (TRAIL - 1)) as f32,
            "{} pieces of {wanted} particles",
            strokes.len()
        );
        let whole = particles
            .particles
            .iter()
            .filter(|particle| particle.len == TRAIL)
            .count();
        // Those born near the view's edge leave it before their trail is whole.
        assert!(
            whole * 4 >= wanted * 3,
            "{whole} of {wanted} with whole trails"
        );
        // Most of them fully drawn already (not fading in from birth).
        let full = strokes.iter().filter(|stroke| stroke.fade > 0.9).count();
        assert!(full > wanted / 3, "{full} bright");
    }

    /// Looking toward the horizon, the middle of the view is sky: the wind still shows
    /// over the ground below it.
    #[test]
    fn the_wind_shows_with_sky_in_the_middle() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let camera = Cam {
            lat: 48.0,
            lon: 11.0,
            heading: 0.0,
            alt: 20.0,
            tilt: 85.0,
            look_up: 20.0,
        };
        let basis = camera.basis_for_model(800.0 / 600.0, Default::default());
        let view = flat(&basis, rect);
        assert!(view.pick(rect.center()).is_none(), "the middle is sky");
        let mut particles = WindParticles::default();
        let strokes = particles.step(&field(10.0, 0.0), &view, 1.0 / 30.0);
        assert!(!strokes.is_empty());
    }

    #[test]
    fn particles_ride_the_relief_and_hide_behind_it() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 600.0));
        let basis = Cam {
            lat: 0.0,
            lon: 0.0,
            heading: 0.0,
            alt: 20.0,
            tilt: 60.0,
            look_up: 0.0,
        }
        .basis(1.0);
        let visibility = TerrainVisibility::new(&basis, Some(&Ridge)).unwrap();
        let view = WindView {
            basis: &basis,
            rect,
            ground: Some(&Ridge),
            visibility: Some(&visibility),
        };
        let mut particles = WindParticles::default();
        // Every place of every step (the particles drift north behind the ridge).
        let mut places: Vec<(Place, Option<Pos2>)> = Vec::new();
        for _ in 0..60 {
            particles.step(&field(0.0, 10.0), &view, 1.0 / 30.0);
            places.extend(particles.particles.iter().flat_map(|particle| {
                (0..particle.len).map(|i| (particle.trail[i], particle.seen[i]))
            }));
        }
        let on_ridge = places
            .iter()
            .filter(|(place, seen)| place.height > 0.0 && seen.is_some())
            .count();
        let hidden = places.iter().filter(|(place, _)| place.hidden).count();
        assert!(
            on_ridge > 20 && hidden > 20,
            "{on_ridge} on the ridge, {hidden} hidden"
        );
        for (place, seen) in places {
            assert_eq!(place.height, Ridge.height(place.lat, place.lon));
            if place.hidden {
                assert!(seen.is_none());
                assert!(place.lat > 0.25, "only behind the ridge: {place:?}");
            } else if let Some(seen) = seen {
                // Drawn where the raised ground is.
                let at = basis.project_precise(view.point(place), rect).unwrap();
                assert!(seen.distance(Pos2::new(at.x as f32, at.y as f32)) < 1e-3);
            }
        }
    }

    #[test]
    fn a_slow_frame_does_not_fling_them_and_a_tiny_view_keeps_few() {
        let (basis, _) = view();
        let small = Rect::from_min_size(Pos2::new(390.0, 290.0), Vec2::new(34.0, 34.0));
        let mut particles = WindParticles::default();
        particles.step(&field(10.0, 0.0), &flat(&basis, small), 5.0);
        assert_eq!(particles.particles.len(), 1);
        // The distance on the sphere: a degree of latitude.
        assert!((distance_m((48.0, 11.0), (49.0, 11.0)) - 111_195.0).abs() < 50.0);
    }
}
