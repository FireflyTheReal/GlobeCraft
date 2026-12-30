//! Which roads there are photos of: the tracks of Panoramax's and Mapillary's drives,
//! laid onto OpenStreetMap's roads (Julien, 2026-12-30: "coverage tied to the road"). A
//! track wanders metres beside its road, and a busy street has hundreds of them: the road
//! itself is drawn once, wherever tracks run along it. What leads through a park or along
//! a beach has no road and keeps its own line. From higher up the tracks alone, one for
//! each strip of the map.
use super::filter::PhotoFilter;
use super::{
    METRES_PER_DEGREE, STRAIGHT_MAX_M, STRAIGHT_WITHIN_M, straightened, straightened_within,
};
use crate::mvt::{self, GeomType};
use crate::roads::{Road, RoadTiles};
use crate::tile_grid::TileKey;
use crate::vector_tiles::{LayerStatus, Snapshot, Source, Spec, TiledLayer};
use globecraft_core::held::Held;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// Coverage shows below this altitude: from higher up it would be a stain on the map.
pub const MAX_ALTITUDE_KM: f64 = 300.0;
/// Below this the tracks are laid onto the roads.
const ON_ROADS_BELOW_KM: f64 = 7.0;
/// The services' tiles hold tracks from about here on; this fine ones place them to a
/// metre, and Mapillary's next level would bring every photo along.
const MIN_ZOOM: u8 = 8;
const MAX_ZOOM: u8 = 13;
/// Tracks of coarser tiles are drawn once for each cell of so many across a tile.
const CELLS_ACROSS_TILE: f64 = 200.0;
/// The most points read from one tile.
const MAX_POINTS_PER_TILE: usize = 600_000;

/// Tracks and roads are compared at points this far apart (metres).
const STEP_M: f64 = 8.0;
/// A road has photos where a track is this near (metres) and runs along it, within this
/// angle (degrees).
const BESIDE_M: f64 = 14.0;
const ALONG_DEG: f64 = 32.0;
/// A gap this short in a road's photos is none, and a stretch this short is a track that
/// only crosses (steps).
const MAX_GAP_STEPS: usize = 4;
const MIN_STRETCH_STEPS: usize = 4;
/// Farther than this from every road (metres) a track goes its own way.
const OFF_ROAD_M: f64 = 20.0;
/// Of tracks off the roads one is drawn for each strip this wide (metres).
const OWN_WAY_CELL_M: f64 = 12.0;
/// A place belongs to the road at most this far away (metres).
const NAMED_WITHIN_M: f64 = 30.0;
/// The points in a square of the index are of so many directions at most.
const DIRECTIONS: usize = 12;

/// A line there are photos along.
#[derive(Clone, Debug, PartialEq)]
pub struct CoverageLine {
    /// Latitude and longitude.
    pub points: Vec<(f64, f64)>,
    /// With 360° photos.
    pub panorama: bool,
    /// When the newest photo along it was taken (Unix milliseconds), and the newest 360°
    /// one, as far as that is known.
    pub newest_ms: Option<i64>,
    pub newest_round_ms: Option<i64>,
}

impl CoverageLine {
    /// A line of photos of one kind and day.
    fn of(points: Vec<(f64, f64)>, panorama: bool, taken_ms: Option<i64>) -> Self {
        Self {
            points,
            panorama,
            newest_ms: taken_ms,
            newest_round_ms: taken_ms.filter(|_| panorama),
        }
    }
}

type Lines = Vec<CoverageLine>;

const fn spec(set: &'static str, address: &'static str) -> Spec<Lines> {
    Spec {
        set,
        source: Source::Web(address),
        bands: &[],
        min_zoom: MIN_ZOOM,
        max_zoom: MAX_ZOOM,
        max_altitude_km: MAX_ALTITUDE_KM,
        skip_zoom: None,
        tiles_across_view: 2.0,
        min_radius_km: 0.5,
        max_tiles: 9,
        max_floor_tiles: 9,
        max_cached_tiles: 32,
        max_cached_bytes: crate::vector_tiles::MAX_VECTOR_CACHE_BYTES,
        size_bytes: |lines| {
            lines
                .iter()
                .map(|line| size_of::<CoverageLine>() + size_of_val(line.points.as_slice()))
                .sum()
        },
        decode,
    }
}

