//! Offline regions: the open satellite imagery (Sentinel-2), the terrain and the map
//! (`map`: borders, names, roads, buildings…; `models`: the national 3D buildings) of a place, downloaded once and kept until
//! the user removes them, for work without a network.
//! Only sources that allow copies are taken (`TileSource::offline`): Esri's terms allow
//! its imagery offline in its own packages and software alone, OpenStreetMap's tile
//! policy forbids bulk downloads. Regions live in the settings folder, which cache
//! cleaners and "Clear tile cache" leave alone; the tile cache reads them for any tile
//! it does not hold itself. On other worlds a region has the imagery and the heights made
//! of the maps whose owners allow it (`worlds`).
use super::cache::is_placeholder;
use super::disk::{DiskCache, Validity, now_secs};
use super::{Provider, TileKey, make_key, unkey, worlds};
use globecraft_core::body::Body;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::Duration;

mod map;
mod models;

pub use models::MAX_BYTES as MAX_MODEL_BYTES;

/// The most tiles a region takes; a wider one stops at a coarser level.
const MAX_TILES: usize = 20_000;
/// The most tiles of another world's region: each is put together from several of its
/// maps' own.
const MAX_WORLD_TILES: usize = 5_000;
/// The finest terrain level taken: 512 pixels a tile, about 6 m each at 50° north.
const FINEST_TERRAIN_ZOOM: u8 = 13;
/// The whole world is kept to this level, so zooming out shows a globe.
const WORLD_IMAGERY_ZOOM: u8 = 4;
const WORLD_TERRAIN_ZOOM: u8 = 2;
/// ... and of another world to this one, imagery and heights.
const OTHER_WORLD_ZOOM: u8 = 3;
/// A region's size (km from its middle to its sides).
pub const RADIUS_KM: std::ops::RangeInclusive<f64> = 1.0..=1_000.0;
/// Downloads at once from each of the two sources: half of what a view takes.
const PARALLEL_PER_SOURCE: usize = 3;
/// A tile that fails is asked for this often in all, a little later each time.
const ATTEMPTS: u32 = 4;
const RETRY_AFTER: Duration = Duration::from_secs(2);
/// While the network is off (Work offline), a download looks again this often.
const PAUSED_CHECK: Duration = Duration::from_secs(1);
/// What a tile takes, about (bytes): Sentinel-2 JPEGs and Mapterhorn WebPs averaged 8
/// and 100 kB over Bonn (2026-12-22); the imagery's varies the more.
const IMAGERY_TILE_BYTES: u64 = 10_000;
const TERRAIN_TILE_BYTES: u64 = 100_000;
/// The same of the tiles made of other worlds' maps (Mars and the Moon, 2026-12-27).
const WORLD_IMAGERY_TILE_BYTES: u64 = 15_000;
const WORLD_HEIGHTS_TILE_BYTES: u64 = 450_000;
/// A removed region's files still in use are deleted this much later, so many times.
const DELETE_AGAIN: Duration = Duration::from_millis(500);
const DELETE_ATTEMPTS: usize = 60;
const MAX_TILE_BYTES: u64 = 16 * 1024 * 1024;
/// No limit on a region's own size but `MAX_TILES`.
const NO_LIMIT_BYTES: u64 = 1 << 50;
const DESCRIPTION: &str = "region.json";
const MERCATOR_MAX_LAT_DEG: f64 = 85.051_128;

type Range = std::ops::RangeInclusive<u32>;

/// The place a region covers: a square round a point, or (`across_km`) a box; and whether its buildings and
/// trees are kept with it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub lat: f64,
    pub lon: f64,
    pub radius_km: f64,
    /// From its middle to its western and eastern sides, where that is another distance
    /// (the phone's upright frame).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub across_km: Option<f64>,
    /// Regions of before 2026-12-23 have none.
    #[serde(default)]
    pub buildings: bool,
    /// With the buildings, the national 3D models of them where there are any. Regions
    /// of before the afternoon of 2026-12-23 have none.
    #[serde(default)]
    pub models: bool,
    /// The world it is on, by its code.
    #[serde(default, with = "by_code", skip_serializing_if = "is_earth")]
    pub world: Body,
}

fn is_earth(world: &Body) -> bool {
    *world == Body::Earth
}

