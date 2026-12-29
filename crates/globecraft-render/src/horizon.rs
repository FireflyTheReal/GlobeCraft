//! The mountains round a place as an eye there sees them: the outlines of the ground,
//! ridge behind ridge out to the skyline, and which summits show (the phone's mountain
//! view). Seen from the eye, the ground along a direction rises, then falls away behind
//! an edge; joined over the directions, those edges are the lines of a drawn panorama.
use crate::sight::{curve_drop_m, elevation_zoom};
use globecraft_core::{EARTH_RADIUS_M, math::haversine_km};
use globecraft_data::tiles::{LoadedElevation, TileCache};
use rayon::prelude::*;
use std::sync::Arc;

/// Directions looked along: a tenth of a degree apart, under two points on a phone.
const DIRECTIONS: usize = 3_600;
/// The nearest ground looked at, and the farthest: the Himalaya is seen from 230 km.
const NEAREST_M: f64 = 20.0;
const FARTHEST_M: f64 = 250_000.0;
/// A step outward: this share of the distance, and at least so many metres.
const STEP_SHARE: f64 = 0.004;
const LEAST_STEP_M: f64 = 10.0;
/// Ground nearer than this draws no edge: the elevation model is too coarse for it.
const NEAREST_EDGE_M: f64 = 150.0;
/// The skyline is drawn from here on: something always bounds the sky.
const NEAREST_SKYLINE_M: f64 = 40.0;
/// An edge counts when the ground seen next lies farther by this share, and metres.
const GAP_SHARE: f64 = 0.03;
const LEAST_GAP_M: f64 = 80.0;
/// The edges of two neighbouring directions are one line when they are this near:
/// in height (degrees, off where the line was or was heading: a wall falls steeply, but
/// evenly) and in distance (its logarithm).
const JOIN_DEG: f64 = 0.3;
const JOIN_DISTANCE: f64 = 0.12;
/// Shorter lines are crumbs (directions).
const LEAST_LINE: usize = 5;
/// A summit is searched for on the ground this near its place (texels each way): maps
/// and elevation models differ by a little.
const SUMMIT_REACH: i32 = 2;
/// Ground this near before a summit does not hide it: its own slopes (a share).
const SUMMIT_FOOT: f64 = 0.03;
/// A summit this little below what hides it still shows (slope).
const SUMMIT_MARGIN: f64 = 0.0007;

/// A point of an outline as seen from the eye.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgePoint {
    pub bearing_deg: f32,
    /// Over the level, degrees.
    pub height_deg: f32,
    pub distance_km: f32,
}

/// A summit to look for.
#[derive(Clone, Debug, PartialEq)]
pub struct Summit {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// Its height on the map, metres.
    pub elevation_m: Option<i32>,
}

/// A summit that shows, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct SeenSummit {
    pub summit: Summit,
    pub at: EdgePoint,
}

/// Directions the edge of the land against the sky is told in: four a degree, from north.
pub const LAND_STEPS: usize = 1_440;

/// How high the land stands against the sky all round an eye, degrees over the level: under
/// it from a summit, whose horizon lies lower. Flat where nothing is known.
#[derive(Clone, Debug, Default)]
pub struct Land(Arc<[f32]>);

impl Land {
    /// From heights at even steps round from north.
    pub fn new(edge: Vec<f32>) -> Self {
        Self(edge.into())
    }

    /// How high it stands towards `bearing_deg`, degrees.
    pub fn up(&self, bearing_deg: f32) -> f32 {
        if self.0.is_empty() || !bearing_deg.is_finite() {
            return 0.0;
        }
        let step = bearing_deg.rem_euclid(360.0) * self.0.len() as f32 / 360.0;
        self.0[step.round() as usize % self.0.len()]
    }

    /// Its heights at even steps round from north; none where it is flat.
    pub fn edge(&self) -> &[f32] {
        &self.0
    }

    /// The same land, not only as high.
    pub fn is(&self, other: &Self) -> bool {
        self.0.is_empty() && other.0.is_empty() || Arc::ptr_eq(&self.0, &other.0)
    }
}

