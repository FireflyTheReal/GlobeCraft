//! Streaming one of GlobeCraft's map data sets (`crate::map_data`) tile by tile for the
//! view: a zoom level for the altitude, the tiles around the view nearest first, a few
//! downloads at a time, decoded on the feature pool, kept in memory, and coarser loaded
//! tiles drawn while finer ones arrive. Used by the transport, road, place name and
//! point of interest layers.
//!
//! Tiles are kept on disk too (roadmap 3.4), one SQLite file per set in the cache
//! folder, as downloaded, under the limit `set_disk_cache_limit` sets (the border tile
//! cache's, in Settings -> Cache). A tile on disk shows at once; one of an older
//! build of the set shows too and is downloaded again.
use crate::boundaries::osm_tiles::pick::{around, far_corners_disc, ideal_zoom, seen_disc};
use crate::boundaries::osm_tiles::store::DiskStore;
use crate::tile_grid::TileKey;
use globecraft_core::KM_PER_DEGREE;
use globecraft_core::language::Lang;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod layer;
pub use layer::{LayerStatus, LayerTile, TiledLayer};

/// Until the app sets it: the border tile cache's default.
const DEFAULT_DISK_LIMIT_BYTES: u64 = 64 * 1024 * 1024;
static DISK_LIMIT_BYTES: AtomicU64 = AtomicU64::new(DEFAULT_DISK_LIMIT_BYTES);

/// Each vector set's disk cache stays under this many bytes (applied at the next
/// download, and at once to a smaller limit).
pub fn set_disk_cache_limit(bytes: u64) {
    DISK_LIMIT_BYTES.store(bytes, Ordering::Relaxed);
}

/// The vector sets cached on disk.
const DISK_SETS: [&str; 11] = [
    "transport",
    "roads",
    "poi",
    "places",
    "buildings",
    "trees",
    "photos-panoramax",
    "photos-panoramax-fine",
    "photos-mapillary",
    "photos-coverage",
    "photos-coverage-mapillary",
];

fn disk_path(set: &str) -> std::path::PathBuf {
    crate::paths::cache_dir().join(format!("map_data_{set}.sqlite"))
}

/// The bytes the vector sets' disk caches hold now (their files' sizes), with the
/// 3D building models' (`building_models`).
pub fn disk_cache_usage() -> u64 {
    DISK_SETS
        .iter()
        .filter_map(|set| std::fs::metadata(disk_path(set)).ok())
        .map(|meta| meta.len())
        .sum::<u64>()
        + crate::building_models::disk_usage()
}

/// Each vector set's disk limit (bytes), as set.
pub(crate) fn disk_limit() -> u64 {
    DISK_LIMIT_BYTES.load(Ordering::Relaxed)
}

/// Tiles downloaded in one batch. A batch shares archive lookups and coalesced byte
/// ranges, so a view's 64 tiles take a few requests instead of one per tile.
const MAX_BATCH_TILES: usize = 8;
/// Tiles downloading at once, in several batches: the nearest tiles appear as soon as
/// their batch is in, instead of waiting for one large batch.
const MAX_INFLIGHT_TILES: usize = 24;
/// A tile that could not be decoded is tried again after this long.
const FAILED_RETRY: Duration = Duration::from_secs(30);
/// A batch that failed as a whole (a network error, an archive that did not answer)
/// is tried again soon: its tiles are most likely fine.
const BATCH_RETRY: Duration = Duration::from_secs(4);
const TEMPLATE_RETRY: Duration = Duration::from_secs(60);
/// Decoded vector tiles kept per set are bounded by both count and this estimated
/// heap budget. The estimate counts owned names and coordinate capacity, not the
/// allocator's overhead.
pub(crate) const MAX_VECTOR_CACHE_BYTES: usize = 64 * 1024 * 1024;