mod by_code {
    use globecraft_core::body::Body;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(world: &Body, out: S) -> Result<S::Ok, S::Error> {
        out.serialize_str(world.code())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Body, D::Error> {
        let code = String::deserialize(from)?;
        Body::from_code(&code).ok_or_else(|| D::Error::custom(format!("no world '{code}'")))
    }
}

impl Region {
    /// How many degrees it reaches north and south, and as many of a great circle east
    /// and west.
    fn reach_deg(&self) -> (f64, f64) {
        let degree_km = globecraft_core::METERS_PER_DEGREE / 1_000.0 * self.world.scale();
        (
            self.radius_km / degree_km,
            self.across_km.unwrap_or(self.radius_km) / degree_km,
        )
    }

    /// Its box: west, south, east and north (degrees; past 180° over the date line).
    pub fn place(&self) -> [f64; 4] {
        let (reach_lat, across) = self.reach_deg();
        let reach_lon = across / self.lat.to_radians().cos().max(0.01);
        [
            self.lon - reach_lon,
            self.lat - reach_lat,
            self.lon + reach_lon,
            self.lat + reach_lat,
        ]
    }

    /// The national 3D models kept with it.
    pub fn building_models(&self) -> Vec<&'static crate::building_models::ModelSource> {
        if models::wanted(self) {
            crate::building_models::sources_in(self.place())
        } else {
            Vec::new()
        }
    }

    /// Its columns (more than one run over the date line) and rows of tiles at `zoom`.
    fn tiles(&self, zoom: u8) -> (Vec<Range>, Range) {
        let n = f64::from(1u32 << zoom);
        let last = (1u32 << zoom) - 1;
        let (reach_lat, across) = self.reach_deg();
        let (south, north) = (self.lat - reach_lat, self.lat + reach_lat);
        // As wide as asked where the region is widest in degrees: nearer the pole.
        let widest = south.abs().max(north.abs()).min(MERCATOR_MAX_LAT_DEG);
        let reach_lon = across / widest.to_radians().cos();
        let row = |lat: f64| {
            let lat = lat
                .clamp(-MERCATOR_MAX_LAT_DEG, MERCATOR_MAX_LAT_DEG)
                .to_radians();
            let v = (1.0 - lat.tan().asinh() / std::f64::consts::PI) / 2.0;
            ((v * n) as u32).min(last)
        };
        let rows = row(north)..=row(south);
        if reach_lon >= 180.0 {
            return (vec![0..=last], rows);
        }
        let column = |lon: f64| {
            let u = ((lon + 180.0) / 360.0).rem_euclid(1.0);
            ((u * n) as u32).min(last)
        };
        let (west, east) = (column(self.lon - reach_lon), column(self.lon + reach_lon));
        let columns = if west <= east && 2.0 * reach_lon * n / 360.0 < n - 1.0 {
            vec![west..=east]
        } else if west > east {
            vec![west..=last, 0..=east]
        } else {
            vec![0..=last]
        };
        (columns, rows)
    }

    fn tile_count(&self, zoom: u8) -> usize {
        let (columns, rows) = self.tiles(zoom);
        count(&columns, &rows)
    }

    fn holds(&self, zoom: u8, x: u32, y: u32) -> bool {
        let (columns, rows) = self.tiles(zoom);
        rows.contains(&y) && columns.iter().any(|run| run.contains(&x))
    }
}

/// The tiles in these columns and rows.
fn count(columns: &[Range], rows: &Range) -> usize {
    columns.iter().map(|run| run.clone().count()).sum::<usize>() * rows.clone().count()
}

/// What a region would download.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    keys: Vec<TileKey>,
    map: Vec<(usize, crate::tile_grid::TileKey)>,
    pub imagery_zoom: u8,
    pub terrain_zoom: u8,
    pub world: Body,
}

impl Plan {
    pub fn tiles(&self) -> usize {
        self.keys.len() + self.map.len()
    }
    /// About how much it takes on disk.
    pub fn estimated_bytes(&self) -> u64 {
        self.keys
            .iter()
            .map(|&key| match (unkey(key).0, is_earth(&self.world)) {
                (Provider::TerrainDem, true) => TERRAIN_TILE_BYTES,
                (Provider::TerrainDem, false) => WORLD_HEIGHTS_TILE_BYTES,
                (_, true) => IMAGERY_TILE_BYTES,
                (_, false) => WORLD_IMAGERY_TILE_BYTES,
            })
            .sum::<u64>()
            + map::estimated_bytes(&self.map)
    }
    /// Whether the buildings are in it: a wide region goes without.
    pub fn has_buildings(&self) -> bool {
        map::has_buildings(&self.map)
    }
    /// The imagery's finest pixels on the ground at `lat` (metres).
    pub fn imagery_pixel_m(&self, lat: f64) -> f64 {
        let widest = 156_543.034 * self.world.scale();
        widest * lat.to_radians().cos() / f64::from(1u32 << self.imagery_zoom)
    }
}