static PANORAMAX: Spec<Lines> = spec(
    "photos-coverage",
    // The first edition of its tiles has the tracks at every level, the second a grid.
    "https://api.panoramax.xyz/api/map/{z}/{x}/{y}.mvt",
);
static MAPILLARY: Spec<Lines> = spec(
    "photos-coverage-mapillary",
    "https://tiles.mapillary.com/maps/vtp/mly1_public/2/{z}/{x}/{y}?access_token={key:mapillary}",
);

/// The day a track was taken: Panoramax's `date` (2023-09-15), Mapillary's `captured_at`
/// (Unix milliseconds).
fn taken_ms(layer: &mvt::Layer, feature: &mvt::Feature) -> Option<i64> {
    if let Some(taken) = (layer.tag(feature, "captured_at")).and_then(mvt::Value::as_number) {
        return Some(taken as i64);
    }
    let day = (layer.tag(feature, "date")).and_then(mvt::Value::as_text)?;
    let day = day.get(..10)?.parse::<chrono::NaiveDate>().ok()?;
    Some(day.and_hms_opt(12, 0, 0)?.and_utc().timestamp_millis())
}

/// The tracks of a tile: Panoramax's layer `sequences` (`type`), Mapillary's `sequence`
/// (`is_pano`).
fn decode(key: TileKey, bytes: &[u8]) -> Option<Lines> {
    let layers = mvt::decode(bytes, |name| name == "sequences" || name == "sequence")?;
    let mut lines = Vec::new();
    let mut left = MAX_POINTS_PER_TILE;
    for layer in &layers {
        let extent = f64::from(layer.extent.max(1));
        for feature in &layer.features {
            if feature.kind != GeomType::Line {
                continue;
            }
            let round = layer.tag(feature, "type").and_then(mvt::Value::as_text)
                == Some("equirectangular")
                || (layer.tag(feature, "is_pano"))
                    .and_then(mvt::Value::as_number)
                    .is_some_and(|round| round > 0.0);
            let taken_ms = taken_ms(layer, feature);
            for part in &feature.parts {
                let Some(rest) = left.checked_sub(part.len()) else {
                    return Some(once_each(key, lines));
                };
                left = rest;
                let points: Vec<(f64, f64)> = (part.iter())
                    .map(|&(x, y)| key.point(x / extent, y / extent))
                    .collect();
                if points.len() >= 2 {
                    lines.push(CoverageLine::of(straightened(&points), round, taken_ms));
                }
            }
        }
    }
    Some(once_each(key, lines))
}

/// The tracks of a coarse tile without those that run where another did; of the finest
/// ones, which are laid onto the roads, all.
fn once_each(key: TileKey, lines: Lines) -> Lines {
    if key.z >= MAX_ZOOM {
        return lines;
    }
    let ((north, west), (_, east)) = (key.point(0.0, 0.0), key.point(1.0, 1.0));
    let plane = Plane::at(north);
    let cell_m =
        (plane.metres((north, east)).0 - plane.metres((north, west)).0) / CELLS_ACROSS_TILE;
    let tracks = lines.iter().map(|line| Track {
        samples: plane.samples(&line.points, cell_m / 2.0),
        panorama: line.panorama,
        taken_ms: line.newest_ms,
    });
    strips(&plane, tracks.collect(), cell_m)
}

/// The earth flat around a place, in metres east and north.
#[derive(Clone, Copy, Debug)]
struct Plane {
    metres_per_lon: f64,
}

/// A point of a line on the plane, and the way the line goes there (radians, either way
/// along it the same: 0 to pi).
#[derive(Clone, Copy, Debug)]
struct Sample {
    at: (f64, f64),
    way: f64,
}

type Cell = (i32, i32);