/// Where a set's archives are found.
#[derive(Clone, Copy)]
pub(crate) enum Source {
    /// GlobeCraft's map-data manifest (`crate::map_data`).
    Manifest,
    /// Overture Maps' newest published tiles of this theme (`crate::buildings::overture`).
    Overture(&'static str),
    /// A web service's tiles at this address ([`web_address`], and `{key:<id>}`
    /// filled in when a tile is asked for: `crate::keys`). Kept on disk for
    /// [`WEB_TILE_DAYS`] (the week's number joins the address as a fragment, which no
    /// request sends), then asked for again while the kept tile shows.
    Web(&'static str),
}

/// The address of tile `key` at a web service whose addresses look like `address`: by the
/// tile's numbers, or by its edges in degrees.
pub(crate) fn web_address(address: &str, key: TileKey) -> String {
    let ((north, west), (south, east)) = (key.point(0.0, 0.0), key.point(1.0, 1.0));
    let mut filled = (address.replace("{z}", &key.z.to_string()))
        .replace("{x}", &key.x.to_string())
        .replace("{y}", &key.y.to_string());
    for (edge, degrees) in [
        ("{north}", north),
        ("{west}", west),
        ("{south}", south),
        ("{east}", east),
    ] {
        filled = filled.replace(edge, &format!("{degrees:.6}"));
    }
    filled
}

/// How long a web service's tile is kept before it is asked for again (days): new
/// street-level photos appear within a week.
pub(crate) const WEB_TILE_DAYS: u64 = 7;
const SECONDS_PER_DAY: u64 = 86_400;
/// The most one web tile may hold.
const MAX_WEB_TILE_BYTES: u64 = 12 * 1024 * 1024;

/// A web source's address this week: the fragment changes once a week, so tiles
/// stored under last week's address are shown and fetched again.
fn web_template(address: &str, unix_seconds: u64) -> String {
    format!(
        "{address}#{}",
        unix_seconds / (WEB_TILE_DAYS * SECONDS_PER_DAY)
    )
}

/// How one set is streamed.
pub struct Spec<T> {
    /// The manifest entry, and the name of the set's disk cache.
    pub(crate) set: &'static str,
    pub(crate) source: Source,
    /// Further entries holding more zooms of the same set (see
    /// `map_data::banded_template`).
    pub(crate) bands: &'static [&'static str],
    /// The coarsest and finest levels fetched.
    pub(crate) min_zoom: u8,
    pub(crate) max_zoom: u8,
    /// Above this camera altitude the layer shows nothing and fetches nothing.
    pub(crate) max_altitude_km: f64,
    /// A level never fetched (the next finer one is used): one with nothing the
    /// finer one lacks, or whose data is too thinned out to show.
    pub(crate) skip_zoom: Option<u8>,
    pub(crate) tiles_across_view: f64,
    /// The view's area reaches at least this far (km) from its centre, however low
    /// the camera.
    pub(crate) min_radius_km: f64,
    /// More tiles than this go one level up instead.
    pub(crate) max_tiles: usize,
    /// The most tiles taken to stay at a caller's floor level.
    pub(crate) max_floor_tiles: usize,
    /// Decoded tiles kept in memory.
    pub(crate) max_cached_tiles: usize,
    /// Estimated decoded memory the tiles may occupy before the least recently used
    /// are dropped.
    pub(crate) max_cached_bytes: usize,
    /// Estimated heap size of one decoded tile.
    pub(crate) size_bytes: fn(&T) -> usize,
    /// A decompressed vector tile's content.
    pub(crate) decode: fn(TileKey, &[u8]) -> Option<T>,
}

/// How long a tile takes to fade in once it is shown.
const FADE_IN: Duration = Duration::from_millis(450);
/// A replaced tile stays fully drawn this long (its replacement fades in over it),
/// then fades out over `FADE_OUT`, as the borders exchange their sets.
const FADE_OUT_DELAY: Duration = Duration::from_millis(250);
const FADE_OUT: Duration = Duration::from_millis(350);

/// When a tile was shown and, once replaced, when it was: its drawing fades in after
/// the first and out after the second, wherever the view is meanwhile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TileFade {
    /// `None`: shown long enough ago to be fully drawn.
    pub shown: Option<Instant>,
    pub retired: Option<Instant>,
}

impl TileFade {
    /// The tile's opacity at `now`.
    pub fn opacity(&self, now: Instant) -> f32 {
        let smooth = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let since = |at: Instant| now.saturating_duration_since(at).as_secs_f32();
        let fade_in = self
            .shown
            .map_or(1.0, |at| smooth(since(at) / FADE_IN.as_secs_f32()));
        let fade_out = self.retired.map_or(1.0, |at| {
            1.0 - smooth((since(at) - FADE_OUT_DELAY.as_secs_f32()) / FADE_OUT.as_secs_f32())
        });
        fade_in * fade_out
    }
    /// Whether the opacity still changes.
    pub fn animating(&self, now: Instant) -> bool {
        self.shown
            .is_some_and(|at| now.saturating_duration_since(at) < FADE_IN)
            || self.retired.is_some()
    }
    /// Whether a replaced tile has faded out completely.
    fn gone(&self, now: Instant) -> bool {
        self.retired
            .is_some_and(|at| now.saturating_duration_since(at) >= FADE_OUT_DELAY + FADE_OUT)
    }
}

/// The tiles to draw for the current view: wanted tiles that are loaded, coarser
/// loaded tiles in place of those still loading, and replaced tiles fading out.
#[derive(Debug)]
pub struct Snapshot<T> {
    pub tiles: Vec<Arc<T>>,
    /// The level the view wants.
    pub zoom: u8,
    /// Each tile's fade, in the order of `tiles` (missing: fully drawn).
    pub fades: Vec<TileFade>,
}