/// The imagery and the heights a region of `world` has: each with the level to which the
/// whole world is kept, and its finest.
fn sources(world: Body) -> Vec<(Provider, u8, u8)> {
    if world == Body::Earth {
        let finest = Provider::Sentinel2.max_zoom();
        return vec![
            (Provider::Sentinel2, WORLD_IMAGERY_ZOOM, finest),
            (
                Provider::TerrainDem,
                WORLD_TERRAIN_ZOOM,
                FINEST_TERRAIN_ZOOM,
            ),
        ];
    }
    let levels = [
        (Provider::Worlds, worlds::finest_kept(world)),
        (Provider::TerrainDem, worlds::finest_heights(world)),
    ];
    (levels.into_iter())
        .filter_map(|(provider, finest)| Some((provider, OTHER_WORLD_ZOOM, finest?)))
        .collect()
}

/// The tiles of `region`, coarse levels first: every level of both sources, as fine as
/// `MAX_TILES` allows, and the Earth's map.
pub fn plan(region: &Region) -> Plan {
    let earth = is_earth(&region.world);
    let mut plan = Plan {
        map: if earth { map::plan(region) } else { Vec::new() },
        world: region.world,
        ..Plan::default()
    };
    let most = if earth { MAX_TILES } else { MAX_WORLD_TILES };
    let sources = sources(region.world);
    let finest = sources.iter().map(|(.., finest)| *finest).max();
    for zoom in 0..=finest.unwrap_or(0) {
        for &(provider, world, finest) in &sources {
            if zoom > finest {
                continue;
            }
            let everywhere = 0..=(1u32 << zoom) - 1;
            let (columns, rows) = if zoom <= world {
                (vec![everywhere.clone()], everywhere)
            } else {
                region.tiles(zoom)
            };
            let count = count(&columns, &rows);
            if plan.keys.len() + count > most {
                return plan;
            }
            for y in rows {
                for x in columns.iter().cloned().flatten() {
                    plan.keys
                        .push(make_key(provider, zoom, x, y, region.world.index()));
                }
            }
            if provider == Provider::TerrainDem {
                plan.terrain_zoom = zoom;
            } else {
                plan.imagery_zoom = zoom;
            }
        }
    }
    plan
}

/// How a region's download stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackState {
    Downloading,
    /// Every tile there is is on disk.
    Complete,
    /// Stopped, or some tiles could not be had: `resume` asks for them again.
    Incomplete,
}

/// A region as the list shows it.
#[derive(Clone, Debug)]
pub struct PackInfo {
    pub id: u64,
    pub name: String,
    pub region: Region,
    pub state: PackState,
    pub tiles: usize,
    /// Tiles on disk, or known not to exist.
    pub done: usize,
    pub bytes: u64,
}

/// What is written beside a region's tiles.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Description {
    id: u64,
    name: String,
    region: Region,
    complete: bool,
    #[serde(default)]
    bytes: u64,
    /// The format of its map (`map::FORMAT`); a region of before the map has none, and
    /// shows as incomplete until it is resumed.
    #[serde(default)]
    map: u32,
    /// How many files of national building models it has.
    #[serde(default)]
    model_files: usize,
}

struct Pack {
    about: Mutex<Description>,
    region: Region,
    folder: PathBuf,
    disk: DiskCache,
    map: map::MapTiles,
    /// Its tiles, and its national models' files, known once their tilesets are read.
    tiles: usize,
    models: AtomicUsize,
    done: AtomicUsize,
    bytes: AtomicU64,
    running: AtomicBool,
    stop: AtomicBool,
    complete: AtomicBool,
}

impl Pack {
    fn new(folder: PathBuf, about: Description) -> Self {
        let tiles = plan(&about.region).tiles();
        let complete = about.complete && about.map == map::FORMAT;
        Self {
            region: about.region,
            disk: DiskCache::with_budget(folder.clone(), NO_LIMIT_BYTES),
            map: map::MapTiles::new(&folder),
            folder,
            tiles,
            models: AtomicUsize::new(about.model_files),
            done: AtomicUsize::new(if complete {
                tiles + about.model_files
            } else {
                0
            }),
            bytes: AtomicU64::new(about.bytes),
            running: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            complete: AtomicBool::new(complete),
            about: Mutex::new(about),
        }
    }