impl Plane {
    fn at(lat: f64) -> Self {
        Self {
            metres_per_lon: METRES_PER_DEGREE * lat.to_radians().cos().max(0.01),
        }
    }

    fn metres(&self, (lat, lon): (f64, f64)) -> (f64, f64) {
        (lon * self.metres_per_lon, lat * METRES_PER_DEGREE)
    }

    fn place(&self, (east, north): (f64, f64)) -> (f64, f64) {
        (north / METRES_PER_DEGREE, east / self.metres_per_lon)
    }

    /// Points along `line`, about `step_m` apart, its corners among them.
    fn samples(&self, line: &[(f64, f64)], step_m: f64) -> Vec<Sample> {
        let mut samples = Vec::new();
        for ends in line.windows(2) {
            let (from, to) = (self.metres(ends[0]), self.metres(ends[1]));
            let (east, north) = (to.0 - from.0, to.1 - from.1);
            let length = east.hypot(north);
            if !length.is_finite() || length < 0.01 {
                continue;
            }
            let way = east.atan2(north).rem_euclid(std::f64::consts::PI);
            let steps = (length / step_m).ceil().max(1.0);
            // The last one is the next piece's first.
            for step in 0..steps as usize {
                let share = step as f64 / steps;
                samples.push(Sample {
                    at: (from.0 + east * share, from.1 + north * share),
                    way,
                });
            }
            if ends[1] == line[line.len() - 1] {
                samples.push(Sample { at: to, way });
            }
        }
        samples
    }
}

fn cell((east, north): (f64, f64), size_m: f64) -> Cell {
    (
        (east / size_m).floor() as i32,
        (north / size_m).floor() as i32,
    )
}

/// The squares of `size_m` around `at`: its own and its neighbours.
fn cells_around(at: (f64, f64), size_m: f64) -> impl Iterator<Item = Cell> {
    let (x, y) = cell(at, size_m);
    (-1..=1).flat_map(move |i| (-1..=1).map(move |j| (x + i, y + j)))
}

/// How far apart two ways along lines are (radians, 0 to half pi).
fn between(a: f64, b: f64) -> f64 {
    let apart = (a - b).rem_euclid(std::f64::consts::PI);
    apart.min(std::f64::consts::PI - apart)
}

/// Points of lines to be found by place.
#[derive(Default)]
struct Index {
    cells: HashMap<Cell, Vec<(Sample, bool)>>,
}

impl Index {
    /// The cells are as wide as the farthest that is asked for.
    const CELL_M: f64 = OFF_ROAD_M;

    fn add(&mut self, sample: Sample, panorama: bool) {
        let held = self.cells.entry(cell(sample.at, Self::CELL_M)).or_default();
        // Hundreds of drives along a street say nothing new.
        let known = held.iter().any(|(other, round)| {
            let apart = (other.at.0 - sample.at.0).hypot(other.at.1 - sample.at.1);
            *round == panorama && apart < STEP_M / 2.0 && between(other.way, sample.way) < 0.2
        });
        if !known && held.len() < 4 * DIRECTIONS {
            held.push((sample, panorama));
        }
    }

    /// Whether lines run within `reach_m` of `sample` the same way (`along`) or any;
    /// `Some(true)` when one of them has 360° photos.
    fn beside(&self, sample: Sample, reach_m: f64, along: bool) -> Option<bool> {
        let mut found = None;
        for near in cells_around(sample.at, Self::CELL_M).filter_map(|cell| self.cells.get(&cell)) {
            for (other, panorama) in near {
                let apart = (other.at.0 - sample.at.0).hypot(other.at.1 - sample.at.1);
                if apart > reach_m
                    || along && between(other.way, sample.way) > ALONG_DEG.to_radians()
                {
                    continue;
                }
                if *panorama {
                    return Some(true);
                }
                found = Some(false);
            }
        }
        found
    }
}

/// One drive's or walk's line.
struct Track {
    samples: Vec<Sample>,
    panorama: bool,
    taken_ms: Option<i64>,
}

/// A point of a strip (metres), and which strip it is of.
type OfStrip = ((f64, f64), usize);

