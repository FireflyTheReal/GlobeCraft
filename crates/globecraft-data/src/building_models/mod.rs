//! Detailed 3D building models streamed as OGC 3D Tiles from national services (3D
//! BAG, basemap.de, swisstopo, PLATEAU): roofs as built (LoD2) where the Buildings layer
//! otherwise extrudes Overture's footprints. Each source's tileset is read when the
//! view comes within its country; the tiles the view needs load nearest first, are
//! cut into buildings (`shape`) and stood on the app's own ground by the renderer.
//! shortcut: contents are kept in memory only (`MAX_CACHE_BYTES`), not on disk.
mod disk;
mod draco;
pub mod facade;
pub mod gltf;
mod i3s;
mod meshopt;
pub mod shape;
pub mod tileset;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tileset::{Content, Eye, Region, Tileset};

/// How a model is streamed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModelFormat {
    /// 3D Tiles 1.0/1.1: tilesets of b3dm or glb contents.
    Tiles3d,
    /// An I3S scene layer of node pages and Draco geometries (`i3s`).
    I3s,
}

/// A national building model streamed as 3D Tiles or I3S.
#[derive(Clone, Copy, Debug)]
pub struct ModelSource {
    /// Saved in the settings: never change one.
    pub code: &'static str,
    /// Its name in the Data Sources window (a locale key).
    pub name_key: &'static str,
    pub format: ModelFormat,
    /// Its tilesets' roots (I3S: its scene layers).
    pub roots: &'static [&'static str],
    /// Where it has buildings (west, south, east, north in degrees): its tilesets are
    /// read only when the view is in one.
    pub coverage: &'static [[f64; 4]],
    /// The map credit while its buildings show.
    pub credit: &'static str,
}

pub const SOURCES: [ModelSource; 5] = [
    ModelSource {
        code: "models_3dbag",
        format: ModelFormat::Tiles3d,
        name_key: "buildings-model-3dbag",
        roots: &["https://data.3dbag.nl/v20250903/cesium3dtiles/lod22/tileset.json"],
        coverage: &[[3.2, 50.7, 7.3, 53.7]],
        credit: "3D BAG by tudelft3d and 3DGI (CC BY 4.0)",
    },
    ModelSource {
        code: "models_basemap_de",
        format: ModelFormat::Tiles3d,
        name_key: "buildings-model-basemap-de",
        roots: &["https://sgx.geodatenzentrum.de/gdz_basemapde_3d_gebaeude/lod2_4326_null.json"],
        coverage: &[[5.8, 47.2, 15.1, 55.1]],
        credit: "© basemap.de / BKG (CC BY 4.0)",
    },
    ModelSource {
        code: "models_swisstopo",
        format: ModelFormat::Tiles3d,
        name_key: "buildings-model-swisstopo",
        roots: &["https://3d.geo.admin.ch/ch.swisstopo.swissbuildings3d.3d/v1/tileset.json"],
        coverage: &[[5.9, 45.8, 10.5, 47.9]],
        credit: "© swisstopo (swissBUILDINGS3D)",
    },
    ModelSource {
        code: plateau::CODE,
        format: ModelFormat::Tiles3d,
        name_key: "buildings-model-plateau",
        roots: plateau::ROOTS,
        coverage: &[[122.9, 24.0, 146.0, 45.6]],
        credit: "PLATEAU, MLIT Japan (CC BY 4.0)",
    },
    ModelSource {
        code: "models_estonia",
        format: ModelFormat::I3s,
        name_key: "buildings-model-estonia",
        roots: &[
            "https://tiles.arcgis.com/tiles/ZYGCYltwz5ExeoGm/arcgis/rest/services/Hooned_LOD2/SceneServer/layers/0",
        ],
        coverage: &[[21.7, 57.5, 28.3, 59.8]],
        credit: "3D buildings LoD2: Maa- ja Ruumiamet 2025",
    },
];

mod plateau;

/// Shown below this camera altitude (km), as Overture's blocks are.
pub const MAX_ALTITUDE_KM: f64 = crate::buildings::MAX_ALTITUDE_KM;
/// Tiles farther than this many times the camera's distance (on the ground) are left
/// out, within these bounds (metres).
const RANGE_PER_DISTANCE: f64 = 3.0;
const MIN_RANGE_M: f64 = 1_500.0;
const MAX_RANGE_M: f64 = 8_000.0;
/// Loads under way at once, per source.
const PARALLEL_LOADS: usize = 6;
/// Contents kept, decoded, at most (bytes, all sources): the least recently shown go.
const MAX_CACHE_BYTES: usize = 256 * 1024 * 1024;
/// Contents shown at most, nearest first, and their triangles at most: a tilted
/// view over Delft held 1.6 million (2026-12-09).
const MAX_SHOWN_CONTENTS: usize = 160;
const MAX_SHOWN_TRIANGLES: usize = 700_000;
/// One content or tileset file at most (bytes).
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// A failed load is tried again after this.
const RETRY: Duration = Duration::from_secs(30);
/// The tiles are chosen again at least this often, for loads that failed.
const RECHOOSE: Duration = Duration::from_secs(2);