    fn describe(&self) -> std::io::Result<()> {
        let about = {
            let mut about = self
                .about
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            about.complete = self.complete.load(Ordering::Acquire);
            about.bytes = self.bytes.load(Ordering::Acquire);
            about.map = map::FORMAT;
            about.model_files = self.models.load(Ordering::Acquire);
            about.clone()
        };
        let text = serde_json::to_vec_pretty(&about)?;
        crate::paths::write_atomic(&self.folder.join(DESCRIPTION), &text, false)
    }

    fn info(&self) -> PackInfo {
        let about = self
            .about
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let tiles = self.tiles + self.models.load(Ordering::Acquire);
        PackInfo {
            id: about.id,
            name: about.name.clone(),
            region: self.region,
            state: if self.running.load(Ordering::Acquire) {
                PackState::Downloading
            } else if self.complete.load(Ordering::Acquire) {
                PackState::Complete
            } else {
                PackState::Incomplete
            },
            tiles,
            done: self.done.load(Ordering::Acquire).min(tiles),
            bytes: self.bytes.load(Ordering::Acquire),
        }
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    /// Waits while the network is off (Work Offline); an error once stopped.
    async fn network(&self) -> Result<(), crate::Error> {
        while crate::network::offline() && !self.stopped() {
            tokio::time::sleep(PAUSED_CHECK).await;
        }
        if self.stopped() {
            return Err(crate::Error::msg("stopped"));
        }
        Ok(())
    }

    fn holds(&self, key: TileKey) -> bool {
        let (provider, zoom, x, y, _) = unkey(key);
        if worlds::of_key(key).unwrap_or(Body::Earth) != self.region.world {
            return false;
        }
        (sources(self.region.world).into_iter())
            .find(|(source, ..)| *source == provider)
            .is_some_and(|(_, world, _)| zoom <= world || self.region.holds(zoom, x, y))
    }
}

/// The regions on this computer.
pub struct Packs {
    root: PathBuf,
    packs: RwLock<Vec<Arc<Pack>>>,
}

static PACKS: LazyLock<Packs> =
    LazyLock::new(|| Packs::open(crate::paths::config_dir().join("offline")));

/// The user's offline regions.
pub fn packs() -> &'static Packs {
    &PACKS
}