/// The ground round an eye.
#[derive(Clone, Debug, Default)]
pub struct Skyline {
    /// The height of the ground under the eye, metres; none while it loads.
    pub ground_m: Option<f64>,
    /// Its edge against the sky, without a gap: `lines` leave out what is near or short.
    pub land: Land,
    pub lines: Vec<Vec<EdgePoint>>,
    pub summits: Vec<SeenSummit>,
}

/// The distances looked at and the elevation level read at each.
fn steps(lat: f64) -> Vec<(f64, u8)> {
    let mut steps = Vec::new();
    let mut distance = NEAREST_M;
    while distance < FARTHEST_M {
        let step = (distance * STEP_SHARE).max(LEAST_STEP_M);
        steps.push((distance, elevation_zoom(step, lat)));
        distance += step;
    }
    steps
}

/// The place `distance_m` from (`lat`, `lon`) towards `bearing` (radians).
fn destination(lat: f64, lon: f64, bearing: f64, distance_m: f64) -> (f64, f64) {
    let (sin_lat, cos_lat) = lat.to_radians().sin_cos();
    let (sin_far, cos_far) = (distance_m / EARTH_RADIUS_M).sin_cos();
    let there = (sin_lat * cos_far + cos_lat * sin_far * bearing.cos()).clamp(-1.0, 1.0);
    let east = (bearing.sin() * sin_far * cos_lat).atan2(cos_far - sin_lat * there);
    (there.asin().to_degrees(), lon + east.to_degrees())
}

/// The bearing from one place to another, radians.
fn bearing(from: (f64, f64), to: (f64, f64)) -> f64 {
    let (a, b) = (from.0.to_radians(), to.0.to_radians());
    let east = (to.1 - from.1).to_radians();
    (east.sin() * b.cos()).atan2(a.cos() * b.sin() - a.sin() * b.cos() * east.cos())
}

/// A place picked on a map this near a summit means the summit: 20 m beside the Mönch's the
/// ground is 24 m lower, and the top hid half the sky.
const TOP_REACH_M: f64 = 60.0;
/// All the ground this far round a summit lies lower.
const TOP_ROUND_M: f64 = 100.0;
/// Less than this above the place picked it is no other place, metres.
const TOP_HIGHER_M: f64 = 3.0;

/// The summit right beside `at`, if there is one, and its height: the highest ground near,
/// lower all round.
fn top_beside(
    at: (f64, f64),
    mut read: impl FnMut((f64, f64)) -> Option<f64>,
) -> Option<((f64, f64), f64)> {
    let here = read(at)?;
    let mut ring = |distance: f64, spokes: usize| {
        let bearings = (0..spokes).map(|n| std::f64::consts::TAU * n as f64 / spokes as f64);
        let places = bearings.map(|bearing| destination(at.0, at.1, bearing, distance));
        let heights = places.filter_map(|there| Some((there, read(there)?)));
        heights.max_by(|a, b| a.1.total_cmp(&b.1))
    };
    let within = (1..=6).filter_map(|n| ring(TOP_REACH_M * f64::from(n) / 6.0, 24));
    let top = within.max_by(|a, b| a.1.total_cmp(&b.1))?;
    let round = [0.8, 1.0, 1.2].map(|share| ring(TOP_ROUND_M * share, 36));
    let lower = round
        .iter()
        .all(|one| one.is_some_and(|(_, up)| up < top.1));
    (lower && top.1 > here + TOP_HIGHER_M).then_some(top)
}

/// Where someone stands who picked (`lat`, `lon`) on a map: there, or on the summit right
/// beside it, as far as the elevation loaded tells.
pub fn standing_place(cache: &TileCache, (lat, lon): (f64, f64)) -> (f64, f64) {
    let zoom = steps(lat)[0].1;
    let mut heights = Heights::new(cache);
    top_beside((lat, lon), |there| heights.at(there, zoom)).map_or((lat, lon), |(top, _)| top)
}

