//! The camera over the relief, as on the desktop (`navigation.rs`, `follow_ground`):
//! the looked-at point lies on the ground under the view centre, and a tilted camera
//! keeps clear of the slopes round it. Without it the phone's camera counted its height
//! from the sea, and a close view over high ground (Davos at 1,540 m) began inside the
//! hill.
use globecraft_core::camera::{Basis, Cam};
use globecraft_core::earth_model::EarthModel;
use globecraft_data::tiles::TileCache;
use std::time::{Duration, Instant};

const METERS_PER_KM: f64 = 1000.0;
const EARTH_CIRCUMFERENCE_KM: f64 = 40_075.0;
const METERS_PER_DEGREE_LAT: f64 = 111_320.0;
/// How deep the looked-at point may lie in the ground (km, and km per km of the
/// camera's distance) before it is lifted straight out rather than slid along the
/// line of sight: more than a finer elevation tile changes it (the desktop's values).
const BURIED_KM: f64 = 0.02;
const BURIED_PER_KM: f64 = 0.02;
/// After the heading or tilt last changed, the looked-at point stays put this long.
const ORBIT_HOLD: Duration = Duration::from_millis(250);
/// The looked-at point moves only when it is off the ground by more than this (km).
const GROUND_SETTLED_KM: f64 = 0.0005;
/// The camera keeps this far over the ground under it and round it (km, metres)...
const MIN_GROUND_CLEARANCE_KM: f64 = 0.01;
const CLEARANCE_RADIUS_M: f64 = 30.0;
/// ...at these points (unit offsets east and north): under it and eight round it.
const CLEARANCE_AROUND: [(f64, f64); 9] = [
    (0.0, 0.0),
    (1.0, 0.0),
    (-1.0, 0.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (0.7, 0.7),
    (0.7, -0.7),
    (-0.7, 0.7),
    (-0.7, -0.7),
];
/// The level the clearance reads: the relief's finest.
const CLEARANCE_ZOOM: u8 = 17;
/// Backing away along a nearly level line of sight rises at least this much a km.
const MIN_RISE_PER_KM: f64 = 0.087;

/// The ground under the looked-at point, and when the camera last turned about it.
#[derive(Default)]
pub(crate) struct Ground {
    /// How high the looked-at point is (km, exaggerated as the relief is drawn).
    pub km: f64,
    orbit_seen: (f64, f64),
    orbit_changed: Option<Instant>,
}

impl Ground {
    /// The view from `cam` at this ground.
    pub fn basis(&self, cam: &Cam, aspect: f64) -> Basis {
        cam.basis_over_ground(aspect, EarthModel::default(), self.km)
    }

    /// Moves the looked-at point onto the relief (while it shows) and keeps a tilted
    /// camera above it; true when the view changed.
    pub fn follow(
        &mut self,
        cam: &mut Cam,
        cache: &TileCache,
        relief: bool,
        exaggeration: f64,
    ) -> bool {
        if !relief {
            let changed = self.km != 0.0;
            self.km = 0.0;
            return changed;
        }
        let height_km = |lat: f64, lon: f64, zoom: u8, request: bool| {
            let metres = if request {
                cache.elevation_m(lat, lon, zoom)
            } else {
                cache.loaded_elevation_m(lat, lon, zoom)
            };
            metres.map(|m| f64::from(m) / METERS_PER_KM * exaggeration)
        };
        // About a tile across the view: the height of what is looked at.
        let zoom = (EARTH_CIRCUMFERENCE_KM / cam.alt.max(0.05))
            .log2()
            .clamp(0.0, 15.0) as u8;
        let under_point = height_km(cam.lat, cam.lon, zoom, true);
        let hit = cam.sight_hit(self.km, |lat, lon| height_km(lat, lon, zoom, false));
        let off_by = BURIED_KM + cam.alt * BURIED_PER_KM;
        // Deep in the ground (a jump to a mountain) or high over it (a jump to the
        // lowland): straight onto the ground; else slid along the line of sight, so
        // the picture stays still.
        let buried = under_point.filter(|ground| {
            *ground > self.km + off_by && (hit.is_none() || *ground > self.km + cam.alt)
        });
        let floating = under_point.filter(|ground| *ground < self.km - off_by);
        let mut changed = false;
        let rise = match (buried, hit, floating) {
            (Some(ground), _, _) | (None, None, Some(ground)) => {
                self.km = ground;
                changed = true;
                0.0
            }
            (None, Some(rise), _) => rise,
            (None, None, None) => 0.0,
        };
        // While the heading or tilt changes the view turns about the looked-at point.
        let orbit = (cam.heading, cam.tilt);
        if orbit != self.orbit_seen {
            self.orbit_seen = orbit;
            self.orbit_changed = Some(Instant::now());
        }
        let orbiting = self
            .orbit_changed
            .is_some_and(|changed| changed.elapsed() < ORBIT_HOLD);
        if !orbiting && rise.abs() > GROUND_SETTLED_KM {
            self.km += cam.slide_target(rise);
            changed = true;
        }
        if cam.tilt > 0.0 {
            changed |= self.keep_clear(cam, |lat, lon| height_km(lat, lon, CLEARANCE_ZOOM, true));
        }
        changed
    }

    /// Backs the camera away along the view line until it clears the ground under it
    /// and round it; true when it moved.
    fn keep_clear(&self, cam: &mut Cam, height_km: impl Fn(f64, f64) -> Option<f64>) -> bool {
        let basis = self.basis(cam, 1.0);
        let geometry = EarthModel::default().geometry();
        let (lat, lon) = geometry.coordinates(basis.c);
        let camera_km =
            (basis.c - geometry.position(lat, lon)).length() * globecraft_core::EARTH_RADIUS_KM;
        let metres_per_degree_lon = METERS_PER_DEGREE_LAT * lat.to_radians().cos().max(0.01);
        let Some(below_km) = CLEARANCE_AROUND
            .iter()
            .filter_map(|(east, north)| {
                height_km(
                    lat + north * CLEARANCE_RADIUS_M / METERS_PER_DEGREE_LAT,
                    lon + east * CLEARANCE_RADIUS_M / metres_per_degree_lon,
                )
            })
            .reduce(f64::max)
        else {
            return false;
        };
        let lacking = below_km + MIN_GROUND_CLEARANCE_KM - camera_km;
        if lacking <= 0.0 {
            return false;
        }
        let rise_per_km = cam.tilt.to_radians().cos().max(MIN_RISE_PER_KM);
        cam.alt += lacking / rise_per_km;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_over_lowered_ground_backs_away_from_a_slope_it_would_be_in() {
        // Looking level-ish at a point 1 km up, 50 m away: ground 1.2 km round the
        // camera puts it inside; it backs away till it clears.
        let ground = Ground {
            km: 1.0,
            ..Ground::default()
        };
        let mut cam = Cam {
            lat: 46.8,
            lon: 9.83,
            heading: 0.0,
            alt: 0.05,
            tilt: 60.0,
            look_up: 0.0,
        };
        assert!(ground.keep_clear(&mut cam, |_, _| Some(1.2)));
        let basis = ground.basis(&cam, 1.0);
        let geometry = EarthModel::default().geometry();
        let (lat, lon) = geometry.coordinates(basis.c);
        let above =
            (basis.c - geometry.position(lat, lon)).length() * globecraft_core::EARTH_RADIUS_KM;
        assert!(above >= 1.2 + MIN_GROUND_CLEARANCE_KM - 1e-6, "{above}");
        // Ground it clears leaves it where it is.
        let before = cam;
        assert!(!ground.keep_clear(&mut cam, |_, _| Some(0.9)));
        assert_eq!(cam, before);
    }
}