/// `tracks` without what runs within about `cell_m` of another: those with 360° photos
/// first, then the longer ones. What stays knows the newest day of those left out.
fn strips(plane: &Plane, mut tracks: Vec<Track>, cell_m: f64) -> Lines {
    tracks.sort_by_key(|track| (!track.panorama, usize::MAX - track.samples.len()));
    // Coarse lines are straightened as coarsely: no more points than show.
    let within_m = (cell_m / 5.0).max(STRAIGHT_WITHIN_M);
    let longest_m = (cell_m * 8.0).max(STRAIGHT_MAX_M);
    let mut taken: HashMap<Cell, Vec<OfStrip>> = HashMap::new();
    let mut strips: Lines = Vec::new();
    for track in tracks {
        let (panorama, taken_ms) = (track.panorama, track.taken_ms);
        let mut own = Vec::new();
        let mut piece: Vec<(f64, f64)> = Vec::new();
        let end = |piece: &mut Vec<(f64, f64)>, strips: &mut Lines| {
            if piece.len() >= 2 {
                let points = straightened_within(piece, within_m, longest_m);
                strips.push(CoverageLine::of(points, panorama, taken_ms));
            }
            piece.clear();
        };
        for sample in track.samples {
            let place = plane.place(sample.at);
            let there = cells_around(sample.at, cell_m)
                .filter_map(|cell| taken.get(&cell))
                .flatten()
                .find(|(at, _)| (at.0 - sample.at.0).hypot(at.1 - sample.at.1) < 0.8 * cell_m);
            if let Some(&(_, strip)) = there {
                if let Some(strip) = strips.get_mut(strip) {
                    strip.newest_ms = strip.newest_ms.max(taken_ms);
                    let round_ms = taken_ms.filter(|_| panorama);
                    strip.newest_round_ms = strip.newest_round_ms.max(round_ms);
                }
                // Up to the line that is there already.
                if !piece.is_empty() {
                    piece.push(place);
                }
                end(&mut piece, &mut strips);
            } else {
                own.push((sample.at, strips.len()));
                piece.push(place);
            }
        }
        end(&mut piece, &mut strips);
        for (at, strip) in own {
            taken.entry(cell(at, cell_m)).or_default().push((at, strip));
        }
    }
    strips
}

/// The lines there are photos along, ready to draw.
#[derive(Debug, Default)]
pub struct Network {
    pub lines: Vec<CoverageLine>,
    /// The squares lines lie in, where they were laid onto roads: a photo there needs no
    /// mark of its own.
    cells: HashSet<Cell>,
    plane: Option<Plane>,
}

impl Network {
    /// `tracks` laid onto `roads`.
    fn on_roads<'a>(
        tracks: impl Iterator<Item = &'a CoverageLine> + Clone,
        roads: impl Iterator<Item = &'a [(f64, f64)]> + Clone,
    ) -> Self {
        let Some(first) = tracks.clone().find_map(|track| track.points.first()) else {
            return Self::default();
        };
        let plane = Plane::at(first.0);
        let mut photos = Index::default();
        for track in tracks.clone() {
            for sample in plane.samples(&track.points, STEP_M) {
                photos.add(sample, track.panorama);
            }
        }
        let mut lines = Vec::new();
        let mut on_road = Index::default();
        for road in roads {
            let samples = plane.samples(road, STEP_M);
            for sample in &samples {
                on_road.add(*sample, false);
            }
            let kinds = samples
                .iter()
                .map(|sample| photos.beside(*sample, BESIDE_M, true));
            for (stretch, panorama) in stretches(&kinds.collect::<Vec<_>>()) {
                let points: Vec<(f64, f64)> = (samples[stretch].iter())
                    .map(|sample| plane.place(sample.at))
                    .collect();
                lines.push(CoverageLine::of(straightened(&points), panorama, None));
            }
        }
        // What goes its own way.
        let mut own = Vec::new();
        for track in tracks {
            let of = |samples| Track {
                samples,
                panorama: track.panorama,
                taken_ms: track.newest_ms,
            };
            let mut piece = Vec::new();
            for sample in plane.samples(&track.points, STEP_M) {
                if on_road.beside(sample, OFF_ROAD_M, false).is_none() {
                    piece.push(sample);
                } else if !piece.is_empty() {
                    own.push(of(std::mem::take(&mut piece)));
                }
            }
            own.push(of(piece));
        }
        own.retain(|track| track.samples.len() >= MIN_STRETCH_STEPS);
        lines.extend(strips(&plane, own, OWN_WAY_CELL_M));
        let cells = (lines.iter())
            .flat_map(|line| plane.samples(&line.points, STEP_M))
            .map(|sample| cell(sample.at, BESIDE_M))
            .collect();
        Self {
            lines,
            cells,
            plane: Some(plane),
        }
    }

    /// Whether a line lies by this place, a road's width away at most.
    pub fn beside(&self, lat: f64, lon: f64) -> bool {
        self.plane.is_some_and(|plane| {
            cells_around(plane.metres((lat, lon)), BESIDE_M).any(|cell| self.cells.contains(&cell))
        })
    }
}