impl<T> Snapshot<T> {
    /// The fade of tile `index`.
    pub fn fade(&self, index: usize) -> TileFade {
        self.fades.get(index).copied().unwrap_or_default()
    }
    /// Whether a tile is fading in or out at `now`.
    pub fn fading(&self, now: Instant) -> bool {
        self.fades.iter().any(|fade| fade.animating(now))
    }
}

/// A tile on show, for the fades.
struct Shown<T> {
    tile: Arc<T>,
    fade: TileFade,
}

/// Where and how the view looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct View {
    pub(crate) at: crate::ViewQuery,
    /// Tiles at least this fine (e.g. the level a layer's features start at).
    pub(crate) floor: u8,
}

struct Shared<T> {
    template: Option<Arc<str>>,
    template_loading: bool,
    template_failed: Option<Instant>,
    template_error: Option<String>,
    tiles: HashMap<TileKey, Cached<T>>,
    inflight: HashSet<TileKey>,
    /// When a failed tile may be requested again.
    failed: HashMap<TileKey, Instant>,
    /// Bumped whenever a tile arrives.
    revision: u64,
}

struct Cached<T> {
    tile: Arc<T>,
    used: Instant,
    /// Estimated decoded heap size, see `Spec::size_bytes`.
    bytes: usize,
    /// The language its names were read for.
    names: Lang,
}

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Self {
            template: None,
            template_loading: false,
            template_failed: None,
            template_error: None,
            tiles: HashMap::new(),
            inflight: HashSet::new(),
            failed: HashMap::new(),
            revision: 0,
        }
    }
}

/// One set streamed for the view: call [`Self::update`] every frame it is shown.
pub(crate) struct TileStream<T: 'static> {
    spec: &'static Spec<T>,
    shared: Arc<Mutex<Shared<T>>>,
    disk: Arc<DiskStore>,
    /// The disk limit last applied, to shrink the file when it gets smaller.
    disk_limit: u64,
    snapshot: Option<Arc<Snapshot<T>>>,
    /// What the snapshot was built from: the wanted tiles and the revision.
    built: Option<(Vec<TileKey>, u64)>,
    /// The tiles on show, current and fading out.
    shown: HashMap<TileKey, Shown<T>>,
}

