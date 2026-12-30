//! An eye that stands still and looks where it is told: around with a phone in hand
//! (Julien, 24 Dec 2026: "stuck in place looking around").
use super::{Cam, MAX_TILT_DEG};
use crate::earth_model::EarthModel;
use crate::math::{ll_to_v3, wrap_lon};
use crate::{EARTH_RADIUS_KM, MIN_CAMERA_ALTITUDE_KM};
use glam::DVec3;

/// The view leans about the ground up to here and is raised about the eye past it: what
/// it looks at stays near, and with it what is loaded and how finely.
const LEAN_DEG: f64 = 60.0;
/// Times the place straight below the eye is found again; it settles within a few.
const FOOT_REFINEMENTS: usize = 6;
/// The lowest an eye stands over the ground, km: one who walks along a street.
const LOWEST_KM: f64 = 0.0015;

/// Where an eye stands, and which way along the ground it began to look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandingEye {
    /// Straight down from the eye: its altitude is the eye's height over the ground.
    down: Cam,
    ground_km: f64,
}

impl StandingEye {
    /// The eye of `cam`, whose looked-at point lies `ground_km` up, and how far it looks
    /// up from straight down (degrees). `under` tells the ground's height (km) at a place.
    pub fn of(
        cam: &Cam,
        ground_km: f64,
        model: EarthModel,
        under: impl Fn(f64, f64) -> Option<f64>,
    ) -> (Self, f64) {
        let basis = cam.basis_over_ground(1.0, model, ground_km);
        let geometry = model.geometry();
        // `coordinates` is exact on the surface only: found again from the foot below.
        let mut foot = basis.c;
        let (mut lat, mut lon, mut normal, mut above) = (cam.lat, cam.lon, DVec3::Z, 0.0);
        for _ in 0..FOOT_REFINEMENTS {
            (lat, lon) = geometry.coordinates(foot);
            normal = ll_to_v3(lat, lon);
            above = (basis.c - geometry.position(lat, lon)).dot(normal);
            foot = basis.c - normal * above;
        }
        let above_sea_km = above * EARTH_RADIUS_KM;
        let ground_km = under(lat, lon).unwrap_or(ground_km);
        let rotation = basis.rotation_from_view();
        let (forward, up) = (rotation * DVec3::NEG_Z, rotation * DVec3::Y);
        let down = (-forward.dot(normal)).clamp(-1.0, 1.0);
        // Which way it looks along the ground; looking down, the screen's top tells.
        let along = forward * down.acos().sin() + up * down;
        let (la, lo) = (lat.to_radians(), lon.to_radians());
        let east = DVec3::new(-lo.sin(), lo.cos(), 0.0);
        let north = DVec3::new(-la.sin() * lo.cos(), -la.sin() * lo.sin(), la.cos());
        let eye = Self {
            down: Cam {
                lat,
                lon,
                heading: along.dot(east).atan2(along.dot(north)).to_degrees(),
                alt: (above_sea_km - ground_km).max(LOWEST_KM),
                tilt: 0.0,
                look_up: 0.0,
            },
            ground_km,
        };
        (eye, down.acos().to_degrees())
    }

    /// An eye `height_km` over the ground at (`lat`, `lon`), which lies `ground_km` up,
    /// turned to `heading`.
    pub fn at((lat, lon): (f64, f64), height_km: f64, ground_km: f64, heading: f64) -> Self {
        Self {
            down: Cam {
                lat,
                lon,
                heading,
                alt: height_km.max(LOWEST_KM),
                tilt: 0.0,
                look_up: 0.0,
            },
            ground_km,
        }
    }

    /// The place it stands over.
    pub fn place(&self) -> (f64, f64) {
        (self.down.lat, self.down.lon)
    }

    /// The bearing it began with, degrees.
    pub fn bearing(&self) -> f64 {
        self.down.heading
    }

    /// Its height over the ground below it, km.
    pub fn height_km(&self) -> f64 {
        self.down.alt
    }

    /// The ground its views count their distance from, km.
    pub fn ground_km(&self) -> f64 {
        self.ground_km
    }

    /// Goes up or down to `km` over the ground.
    pub fn set_height_km(&mut self, km: f64) {
        self.down.alt = km.max(LOWEST_KM);
    }

    /// Lifts it to `clearance_km` over ground that turned out `under_km` high.
    pub fn keep_over(&mut self, under_km: f64, clearance_km: f64) {
        self.ground_km += (under_km + clearance_km - self.ground_km - self.down.alt).max(0.0);
    }