/// A building of a model: its triangles in metres east, north and up from its
/// footprint's middle at its lowest point, its faces (flat parts) in order.
#[derive(Clone, Debug)]
pub struct ModelBuilding {
    pub lat: f64,
    pub lon: f64,
    pub points: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// Each triangle's corners' places on its content's photographs (shares from their
    /// left and top); empty without any.
    pub places: Vec<[[f32; 2]; 3]>,
    pub faces: Vec<ModelFace>,
    /// Its highest point over its lowest, and its farthest corner from its middle on
    /// the ground (metres).
    pub height_m: f32,
    pub radius_m: f32,
}

/// A building's flat parts turned one way: `triangles` into the building's.
#[derive(Clone, Debug)]
pub struct ModelFace {
    /// East, north, up; for a two-sided face, the one up (a wall's either way).
    pub normal: [f32; 3],
    pub roof: bool,
    /// Drawn from both sides: its winding says nothing of which is outside.
    pub two_sided: bool,
    /// Shown by its content's photographs (`ModelTile::facade`).
    pub photographed: bool,
    pub triangles: std::ops::Range<u32>,
}

/// A loaded content: its buildings and where they are.
#[derive(Debug)]
pub struct ModelTile {
    pub buildings: Vec<ModelBuilding>,
    /// The photographs of their walls and roofs.
    pub facade: Option<Arc<facade::Facade>>,
    /// Its buildings' box on the ground: Overture's blocks inside are not drawn.
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
    /// Its source (index into `SOURCES`).
    pub source: usize,
    pub triangles: usize,
    bytes: usize,
}

impl ModelTile {
    pub fn new(buildings: Vec<ModelBuilding>, source: usize) -> Self {
        let (mut west, mut south, mut east, mut north) = (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        );
        let mut bytes = 0;
        let triangles = buildings.iter().map(|b| b.triangles.len()).sum();
        for building in &buildings {
            let r_lat = f64::from(building.radius_m) / globecraft_core::METERS_PER_DEGREE;
            let r_lon = r_lat / building.lat.to_radians().cos().max(0.01);
            west = west.min(building.lon - r_lon);
            east = east.max(building.lon + r_lon);
            south = south.min(building.lat - r_lat);
            north = north.max(building.lat + r_lat);
            bytes += std::mem::size_of::<ModelBuilding>()
                + building.points.len() * 12
                + building.triangles.len() * 12
                + building.places.len() * 24
                + building.faces.len() * std::mem::size_of::<ModelFace>();
        }
        Self {
            buildings,
            facade: None,
            west,
            south,
            east,
            north,
            source,
            triangles,
            bytes,
        }
    }

    fn with_facade(mut self, facade: facade::Facade) -> Self {
        self.bytes += facade.bytes();
        self.facade = Some(Arc::new(facade));
        self
    }

    /// Whether (`lat`, `lon`) is among its buildings.
    pub fn covers(&self, lat: f64, lon: f64) -> bool {
        lat >= self.south && lat <= self.north && lon >= self.west && lon <= self.east
    }
}

/// The model tiles a view shows.
#[derive(Debug, Default)]
pub struct ModelSnapshot {
    pub tiles: Vec<Arc<ModelTile>>,
    /// Each grid cell's tiles (indices into `tiles`), for `covers`: it is asked once
    /// per Overture building on each projection.
    cells: HashMap<(i32, i32), Vec<u32>>,
    /// Tiles over more than `MAX_CELLS_PER_TILE` cells: checked everywhere.
    wide: Vec<u32>,
}

/// `ModelSnapshot::covers`' grid step (degrees): about a kilometre, the size of a
/// leaf tile.
const COVER_CELL_DEG: f64 = 0.01;
/// A tile over more cells than this is listed once, not in each cell.
const MAX_CELLS_PER_TILE: i64 = 64;

fn cover_cell(lat: f64, lon: f64) -> (i32, i32) {
    (
        (lat / COVER_CELL_DEG).floor() as i32,
        (lon / COVER_CELL_DEG).floor() as i32,
    )
}