impl<T: Send + Sync + 'static> TileStream<T> {
    pub(crate) fn new(spec: &'static Spec<T>) -> Self {
        debug_assert!(
            DISK_SETS.contains(&spec.set),
            "{} has no disk file",
            spec.set
        );
        Self::with_disk(
            spec,
            DiskStore::vector_set_in(&crate::paths::cache_dir(), spec.set),
        )
    }

    fn with_disk(spec: &'static Spec<T>, disk: DiskStore) -> Self {
        Self {
            spec,
            shared: Arc::default(),
            disk: Arc::new(disk),
            disk_limit: DISK_LIMIT_BYTES.load(Ordering::Relaxed),
            snapshot: None,
            built: None,
            shown: HashMap::new(),
        }
    }

    /// The tiles to draw, when something is loaded.
    pub(crate) fn shared_snapshot(&self) -> Option<Arc<Snapshot<T>>> {
        self.snapshot
            .clone()
            .filter(|snapshot| !snapshot.tiles.is_empty())
    }

    /// Why nothing shows yet, if something is wrong.
    pub(crate) fn error(&self) -> Option<String> {
        self.shared.lock().ok()?.template_error.clone()
    }

    /// Whether downloads are running.
    pub(crate) fn loading(&self) -> bool {
        self.shared
            .lock()
            .is_ok_and(|shared| !shared.inflight.is_empty())
    }

    /// Forgets the view (the layer is off or out of range).
    pub(crate) fn hide(&mut self) {
        self.snapshot = None;
        self.built = None;
        self.shown.clear();
    }

    pub(crate) fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        view: View,
        repaint: impl Fn() + Send + Sync + Clone + 'static,
    ) {
        let spec = self.spec;
        let (zoom, wanted) = wanted(spec, view);
        let now = Instant::now();
        let limit = DISK_LIMIT_BYTES.load(Ordering::Relaxed);
        if limit < self.disk_limit {
            let disk = self.disk.clone();
            runtime.spawn(async move {
                let _ = disk.shrink(limit).await;
            });
        }
        self.disk_limit = limit;
        let Ok(mut shared) = self.shared.lock() else {
            return;
        };
        let Some(template) = shared.template.clone() else {
            let due = shared
                .template_failed
                .is_none_or(|at| now.duration_since(at) >= TEMPLATE_RETRY);
            if !shared.template_loading && due {
                shared.template_loading = true;
                let (state, disk) = (self.shared.clone(), self.disk.clone());
                runtime.spawn(async move {
                    let result = match spec.source {
                        Source::Manifest => {
                            crate::map_data::banded_template(spec.set, spec.bands).await
                        }
                        Source::Overture(theme) => crate::buildings::overture(theme).await,
                        Source::Web(address) => Ok(web_template(
                            address,
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map_or(0, |since| since.as_secs()),
                        )),
                    };
                    // Offline, the set last read still shows what the disk holds.
                    let result = match result {
                        Ok(template) => {
                            let _ = disk.set_template(template.clone()).await;
                            Ok(template)
                        }
                        Err(error) => match disk.template().await {
                            Ok(Some(template)) => Ok(template),
                            _ => Err(error),
                        },
                    };
                    if let Ok(mut shared) = state.lock() {
                        shared.template_loading = false;
                        match result {
                            Ok(template) => {
                                shared.template = Some(template.into());
                                shared.template_error = None;
                            }
                            Err(error) => {
                                shared.template_failed = Some(Instant::now());
                                shared.template_error = Some(error.to_string());
                            }
                        }
                    }
                    repaint();
                });
            }
            return;
        };
        let names = crate::map_names::language();
        // Downloads for missing tiles, nearest first, in batches that share their
        // archive lookups and coalesced byte ranges. For a tile that cannot be had (no
        // network) the next coarser one is asked for, which the disk may hold.
        let mut asked = wanted.clone();
        for key in &wanted {
            let mut at = *key;
            while shared.failed.contains_key(&at)
                && !shared.tiles.contains_key(&at)
                && let Some(parent) = at.parent().filter(|parent| parent.z >= spec.min_zoom)
            {
                at = parent;
                if spec.skip_zoom != Some(at.z) && !asked.contains(&at) {
                    asked.push(at);
                }
            }
        }
        let mut batch = Vec::new();
        for key in &asked {
            if shared.inflight.len() >= MAX_INFLIGHT_TILES {
                break;
            }
            let retry = shared.failed.get(key).is_none_or(|at| now >= *at);
            // After a change of language a tile shows until it is read again.
            let read = shared
                .tiles
                .get(key)
                .is_some_and(|tile| tile.names == names);
            if read || shared.inflight.contains(key) || !retry {
                continue;
            }
            shared.inflight.insert(*key);
            batch.push(*key);
            if batch.len() == MAX_BATCH_TILES {
                self.spawn_batch(runtime, std::mem::take(&mut batch), &template, &repaint);
            }
        }
        if !batch.is_empty() {
            self.spawn_batch(runtime, batch, &template, &repaint);
        }
        let expired = self.shown.values().any(|shown| shown.fade.gone(now));
        if !expired
            && self
                .built
                .as_ref()
                .is_some_and(|(keys, revision)| *keys == wanted && *revision == shared.revision)
        {
            return;
        }
        // Each wanted tile, or its nearest loaded ancestor while it loads.
        let mut chosen: Vec<TileKey> = Vec::new();
        for key in &wanted {
            let mut candidate = Some(*key);
            while let Some(at) = candidate {
                if shared.tiles.contains_key(&at) {
                    if !chosen.contains(&at) {
                        chosen.push(at);
                    }
                    break;
                }
                candidate = at.parent().filter(|parent| parent.z >= spec.min_zoom);
            }
        }
        // New tiles fade in; tiles no longer chosen fade out, then go.
        for key in &chosen {
            let Some(entry) = shared.tiles.get_mut(key) else {
                continue;
            };
            entry.used = now;
            let tile = entry.tile.clone();
            match self.shown.get_mut(key) {
                Some(shown) => {
                    shown.tile = tile;
                    if shown.fade.retired.take().is_some() {
                        // Back before it had gone: shown in full again.
                        shown.fade.shown = None;
                    }
                }
                None => {
                    self.shown.insert(
                        *key,
                        Shown {
                            tile,
                            fade: TileFade {
                                shown: Some(now),
                                retired: None,
                            },
                        },
                    );
                }
            }
        }
        for (key, shown) in &mut self.shown {
            if !chosen.contains(key) && shown.fade.retired.is_none() {
                shown.fade.retired = Some(now);
            }
            // Fully faded in: no longer animating.
            if shown
                .fade
                .shown
                .is_some_and(|at| now.saturating_duration_since(at) >= FADE_IN)
            {
                shown.fade.shown = None;
            }
        }
        self.shown.retain(|_, shown| !shown.fade.gone(now));
        let retiring = self
            .shown
            .iter()
            .filter(|(key, _)| !chosen.contains(key))
            .map(|(_, shown)| (shown.tile.clone(), shown.fade));
        let (tiles, fades) = chosen
            .iter()
            .filter_map(|key| self.shown.get(key).map(|s| (s.tile.clone(), s.fade)))
            .chain(retiring)
            .unzip();
        self.built = Some((wanted, shared.revision));
        self.snapshot = Some(Arc::new(Snapshot { tiles, zoom, fades }));
    }
}