/// Asks for all the elevation a skyline from (`lat`, `lon`) reads.
pub fn request(cache: &TileCache, lat: f64, lon: f64) {
    /// Directions and distances apart less than half a tile at every level.
    const SPOKES: usize = 48;
    const STRIDE: usize = 24;
    for (distance, zoom) in steps(lat).into_iter().step_by(STRIDE) {
        for spoke in 0..SPOKES {
            let bearing = std::f64::consts::TAU * spoke as f64 / SPOKES as f64;
            let (lat, lon) = destination(lat, lon, bearing, distance);
            let _ = cache.elevation_m(lat, lon, zoom);
        }
    }
}

/// The loaded elevation at every level, read by one thread.
struct Heights<'a> {
    levels: Vec<Option<LoadedElevation<'a>>>,
    cache: &'a TileCache,
}

impl<'a> Heights<'a> {
    fn new(cache: &'a TileCache) -> Self {
        Self {
            levels: std::iter::repeat_with(|| None).take(32).collect(),
            cache,
        }
    }

    fn at(&mut self, (lat, lon): (f64, f64), zoom: u8) -> Option<f64> {
        let cache = self.cache;
        self.levels[usize::from(zoom)]
            .get_or_insert_with(|| LoadedElevation::new(cache, zoom))
            .height_m(lat, lon)
            .map(f64::from)
    }
}

/// What an eye sees `eye_over_ground_m` over `at` (`standing_place`), from the elevation
/// loaded so far, with those of `summits` that show.
pub fn skyline(
    cache: &TileCache,
    at: (f64, f64),
    eye_over_ground_m: f64,
    summits: &[Summit],
) -> Skyline {
    let (lat, lon) = standing_place(cache, at);
    let ground_m = Heights::new(cache).at((lat, lon), steps(lat)[0].1);
    compute((lat, lon), ground_m, eye_over_ground_m, summits, || {
        let mut heights = Heights::new(cache);
        move |at, zoom| heights.at(at, zoom)
    })
}

/// Works [`skyline`] out on the Rayon pool and hands it to `done`.
pub fn skyline_in_background(
    cache: Arc<TileCache>,
    at: (f64, f64),
    eye_over_ground_m: f64,
    summits: Vec<Summit>,
    done: impl FnOnce(Skyline) + Send + 'static,
) {
    rayon::spawn(move || done(skyline(&cache, at, eye_over_ground_m, &summits)));
}

/// As [`skyline`], over ground read by what `reader` makes (one for each thread).
fn compute<R: FnMut((f64, f64), u8) -> Option<f64>>(
    at: (f64, f64),
    ground_m: Option<f64>,
    eye_over_ground_m: f64,
    summits: &[Summit],
    reader: impl Fn() -> R + Sync,
) -> Skyline {
    let steps = steps(at.0);
    let eye_m = ground_m.unwrap_or_default() + eye_over_ground_m;
    let slope =
        |height_m: f64, distance: f64| (height_m - curve_drop_m(distance) - eye_m) / distance;
    let (columns, tops): (Vec<Vec<(f64, f64)>>, Vec<f64>) = (0..DIRECTIONS)
        .into_par_iter()
        .map_init(&reader, |read, n| {
            let bearing = std::f64::consts::TAU * n as f64 / DIRECTIONS as f64;
            let mut top = f64::NEG_INFINITY;
            let edges = edges(steps.iter().map(|&(distance, zoom)| {
                let there = destination(at.0, at.1, bearing, distance);
                let slope = slope(read(there, zoom).unwrap_or_default(), distance);
                top = top.max(slope);
                (distance, slope)
            }));
            (edges, top)
        })
        .unzip();
    let summits = summits
        .par_iter()
        .map_init(&reader, |read, summit| {
            seen(at, &steps, summit, read, &slope).map(|at| SeenSummit {
                summit: summit.clone(),
                at,
            })
        })
        .flatten()
        .collect();
    Skyline {
        ground_m,
        // Seen from an eye whose own height is not known it would stand far too high.
        land: ground_m.map_or_else(Land::default, |_| land(&tops)),
        lines: join(&columns),
        summits,
    }
}

