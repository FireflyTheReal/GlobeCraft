//! The mountain tops round a place, from the `poi` tile set (`crate::poi`): its coarse
//! tiles hold the highest few of a wide area, its fine ones those nearby. Three rings of
//! tiles give the tops a wanderer may see: every one near, only the great ones far away.
use crate::poi::{self, PointKind};
use crate::tile_grid::TileKey;
use crate::vector_tiles::{MAX_VECTOR_CACHE_BYTES, Source, Spec, TiledLayer};
use std::collections::HashMap;

/// One tile's mountain tops.
#[derive(Debug, Default)]
pub struct SummitTile {
    summits: Vec<Summit>,
}

/// A mountain top.
#[derive(Clone, Debug, PartialEq)]
pub struct Summit {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// Metres.
    pub elevation_m: Option<i32>,
}

/// The rings: the level of their tiles and how far they reach, km. A tile of level 7
/// has the five highest of about 80 km, one of level 11 those of 5 km.
const RINGS: [(u8, f64); 3] = [(7, 250.0), (9, 100.0), (11, 28.0)];
/// The tiles of the widest ring fit in this many.
const MAX_TILES: usize = 64;
/// Two tops of one name this near are one, a little off on a coarser ring (degrees).
const SAME_DEG: f64 = 0.01;

const fn ring(n: usize) -> Spec<SummitTile> {
    Spec {
        set: "poi",
        source: Source::Manifest,
        bands: &[],
        min_zoom: RINGS[n].0,
        max_zoom: RINGS[n].0,
        max_altitude_km: f64::INFINITY,
        skip_zoom: None,
        tiles_across_view: 3.0,
        min_radius_km: RINGS[n].1,
        max_tiles: MAX_TILES,
        max_floor_tiles: MAX_TILES,
        max_cached_tiles: 2 * MAX_TILES,
        max_cached_bytes: MAX_VECTOR_CACHE_BYTES,
        size_bytes,
        decode,
    }
}
static SPECS: [Spec<SummitTile>; 3] = [ring(0), ring(1), ring(2)];

fn size_bytes(tile: &SummitTile) -> usize {
    let names: usize = tile.summits.iter().map(|top| top.name.capacity()).sum();
    tile.summits.capacity() * std::mem::size_of::<Summit>() + names
}

fn decode(key: TileKey, bytes: &[u8]) -> Option<SummitTile> {
    let points = poi::decode(key, bytes)?.points.into_iter();
    let tops = points.filter(|point| point.kind == PointKind::Peak);
    let summits = tops.map(|top| Summit {
        name: top.name,
        lat: top.lat,
        lon: top.lon,
        elevation_m: top.elevation_m,
    });
    Some(SummitTile {
        summits: summits.collect(),
    })
}

/// The mountain tops round one place at a time.
pub struct Summits {
    rings: [TiledLayer<SummitTile>; 3],
}

impl Default for Summits {
    fn default() -> Self {
        Self {
            rings: [0, 1, 2].map(|n| TiledLayer::with_spec(&SPECS[n])),
        }
    }
}

impl Summits {
    /// Keeps the tiles round (`lat`, `lon`) coming; call it until nothing loads.
    pub fn update(&mut self, runtime: &crate::runtime::ServiceRuntime, lat: f64, lon: f64) {
        let above = crate::ViewQuery {
            latitude: lat,
            longitude: lon,
            altitude_km: 0.1,
            tilt_deg: 0.0,
            heading_deg: 0.0,
        };
        for ring in &mut self.rings {
            ring.update(runtime, true, above, || {});
        }
    }

    /// Changes when more has arrived.
    pub fn arrived(&self) -> usize {
        let snapshots = self.rings.iter().filter_map(|ring| ring.shared_snapshot());
        snapshots.map(|snapshot| snapshot.tiles.len()).sum()
    }

    pub fn loading(&self) -> bool {
        self.rings.iter().any(TiledLayer::loading)
    }

    /// The tops there are, each once.
    pub fn all(&self) -> Vec<Summit> {
        let mut all: Vec<Summit> = Vec::new();
        let mut known: HashMap<String, Vec<usize>> = HashMap::new();
        // The finest first: its places are the most exact.
        for snapshot in (self.rings.iter().rev()).filter_map(|ring| ring.shared_snapshot()) {
            for top in snapshot.tiles.iter().flat_map(|tile| &tile.summits) {
                let namesakes = known.entry(top.name.clone()).or_default();
                let same = |&n: &usize| {
                    let other: &Summit = &all[n];
                    (other.lat - top.lat).abs() < SAME_DEG && (other.lon - top.lon).abs() < SAME_DEG
                };
                if !namesakes.iter().any(same) {
                    namesakes.push(all.len());
                    all.push(top.clone());
                }
            }
        }
        all
    }
}