/// The stretches with photos of a road, from what lies beside each of its points, and
/// whether they have 360° ones.
fn stretches(beside: &[Option<bool>]) -> Vec<(std::ops::Range<usize>, bool)> {
    // Runs of one kind, each with its end.
    let mut runs: Vec<(Option<bool>, usize)> = Vec::new();
    for kind in beside {
        match runs.last_mut() {
            Some((last, count)) if last == kind => *count += 1,
            _ => runs.push((*kind, 1)),
        }
    }
    let mut stretches: Vec<(std::ops::Range<usize>, bool)> = Vec::new();
    let mut at = 0;
    for (kind, count) in runs {
        let range = at..at + count;
        at = range.end;
        let Some(panorama) = kind else {
            continue;
        };
        match stretches.last_mut() {
            // Over a short gap, and over a few steps of the other kind, it goes on.
            Some((last, round))
                if range.start - last.end <= MAX_GAP_STEPS
                    && (*round == panorama || count < MIN_STRETCH_STEPS) =>
            {
                last.end = range.end;
            }
            Some((last, _)) if range.start - last.end <= MAX_GAP_STEPS => {
                // They meet without a gap.
                let start = last.end.saturating_sub(1);
                stretches.push((start..range.end, panorama));
            }
            _ => stretches.push((range, panorama)),
        }
    }
    // A road shorter than a stretch counts when all of it has photos.
    stretches.retain(|(range, _)| {
        range.len() >= 2 && (range.len() >= MIN_STRETCH_STEPS || range.len() == beside.len())
    });
    stretches
}

type TracksSnapshot = Held<Snapshot<Lines>>;
type RoadsSnapshot = Held<Snapshot<crate::roads::tiles::RoadTile>>;

/// The name of the road nearest to `place`, of those that have one.
fn nearest_name<'a>(roads: impl Iterator<Item = &'a Road>, place: (f64, f64)) -> Option<&'a str> {
    let plane = Plane::at(place.0);
    let at = plane.metres(place);
    let away = |road: &Road| {
        (road.points.windows(2))
            .map(|ends| {
                let (from, to) = (plane.metres(ends[0]), plane.metres(ends[1]));
                let (east, north) = (to.0 - from.0, to.1 - from.1);
                let (x, y) = (at.0 - from.0, at.1 - from.1);
                let along = (x * east + y * north) / (east * east + north * north).max(1e-9);
                let along = along.clamp(0.0, 1.0);
                (x - along * east).hypot(y - along * north)
            })
            .fold(f64::INFINITY, f64::min)
    };
    roads
        .filter(|road| !road.name.is_empty())
        .map(|road| (away(road), road.name.as_str()))
        .filter(|(metres, _)| *metres <= NAMED_WITHIN_M)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, name)| name)
}

/// What a network was made from.
#[derive(Clone, PartialEq)]
struct Sources {
    tracks: Vec<TracksSnapshot>,
    roads: Option<RoadsSnapshot>,
    filter: PhotoFilter,
}