impl Packs {
    /// Reads the regions kept in `root`; a folder without a readable description is
    /// left alone.
    fn open(root: PathBuf) -> Self {
        let mut packs: Vec<Arc<Pack>> = std::fs::read_dir(&root)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let folder = entry.path();
                let text = std::fs::read(folder.join(DESCRIPTION)).ok()?;
                let about: Description = serde_json::from_slice(&text).ok()?;
                Some(Arc::new(Pack::new(folder, about)))
            })
            .collect();
        packs.sort_by_key(|pack| pack.info().id);
        Self {
            root,
            packs: RwLock::new(packs),
        }
    }

    fn all(&self) -> Vec<Arc<Pack>> {
        self.packs
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn find(&self, id: u64) -> Result<Arc<Pack>, crate::Error> {
        self.all()
            .into_iter()
            .find(|pack| pack.info().id == id)
            .ok_or_else(|| crate::Error::msg(format!("there is no offline region {id}")))
    }

    pub fn list(&self) -> Vec<PackInfo> {
        self.all().iter().map(|pack| pack.info()).collect()
    }

    /// Whether any region is being downloaded.
    pub fn downloading(&self) -> bool {
        self.all()
            .iter()
            .any(|pack| pack.running.load(Ordering::Acquire))
    }

    /// Keeps `region` as `name` and starts its download; `wake` runs as it goes on.
    /// Returns its id.
    pub fn save(
        &self,
        runtime: &crate::runtime::ServiceRuntime,
        name: &str,
        region: Region,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<u64, crate::Error> {
        if !(region.lat.abs() <= MERCATOR_MAX_LAT_DEG
            && region.lon.abs() <= 180.0
            && RADIUS_KM.contains(&region.radius_km)
            && region.across_km.is_none_or(|km| RADIUS_KM.contains(&km)))
        {
            return Err(crate::Error::msg(format!(
                "an offline region is {} to {} km round a point between 85° south and north",
                RADIUS_KM.start(),
                RADIUS_KM.end()
            )));
        }
        let id = self
            .all()
            .iter()
            .map(|pack| pack.info().id)
            .max()
            .unwrap_or(0)
            + 1;
        let folder = self.root.join(id.to_string());
        std::fs::create_dir_all(&folder)?;
        let pack = Arc::new(Pack::new(
            folder,
            Description {
                id,
                name: name.trim().to_owned(),
                region,
                complete: false,
                bytes: 0,
                map: map::FORMAT,
                model_files: 0,
            },
        ));
        pack.describe()?;
        self.packs
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(pack);
        self.resume(runtime, id, wake)?;
        Ok(id)
    }

    /// Asks for the tiles a region still lacks.
    pub fn resume(
        &self,
        runtime: &crate::runtime::ServiceRuntime,
        id: u64,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<(), crate::Error> {
        let pack = self.find(id)?;
        if pack.running.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        pack.stop.store(false, Ordering::Release);
        pack.done.store(0, Ordering::Release);
        runtime.spawn(download(pack, Arc::new(wake)));
        Ok(())
    }

    /// Stops a region's download; what it has stays.
    pub fn stop(&self, id: u64) -> Result<(), crate::Error> {
        self.find(id)?.stop.store(true, Ordering::Release);
        Ok(())
    }

    /// Deletes a region and its tiles.
    pub fn remove(&self, id: u64) -> Result<(), crate::Error> {
        let pack = self.find(id)?;
        pack.stop.store(true, Ordering::Release);
        self.packs
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|kept| !Arc::ptr_eq(kept, &pack));
        // Without its description the folder is no region any more, whatever happens to
        // the rest: Windows keeps a file until its last reader has closed it.
        let folder = pack.folder.clone();
        drop(pack);
        std::fs::remove_file(folder.join(DESCRIPTION))?;
        if std::fs::remove_dir_all(&folder).is_err() {
            std::thread::spawn(move || {
                for _ in 0..DELETE_ATTEMPTS {
                    std::thread::sleep(DELETE_AGAIN);
                    if std::fs::remove_dir_all(&folder).is_ok() || !folder.exists() {
                        return;
                    }
                }
                crate::log_line!("Offline region: {} could not be deleted", folder.display());
            });
        }
        Ok(())
    }

    /// Tile `key` of the disk cache `file` (borders, roads…) from a region that has it.
    pub(crate) async fn read_map(
        &self,
        file: &std::ffi::OsStr,
        key: crate::tile_grid::TileKey,
        version: &str,
    ) -> Option<crate::boundaries::osm_tiles::store::Stored> {
        for pack in self.all() {
            if let Some(found) = pack.map.read(file, key, version).await {
                return Some(found);
            }
        }
        None
    }

    /// The archives the disk cache `file` was filled from, as a region noted them.
    pub(crate) async fn map_template(&self, file: &std::ffi::OsStr) -> Option<String> {
        for pack in self.all() {
            if let Some(found) = pack.map.template(file).await {
                return Some(found);
            }
        }
        None
    }

    /// A tile's bytes from a region that has it.
    pub(super) async fn read(&self, key: TileKey) -> Option<(Vec<u8>, Option<Validity>)> {
        for pack in self.all() {
            if pack.holds(key)
                && let Ok(path) = pack.disk.path(key)
                && let Some(found) = pack.disk.read(&path).await
            {
                return Some(found);
            }
        }
        None
    }
}

/// Downloads what `pack` lacks: imagery, terrain, map and building models side by side.
async fn download(pack: Arc<Pack>, wake: Arc<dyn Fn() + Send + Sync>) {
    let keys = plan(&pack.region).keys;
    let missed = Arc::new(AtomicUsize::new(0));
    let map = tokio::spawn(map::download(pack.clone(), wake.clone()));
    let models = tokio::spawn(models::download(pack.clone(), wake.clone()));
    let mut workers = tokio::task::JoinSet::new();
    for (provider, ..) in sources(pack.region.world) {
        let queue: Vec<TileKey> = keys
            .iter()
            .copied()
            .filter(|&key| unkey(key).0 == provider)
            .collect();
        let (queue, next) = (Arc::new(queue), Arc::new(AtomicUsize::new(0)));
        for _ in 0..PARALLEL_PER_SOURCE {
            let (pack, wake, missed) = (pack.clone(), wake.clone(), missed.clone());
            let (queue, next) = (queue.clone(), next.clone());
            workers.spawn(async move {
                while let Some(&key) = queue.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if pack.stopped() {
                        return;
                    }
                    match keep(&pack, key).await {
                        Ok(()) => {
                            pack.done.fetch_add(1, Ordering::AcqRel);
                        }
                        Err(error) => {
                            if missed.fetch_add(1, Ordering::AcqRel) == 0 {
                                crate::log_line!("Offline region: a tile failed: {error}");
                            }
                        }
                    }
                    wake();
                }
            });
        }
    }
    while workers.join_next().await.is_some() {}
    let map_whole = map.await.is_ok_and(|missed| missed == 0);
    let models_whole = models.await.is_ok_and(|missed| missed == 0);
    let whole = !pack.stopped() && map_whole && models_whole && missed.load(Ordering::Acquire) == 0;
    pack.complete.store(whole, Ordering::Release);
    if let Ok(bytes) = pack.disk.usage_bytes().await {
        // The map's files lie in the same folder; the imagery's count leaves them out.
        pack.bytes
            .store(bytes + pack.map.bytes(), Ordering::Release);
    }
    pack.running.store(false, Ordering::Release);
    // A region removed meanwhile has no folder to write to.
    if pack.folder.is_dir()
        && let Err(error) = pack.describe()
    {
        crate::log_line!("Offline region: not noted as downloaded: {error}");
    }
    wake();
}