impl ModelSnapshot {
    pub fn new(tiles: Vec<Arc<ModelTile>>) -> Self {
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        let mut wide = Vec::new();
        for (index, tile) in tiles.iter().enumerate() {
            if !(tile.south <= tile.north && tile.west <= tile.east) {
                continue; // No buildings: it covers nothing.
            }
            let (south, west) = cover_cell(tile.south, tile.west);
            let (north, east) = cover_cell(tile.north, tile.east);
            let count =
                (i64::from(north) - i64::from(south) + 1) * (i64::from(east) - i64::from(west) + 1);
            if count > MAX_CELLS_PER_TILE {
                wide.push(index as u32);
                continue;
            }
            for row in south..=north {
                for column in west..=east {
                    cells.entry((row, column)).or_default().push(index as u32);
                }
            }
        }
        Self { tiles, cells, wide }
    }

    /// Whether a model shows buildings at (`lat`, `lon`): Overture's block there is
    /// left out.
    pub fn covers(&self, lat: f64, lon: f64) -> bool {
        self.cells
            .get(&cover_cell(lat, lon))
            .into_iter()
            .flatten()
            .chain(&self.wide)
            .any(|&index| self.tiles[index as usize].covers(lat, lon))
    }

    /// The sources whose buildings show.
    pub fn sources(&self) -> impl Iterator<Item = &'static ModelSource> + '_ {
        let mut seen = [false; SOURCES.len()];
        for tile in &self.tiles {
            seen[tile.source] = true;
        }
        SOURCES
            .iter()
            .zip(seen)
            .filter(|(_, seen)| *seen)
            .map(|(source, _)| source)
    }
}

/// A content as loaded so far.
enum Loaded {
    Loading,
    Ready {
        tile: Arc<ModelTile>,
        shown: Instant,
    },
    Failed(Instant),
}

/// What a load brings back.
enum Arrival {
    Root {
        source: usize,
        root: usize,
        result: Result<Tileset, crate::Error>,
    },
    Tileset {
        source: usize,
        tile: usize,
        result: Result<Tileset, crate::Error>,
    },
    Content {
        source: usize,
        address: String,
        result: Result<ModelTile, crate::Error>,
    },
}

/// A source's tilesets and loads.
#[derive(Default)]
struct SourceState {
    /// One per root, read once the view comes in range.
    tilesets: Vec<Option<Tileset>>,
    /// Roots asked for (and when, for a retry).
    roots_asked: HashMap<usize, Instant>,
    /// External tilesets asked for (tile index per root): when, or `None` while the
    /// load is under way (a slow one is not asked for twice, so not grafted twice).
    grafts_asked: HashMap<(usize, usize), Option<Instant>>,
    /// Roots under way.
    roots_loading: std::collections::HashSet<usize>,
    loading: usize,
    error: Option<String>,
}

/// The detailed building models round the view.
pub struct BuildingModels {
    sources: Vec<SourceState>,
    contents: HashMap<String, Loaded>,
    tx: mpsc::Sender<Arrival>,
    rx: mpsc::Receiver<Arrival>,
    snapshot: Option<Arc<ModelSnapshot>>,
    /// The view and switches last chosen for, and whether anything arrived since.
    chosen_for: Option<(crate::ViewQuery, [bool; SOURCES.len()])>,
    /// Whether models that have photographs of their walls are read with them.
    photos: bool,
    chosen_at: Option<Instant>,
    changed: bool,
}

impl Default for BuildingModels {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            sources: SOURCES.iter().map(|_| SourceState::default()).collect(),
            contents: HashMap::new(),
            tx,
            rx,
            snapshot: None,
            chosen_for: None,
            photos: false,
            chosen_at: None,
            changed: false,
        }
    }
}

impl BuildingModels {
    /// Reads the models that have photographs of their buildings' walls and roofs
    /// (PLATEAU) with them or without: what was read the other way is let go.
    pub fn set_photos(&mut self, photos: bool) {
        if self.photos == photos {
            return;
        }
        let fresh = Self {
            photos,
            ..Self::default()
        };
        *self = fresh;
    }