impl Sources {
    fn network(&self) -> Network {
        let tracks = (self.tracks.iter())
            .flat_map(|snapshot| &snapshot.0.tiles)
            .flat_map(|tile| tile.iter())
            .filter(|line| self.filter.takes_line(line));
        match &self.roads {
            Some(roads) => {
                let roads = (roads.0.tiles.iter())
                    .flat_map(|tile| &tile.roads)
                    .map(|road| road.points.as_slice());
                Network::on_roads(tracks, roads)
            }
            None => Network {
                lines: tracks.cloned().collect(),
                ..Network::default()
            },
        }
    }
}

type Done = Option<(Sources, Arc<Network>)>;

/// The coverage around the view.
pub struct Coverage {
    panoramax: TiledLayer<Lines>,
    mapillary: TiledLayer<Lines>,
    roads: RoadTiles,
    filter: PhotoFilter,
    /// What is being laid out, and what was.
    laying: Option<Sources>,
    laid: Arc<Mutex<Done>>,
    shown: Done,
}

impl Default for Coverage {
    fn default() -> Self {
        Self {
            panoramax: TiledLayer::with_spec(&PANORAMAX),
            mapillary: TiledLayer::with_spec(&MAPILLARY),
            roads: RoadTiles::default(),
            filter: PhotoFilter::default(),
            laying: None,
            laid: Arc::default(),
            shown: None,
        }
    }
}

impl Coverage {
    /// Shows only the roads with photos `filter` wants.
    pub fn set_filter(&mut self, filter: PhotoFilter) {
        self.filter = filter;
    }

