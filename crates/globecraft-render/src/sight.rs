//! Line of sight and viewshed (E8): what an eye a little above the ground sees. Along
//! each line from the eye, a point is seen when the slope up to it is at least the
//! steepest slope to any nearer ground; the Earth's curve (with the usual refraction)
//! lowers the far ground. The buildings shown stand on the ground: they hide what is
//! behind them, and an eye over one stands on its roof.
use crate::screen_raster::Sample;
use crate::weather::over;
use globecraft_core::{EARTH_RADIUS_M, KM_PER_DEGREE};
use globecraft_data::buildings::BuildingTile;
use globecraft_data::tiles::{LoadedElevation, TileCache};
use rayon::prelude::*;
use std::sync::Arc;

/// Light bends a seventh of the way round with the Earth (standard refraction).
const REFRACTION_COEFFICIENT: f64 = 0.13;
/// Directions a viewshed is swept along (a quarter degree apart).
const VIEWSHED_AZIMUTHS: usize = 1440;
/// Steps along each direction at most; the step is at least [`MIN_STEP_M`].
const MAX_VIEWSHED_STEPS: usize = 600;
const MIN_STEP_M: f64 = 30.0;
/// Elevation is read at about this many texels per sweep step or sample.
const TEXELS_PER_STEP: f64 = 2.0;
/// An elevation tile's width in texels, for choosing its level.
const ELEVATION_TILE_PX: f64 = 512.0;
const MAX_SIGHT_ZOOM: f64 = 14.0;
const SEEN_TINT: [u8; 4] = [60, 220, 90, 110];
const HIDDEN_TINT: [u8; 4] = [210, 40, 40, 80];

/// How far the ground `distance_m` away sinks below the eye's level.
pub(crate) fn curve_drop_m(distance_m: f64) -> f64 {
    distance_m * distance_m * (1.0 - REFRACTION_COEFFICIENT) / (2.0 * EARTH_RADIUS_M)
}

/// Whether each ground point (distance from the eye in metres, height in metres; none
/// for unknown ground, taken as sea level), in order of distance, is seen from an eye
/// at `eye_m` above sea level.
pub fn sweep(eye_m: f64, ground: impl IntoIterator<Item = (f64, Option<f32>)>) -> Vec<bool> {
    let mut steepest = f64::NEG_INFINITY;
    ground
        .into_iter()
        .map(|(distance, height)| {
            let height = f64::from(height.unwrap_or_default()) - curve_drop_m(distance);
            let slope = (height - eye_m) / distance.max(f64::EPSILON);
            let seen = slope >= steepest;
            steepest = steepest.max(slope);
            seen
        })
        .collect()
}

/// East and north of `(lat0, lon0)` in metres, flat about it (good to a few metres
/// over the hundred kilometres a viewshed reaches).
fn local_m(lat0: f64, lon0: f64, lat: f64, lon: f64) -> (f64, f64) {
    let east = (lon - lon0 + 180.0).rem_euclid(360.0) - 180.0;
    let metres = KM_PER_DEGREE * 1000.0;
    (
        east * metres * lat0.to_radians().cos(),
        (lat - lat0) * metres,
    )
}

/// The elevation level whose texels are about `step_m` / [`TEXELS_PER_STEP`] at `lat`.
pub fn elevation_zoom(step_m: f64, lat: f64) -> u8 {
    let world_m = globecraft_core::KM_PER_DEGREE * 1000.0 * 360.0 * lat.to_radians().cos();
    (world_m / (ELEVATION_TILE_PX * step_m / TEXELS_PER_STEP))
        .log2()
        .clamp(0.0, MAX_SIGHT_ZOOM) as u8
}