impl<T: Send + Sync + 'static> TileStream<T> {
    /// Loads a batch: from disk what is there, then from the network what was not
    /// (or was of an older build), stored to disk as it arrives.
    fn spawn_batch(
        &self,
        runtime: &crate::runtime::ServiceRuntime,
        batch: Vec<TileKey>,
        template: &Arc<str>,
        repaint: &(impl Fn() + Send + Sync + Clone + 'static),
    ) {
        let spec = self.spec;
        let names = crate::map_names::language();
        let (state, disk, template, repaint) = (
            self.shared.clone(),
            self.disk.clone(),
            template.clone(),
            repaint.clone(),
        );
        runtime.spawn(async move {
            let mut stored = Vec::new();
            let mut download = Vec::new();
            for &key in &batch {
                match disk.read(key, template.to_string()).await {
                    Ok(Some(tile)) => {
                        if !tile.current {
                            download.push(key);
                        }
                        stored.push((key, tile.bytes));
                    }
                    _ => download.push(key),
                }
            }
            if !stored.is_empty() {
                let decoded = crate::cpu::run(crate::cpu::Service::Features, move || {
                    Ok::<_, crate::Error>(
                        stored
                            .into_iter()
                            .filter_map(|(key, bytes)| {
                                let bytes = crate::map_data::gunzip_if_needed(bytes).ok()?;
                                Some((key, (spec.decode)(key, &bytes)?))
                            })
                            .collect::<Vec<_>>(),
                    )
                })
                .await
                .unwrap_or_default();
                if let Ok(mut shared) = state.lock() {
                    let now = Instant::now();
                    for (key, tile) in decoded {
                        if !download.contains(&key) {
                            shared.inflight.remove(&key);
                        }
                        shared.failed.remove(&key);
                        insert(&mut shared, spec, (key, tile), names, now);
                    }
                    shared.revision += 1;
                    evict(
                        &mut shared.tiles,
                        spec.max_cached_tiles,
                        spec.max_cached_bytes,
                    );
                }
                repaint();
            }
            // A stored tile that did not decode is downloaded again.
            if let Ok(shared) = state.lock() {
                for key in &batch {
                    if !download.contains(key) && !shared.tiles.contains_key(key) {
                        download.push(*key);
                    }
                }
                download.retain(|key| shared.inflight.contains(key));
            }
            if download.is_empty() {
                return;
            }
            let result = fetch_many_stored(spec, &download, &template).await;
            let mut to_store = Vec::new();
            if let Ok(mut shared) = state.lock() {
                let now = Instant::now();
                let mut arrived = false;
                // Every key of the batch is settled here, whatever came back.
                for key in &download {
                    shared.inflight.remove(key);
                }
                match result {
                    Ok(tiles) => {
                        for (key, tile) in tiles {
                            match tile {
                                Ok((tile, bytes)) => {
                                    shared.failed.remove(&key);
                                    insert(&mut shared, spec, (key, tile), names, now);
                                    to_store.push((key, bytes));
                                    arrived = true;
                                }
                                // A tile already shown stays.
                                Err(_) => {
                                    shared.failed.insert(key, now + FAILED_RETRY);
                                }
                            }
                        }
                    }
                    Err(_) => {
                        for key in &download {
                            shared.failed.insert(*key, now + BATCH_RETRY);
                        }
                    }
                }
                if arrived {
                    shared.revision += 1;
                    evict(
                        &mut shared.tiles,
                        spec.max_cached_tiles,
                        spec.max_cached_bytes,
                    );
                }
            }
            repaint();
            let limit = DISK_LIMIT_BYTES.load(Ordering::Relaxed);
            for (key, bytes) in to_store {
                let _ = disk.write(key, template.to_string(), bytes, limit).await;
            }
        });
    }
}

fn insert<T>(
    shared: &mut Shared<T>,
    spec: &Spec<T>,
    (key, tile): (TileKey, T),
    names: Lang,
    now: Instant,
) {
    let bytes = (spec.size_bytes)(&tile);
    shared.tiles.insert(
        key,
        Cached {
            tile: Arc::new(tile),
            used: now,
            bytes,
            names,
        },
    );
}