    /// The view from here turned by `turn_deg` to the right of where it began, and
    /// `pitch_deg` up from straight down: 90 is level, 180 straight up.
    pub fn view(&self, turn_deg: f64, pitch_deg: f64, model: EarthModel) -> Cam {
        let mut cam = Cam {
            heading: wrap_lon(self.down.heading + turn_deg),
            ..self.down
        };
        let lean = pitch_deg
            .min(LEAN_DEG)
            .max(pitch_deg - super::MAX_LOOK_UP_DEG)
            .clamp(0.0, MAX_TILT_DEG);
        // Where the ground ends before that, this raises the rest about the eye.
        // It stands as low as it does: rounding alone brings it no nearer.
        let closest_km = (0.99 * self.down.alt).min(MIN_CAMERA_ALTITUDE_KM);
        cam.look_around_within(0.0, lean, model, self.ground_km, closest_km);
        cam.look_up = (cam.look_up + (pitch_deg - lean).max(0.0)).min(cam.max_look_up());
        cam
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: EarthModel = EarthModel::Wgs84;

    fn eye(cam: &Cam, ground_km: f64) -> DVec3 {
        cam.basis_over_ground(1.0, MODEL, ground_km).c
    }

    /// Bearing and angle from straight down of the middle of the view, at the eye.
    fn sight(cam: &Cam, ground_km: f64) -> (f64, f64) {
        let (eye, pitch) = StandingEye::of(cam, ground_km, MODEL, |_, _| None);
        (eye.bearing(), pitch)
    }

    #[test]
    fn it_stands_still_wherever_it_looks() {
        // Over the Inn valley, and from so far up that the globe's rim is near.
        for (alt, tilt) in [(4.0, 50.0), (2_000.0, 20.0)] {
            let start = Cam {
                lat: 47.27,
                lon: 11.39,
                heading: 30.0,
                alt,
                tilt,
                look_up: 0.0,
            };
            let ground_km = 0.6;
            let (stood, bearing) = (eye(&start, ground_km), sight(&start, ground_km).0);
            // The ground below the eye is higher than what it looked at.
            let (stand, pitch) = StandingEye::of(&start, ground_km, MODEL, |_, _| Some(1.1));
            // It begins with the very view there was.
            let first = stand.view(0.0, pitch, MODEL);
            let (b, p) = sight(&first, stand.ground_km());
            let off = (wrap_lon(b - bearing).abs(), (p - pitch).abs());
            // From far up the Earth's flattening leaves a trace of roll.
            let least = if alt > 100.0 { 0.1 } else { 0.02 };
            assert!(off.0 < least && off.1 < least, "{alt} km: {off:?} off");
            for pitch in [0.0, 5.0, 45.0, 70.0, 90.0, 120.0, 150.0, 170.0] {
                // Up there the horizon lies lower, and with it the most it can look up.
                if alt > 100.0 && pitch > 120.0 {
                    continue;
                }
                for turn in [0.0, 90.0, 179.0, -120.0] {
                    let cam = stand.view(turn, pitch, MODEL);
                    // A hundredth of a pixel at most.
                    let off = eye(&cam, stand.ground_km()).distance(stood) * EARTH_RADIUS_KM;
                    assert!(off < alt * 1e-5, "{alt} km, {turn} {pitch}: moved {off} km");
                    let (b, p) = sight(&cam, stand.ground_km());
                    assert!((p - pitch).abs() < least, "{alt} km, {turn} {pitch}: {p}");
                    let wrong = wrap_lon(b - bearing - turn).abs();
                    assert!(wrong < least, "{alt} km, {turn} {pitch}: {wrong} off");
                    // What it looks at stays near unless it looks far up.
                    assert!(alt > 100.0 || pitch > 150.0 || cam.alt < stand.height_km() * 2.1);
                }
            }
        }
    }

    #[test]
    fn a_walker_sees_level_over_the_street() {
        let stand = StandingEye::at((48.58, 7.75), 0.0017, 0.14, 40.0);
        let stood = eye(&stand.view(0.0, 0.0, MODEL), 0.14);
        for pitch in [5.0, 60.0, 90.0, 130.0] {
            let cam = stand.view(0.0, pitch, MODEL);
            assert!(eye(&cam, 0.14).distance(stood) * EARTH_RADIUS_KM < 1e-6);
            let (bearing, seen) = sight(&cam, 0.14);
            assert!((seen - pitch).abs() < 0.1, "{pitch}: {seen}");
            assert!(wrap_lon(bearing - 40.0).abs() < 0.1, "{pitch}: {bearing}");
        }
    }

    #[test]
    fn ground_that_rises_over_it_lifts_it() {
        let cam = Cam {
            lat: 47.0,
            lon: 11.0,
            heading: 0.0,
            alt: 0.2,
            tilt: 0.0,
            look_up: 0.0,
        };
        let (mut stand, _) = StandingEye::of(&cam, 1.0, MODEL, |_, _| Some(1.0));
        stand.keep_over(1.1, 0.01);
        assert_eq!(stand.ground_km(), 1.0);
        stand.keep_over(1.3, 0.01);
        assert!((stand.ground_km() + stand.height_km() - 1.31).abs() < 1e-6);
    }
}