/// Asks for the elevation tiles at `zoom` over the box around `(lat, lon)`.
fn request_elevation(cache: &TileCache, lat: f64, lon: f64, half_deg: (f64, f64), zoom: u8) {
    let tile_deg = 360.0 / f64::from(1u32 << zoom);
    let steps = |half: f64| ((2.0 * half / (tile_deg / 2.0)).ceil() as usize).min(64);
    let (rows, columns) = (steps(half_deg.0), steps(half_deg.1));
    for row in 0..=rows {
        for column in 0..=columns {
            let at_lat = lat - half_deg.0 + 2.0 * half_deg.0 * row as f64 / rows.max(1) as f64;
            let at_lon =
                lon - half_deg.1 + 2.0 * half_deg.1 * column as f64 / columns.max(1) as f64;
            let _ = cache.elevation_m(at_lat.clamp(-85.0, 85.0), at_lon, zoom);
        }
    }
}

/// Sweeps the viewshed of an eye `eye_above_ground_m` over `at`, out to `radius_km`,
/// on the Rayon pool: asks for the elevation it needs first, reads what is loaded,
/// and hands the result to `done` (again once more elevation has arrived, by the
/// caller's choice).
pub fn sweep_in_background(
    at: (f64, f64),
    eye_above_ground_m: f64,
    radius_km: f64,
    cache: Arc<TileCache>,
    buildings: Vec<Arc<BuildingTile>>,
    done: impl FnOnce(Viewshed) + Send + 'static,
) {
    rayon::spawn(move || {
        let (lat, lon) = at;
        let step_m = (radius_km * 1000.0 / MAX_VIEWSHED_STEPS as f64).max(MIN_STEP_M);
        let zoom = elevation_zoom(step_m, lat);
        let half_lat = radius_km / KM_PER_DEGREE;
        let half_lon = half_lat / lat.to_radians().cos().max(f64::EPSILON);
        request_elevation(&cache, lat, lon, (half_lat, half_lon), zoom);
        let heights = LoadedElevation::new(&cache, zoom);
        let height =
            |lat: f64, lon: f64| with_buildings(heights.height_m(lat, lon), &buildings, lat, lon);
        done(Viewshed::compute(
            lat,
            lon,
            eye_above_ground_m,
            radius_km,
            &height,
        ));
    });
}

/// The height at `(lat, lon)` (metres): the ground's (`ground`, none where unknown)
/// with the tallest block of `buildings` there standing on it.
pub fn with_buildings(
    ground: Option<f32>,
    buildings: &[Arc<BuildingTile>],
    lat: f64,
    lon: f64,
) -> Option<f32> {
    let block = buildings
        .iter()
        .filter(|tile| tile.heights.tallest_m > 0.0)
        .filter_map(|tile| tile.heights.at(lat, lon))
        .fold(0.0f32, f32::max);
    if block > 0.0 {
        Some(ground.unwrap_or_default() + block)
    } else {
        ground
    }
}

/// What is seen from an eye over one place, out to a radius.
pub struct Viewshed {
    lat: f64,
    lon: f64,
    radius_m: f64,
    step_m: f64,
    steps: usize,
    /// Direction by direction (clockwise from north), step by step.
    seen: Vec<bool>,
}

impl Viewshed {
    /// Swept from an eye `eye_above_ground_m` over the ground at `(lat, lon)`, out to
    /// `radius_km`, reading `height` (metres; none where no elevation is known).
    pub fn compute(
        lat: f64,
        lon: f64,
        eye_above_ground_m: f64,
        radius_km: f64,
        height: &(dyn Fn(f64, f64) -> Option<f32> + Sync),
    ) -> Self {
        let radius_m = radius_km * 1000.0;
        let step_m = (radius_m / MAX_VIEWSHED_STEPS as f64).max(MIN_STEP_M);
        let steps = (radius_m / step_m).ceil() as usize;
        let eye_m = f64::from(height(lat, lon).unwrap_or_default()) + eye_above_ground_m;
        let metres = KM_PER_DEGREE * 1000.0;
        let seen = (0..VIEWSHED_AZIMUTHS)
            .into_par_iter()
            .flat_map_iter(|azimuth| {
                let (sin, cos) = (azimuth as f64 * 360.0 / VIEWSHED_AZIMUTHS as f64)
                    .to_radians()
                    .sin_cos();
                sweep(
                    eye_m,
                    (1..=steps).map(|step| {
                        let distance = step as f64 * step_m;
                        let north = lat + distance * cos / metres;
                        let east = lon + distance * sin / (metres * lat.to_radians().cos());
                        (distance, height(north, east))
                    }),
                )
            })
            .collect();
        Self {
            lat,
            lon,
            radius_m,
            step_m,
            steps,
            seen,
        }
    }