/// The zoom level and the tiles around the view, nearest first.
pub(crate) fn wanted<T>(spec: &Spec<T>, view: View) -> (u8, Vec<TileKey>) {
    let floor = view.floor.clamp(spec.min_zoom, spec.max_zoom);
    let skip = |zoom: u8| spec.skip_zoom == Some(zoom);
    let mut zoom = ideal_zoom(
        view.at.latitude,
        view.at.altitude_km,
        spec.tiles_across_view,
    )
    .round()
    .clamp(f64::from(floor), f64::from(spec.max_zoom)) as u8;
    if skip(zoom) && zoom < spec.max_zoom {
        zoom += 1;
    }
    let ((latitude, longitude), radius) = seen_disc(view.at);
    let radius = radius.max(spec.min_radius_km / KM_PER_DEGREE);
    loop {
        let tiles = around(zoom, latitude, longitude, radius);
        let limit = if zoom <= floor {
            spec.max_floor_tiles
        } else {
            spec.max_tiles
        };
        if tiles.len() <= limit || zoom <= spec.min_zoom {
            let mut tiles: Vec<TileKey> = tiles.into_iter().take(spec.max_floor_tiles).collect();
            far_corners(spec, view, zoom, &mut tiles);
            return (zoom, tiles);
        }
        zoom -= 1;
        if skip(zoom) && zoom > spec.min_zoom {
            zoom -= 1;
        }
    }
}

/// Adds the ground toward the top corners of a wide tilted view (`far_corners_disc`)
/// a level coarser than `tiles`: a coarser tile where none of its quarters is among
/// `tiles`, and the missing quarters where some are. At most half the view's tiles
/// more, and room is left in the cache.
fn far_corners<T>(spec: &Spec<T>, view: View, zoom: u8, tiles: &mut Vec<TileKey>) {
    let Some(coarser) = zoom
        .checked_sub(1)
        .filter(|&z| z >= spec.min_zoom && spec.skip_zoom != Some(z))
    else {
        return;
    };
    let Some(((latitude, longitude), radius)) = far_corners_disc(view.at) else {
        return;
    };
    let room = (spec.max_tiles / 2).min(spec.max_cached_tiles.saturating_sub(2 * tiles.len()));
    let fine: HashSet<TileKey> = tiles.iter().copied().collect();
    let mut extra = Vec::new();
    for tile in around(coarser, latitude, longitude, radius) {
        if extra.len() >= room {
            break;
        }
        let quarters = tile.children();
        match quarters
            .iter()
            .filter(|quarter| fine.contains(quarter))
            .count()
        {
            0 => extra.push(tile),
            4 => {}
            _ => extra.extend(
                quarters
                    .into_iter()
                    .filter(|quarter| !fine.contains(quarter)),
            ),
        }
    }
    extra.truncate(room);
    tiles.extend(extra);
}

/// Drops the tiles used longest ago until both the count and the estimated heap
/// budget fit. Tiles are never evicted below one, even when a single tile exceeds the
/// byte target, so a view can still draw.
fn evict<T>(tiles: &mut HashMap<TileKey, Cached<T>>, limit: usize, max_bytes: usize) {
    let mut total_bytes: usize = tiles.values().map(|cached| cached.bytes).sum();
    if tiles.len() <= limit && total_bytes <= max_bytes {
        return;
    }
    let mut ages: Vec<(Instant, TileKey)> = tiles
        .iter()
        .map(|(key, cached)| (cached.used, *key))
        .collect();
    ages.sort();
    for (_, key) in ages {
        if tiles.len() <= 1 || (tiles.len() <= limit && total_bytes <= max_bytes) {
            break;
        }
        if let Some(cached) = tiles.remove(&key) {
            total_bytes = total_bytes.saturating_sub(cached.bytes);
        }
    }
}

/// Fetches and decodes several tiles at once. Their archive locations and exactly
/// contiguous byte ranges are read in as few requests as possible; decoding stays on
/// the feature pool. One failed tile does not discard the others.
#[cfg(test)]
pub(crate) async fn fetch_many<T: Send + 'static>(
    spec: &'static Spec<T>,
    keys: &[TileKey],
    template: &str,
) -> Result<Vec<(TileKey, Result<T, crate::Error>)>, crate::Error> {
    Ok(fetch_many_stored(spec, keys, template)
        .await?
        .into_iter()
        .map(|(key, tile)| (key, tile.map(|(tile, _)| tile)))
        .collect())
}