/// The land's edge from the steepest slope along each direction: the highest within each
/// step, so that no tip is lost.
fn land(tops: &[f64]) -> Land {
    let edge = (0..LAND_STEPS).map(|step| {
        let middle = (step as f64 / LAND_STEPS as f64 * tops.len() as f64).round() as usize;
        let around = [middle + tops.len() - 1, middle, middle + 1];
        let highest = around.map(|n| tops[n % tops.len()]);
        highest.into_iter().fold(f64::NEG_INFINITY, f64::max)
    });
    Land::new(edge.map(|slope| slope.atan().to_degrees() as f32).collect())
}

/// The edges along one direction, nearest first (distance and slope), from the slopes
/// up to its ground in order of distance.
fn edges(ground: impl Iterator<Item = (f64, f64)>) -> Vec<(f64, f64)> {
    let mut edges = Vec::new();
    let mut crest: Option<(f64, f64)> = None;
    let mut hidden = false;
    for (distance, slope) in ground {
        if let Some((near, steepest)) = crest {
            if slope <= steepest {
                hidden = true;
                continue;
            }
            let gap = (near * GAP_SHARE).max(LEAST_GAP_M);
            if hidden && distance - near > gap && near > NEAREST_EDGE_M {
                edges.push((near, steepest));
            }
        }
        crest = Some((distance, slope));
        hidden = false;
    }
    edges.extend(crest.filter(|(distance, _)| *distance > NEAREST_SKYLINE_M));
    edges
}