/// Sees that `pack` holds tile `key`, if there is one.
async fn keep(pack: &Pack, key: TileKey) -> Result<(), crate::Error> {
    let path = pack.disk.path(key)?;
    if pack.disk.read(&path).await.is_some() {
        return Ok(());
    }
    if worlds::of_key(key).is_some() {
        return keep_made(pack, key, &path).await;
    }
    let (provider, zoom, x, y, release) = unkey(key);
    let url = provider.url(zoom, x, y, release);
    let mut attempt = 0;
    loop {
        pack.network().await?;
        attempt += 1;
        let request = crate::http::client(crate::http::Policy::Tile)?.get(url.as_str());
        let wait = match crate::http::conditional_body(request, MAX_TILE_BYTES).await {
            Ok(crate::http::Conditional::Body { bytes, .. }) if is_placeholder(&bytes) => {
                return Ok(());
            }
            Ok(crate::http::Conditional::Body {
                bytes,
                etag,
                last_modified,
            }) => {
                let length = bytes.len() as u64;
                let validity = Validity {
                    fetched_secs: now_secs(),
                    etag,
                    last_modified,
                };
                pack.disk
                    .write_owned(&path, bytes, Some(validity), pack.disk.epoch())
                    .await?;
                pack.bytes.fetch_add(length, Ordering::AcqRel);
                return Ok(());
            }
            Ok(crate::http::Conditional::RetryAfter(wait)) => wait,
            Ok(crate::http::Conditional::NotModified) => {
                return Err(crate::Error::msg("answered \"not modified\" unasked"));
            }
            // No tile there (the sea in the terrain): nothing to keep.
            Err(crate::Error::Http(error))
                if error.status() == Some(reqwest::StatusCode::NOT_FOUND) =>
            {
                return Ok(());
            }
            Err(error) if attempt >= ATTEMPTS => return Err(error),
            Err(_) => RETRY_AFTER * attempt,
        };
        if attempt >= ATTEMPTS * 2 {
            return Err(crate::Error::msg("the server keeps asking to wait"));
        }
        tokio::time::sleep(wait).await;
        if pack.stopped() {
            return Err(crate::Error::msg("stopped"));
        }
    }
}