    /// Whether `(lat, lon)` is seen; `None` beyond the radius.
    pub fn seen_at(&self, lat: f64, lon: f64) -> Option<bool> {
        let (east, north) = local_m(self.lat, self.lon, lat, lon);
        let distance = east.hypot(north);
        if distance > self.radius_m {
            return None;
        }
        if distance < self.step_m {
            return Some(true);
        }
        let turn = east.atan2(north).to_degrees().rem_euclid(360.0);
        let azimuth =
            (turn / 360.0 * VIEWSHED_AZIMUTHS as f64).round() as usize % VIEWSHED_AZIMUTHS;
        let step = ((distance / self.step_m).round() as usize).clamp(1, self.steps) - 1;
        Some(self.seen[azimuth * self.steps + step])
    }

    /// The share of the swept ground that is seen (0 … 1).
    pub fn seen_share(&self) -> f64 {
        self.seen.iter().filter(|seen| **seen).count() as f64 / self.seen.len().max(1) as f64
    }
}

/// The viewshed as a screen picture's sample: seen ground green, hidden ground red.
pub fn viewshed_sample(viewshed: Arc<Viewshed>) -> Sample {
    Arc::new(move |lat, lon, pixel| match viewshed.seen_at(lat, lon) {
        Some(true) => over(pixel, SEEN_TINT),
        Some(false) => over(pixel, HIDDEN_TINT),
        None => {}
    })
}