    /// Takes in what arrived, and chooses and asks for the tiles of `view` from the
    /// sources switched `on` (in the order of `SOURCES`) when `enabled`.
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        on: [bool; SOURCES.len()],
        view: crate::ViewQuery,
        repaint: impl Fn() + Clone + Send + Sync + 'static,
    ) {
        self.receive();
        let enabled = enabled && view.altitude_km <= MAX_ALTITUDE_KM;
        if !enabled {
            if self.snapshot.take().is_some() {
                self.chosen_for = None;
            }
            return;
        }
        // Chosen again when the view or anything loaded changed, and now and then
        // for the loads that failed.
        let recent = self.chosen_at.is_some_and(|at| at.elapsed() < RECHOOSE);
        if !self.changed && recent && self.chosen_for == Some((view, on)) {
            return;
        }
        self.changed = false;
        self.chosen_for = Some((view, on));
        self.chosen_at = Some(Instant::now());
        let range_m =
            (view.altitude_km * 1000.0 * RANGE_PER_DISTANCE).clamp(MIN_RANGE_M, MAX_RANGE_M);
        let eye = Eye::of(view, range_m);
        let mut shown = Vec::new();
        for (source, (spec, switched_on)) in SOURCES.iter().zip(on).enumerate() {
            if !switched_on || !covers(spec, &eye) {
                continue;
            }
            shown.extend(self.choose(runtime, source, &eye, repaint.clone()));
        }
        shown.sort_by(|a: &(f64, Arc<ModelTile>), b| a.0.total_cmp(&b.0));
        let mut triangles = 0;
        let tiles: Vec<Arc<ModelTile>> = shown
            .into_iter()
            .take(MAX_SHOWN_CONTENTS)
            .take_while(|(_, tile)| {
                triangles += tile.triangles;
                triangles <= MAX_SHOWN_TRIANGLES
            })
            .map(|(_, tile)| tile)
            .collect();
        let same = self.snapshot.as_ref().is_some_and(|old| {
            old.tiles.len() == tiles.len()
                && old.tiles.iter().zip(&tiles).all(|(a, b)| Arc::ptr_eq(a, b))
        });
        if !same {
            self.snapshot = Some(Arc::new(ModelSnapshot::new(tiles)));
        }
        self.evict();
    }

    /// The tiles shown, if any.
    pub fn snapshot(&self) -> Option<Arc<ModelSnapshot>> {
        self.snapshot.clone()
    }

    /// Whether loads are under way.
    pub fn loading(&self) -> bool {
        self.sources.iter().any(|s| s.loading > 0)
    }

    /// The last error of each source that had one.
    pub fn errors(&self) -> impl Iterator<Item = (&'static ModelSource, &str)> {
        SOURCES
            .iter()
            .zip(&self.sources)
            .filter_map(|(spec, state)| Some((spec, state.error.as_deref()?)))
    }

    fn receive(&mut self) {
        while let Ok(arrival) = self.rx.try_recv() {
            self.changed = true;
            match arrival {
                Arrival::Root {
                    source,
                    root,
                    result,
                } => {
                    let state = &mut self.sources[source];
                    state.loading -= 1;
                    state.roots_loading.remove(&root);
                    match result {
                        Ok(mut tileset) => {
                            let spec = &SOURCES[source];
                            state.tilesets.resize_with(spec.roots.len(), || None);
                            // PLATEAU's LoD1 for the cities without LoD2.
                            if let Some(lod2) = plateau::lod2_of(spec, root)
                                .and_then(|pair| state.tilesets[pair].as_ref())
                            {
                                plateau::lod1_fill(&mut tileset, lod2);
                            }
                            state.tilesets[root] = Some(tileset);
                        }
                        Err(error) => {
                            crate::log_line!(
                                "Building models: {}: {}",
                                SOURCES[source].code,
                                chain(&error)
                            );
                            state.error = Some(error.to_string());
                        }
                    }
                }
                Arrival::Tileset {
                    source,
                    tile,
                    result,
                } => {
                    let state = &mut self.sources[source];
                    state.loading -= 1;
                    let root = tile >> TILE_BITS;
                    let index = tile & TILE_MASK;
                    let failed = result.is_err();
                    let grafted = result.and_then(|sub| {
                        let tileset = state
                            .tilesets
                            .get_mut(root)
                            .and_then(Option::as_mut)
                            .ok_or_else(|| crate::Error::msg("tileset gone"))?;
                        // Grafted once only, however many times it came.
                        if tileset.tiles[index].children.is_empty() {
                            tileset.attach(sub, index);
                        }
                        Ok(())
                    });
                    // A failure is asked for again after `RETRY`; a success never.
                    state
                        .grafts_asked
                        .insert((root, index), failed.then(Instant::now));
                    if let Err(error) = grafted {
                        crate::log_line!("Building models: {}: {error}", SOURCES[source].code);
                        state.error = Some(error.to_string());
                    }
                }
                Arrival::Content {
                    source,
                    address,
                    result,
                } => {
                    let state = &mut self.sources[source];
                    state.loading -= 1;
                    let loaded = match result {
                        Ok(tile) => Loaded::Ready {
                            tile: Arc::new(tile),
                            shown: Instant::now(),
                        },
                        Err(error) => {
                            crate::log_line!("Building models: {address}: {error}");
                            state.error = Some(error.to_string());
                            Loaded::Failed(Instant::now())
                        }
                    };
                    self.contents.insert(address, loaded);
                }
            }
        }
    }

    /// The tiles of `source` the view shows (with their distance), asking for the
    /// rest.
    fn choose(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        source: usize,
        eye: &Eye,
        repaint: impl Fn() + Clone + Send + Sync + 'static,
    ) -> Vec<(f64, Arc<ModelTile>)> {
        let spec = &SOURCES[source];
        let mut shown = Vec::new();
        let state = &mut self.sources[source];
        state.tilesets.resize_with(spec.roots.len(), || None);
        for (root, address) in spec.roots.iter().enumerate() {
            let Some(tileset) = &state.tilesets[root] else {
                // A root not read: ask for it, unless the last try is recent.
                // PLATEAU's LoD1 waits for the LoD2 it leaves cities out for.
                let waits =
                    plateau::lod2_of(spec, root).is_some_and(|pair| state.tilesets[pair].is_none());
                let due = !waits
                    && !state.roots_loading.contains(&root)
                    && state
                        .roots_asked
                        .get(&root)
                        .is_none_or(|at| at.elapsed() >= RETRY);
                if due && state.loading < PARALLEL_LOADS && root_in_range(spec, root, eye) {
                    state.roots_asked.insert(root, Instant::now());
                    state.roots_loading.insert(root);
                    state.loading += 1;
                    let (tx, repaint, address) = (
                        self.tx.clone(),
                        repaint.clone(),
                        plateau::root_address(address, self.photos),
                    );
                    runtime.spawn(async move {
                        let result = match SOURCES[source].format {
                            ModelFormat::Tiles3d => {
                                read_tileset(
                                    address,
                                    glam::DMat4::IDENTITY,
                                    false,
                                    disk::Order::ServerFirst,
                                )
                                .await
                            }
                            ModelFormat::I3s => i3s::read_layer(&address).await,
                        };
                        let _ = tx.send(Arrival::Root {
                            source,
                            root,
                            result,
                        });
                        repaint();
                    });
                }
                continue;
            };
            let contents = &self.contents;
            let ready = |tile: usize| match &tileset.tiles[tile].content {
                Content::Model(address) => {
                    matches!(contents.get(address), Some(Loaded::Ready { .. }))
                }
                _ => false,
            };
            let selection = tileset.select(eye, &ready);
            let now = Instant::now();
            for &tile in &selection.shown {
                if let Content::Model(address) = &tileset.tiles[tile].content
                    && let Some(Loaded::Ready {
                        tile: model,
                        shown: at,
                    }) = self.contents.get_mut(address)
                {
                    *at = now;
                    let distance = eye_distance(eye, &tileset.tiles[tile].region);
                    shown.push((distance, model.clone()));
                }
            }
            for &(tile, _) in &selection.wanted {
                if state.loading >= PARALLEL_LOADS {
                    break;
                }
                match &tileset.tiles[tile].content {
                    Content::Model(address) => {
                        let due = match self.contents.get(address) {
                            None => true,
                            Some(Loaded::Failed(at)) => at.elapsed() >= RETRY,
                            _ => false,
                        };
                        if !due {
                            continue;
                        }
                        self.contents.insert(address.clone(), Loaded::Loading);
                        state.loading += 1;
                        let (tx, repaint, address) =
                            (self.tx.clone(), repaint.clone(), address.clone());
                        let transform = tileset.tiles[tile].transform;
                        let photos = self.photos;
                        runtime.spawn(async move {
                            let result = load(&address, transform, source, photos).await;
                            let _ = tx.send(Arrival::Content {
                                source,
                                address,
                                result,
                            });
                            repaint();
                        });
                    }
                    Content::Tileset(address) => {
                        let key = (root, tile);
                        // Not asked for yet, or failed long enough ago.
                        let due = match state.grafts_asked.get(&key) {
                            None => true,
                            Some(Some(failed)) => failed.elapsed() >= RETRY,
                            Some(None) => false,
                        };
                        if !due {
                            continue;
                        }
                        state.grafts_asked.insert(key, None);
                        state.loading += 1;
                        let (tx, repaint, address) =
                            (self.tx.clone(), repaint.clone(), address.clone());
                        let (frame, adds) =
                            (tileset.tiles[tile].transform, tileset.tiles[tile].adds);
                        let tile = (root << TILE_BITS) | tile;
                        runtime.spawn(async move {
                            let result =
                                read_tileset(address, frame, adds, disk::Order::DiskFirst).await;
                            let _ = tx.send(Arrival::Tileset {
                                source,
                                tile,
                                result,
                            });
                            repaint();
                        });
                    }
                    Content::None => {}
                }
            }
        }
        shown
    }

    /// Drops the contents least recently shown past `MAX_CACHE_BYTES`.
    fn evict(&mut self) {
        let mut ready: Vec<(Instant, usize, String)> = self
            .contents
            .iter()
            .filter_map(|(address, loaded)| match loaded {
                Loaded::Ready { tile, shown } => Some((*shown, tile.bytes, address.clone())),
                _ => None,
            })
            .collect();
        let mut total: usize = ready.iter().map(|r| r.1).sum();
        if total <= MAX_CACHE_BYTES {
            return;
        }
        ready.sort_by_key(|r| r.0);
        let in_view: std::collections::HashSet<*const ModelTile> = self
            .snapshot
            .iter()
            .flat_map(|s| s.tiles.iter().map(Arc::as_ptr))
            .collect();
        for (_, bytes, address) in ready {
            if total <= MAX_CACHE_BYTES {
                break;
            }
            if let Some(Loaded::Ready { tile, .. }) = self.contents.get(&address)
                && in_view.contains(&Arc::as_ptr(tile))
            {
                continue;
            }
            self.contents.remove(&address);
            total -= bytes;
        }
    }
}