/// Joins the edges of neighbouring directions into lines.
fn join(columns: &[Vec<(f64, f64)>]) -> Vec<Vec<EdgePoint>> {
    let mut done = Vec::new();
    let mut open: Vec<Vec<EdgePoint>> = Vec::new();
    // Once round and the first direction again, so that the lines meet in the north.
    for n in 0..=columns.len() {
        let mut taken = vec![false; open.len()];
        let mut begun = Vec::new();
        for &(distance, slope) in &columns[n % columns.len()] {
            let point = EdgePoint {
                bearing_deg: (n as f64 * 360.0 / columns.len() as f64) as f32,
                height_deg: slope.atan().to_degrees() as f32,
                distance_km: (distance / 1000.0) as f32,
            };
            let apart = |line: &Vec<EdgePoint>| {
                let last = line[line.len() - 1];
                let before = line[line.len().saturating_sub(2)].height_deg;
                let level = (last.height_deg - point.height_deg).abs();
                let onward = (2.0 * last.height_deg - before - point.height_deg).abs();
                let up = f64::from(level.min(onward)) / JOIN_DEG;
                let away =
                    f64::from((last.distance_km / point.distance_km).ln().abs()) / JOIN_DISTANCE;
                (up < 1.0 && away < 1.0).then_some(up + away)
            };
            let nearest = open
                .iter()
                .enumerate()
                .filter(|(n, _)| !taken[*n])
                .filter_map(|(n, line)| Some((n, apart(line)?)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            match nearest {
                Some((n, _)) => {
                    taken[n] = true;
                    open[n].push(point);
                }
                None => begun.push(vec![point]),
            }
        }
        let mut goes_on = taken.into_iter();
        open = open
            .into_iter()
            .filter_map(|line| {
                if goes_on.next() == Some(true) {
                    Some(line)
                } else {
                    done.push(line);
                    None
                }
            })
            .collect();
        open.extend(begun);
    }
    done.extend(open);
    done.retain(|line| line.len() >= LEAST_LINE);
    done
}

/// Where a summit shows from the eye at `at`, if it does.
fn seen(
    at: (f64, f64),
    steps: &[(f64, u8)],
    summit: &Summit,
    read: &mut impl FnMut((f64, f64), u8) -> Option<f64>,
    slope: &impl Fn(f64, f64) -> f64,
) -> Option<EdgePoint> {
    let distance = haversine_km(at, (summit.lat, summit.lon)) * 1000.0;
    let reached = steps.partition_point(|(step, _)| *step < distance);
    let &(_, zoom) = steps.get(reached)?;
    if distance < NEAREST_EDGE_M {
        return None;
    }
    let towards = bearing(at, (summit.lat, summit.lon));
    // The top of the ground round it, as the outline has it.
    let texel = 360.0 / f64::from(1u32 << zoom) / 512.0;
    let mut top = f64::NEG_INFINITY;
    for north in -SUMMIT_REACH..=SUMMIT_REACH {
        for east in -SUMMIT_REACH..=SUMMIT_REACH {
            let lat = summit.lat + f64::from(north) * texel * summit.lat.to_radians().cos();
            let lon = summit.lon + f64::from(east) * texel;
            top = top.max(read((lat, lon), zoom).unwrap_or(f64::NEG_INFINITY));
        }
    }
    let up = slope(top.is_finite().then_some(top)?, distance);
    let hidden = steps
        .iter()
        .take_while(|(step, _)| *step < distance * (1.0 - SUMMIT_FOOT))
        .any(|&(step, zoom)| {
            let ground = read(destination(at.0, at.1, towards, step), zoom);
            ground.is_some_and(|ground| slope(ground, step) > up + SUMMIT_MARGIN)
        });
    (!hidden).then(|| EdgePoint {
        bearing_deg: towards.to_degrees().rem_euclid(360.0) as f32,
        height_deg: up.atan().to_degrees() as f32,
        distance_km: (distance / 1000.0) as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: (f64, f64) = (47.0, 11.0);

    /// Two cones on a plain: one 1,000 m high 10 km to the east, one 3,000 m high
    /// 30 km to the north-east, and one hidden behind the first.
    fn cones() -> Vec<Summit> {
        [
            ("East", 90.0, 10e3, 1_000),
            ("Far", 45.0, 30e3, 3_000),
            ("Behind", 90.0, 25e3, 900),
        ]
        .map(|(name, bearing, distance, height): (&str, f64, f64, i32)| {
            let (lat, lon) = destination(EYE.0, EYE.1, bearing.to_radians(), distance);
            Summit {
                name: name.into(),
                lat,
                lon,
                elevation_m: Some(height),
            }
        })
        .to_vec()
    }

    fn ground(at: (f64, f64)) -> f64 {
        cones()
            .iter()
            .map(|cone| {
                let away = haversine_km(at, (cone.lat, cone.lon)) * 1000.0;
                (f64::from(cone.elevation_m.unwrap()) - away * 0.5).max(0.0)
            })
            .fold(0.0, f64::max)
    }

    #[test]
    fn mountains_stand_where_they_are_and_hide_what_is_behind() {
        let skyline = compute(EYE, Some(0.0), 2.0, &cones(), || |at, _| Some(ground(at)));
        let seen: Vec<&str> = skyline
            .summits
            .iter()
            .map(|s| s.summit.name.as_str())
            .collect();
        assert_eq!(seen, ["East", "Far"]);
        let east = skyline.summits[0].at;
        assert!((east.bearing_deg - 90.0).abs() < 0.1);
        // 1,000 m less the curve's 7 m over 10 km: 5.66 degrees up.
        assert!((east.height_deg - 5.66).abs() < 0.1, "{}", east.height_deg);
        // The outline passes through both tops.
        for summit in &skyline.summits {
            let on_line = skyline.lines.iter().flatten().any(|point| {
                (point.bearing_deg - summit.at.bearing_deg).abs() < 0.1
                    && (point.height_deg - summit.at.height_deg).abs() < 0.15
                    && (point.distance_km / summit.at.distance_km - 1.0).abs() < 0.03
            });
            assert!(on_line, "{}", summit.summit.name);
        }
        // Over the plain, the skyline is the sea's: a little under the level.
        let west = skyline.lines.iter().flatten();
        let west = west.filter(|point| (point.bearing_deg - 250.0).abs() < 0.05);
        let west: Vec<f32> = west.map(|point| point.height_deg).collect();
        assert!(west.iter().all(|up| (-0.2..0.0).contains(up)), "{west:?}");
        // The land's edge has them all.
        let land = &skyline.land;
        assert!((-0.2..0.0).contains(&land.up(250.0)) && land.edge().len() == LAND_STEPS);
        assert!((land.up(90.0) - east.height_deg).abs() < 0.2);
        assert!((land.up(450.0) - land.up(90.0)).abs() < 1e-6);
    }

    /// From a summit the horizon lies under the level; before a wall right there the sky
    /// begins at its top, though no line is drawn of what is so near.
    #[test]
    fn the_land_has_no_gaps_on_summits_and_under_walls() {
        let over = |ground: fn(f64) -> f64, at_eye: f64| {
            let read = move |at, _| Some(ground(haversine_km(EYE, at) * 1_000.0));
            compute(EYE, Some(at_eye), 2.0, &[], || read).land
        };
        let summit = over(|away| (3_000.0 - away * 0.7).max(0.0), 3_000.0);
        let dip = |up: &f32| (-2.0..-1.4).contains(up);
        assert!(summit.edge().iter().all(dip), "{:?}", summit.up(0.0));
        let wall = over(
            |away| {
                if away > 15.0 && away < 35.0 {
                    40.0
                } else {
                    0.0
                }
            },
            0.0,
        );
        assert!(
            wall.edge().iter().all(|up| *up > 45.0),
            "{:?}",
            wall.up(0.0)
        );
        // While the ground under the eye loads nothing is known.
        let loading = compute(EYE, None, 2.0, &[], || |_, _| Some(2_000.0));
        assert!(loading.land.edge().is_empty() && loading.land.up(10.0) == 0.0);
    }

    #[test]
    fn a_ridge_before_a_mountain_is_a_line_of_its_own() {
        // Slopes along one direction: up a ridge at 2 km, a valley, the mountain.
        let ground = [
            (1_000.0, 0.05),
            (2_000.0, 0.1),
            (2_100.0, 0.08),
            (5_000.0, 0.09),
            (8_000.0, 0.2),
            (8_100.0, 0.1),
        ];
        assert_eq!(edges(ground.into_iter()), [(2_000.0, 0.1), (8_000.0, 0.2)]);
        // Rising all the way it is one.
        let ground = [(1_000.0, 0.05), (1_010.0, 0.1), (1_020.0, 0.2)];
        assert_eq!(edges(ground.into_iter()), [(1_020.0, 0.2)]);
    }

    #[test]
    fn beside_a_summit_one_stands_on_it() {
        let cone = |at: (f64, f64)| Some(4_000.0 - haversine_km(EYE, at) * 1_000.0);
        let beside = destination(EYE.0, EYE.1, 1.0, 25.0);
        let (top, up) = top_beside(beside, cone).unwrap();
        assert!(
            haversine_km(EYE, top) < 0.006 && up > 3_994.0,
            "{top:?} {up}"
        );
        // On it, on a slope, under a wall and on a plain one stays.
        assert!(top_beside(EYE, cone).is_none());
        assert!(top_beside(destination(EYE.0, EYE.1, 1.0, 300.0), cone).is_none());
        let wall = |at: (f64, f64)| Some(if at.1 > EYE.1 + 0.0004 { 500.0 } else { 0.0 });
        assert!(top_beside(EYE, wall).is_none());
        assert!(top_beside(EYE, |_| Some(12.0)).is_none());
        assert!(top_beside(EYE, |_| None).is_none());
    }

    #[test]
    fn destinations_and_bearings_agree() {
        for degrees in [0.0, 73.0, 181.0, 300.0] {
            let there = destination(EYE.0, EYE.1, f64::to_radians(degrees), 123_000.0);
            assert!((haversine_km(EYE, there) - 123.0).abs() < 0.2);
            assert!((bearing(EYE, there).to_degrees().rem_euclid(360.0) - degrees).abs() < 0.01);
        }
    }
}