/// [`fetch_many`], with each tile's bytes as the disk cache keeps them (gzip).
async fn fetch_many_stored<T: Send + 'static>(
    spec: &'static Spec<T>,
    keys: &[TileKey],
    template: &str,
) -> Result<Vec<(TileKey, Result<(T, Vec<u8>), crate::Error>)>, crate::Error> {
    if let Source::Web(_) = spec.source {
        return fetch_web(spec, keys, template).await;
    }
    let archives = template
        .strip_prefix(crate::map_data::PMTILES_PREFIX)
        .ok_or_else(|| crate::Error::msg("map data tiles need GlobeCraft's archives"))?
        .to_owned();
    let tiles: Vec<(u8, u32, u32)> = keys.iter().map(|key| (key.z, key.x, key.y)).collect();
    let parts = crate::map_data::tile_parts_many(&tiles, &archives).await?;
    let keys = keys.to_vec();
    crate::cpu::run(crate::cpu::Service::Features, move || {
        Ok::<_, crate::Error>(
            keys.into_iter()
                .zip(parts)
                .map(|(key, parts)| {
                    let result = (|| {
                        let mut bytes = Vec::new();
                        for part in parts {
                            bytes.extend(crate::map_data::gunzip_if_needed(part)?);
                        }
                        let tile = (spec.decode)(key, &bytes).ok_or_else(|| {
                            crate::Error::msg(format!(
                                "malformed {} tile {}/{}/{}",
                                spec.set, key.z, key.x, key.y
                            ))
                        })?;
                        Ok((tile, gzip(&bytes)?))
                    })();
                    (key, result)
                })
                .collect(),
        )
    })
    .await
}

/// A web source's tiles, asked for at once. An answer without content (204, or 404
/// where a service has nothing there) is an empty tile.
async fn fetch_web<T: Send + 'static>(
    spec: &'static Spec<T>,
    keys: &[TileKey],
    template: &str,
) -> Result<Vec<(TileKey, Result<(T, Vec<u8>), crate::Error>)>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::StreetPhotos)?;
    let address = template.split('#').next().unwrap_or(template);
    let mut jobs = tokio::task::JoinSet::new();
    for (index, key) in keys.iter().enumerate() {
        let tile = web_address(address, *key);
        let client = client.clone();
        jobs.spawn(async move {
            let result = async {
                let address = crate::keys::fill(&tile)?;
                let response = client.get(&address).send().await?;
                let status = response.status();
                if status == reqwest::StatusCode::NO_CONTENT
                    || status == reqwest::StatusCode::NOT_FOUND
                {
                    return Ok(Vec::new());
                }
                crate::http::read_limited(response.error_for_status()?, MAX_WEB_TILE_BYTES).await
            }
            .await
            .map_err(crate::keys::redact_error);
            (index, result)
        });
    }
    let mut bodies: Vec<Option<Result<Vec<u8>, crate::Error>>> =
        keys.iter().map(|_| None).collect();
    while let Some(done) = jobs.join_next().await {
        if let Ok((index, result)) = done {
            bodies[index] = Some(result);
        }
    }
    let keys = keys.to_vec();
    crate::cpu::run(crate::cpu::Service::Features, move || {
        Ok::<_, crate::Error>(
            keys.into_iter()
                .zip(bodies)
                .map(|(key, body)| {
                    let result = (|| {
                        let body =
                            body.ok_or_else(|| crate::Error::msg("tile request ended"))??;
                        let bytes = crate::map_data::gunzip_if_needed(body)?;
                        let tile = (spec.decode)(key, &bytes).ok_or_else(|| {
                            crate::Error::msg(format!(
                                "malformed {} tile {}/{}/{}",
                                spec.set, key.z, key.x, key.y
                            ))
                        })?;
                        Ok((tile, gzip(&bytes)?))
                    })();
                    (key, result)
                })
                .collect(),
        )
    })
    .await
}