/// An error with its causes, for the log.
fn chain(error: &crate::Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        text.push_str(&format!(": {cause}"));
        source = cause.source();
    }
    text
}

/// The models' files kept on disk (bytes), for the settings page.
pub fn disk_usage() -> u64 {
    disk::usage()
}

/// A tile index packs its root in the bits above these.
const TILE_BITS: usize = 40;
const TILE_MASK: usize = (1 << TILE_BITS) - 1;

fn covers(spec: &ModelSource, eye: &Eye) -> bool {
    let margin = eye.range_m / globecraft_core::METERS_PER_DEGREE;
    spec.coverage.iter().any(|&[west, south, east, north]| {
        Region {
            west,
            south,
            east,
            north,
            low_m: 0.0,
            high_m: 0.0,
        }
        .contains(eye.lat, eye.lon, margin)
    })
}

/// Whether root `root` of a source with several (PLATEAU's prefectures) is near.
fn root_in_range(spec: &ModelSource, root: usize, eye: &Eye) -> bool {
    plateau::in_range(spec, root, eye)
}

fn eye_distance(eye: &Eye, region: &Region) -> f64 {
    let lat = eye.lat.clamp(region.south, region.north);
    let lon = eye.lon.clamp(region.west, region.east);
    let east = (lon - eye.lon) * globecraft_core::METERS_PER_DEGREE * eye.lat.to_radians().cos();
    let north = (lat - eye.lat) * globecraft_core::METERS_PER_DEGREE;
    east.hypot(north)
}