/// The same for a tile of another world, made here of its maps.
async fn keep_made(pack: &Pack, key: TileKey, path: &std::path::Path) -> Result<(), crate::Error> {
    let mut attempt = 0;
    loop {
        pack.network().await?;
        attempt += 1;
        let error = match worlds::make(key, true).await {
            Ok(made) if !made.bytes.is_empty() => {
                let length = made.bytes.len() as u64;
                let validity = Validity {
                    fetched_secs: now_secs(),
                    ..Validity::default()
                };
                (pack.disk)
                    .write_owned(path, made.bytes, Some(validity), pack.disk.epoch())
                    .await?;
                pack.bytes.fetch_add(length, Ordering::AcqRel);
                return Ok(());
            }
            // Another map stood in for one that did not answer.
            Ok(_) => crate::Error::msg("a map of this world did not answer"),
            Err(worlds::Missing::Never) => return Ok(()),
            Err(worlds::Missing::Now(error)) => error,
        };
        if attempt >= ATTEMPTS {
            return Err(error);
        }
        tokio::time::sleep(RETRY_AFTER * attempt).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BONN: Region = Region {
        lat: 50.73,
        lon: 7.1,
        radius_km: 10.0,
        across_km: None,
        buildings: false,
        models: false,
        world: Body::Earth,
    };

    #[test]
    fn a_plan_has_the_world_coarse_and_the_region_fine() {
        let plan = plan(&BONN);
        assert_eq!(plan.imagery_zoom, 14);
        assert_eq!(plan.terrain_zoom, FINEST_TERRAIN_ZOOM);
        let world = plan
            .keys
            .iter()
            .filter(|&&key| unkey(key).0 == Provider::Sentinel2 && unkey(key).1 == 4)
            .count();
        assert_eq!(world, 256);
        // 20 km across at 1.55 km a tile: 13 or 14 a side.
        let fine = plan.keys.iter().filter(|&&key| unkey(key).1 == 14).count();
        assert!((169..=225).contains(&fine), "{fine}");
        assert!((4.0..7.0).contains(&plan.imagery_pixel_m(50.73)));
        // Coarse first, so a stopped download shows the whole region.
        let zooms: Vec<u8> = plan.keys.iter().map(|&key| unkey(key).1).collect();
        assert!(zooms.is_sorted());
    }

    #[test]
    fn another_worlds_region_has_only_its_own_tiles_that_may_be_kept() {
        let gale = Region {
            lat: -4.6,
            lon: 137.4,
            radius_km: 50.0,
            world: Body::Mars,
            ..BONN
        };
        let plan = plan(&gale);
        // Esri's finer mosaic of Mars stays out.
        assert_eq!(plan.imagery_zoom, 8);
        assert!(plan.map.is_empty() && !plan.keys.is_empty());
        assert!(
            plan.keys
                .iter()
                .all(|&key| worlds::of_key(key) == Some(Body::Mars))
        );
        // 100 km is nearly twice as many degrees there as here.
        let [west, .., east, _] = gale.place();
        assert!(((east - west) - 1.69).abs() < 0.03, "{}", east - west);
        let text = serde_json::to_string(&gale).unwrap();
        assert!(text.contains(r#""world":"mars""#), "{text}");
        assert_eq!(serde_json::from_str::<Region>(&text).unwrap(), gale);
        // Every world's plan stays within its limit.
        for world in Body::WORLDS {
            let region = Region { world, ..gale };
            assert!(super::plan(&region).keys.len() <= MAX_TILES);
        }
    }

    #[test]
    fn a_wide_region_stops_at_a_coarser_level_within_the_limit() {
        let plan = plan(&Region {
            radius_km: 1_000.0,
            ..BONN
        });
        assert!(plan.keys.len() <= MAX_TILES);
        assert!(
            (8..14).contains(&plan.imagery_zoom),
            "{}",
            plan.imagery_zoom
        );
    }

    #[test]
    fn a_box_is_as_wide_as_asked_and_a_square_is_written_as_before() {
        let narrow = Region {
            across_km: Some(5.0),
            ..BONN
        };
        let ([w, s, e, n], [west, south, east, north]) = (narrow.place(), BONN.place());
        assert_eq!((s, n), (south, north));
        assert!(((e - w) / (east - west) - 0.5).abs() < 1e-9);
        assert!(narrow.tile_count(14) < BONN.tile_count(14) * 2 / 3);
        let text = serde_json::to_string(&BONN).unwrap();
        assert!(!text.contains("across"), "{text}");
        assert_eq!(serde_json::from_str::<Region>(&text).unwrap(), BONN);
    }

    #[test]
    fn a_region_over_the_date_line_has_both_sides() {
        let fiji = Region {
            lat: -17.0,
            lon: 179.9,
            radius_km: 50.0,
            across_km: None,
            buildings: false,
            models: false,
            world: globecraft_core::body::Body::Earth,
        };
        let (columns, _) = fiji.tiles(10);
        assert_eq!(columns.len(), 2, "{columns:?}");
        assert!(fiji.holds(10, 0, 560) && fiji.holds(10, 1023, 560));
        assert!(!fiji.holds(10, 512, 560));
    }

    #[test]
    fn regions_are_found_again_and_only_answer_for_their_tiles() {
        let root = std::env::temp_dir().join(format!("globecraft-packs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let folder = root.join("3");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir_all(root.join("not-a-region")).unwrap();
        let pack = Pack::new(
            folder,
            Description {
                id: 3,
                name: "Bonn".into(),
                region: BONN,
                complete: true,
                bytes: 42,
                map: map::FORMAT,
                model_files: 0,
            },
        );
        pack.describe().unwrap();
        let packs = Packs::open(root.clone());
        let listed = packs.list();
        assert_eq!(listed.len(), 1);
        assert_eq!(
            (listed[0].id, listed[0].state, listed[0].bytes),
            (3, PackState::Complete, 42)
        );
        let key = *plan(&BONN).keys.last().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let found = runtime.block_on(async {
            let kept = &packs.all()[0];
            let path = kept.disk.path(key).unwrap();
            kept.disk
                .write(&path, b"\xff\xd8\xfftile", 0)
                .await
                .unwrap();
            let (provider, zoom, x, y, _) = unkey(key);
            (
                packs.read(key).await,
                packs.read(make_key(provider, zoom, x + 100, y, 0)).await,
                packs
                    .read(make_key(Provider::Satellite, zoom, x, y, 0))
                    .await,
            )
        });
        assert_eq!(found.0.unwrap().0, b"\xff\xd8\xfftile");
        assert!(found.1.is_none() && found.2.is_none());
        packs.remove(3).unwrap();
        assert!(packs.list().is_empty() && !root.join("3").exists());
        assert!(packs.remove(3).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_region_takes_only_sources_that_allow_copies() {
        for key in plan(&BONN).keys {
            assert!(unkey(key).0.source().offline);
        }
        for provider in [Provider::Satellite, Provider::Streets, Provider::Topo] {
            assert!(!provider.source().offline);
        }
    }

    /// A small region downloads, and is read back with the network off (network).
    #[test]
    #[ignore = "network: downloads small offline regions of other worlds"]
    fn live_world_regions_download() {
        let root = std::env::temp_dir().join(format!("globecraft-world-{}", std::process::id()));
        let packs = Packs::open(root.clone());
        let runtime = crate::runtime::ServiceRuntime::new().unwrap();
        for (world, lat, lon) in [(Body::Mars, -4.6, 137.4), (Body::Moon, 26.1, 3.6)] {
            let started = std::time::Instant::now();
            let region = Region {
                lat,
                lon,
                radius_km: 20.0,
                world,
                ..BONN
            };
            let id = packs.save(&runtime, world.code(), region, || {}).unwrap();
            while packs.downloading() {
                std::thread::sleep(Duration::from_millis(200));
            }
            let info = packs.list().into_iter().find(|pack| pack.id == id).unwrap();
            println!("{info:?} in {:?}", started.elapsed());
            println!("estimated {}", plan(&region).estimated_bytes());
            assert_eq!(info.state, PackState::Complete);
            let (mut sums, mut counts) = ([0usize; 2], [0usize; 2]);
            for key in plan(&region).keys {
                let found = runtime.handle().block_on(packs.read(key));
                let kind = usize::from(unkey(key).0 == Provider::TerrainDem);
                if let Some((bytes, _)) = found {
                    assert!(worlds::read_back(key, &bytes).is_some());
                    sums[kind] += bytes.len();
                    counts[kind] += 1;
                }
            }
            println!("imagery and heights: {counts:?} tiles, {sums:?} bytes");
            assert!(counts.iter().all(|count| *count > 80), "{counts:?}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    #[ignore = "network: downloads a small offline region"]
    fn live_region_downloads() {
        let root =
            std::env::temp_dir().join(format!("globecraft-packs-live-{}", std::process::id()));
        let packs = Packs::open(root.clone());
        let runtime = crate::runtime::ServiceRuntime::new().unwrap();
        let started = std::time::Instant::now();
        let id = packs
            .save(
                &runtime,
                "Bonn",
                Region {
                    radius_km: 4.0,
                    across_km: None,
                    buildings: true,
                    models: true,
                    ..BONN
                },
                || {},
            )
            .unwrap();
        while packs.downloading() {
            std::thread::sleep(Duration::from_millis(200));
        }
        let info = &packs.list()[0];
        println!("{info:?} in {:?}", started.elapsed());
        assert_eq!((info.id, info.state), (id, PackState::Complete));
        println!("estimated {}", plan(&info.region).estimated_bytes());
        let (mut sums, mut counts) = ([0usize; 2], [0usize; 2]);
        for key in plan(&info.region).keys {
            let found = runtime.handle().block_on(packs.read(key));
            let kind = usize::from(unkey(key).0 == Provider::TerrainDem);
            if let Some((bytes, _)) = found {
                sums[kind] += bytes.len();
                counts[kind] += 1;
            }
        }
        println!(
            "imagery {} × {} bytes, terrain {} × {} bytes",
            counts[0],
            sums[0] / counts[0].max(1),
            counts[1],
            sums[1] / counts[1].max(1)
        );
        runtime
            .handle()
            .block_on(packs.all()[0].map.print_sizes(&info.region));
        packs.remove(id).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }
}