/// Points along the great circle from `from` to `to`, each with whether the ground
/// there is seen from an eye `eye_above_ground_m` over `from`.
pub fn line_of_sight(
    from: (f64, f64),
    to: (f64, f64),
    eye_above_ground_m: f64,
    samples: usize,
    height: &dyn Fn(f64, f64) -> Option<f32>,
) -> Vec<((f64, f64), bool)> {
    let total_m = globecraft_core::math::haversine_km(from, to) * 1000.0;
    let points: Vec<(f64, f64)> = globecraft_core::math::great_circle(from, to, samples.max(1))
        .into_iter()
        .skip(1)
        .map(globecraft_core::math::v3_to_ll)
        .collect();
    let count = points.len().max(1) as f64;
    let eye_m = f64::from(height(from.0, from.1).unwrap_or_default()) + eye_above_ground_m;
    let seen = sweep(
        eye_m,
        points
            .iter()
            .enumerate()
            .map(|(index, &(lat, lon))| ((index + 1) as f64 / count * total_m, height(lat, lon))),
    );
    points.into_iter().zip(seen).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 40 m block 300 m east of an eye on flat ground hides the ground behind it
    /// along that way only; from its roof the eye sees over it.
    #[test]
    fn a_building_hides_what_is_behind_it_and_an_eye_on_it_sees_over() {
        use globecraft_data::buildings::{Building, Heights};
        let degree_m = KM_PER_DEGREE * 1000.0;
        let (east, half) = (300.0 / degree_m, 15.0 / degree_m);
        let block = Building {
            rings: vec![vec![
                (-half, east - half),
                (-half, east + half),
                (half, east + half),
                (half, east - half),
            ]],
            walls: vec![vec![true; 4]],
            roof: vec![0, 1, 2, 0, 2, 3],
            base_m: 0.0,
            top_m: 40.0,
            roof_colour: None,
            wall_colour: None,
            shaped: None,
            open_roof: 2,
        };
        let heights = Heights::of((0.01, -0.01), (-0.01, 0.01), [&block]);
        let tiles = vec![Arc::new(BuildingTile {
            buildings: vec![block],
            heights,
        })];
        let height = |lat: f64, lon: f64| with_buildings(Some(0.0), &tiles, lat, lon);
        let viewshed = Viewshed::compute(0.0, 0.0, 2.0, 1.0, &height);
        assert_eq!(viewshed.seen_at(0.0, 600.0 / degree_m), Some(false));
        assert_eq!(viewshed.seen_at(0.0, -600.0 / degree_m), Some(true));
        assert_eq!(viewshed.seen_at(600.0 / degree_m, 0.0), Some(true));
        // On the roof, 2 m over it: the ground beyond shows again.
        let line = line_of_sight((0.0, east), (0.0, 0.009), 2.0, 200, &height);
        assert!(line.last().unwrap().1);
        assert_eq!(with_buildings(None, &tiles, 0.0, east), Some(40.0));
        assert_eq!(with_buildings(None, &tiles, 0.0, 0.0), None);
    }

    /// A ridge 200 m high 1 km east of the eye on flat ground at sea level.
    fn ridge(lat: f64, lon: f64) -> Option<f32> {
        let (east, north) = local_m(0.0, 0.0, lat, lon);
        Some(if (900.0..1100.0).contains(&east) && north.abs() < 2000.0 {
            200.0
        } else {
            0.0
        })
    }

    #[test]
    fn a_ridge_hides_the_ground_behind_it_until_far_enough() {
        let seen = sweep(
            2.0,
            [
                (500.0, Some(0.0)),
                (1000.0, Some(200.0)),
                (3000.0, Some(0.0)),
                (3000.0, Some(700.0)),
            ],
        );
        assert_eq!(seen, [true, true, false, true]);
    }

    #[test]
    fn the_curve_of_the_earth_hides_far_flat_ground() {
        // An eye 2 m up sees about 5.4 km over flat sea (with refraction): the sea at
        // the horizon hides what lies beyond.
        let seen = sweep(
            2.0,
            (1..=100).map(|step| (f64::from(step) * 100.0, Some(0.0))),
        );
        assert!(seen[39], "4 km seen");
        assert!(!seen[79], "8 km hidden");
    }

    #[test]
    fn a_viewshed_is_green_before_a_ridge_and_red_behind_it() {
        let shed = Viewshed::compute(0.0, 0.0, 2.0, 3.0, &ridge);
        let east = |metres: f64| metres / (KM_PER_DEGREE * 1000.0);
        assert_eq!(shed.seen_at(0.0, east(500.0)), Some(true));
        assert_eq!(shed.seen_at(0.0, east(2000.0)), Some(false));
        assert_eq!(shed.seen_at(0.0, -east(2000.0)), Some(true));
        assert_eq!(shed.seen_at(0.0, east(4000.0)), None);
        let share = shed.seen_share();
        assert!(share > 0.5 && share < 1.0, "{share}");
    }

    #[test]
    fn the_line_of_sight_turns_hidden_past_the_ridge() {
        let east = |metres: f64| metres / (KM_PER_DEGREE * 1000.0);
        let line = line_of_sight((0.0, 0.0), (0.0, east(3000.0)), 2.0, 60, &ridge);
        let first_hidden = line
            .iter()
            .position(|(_, seen)| !seen)
            .expect("hidden part");
        let (_, lon) = line[first_hidden].0;
        // The ridge's flat top beyond its front edge is already out of sight.
        assert!(
            lon > east(900.0) && lon <= east(1100.0),
            "{}",
            lon / east(1.0)
        );
        assert!(!line.last().unwrap().1);
    }
}