async fn fetch(address: &str) -> Result<Vec<u8>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::BuildingModels)?;
    crate::http::body(client.get(address), MAX_FILE_BYTES).await
}

/// A tileset, fetched and read off the interface's thread.
async fn read_tileset(
    address: String,
    frame: glam::DMat4,
    adds: bool,
    order: disk::Order,
) -> Result<Tileset, crate::Error> {
    let json = disk::cached(&address, order).await?;
    crate::cpu::run(crate::cpu::Service::Features, move || {
        Tileset::parse_under(&json, &address, frame, adds)
    })
    .await
}

/// A content, read and cut into buildings off the interface's thread.
async fn load(
    address: &str,
    transform: glam::DMat4,
    source: usize,
    photos: bool,
) -> Result<ModelTile, crate::Error> {
    let bytes = disk::cached(address, disk::Order::DiskFirst).await?;
    crate::cpu::run(crate::cpu::Service::Features, move || {
        let triangles = match SOURCES[source].format {
            ModelFormat::Tiles3d => gltf::decode(&bytes, transform, photos)?,
            ModelFormat::I3s => i3s::decode(&bytes, transform)?,
        };
        let tile = ModelTile::new(shape::buildings(&triangles), source);
        // A picture that cannot be read leaves the buildings in their plain colours.
        Ok(match triangles.photo.as_deref().map(facade::Facade::read) {
            Some(Ok(facade)) => tile.with_facade(facade),
            Some(Err(error)) => {
                crate::log_line!("Building models: {}: {error}", SOURCES[source].code);
                tile
            }
            None => tile,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixture's buildings, placed by `transform`.
    fn fixture(name: &str, transform: glam::DMat4) -> ModelTile {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name);
        let bytes = std::fs::read(path).unwrap();
        let triangles = gltf::decode(&bytes, transform, false).unwrap();
        ModelTile::new(shape::buildings(&triangles), 0)
    }

    /// Where a tile's buildings are, and how tall the tallest.
    fn summary(tile: &ModelTile) -> (usize, [f64; 2], f32) {
        let tallest = tile
            .buildings
            .iter()
            .map(|b| b.height_m)
            .fold(0.0, f32::max);
        (
            tile.buildings.len(),
            [
                (tile.south + tile.north) / 2.0,
                (tile.west + tile.east) / 2.0,
            ],
            tallest,
        )
    }

    #[test]
    fn each_source_s_contents_become_buildings_where_they_stand() {
        // 3D BAG: glb, EXT_meshopt_compression, KHR_mesh_quantization, the node's
        // matrix in Earth-centred coordinates (y up).
        let bag = fixture("3dbag-t-8-528-448.glb", glam::DMat4::IDENTITY);
        // basemap.de: glb with a property table naming each roof's and wall's
        // building (gml_id), under its root's transform.
        let basemap = fixture(
            "basemap-de-6-19-55.glb",
            glam::DMat4::from_translation(glam::DVec3::new(3_941_416.0, 726_944.625, 4_944_959.5)),
        );
        // swisstopo: b3dm with RTC_CENTER, Draco-compressed.
        let swiss = fixture("swissbuildings3d-9-323-61.b3dm", glam::DMat4::IDENTITY);
        // PLATEAU: b3dm with CESIUM_RTC, Draco-compressed, gml_id in its batch table.
        let plateau = fixture("plateau-toshima-data4.b3dm", glam::DMat4::IDENTITY);
        for (tile, (lat, lon), (min_height, max_height)) in [
            (&bag, (51.964, 5.331), (2.0, 60.0)),
            (&basemap, (54.050, 8.686), (0.5, 40.0)),
            (&swiss, (46.030, 8.826), (0.1, 5.0)),
            (&plateau, (35.742, 139.738), (5.0, 300.0)),
        ] {
            let (count, [at_lat, at_lon], tallest) = summary(tile);
            println!("{count} buildings at {at_lat:.4}, {at_lon:.4}, tallest {tallest} m");
            assert!(count > 0);
            assert!(
                (at_lat - lat).abs() < 0.001 && (at_lon - lon).abs() < 0.001,
                "{at_lat} {at_lon}"
            );
            assert!(tallest > min_height && tallest < max_height, "{tallest}");
            // Every building stands on its lowest point, its corners round its middle.
            for building in &tile.buildings {
                let lowest = building
                    .points
                    .iter()
                    .map(|p| p[2])
                    .fold(f32::MAX, f32::min);
                assert!(lowest.abs() < 1e-3);
                assert!(building.radius_m < 2_000.0);
                assert!(
                    building
                        .faces
                        .iter()
                        .all(|f| f.triangles.end as usize <= building.triangles.len())
                );
            }
        }
        // basemap.de's roofs and walls are one building each, not two.
        assert!(
            basemap
                .buildings
                .iter()
                .all(|b| b.faces.iter().any(|f| f.roof) && b.faces.iter().any(|f| !f.roof))
        );
    }

    #[test]
    fn corners_repeated_by_each_triangle_are_merged() {
        // Draco gives each triangle its own corners: a building's faces share them
        // once merged, so there are fewer points than three a triangle.
        let swiss = fixture("swissbuildings3d-9-323-61.b3dm", glam::DMat4::IDENTITY);
        let points: usize = swiss.buildings.iter().map(|b| b.points.len()).sum();
        assert!(
            points < 3 * swiss.triangles,
            "{points} for {} triangles",
            swiss.triangles
        );
    }

    #[test]
    fn the_grid_finds_the_tile_over_a_place() {
        let building = |lat: f64, lon: f64, radius_m: f32| ModelBuilding {
            lat,
            lon,
            points: Vec::new(),
            places: Vec::new(),
            triangles: Vec::new(),
            faces: Vec::new(),
            height_m: 10.0,
            radius_m,
        };
        let tile = |buildings| Arc::new(ModelTile::new(buildings, 0));
        let snapshot = ModelSnapshot::new(vec![
            // A block in Delft, across a cell edge (52.01°).
            tile(vec![building(52.0098, 4.3571, 50.0)]),
            // A whole canton, more cells than one tile is listed in.
            tile(vec![building(47.0, 8.0, 40_000.0)]),
            tile(Vec::new()),
        ]);
        assert!(snapshot.covers(52.0098, 4.3571));
        assert!(snapshot.covers(52.0101, 4.3571));
        assert!(!snapshot.covers(52.0098, 4.3600));
        assert!(snapshot.covers(47.3, 8.2));
        assert!(!snapshot.covers(48.0, 8.0));
        assert_eq!(snapshot.wide.len(), 1);
    }

    #[test]
    fn an_external_tileset_that_came_twice_is_grafted_once() {
        let rad = |deg: f64| deg.to_radians();
        let json = |content: &str| {
            format!(
                r#"{{"root":{{"boundingVolume":{{"region":[{},{},{},{},0,30]}},"geometricError":100,"content":{{"uri":"{content}"}}}}}}"#,
                rad(4.0),
                rad(52.0),
                rad(4.01),
                rad(52.01)
            )
        };
        let mut models = BuildingModels::default();
        let root =
            Tileset::parse(json("sub.json").as_bytes(), "https://example.org/t.json").unwrap();
        models.sources[0].tilesets = vec![Some(root)];
        // A slow load asked for again after `RETRY`: both answers arrive.
        models.sources[0].loading = 2;
        for _ in 0..2 {
            let sub =
                Tileset::parse(json("a.glb").as_bytes(), "https://example.org/sub.json").unwrap();
            models
                .tx
                .send(Arrival::Tileset {
                    source: 0,
                    tile: 0,
                    result: Ok(sub),
                })
                .unwrap();
        }
        models.receive();
        let tileset = models.sources[0].tilesets[0].as_ref().unwrap();
        assert_eq!(tileset.tiles[0].children.len(), 1);
        assert_eq!(models.sources[0].loading, 0);
        // Read: never asked for again.
        assert_eq!(models.sources[0].grafts_asked.get(&(0, 0)), Some(&None));
    }

    #[test]
    #[ignore = "live: streams the national 3D Tiles"]
    fn live_buildings_load_round_a_view() {
        let runtime = crate::runtime::ServiceRuntime::new().unwrap();
        let only = std::env::var("GLOBECRAFT_MODELS_ONLY").unwrap_or_default();
        for (name, lat, lon) in [
            ("Zurich", 47.3769, 8.5417),
            ("Ikebukuro", 35.7295, 139.7109),
            ("Minato", 35.6586, 139.7454),
            ("Munich", 48.1374, 11.5755),
            ("Delft", 52.0116, 4.3571),
            // LoD1 alone (PLATEAU's Miyazaki prefecture).
            ("Nobeoka", 32.5823, 131.6650),
            ("Tallinn", 59.4372, 24.7454),
            ("Davos", 46.8027, 9.8360),
            ("Erfurt", 50.9727, 11.0386),
        ]
        .into_iter()
        .filter(|(name, ..)| only.is_empty() || only == *name)
        {
            let mut models = BuildingModels::default();
            models.set_photos(true);
            let view = crate::ViewQuery {
                latitude: lat,
                longitude: lon,
                altitude_km: 0.8,
                tilt_deg: 50.0,
                heading_deg: 30.0,
            };
            let started = Instant::now();
            let mut shown = 0;
            while started.elapsed() < Duration::from_secs(90) {
                models.update(&runtime, true, [true; SOURCES.len()], view, || {});
                shown = models.snapshot().map_or(0, |s| s.tiles.len());
                if shown >= 4 && !models.loading() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            for (spec, state) in SOURCES.iter().zip(&models.sources) {
                println!(
                    "  {}: roots read {}, asked {:?}, grafts {}, loading {}",
                    spec.code,
                    state.tilesets.iter().filter(|t| t.is_some()).count(),
                    state.roots_asked.len(),
                    state.grafts_asked.len(),
                    state.loading
                );
            }
            let snapshot = models.snapshot().unwrap_or_default();
            let buildings: usize = snapshot.tiles.iter().map(|t| t.buildings.len()).sum();
            let triangles: usize = snapshot
                .tiles
                .iter()
                .flat_map(|t| &t.buildings)
                .map(|b| b.triangles.len())
                .sum();
            println!(
                "{name}: {shown} tiles, {buildings} buildings, {triangles} triangles in {:?}; covers the view: {}; errors {:?}",
                started.elapsed(),
                snapshot.covers(lat, lon),
                models.errors().collect::<Vec<_>>()
            );
            let facades: Vec<_> = snapshot
                .tiles
                .iter()
                .filter_map(|t| t.facade.as_ref())
                .collect();
            let pixels: u64 = facades
                .iter()
                .map(|f| u64::from(f.width) * u64::from(f.height))
                .sum();
            println!(
                "{name}: {} photographs, {} MP",
                facades.len(),
                pixels / 1_000_000
            );
            assert_eq!(
                facades.is_empty(),
                name != "Ikebukuro" && name != "Minato",
                "{name}"
            );
            // Nothing in Erfurt stands 100 m tall (its cathedral: 83 m); basemap.de's
            // building by the main station hung 137 m up on a spike (11 Dec).
            if name == "Erfurt" {
                let tallest = snapshot
                    .tiles
                    .iter()
                    .flat_map(|t| &t.buildings)
                    .map(|b| b.height_m)
                    .fold(0.0, f32::max);
                assert!(tallest < 100.0, "{tallest}");
            }
            assert!(buildings > 500, "{name}");
            assert!(snapshot.covers(lat, lon), "{name}");
        }
    }
}