    /// Loads the coverage around the view while `wanted`.
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        wanted: bool,
        view: crate::ViewQuery,
        repaint: impl Fn() + Send + Sync + Clone + 'static,
    ) {
        let wanted = wanted && view.altitude_km <= MAX_ALTITUDE_KM;
        let keyed = crate::keys::get(crate::keys::MAPILLARY).is_some();
        let near = view.altitude_km <= ON_ROADS_BELOW_KM;
        (self.panoramax).update(runtime, wanted, view, repaint.clone());
        (self.mapillary).update(runtime, wanted && keyed, view, repaint.clone());
        (self.roads).update(runtime, wanted && near, view, repaint.clone());
        if let Some(done) = self.laid.lock().ok().and_then(|mut laid| laid.take()) {
            (self.laying, self.shown) = (None, Some(done));
        }
        if !wanted {
            self.shown = None;
            return;
        }
        let from = Sources {
            tracks: [&self.panoramax, &self.mapillary]
                .into_iter()
                .filter_map(TiledLayer::shared_snapshot)
                .map(|snapshot| Held::of(&snapshot))
                .collect(),
            roads: (self.roads.snapshot().filter(|_| near)).map(|roads| Held::of(&roads)),
            filter: self.filter,
        };
        let new = self.shown.as_ref().is_none_or(|(made, _)| *made != from);
        if self.laying.is_some() || !new || from.tracks.is_empty() {
            return;
        }
        self.laying = Some(from.clone());
        let laid = Arc::clone(&self.laid);
        runtime.spawn(async move {
            let made = from.clone();
            let network =
                crate::cpu::run(crate::cpu::Service::Features, move || Ok(made.network()));
            // One that failed leaves nothing to draw, and is not tried over and over.
            let network = network.await.unwrap_or_default();
            if let Ok(mut laid) = laid.lock() {
                *laid = Some((from, Arc::new(network)));
            }
            repaint();
        });
    }

    /// The roads they were laid onto.
    pub fn roads(&self) -> impl Iterator<Item = &Road> {
        let roads = (self.shown.as_ref()).and_then(|(from, _)| from.roads.as_ref());
        (roads.into_iter())
            .flat_map(|roads| &roads.0.tiles)
            .flat_map(|tile| &tile.roads)
    }

    /// The name of the street a photo was taken on.
    pub fn street(&self, lat: f64, lon: f64) -> Option<&str> {
        nearest_name(self.roads(), (lat, lon))
    }

    /// The lines to draw: the same ones while nothing new came.
    pub fn network(&self) -> Option<Arc<Network>> {
        self.shown.as_ref().map(|(_, network)| Arc::clone(network))
    }

    /// What there is of a view from `altitude_km`.
    pub fn status(&self, altitude_km: f64) -> LayerStatus {
        let layers = [&self.panoramax, &self.mapillary];
        LayerStatus::of(
            MAX_ALTITUDE_KM,
            altitude_km,
            layers.into_iter().find_map(TiledLayer::error),
            layers.into_iter().any(TiledLayer::loading) || self.laying.is_some(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mvt::encode::{TestFeature, TestValue, layer, tile};

    const LAT: f64 = 50.0;

    /// A line through points given in metres east and north of 50° N, 11° E.
    fn line(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let plane = Plane::at(LAT);
        let (east, north) = plane.metres((LAT, 11.0));
        (points.iter())
            .map(|&(x, y)| plane.place((east + x, north + y)))
            .collect()
    }

    fn track(points: &[(f64, f64)], panorama: bool) -> CoverageLine {
        CoverageLine::of(line(points), panorama, None)
    }

    fn metres(line: &CoverageLine) -> Vec<(f64, f64)> {
        let plane = Plane::at(LAT);
        let from = plane.metres((LAT, 11.0));
        (line.points.iter())
            .map(|&place| {
                let at = plane.metres(place);
                ((at.0 - from.0).round(), (at.1 - from.1).round())
            })
            .collect()
    }

    fn laid(tracks: &[CoverageLine], roads: &[Vec<(f64, f64)>]) -> Network {
        Network::on_roads(tracks.iter(), roads.iter().map(Vec::as_slice))
    }

    #[test]
    fn drives_beside_a_road_are_the_road() {
        let road = line(&[(0.0, 0.0), (400.0, 0.0)]);
        // Three drives wander beside it, up to its middle and beyond.
        let drives = [
            track(&[(0.0, 6.0), (200.0, 3.0)], true),
            track(&[(0.0, -7.0), (200.0, -5.0)], true),
            track(&[(200.0, 4.0), (100.0, 8.0), (0.0, 2.0)], false),
        ];
        let network = laid(&drives, std::slice::from_ref(&road));
        assert_eq!(network.lines.len(), 1, "{:?}", network.lines);
        assert!(network.lines[0].panorama);
        let points = metres(&network.lines[0]);
        assert_eq!(points[0], (0.0, 0.0));
        let end = points.last().unwrap();
        assert!((192.0..=216.0).contains(&end.0) && end.1 == 0.0, "{end:?}");
        let beside = line(&[(100.0, 9.0), (100.0, 60.0)]);
        assert!(network.beside(beside[0].0, beside[0].1));
        assert!(!network.beside(beside[1].0, beside[1].1));
    }

    #[test]
    fn a_drive_that_crosses_a_road_does_not_cover_it() {
        let roads = [
            line(&[(-200.0, 0.0), (200.0, 0.0)]),
            line(&[(0.0, -200.0), (0.0, 200.0)]),
        ];
        let network = laid(&[track(&[(2.0, -200.0), (2.0, 200.0)], false)], &roads);
        assert_eq!(network.lines.len(), 1, "{:?}", network.lines);
        assert!(metres(&network.lines[0]).iter().all(|at| at.0 == 0.0));
        assert!(!network.lines[0].panorama);
    }

    #[test]
    fn a_walk_through_a_park_keeps_its_own_line() {
        let road = line(&[(0.0, 0.0), (400.0, 0.0)]);
        let walks = [
            track(&[(100.0, 5.0), (100.0, 300.0)], false),
            track(&[(103.0, 5.0), (103.0, 300.0)], false),
        ];
        let network = laid(&walks, &[road]);
        assert_eq!(network.lines.len(), 1, "{:?}", network.lines);
        let points = metres(&network.lines[0]);
        assert!(points.iter().all(|at| (100.0..=103.0).contains(&at.0)));
        assert_eq!(points.last().unwrap().1, 300.0);
        // Without any road the tracks are all there is.
        assert_eq!(laid(&walks, &[]).lines.len(), 1);
        assert!(laid(&[], &[]).lines.is_empty());
    }

    #[test]
    fn a_photo_is_on_the_nearest_street_with_a_name() {
        let road = |name: &str, points: &[(f64, f64)]| Road {
            name: name.into(),
            kind: "residential".into(),
            restricted: false,
            points: line(points),
            fade: Default::default(),
        };
        let roads = [
            road("Far Lane", &[(-100.0, 25.0), (100.0, 25.0)]),
            road("Near Street", &[(-100.0, -6.0), (100.0, -6.0)]),
            road("", &[(-100.0, 0.0), (100.0, 0.0)]),
        ];
        let name = |east, north| nearest_name(roads.iter(), line(&[(east, north)])[0]);
        assert_eq!(name(0.0, 0.0), Some("Near Street"));
        assert_eq!(name(0.0, 20.0), Some("Far Lane"));
        assert_eq!(name(0.0, 80.0), None);
    }

    #[test]
    fn a_road_changes_from_round_to_flat_without_a_gap() {
        let kinds = |text: &str| -> Vec<Option<bool>> {
            text.chars()
                .map(|kind| match kind {
                    'o' => Some(true),
                    '-' => Some(false),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(
            stretches(&kinds("oooooo------    ")),
            [(0..6, true), (5..12, false)]
        );
        // A short gap closes, a few steps of the other kind do not count.
        assert_eq!(stretches(&kinds("oooo   oooo--oooo")), [(0..17, true)]);
        assert_eq!(stretches(&kinds("      --       ")), []);
        assert_eq!(stretches(&kinds("--")), [(0..2, false)]);
    }

    #[test]
    fn both_services_tiles_have_their_tracks() {
        let feature = |tags, y| TestFeature {
            tags,
            kind: 2,
            parts: vec![vec![(0, y), (4000, y)]],
        };
        let key = |z| TileKey {
            z,
            x: (1 << z) / 2,
            y: (1 << z) / 3,
        };
        let panoramax = tile(&[layer(
            "sequences",
            4096,
            &[
                feature(vec![("type", TestValue::Text("equirectangular"))], 100),
                feature(vec![("type", TestValue::Text("flat"))], 102),
            ],
        )]);
        let lines = decode(key(13), &panoramax).unwrap();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].panorama && !lines[1].panorama);
        // From higher up they are one, with 360° photos.
        let lines = decode(key(12), &panoramax).unwrap();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].panorama);
        let mapillary = tile(&[layer(
            "sequence",
            4096,
            &[feature(vec![("is_pano", TestValue::Int(1))], 100)],
        )]);
        assert!(decode(key(13), &mapillary).unwrap()[0].panorama);
        assert!(decode(key(13), &[0xff; 8]).is_none());
    }

    /// The real tiles, laid out: how many lines, and how long it took.
    #[test]
    #[ignore = "manual: loads tiles from the network"]
    fn coverage_live() {
        let runtime = crate::runtime::ServiceRuntime::new().unwrap();
        for altitude_km in [1.0, 5.0, 20.0, 150.0] {
            let mut coverage = Coverage::default();
            let view = crate::ViewQuery {
                latitude: 48.5812,
                longitude: 7.7503,
                altitude_km,
                tilt_deg: 0.0,
                heading_deg: 0.0,
            };
            for _ in 0..200 {
                coverage.update(&runtime, true, view, || {});
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let (from, network) = coverage.shown.as_ref().expect("a network");
            let began = std::time::Instant::now();
            let again = from.network();
            let points: usize = again.lines.iter().map(|line| line.points.len()).sum();
            println!(
                "{altitude_km} km: {} tracks, {} lines of {points} points in {:?}; {:?}",
                (from.tracks.iter())
                    .flat_map(|snapshot| &snapshot.0.tiles)
                    .map(|tile| tile.len())
                    .sum::<usize>(),
                network.lines.len(),
                began.elapsed(),
                coverage.status(altitude_km),
            );
        }
    }
}