pub(crate) fn gzip(bytes: &[u8]) -> Result<Vec<u8>, crate::Error> {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(
        Vec::with_capacity(bytes.len() / 3),
        flate2::Compression::fast(),
    );
    encoder.write_all(bytes)?;
    Ok(encoder.finish()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_tiles_are_asked_for_again_each_week() {
        let week = WEB_TILE_DAYS * SECONDS_PER_DAY;
        let address = "https://example.com/{z}/{x}/{y}.mvt";
        assert_eq!(
            web_template(address, 3 * week),
            web_template(address, 4 * week - 1)
        );
        assert_ne!(
            web_template(address, 3 * week),
            web_template(address, 4 * week)
        );
        assert!(web_template(address, 0).starts_with(address));
    }

    fn cached(used: Instant, bytes: usize) -> Cached<()> {
        Cached {
            tile: Arc::new(()),
            used,
            bytes,
            names: Lang::En,
        }
    }

    /// A tile's content in the test set: the bytes it was decoded from.
    static TEST_SPEC: Spec<Vec<u8>> = Spec {
        set: "test",
        source: Source::Manifest,
        bands: &[],
        min_zoom: 4,
        max_zoom: 10,
        max_altitude_km: f64::INFINITY,
        skip_zoom: None,
        tiles_across_view: 3.0,
        min_radius_km: 0.0,
        max_tiles: 64,
        max_floor_tiles: 64,
        max_cached_tiles: 600,
        max_cached_bytes: MAX_VECTOR_CACHE_BYTES,
        size_bytes: Vec::len,
        decode: |_, bytes| Some(bytes.to_vec()),
    };

    /// Tiles on disk show without a download: the stream's first update after the set
    /// is known reads them (the template is an address no request could reach).
    #[test]
    fn tiles_on_disk_show_without_downloading() {
        let dir =
            std::env::temp_dir().join(format!("globecraft-vector-disk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let runtime = crate::runtime::ServiceRuntime::new().unwrap();
        let view = View {
            at: crate::ViewQuery {
                latitude: 48.1,
                longitude: 11.6,
                altitude_km: 400.0,
                tilt_deg: 0.0,
                heading_deg: 0.0,
            },
            floor: 4,
        };
        let (_, keys) = wanted(&TEST_SPEC, view);
        let template = "pmtiles:http://127.0.0.1:9/unreachable-{z}.pmtiles";
        let disk = DiskStore::at(dir.join("test.sqlite"), DiskStore::VECTOR_FORMAT);
        runtime.handle().block_on(async {
            for key in &keys {
                let bytes = gzip(&[key.z, key.x as u8, key.y as u8]).unwrap();
                disk.write(*key, template.to_owned(), bytes, u64::MAX)
                    .await
                    .unwrap();
            }
        });
        let mut stream = TileStream::with_disk(&TEST_SPEC, disk);
        stream.shared.lock().unwrap().template = Some(template.into());
        let deadline = Instant::now() + Duration::from_secs(10);
        let shown = loop {
            stream.update(&runtime, view, || {});
            let count = stream
                .shared_snapshot()
                .map_or(0, |snapshot| snapshot.tiles.len());
            if count == keys.len() || Instant::now() > deadline {
                break count;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(shown, keys.len());
        assert!(!stream.loading(), "nothing was left to download");
        let snapshot = stream.shared_snapshot().unwrap();
        let first = &keys[0];
        assert!(
            snapshot
                .tiles
                .iter()
                .any(|tile| **tile == [first.z, first.x as u8, first.y as u8])
        );
        drop(stream);
        drop(runtime);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_wide_steep_view_adds_coarser_tiles_toward_its_far_corners() {
        let at = |tilt_deg: f64| View {
            at: crate::ViewQuery {
                latitude: 48.1,
                longitude: 11.6,
                altitude_km: 30.0,
                tilt_deg,
                heading_deg: 0.0,
            },
            floor: 4,
        };
        let (zoom, flat) = wanted(&TEST_SPEC, at(0.0));
        assert!(flat.iter().all(|key| key.z == zoom));
        let (zoom, steep) = wanted(&TEST_SPEC, at(80.0));
        let fine: HashSet<TileKey> = steep.iter().copied().filter(|k| k.z == zoom).collect();
        let coarser: Vec<&TileKey> = steep.iter().filter(|key| key.z == zoom - 1).collect();
        assert!(!coarser.is_empty(), "{steep:?}");
        assert!(steep.iter().all(|key| key.z >= zoom - 1));
        // A coarser tile never lies over the finer ones, nor is any tile twice.
        for tile in &coarser {
            assert!(
                tile.children()
                    .iter()
                    .all(|quarter| !fine.contains(quarter))
            );
        }
        let unique: HashSet<&TileKey> = steep.iter().collect();
        assert_eq!(unique.len(), steep.len());
        assert!(steep.len() <= fine.len() + TEST_SPEC.max_tiles / 2 + 3);
    }

    #[test]
    fn eviction_drops_oldest_tiles_until_count_and_bytes_fit() {
        let now = Instant::now();
        let mut tiles = HashMap::new();
        for x in 0..4 {
            tiles.insert(
                TileKey { z: 4, x, y: 0 },
                cached(now + Duration::from_secs(u64::from(x)), 10),
            );
        }
        // Count still fits but 40 estimated bytes do not: the two oldest go.
        evict(&mut tiles, 4, 25);
        assert_eq!(tiles.len(), 2);
        assert!(!tiles.contains_key(&TileKey { z: 4, x: 0, y: 0 }));
        assert!(!tiles.contains_key(&TileKey { z: 4, x: 1, y: 0 }));
        assert!(tiles.contains_key(&TileKey { z: 4, x: 2, y: 0 }));
        // A single tile above the target is kept so the view can still draw.
        let mut one = HashMap::new();
        one.insert(TileKey { z: 4, x: 0, y: 0 }, cached(now, 100));
        evict(&mut one, 10, 50);
        assert_eq!(one.len(), 1);
    }
}
