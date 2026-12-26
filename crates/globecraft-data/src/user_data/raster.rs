//! Tiles of a user's web map, streamed for the view: the level for the altitude, the
//! tiles around the view nearest first, a few downloads at a time, decoded off the
//! interface thread and kept in memory. Coarser loaded tiles stand in while finer
//! ones arrive.
mod caps;
use crate::boundaries::osm_tiles::pick::{around, ideal_zoom, view_radius_deg};
use crate::tile_grid::TileKey;
use image::RgbaImage;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Downloads running at once per layer.
const MAX_INFLIGHT: usize = 8;
/// Tiles kept per layer.
const MAX_TILES: usize = 384;
/// The most tiles one view asks for.
const MAX_WANTED: usize = 64;
/// A tile that failed is asked for again after this long.
const RETRY: Duration = Duration::from_secs(60);
/// The largest tile accepted.
const MAX_TILE_BYTES: u64 = 8 * 1024 * 1024;
/// The deepest level a web map is asked for.
const MAX_ZOOM: u8 = 22;
/// Web Mercator ends here.
const MAX_MERCATOR_LAT: f64 = 85.051_128_78;
/// The whole world is asked for at the layer's coarsest level when it is this few
/// tiles, so the globe is covered past the tiles round the view.
const MAX_COVER_TILES: u32 = 16;
/// The largest answer to GIBS's list of a layer's days (it is under a kilobyte).
const MAX_DOMAINS_BYTES: u64 = 256 * 1024;
const GIBS_WMTS: &str = "https://gibs.earthdata.nasa.gov/wmts/";
/// GIBS sometimes answers a tile with garbage (2026-11-24: the same OMPS ozone tile
/// came back as its true picture, a palette PNG, or as an RGBA PNG of noise or of
/// flat colour, differently each time; RGBA four times in seven over the Arctic;
/// 2026-11-26: also as grey-and-alpha PNGs of streaks, 14 of 144 Arctic tiles over
/// three days). Once a layer has sent a palette PNG, any other is garbage; before
/// that, one with more than this share of partly transparent pixels is (its maps have
/// none)…
const DAMAGED_PARTLY_TRANSPARENT_SHARE: f64 = 0.01;
/// …and is asked for again this soon.
const DAMAGED_RETRY: Duration = Duration::from_secs(2);

enum Entry {
    Loading,
    Loaded {
        image: Arc<RgbaImage>,
        used: Instant,
    },
    Failed {
        at: Instant,
    },
}

#[derive(Default)]
struct Shared {
    tiles: HashMap<TileKey, Entry>,
    /// Bumped whenever a tile arrives.
    revision: u64,
    /// The last download error, for the layer's status.
    error: Option<String>,
    loaded_any: bool,
    /// Bumped when the day changes: downloads for an earlier day are dropped.
    day: u64,
    /// The tiles of earlier days, shown where the current day's have not arrived.
    previous: HashMap<TileKey, Arc<RgbaImage>>,
    /// For a GIBS layer's newest day (`gibs_domains_url`): the day shown instead.
    gibs_day: GibsDay,
    /// The GIBS tiles other than palette PNGs shown before any palette PNG came,
    /// dropped when one does.
    not_palette: std::collections::HashSet<TileKey>,
    /// Downloads started and not ended, whatever day they were for: counted from the
    /// table, a new day emptied it while the old downloads ran on, and scrubbing the
    /// timeline started hundreds at once (audit 2026-12-01).
    running: usize,
    /// How often each tile came back looking damaged (GIBS's noise tiles).
    suspect: HashMap<TileKey, u8>,
}

/// The day a GIBS template's `default` stands for.
#[derive(Default)]
enum GibsDay {
    #[default]
    NotAsked,
    Asking,
    /// The day before GIBS's newest.
    Known(String),
    /// GIBS did not say: its `default` stays.
    Unknown,
}

/// The loaded tiles of one view, read without locking while the overlay is drawn.
pub struct RasterSnapshot {
    tiles: HashMap<TileKey, Arc<RgbaImage>>,
    zoom: u8,
    min_zoom: u8,
    /// The next maps, seen through this day's gaps (`RasterTiles::under`).
    under: Option<Arc<RasterSnapshot>>,
    /// A gap no other day fills is black, as GIBS draws it (a dated photograph's gaps are
    /// made transparent to show the days either side, `NO_DATA_MAX`).
    opaque_gaps: bool,
    /// Its tiles are of GIBS's geographic grid at `caps::CAP_LEVEL` (a cap layer).
    geographic: bool,
    /// The layer past Web Mercator's limit, from the geographic grid (`caps`).
    caps: Option<Arc<RasterSnapshot>>,
}

impl RasterSnapshot {
    /// The colour at a point: from the finest loaded tile there, `None` where no tile
    /// covers it (or outside Web Mercator).
    pub fn sample(&self, lat: f64, lon: f64) -> Option<[u8; 4]> {
        if lat.abs() > MAX_MERCATOR_LAT
            && let Some(caps) = &self.caps
        {
            return caps.sample(lat, lon);
        }
        let own = self.sample_own(lat, lon);
        let colour = match (&self.under, own) {
            (Some(under), None) => under.sample(lat, lon),
            (Some(under), Some(colour)) if colour[3] == 0 => under
                .sample(lat, lon)
                .filter(|colour| colour[3] != 0)
                .or(own),
            _ => own,
        };
        match colour {
            Some([_, _, _, 0]) if self.opaque_gaps => Some([0, 0, 0, u8::MAX]),
            colour => colour,
        }
    }

    fn sample_own(&self, lat: f64, lon: f64) -> Option<[u8; 4]> {
        if self.geographic {
            let (key, u, v) = caps::locate(lat, lon);
            let image = self.tiles.get(&key)?;
            let (w, h) = image.dimensions();
            let px = ((u * f64::from(w)) as u32).min(w - 1);
            let py = ((v * f64::from(h)) as u32).min(h - 1);
            return Some(image.get_pixel(px, py).0);
        }
        if lat.abs() > MAX_MERCATOR_LAT {
            return None;
        }
        let x_unit = (lon + 180.0) / 360.0;
        let radians = lat.to_radians();
        let y_unit = (1.0 - radians.tan().asinh() / std::f64::consts::PI) / 2.0;
        let mut zoom = self.zoom;
        loop {
            let n = f64::from(1u32 << zoom);
            let (fx, fy) = (x_unit.rem_euclid(1.0) * n, y_unit.clamp(0.0, 0.999_999) * n);
            let key = TileKey {
                z: zoom,
                x: (fx as u32).min((1u32 << zoom) - 1),
                y: (fy as u32).min((1u32 << zoom) - 1),
            };
            if let Some(image) = self.tiles.get(&key) {
                let (w, h) = image.dimensions();
                let px = ((fx.fract() * f64::from(w)) as u32).min(w - 1);
                let py = ((fy.fract() * f64::from(h)) as u32).min(h - 1);
                return Some(image.get_pixel(px, py).0);
            }
            if zoom <= self.min_zoom {
                return None;
            }
            zoom -= 1;
        }
    }

    /// Whether it has nothing to show: no tile of its own, of the days under it or of
    /// its caps. A day GIBS has not published yet (MUR's sea ice comes two days
    /// late) has no tiles of its own, and the layer used to vanish with it.
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
            && self.under.as_ref().is_none_or(|under| under.is_empty())
            && self.caps.as_ref().is_none_or(|caps| caps.is_empty())
    }
}

/// What a snapshot was built from: the tiles' revision and the day before's
/// snapshot (its address, 0 for none).
type SnapshotSource = (u64, usize, usize);

/// One web map layer's tiles.
pub struct RasterTiles {
    template: String,
    /// The PMTiles or MBTiles archive the template names, read instead of a web address.
    archive: Option<super::archive::TileArchive>,
    min_zoom: u8,
    max_zoom: u8,
    tile_px: u16,
    /// The day `{date}` stands for (`YYYY-MM-DD`).
    date: String,
    /// A GIBS layer has sent a palette PNG: its other PNGs are garbage. One flag for
    /// all the days of a layer (`under`): GIBS's newest day sent almost only garbage
    /// and seldom a palette PNG, so on its own it kept striped garbage on screen
    /// (2026-11-24).
    palette_seen: Arc<std::sync::atomic::AtomicBool>,
    /// Where GIBS lists the days of a template asking for its newest day.
    gibs_domains: Option<String>,
    /// For such a template, the days round the day shown: a daily map from orbits
    /// leaves a strip between its first and last orbit (near the date line), filled
    /// from the next day (GIBS's newest, whose first orbits are there) and then from
    /// the day before (2026-11-24: the day before alone left a slit). A dated GIBS
    /// layer (`{date}`, Earth Yesterday) fills the gaps between its orbits the same
    /// way, from the day after and the day before the one picked (Julien,
    /// 2026-12-02: a day picked in the calendar showed black stripes).
    under: Option<Box<RasterTiles>>,
    /// Whether this layer is a day shown through another's gaps (no days of its own
    /// under it).
    neighbour: bool,
    /// Whether its tiles are a cap layer's (GIBS's geographic grid, `caps`).
    geographic: bool,
    /// For a daily GIBS layer, the same layer past Web Mercator's limit (`caps`).
    caps: Option<Box<RasterTiles>>,
    shared: Arc<Mutex<Shared>>,
    /// The last snapshot: the tiles wanted, the revision and the day before's
    /// snapshot it was built from.
    snapshot: Option<(Vec<TileKey>, SnapshotSource, Arc<RasterSnapshot>)>,
}

impl RasterTiles {
    pub fn new(template: &str, min_zoom: u8, max_zoom: u8, tile_px: u16) -> Self {
        Self {
            template: template.to_owned(),
            archive: super::archive::TileArchive::from_template(template),
            // A saved or imported layer may say anything: `clamp` panics when the
            // lowest level is above the highest.
            min_zoom: min_zoom.min(MAX_ZOOM),
            max_zoom: max_zoom.clamp(min_zoom.min(MAX_ZOOM), MAX_ZOOM),
            tile_px: tile_px.max(64),
            date: super::day_before(globecraft_core::math::now_unix()),
            gibs_domains: gibs_domains_url(template),
            palette_seen: Arc::default(),
            under: None,
            neighbour: false,
            geographic: false,
            caps: None,
            shared: Arc::default(),
            snapshot: None,
        }
    }

    /// The day a template's `{date}` stands for: daily imagery follows the app's
    /// time. Another day starts the tiles over.
    pub fn set_date(&mut self, date: String) {
        if let Some(caps) = self.caps.as_mut() {
            caps.set_date(date.clone());
        }
        if date == self.date {
            return;
        }
        self.date = date;
        if self.template.contains("{date}") || self.template.contains("{slot}") {
            if let Ok(mut shared) = self.shared.lock() {
                let shared = &mut *shared;
                shared.day += 1;
                let loaded: Vec<(TileKey, Arc<RgbaImage>)> = shared
                    .tiles
                    .drain()
                    .filter_map(|(key, entry)| match entry {
                        Entry::Loaded { image, .. } => Some((key, image)),
                        _ => None,
                    })
                    .collect();
                // The newest tile of each place stays until the new day's arrives.
                if shared.previous.len() + loaded.len() > MAX_TILES {
                    shared.previous.clear();
                }
                shared.previous.extend(loaded);
            }
            self.snapshot = None;
        }
    }

    /// Requests the tiles the view needs and returns what is loaded for it.
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        view: crate::ViewQuery,
        repaint: impl Fn() + Send + Sync + Clone + 'static,
    ) -> Option<Arc<RasterSnapshot>> {
        let crate::ViewQuery {
            latitude: lat,
            longitude: lon,
            altitude_km,
            tilt_deg,
            ..
        } = view;
        // Tiles across the view: a 256-pixel tile about every 400 screen pixels keeps
        // the overlay about as sharp as the imagery under it.
        let across = 4.0 * 256.0 / f64::from(self.tile_px);
        let mut zoom = ideal_zoom(lat, altitude_km, across)
            .round()
            .clamp(f64::from(self.min_zoom), f64::from(self.max_zoom)) as u8;
        let radius = view_radius_deg(altitude_km, tilt_deg);
        if self.geographic {
            zoom = caps::CAP_LEVEL;
        }
        let mut wanted = if self.geographic {
            caps::wanted(lat, radius, MAX_MERCATOR_LAT)
        } else {
            loop {
                let tiles = around(zoom, lat, lon, radius);
                if tiles.len() <= MAX_WANTED || zoom <= self.min_zoom {
                    break tiles.into_iter().take(MAX_WANTED).collect::<Vec<_>>();
                }
                zoom -= 1;
            }
        };
        // The world at the coarsest level first, when it is a few tiles: the tiles
        // round the view left the rest of the globe empty from far away.
        let side = 1u32 << self.min_zoom;
        if !self.geographic && side * side <= MAX_COVER_TILES {
            let cover: Vec<TileKey> = (0..side)
                .flat_map(|y| (0..side).map(move |x| (x, y)))
                .map(|(x, y)| TileKey {
                    z: self.min_zoom,
                    x,
                    y,
                })
                .filter(|key| !wanted.contains(key))
                .collect();
            wanted.splice(0..0, cover);
        }
        let now = Instant::now();
        let Ok(mut shared) = self.shared.lock() else {
            return None;
        };
        // GIBS's newest day is often only partly in (a few orbits of a daily map):
        // the day before it, once GIBS has said which that is.
        let template = match (&self.gibs_domains, &shared.gibs_day) {
            (None, _) | (Some(_), GibsDay::Unknown) => self.template.clone(),
            (Some(_), GibsDay::Known(day)) => {
                if self.under.is_none()
                    && let (Some(newest), Some(before)) =
                        (shifted_day(day, 1), shifted_day(day, -1))
                {
                    let of = |day: &str| {
                        RasterTiles::new(
                            &self.template.replacen(
                                "/default/default/",
                                &format!("/default/{day}/"),
                                1,
                            ),
                            self.min_zoom,
                            self.max_zoom,
                            self.tile_px,
                        )
                    };
                    let (mut next, mut earlier) = (of(&newest), of(&before));
                    next.palette_seen = self.palette_seen.clone();
                    earlier.palette_seen = self.palette_seen.clone();
                    next.under = Some(Box::new(earlier));
                    self.under = Some(Box::new(next));
                }
                self.template
                    .replacen("/default/default/", &format!("/default/{day}/"), 1)
            }
            (Some(_), GibsDay::Asking) => return None,
            (Some(url), GibsDay::NotAsked) => {
                shared.gibs_day = GibsDay::Asking;
                let (state, url, repaint) = (self.shared.clone(), url.clone(), repaint.clone());
                runtime.spawn(async move {
                    let day = gibs_day_before_newest(url).await;
                    if let Ok(mut shared) = state.lock() {
                        shared.gibs_day = day.map_or(GibsDay::Unknown, GibsDay::Known);
                    }
                    repaint();
                });
                return None;
            }
        };
        let gibs = template.starts_with(GIBS_WMTS);
        let dated = gibs && !self.neighbour && self.template.contains("{date}");
        if dated
            && let (Some(after), Some(before)) =
                (shifted_day(&self.date, 1), shifted_day(&self.date, -1))
        {
            let neighbour = |palette: &Arc<std::sync::atomic::AtomicBool>| {
                let mut day =
                    RasterTiles::new(&self.template, self.min_zoom, self.max_zoom, self.tile_px);
                day.neighbour = true;
                day.geographic = self.geographic;
                day.palette_seen = palette.clone();
                day
            };
            let next = self.under.get_or_insert_with(|| {
                let mut next = neighbour(&self.palette_seen);
                next.under = Some(Box::new(neighbour(&self.palette_seen)));
                Box::new(next)
            });
            next.set_date(after);
            if let Some(earlier) = next.under.as_mut() {
                earlier.set_date(before);
            }
        }
        let under = self
            .under
            .as_mut()
            .and_then(|under| under.update(runtime, view, repaint.clone()));
        // A daily GIBS layer past 85°: its twin in the geographic grid.
        if dated
            && self.caps.is_none()
            && let Some(geographic) = caps::geographic_template(&self.template)
        {
            let mut cap = RasterTiles::new(&geographic, caps::CAP_LEVEL, caps::CAP_LEVEL, 512);
            // Its own days either side fill its gaps, as the layer's do (MUR's
            // newest day comes two days late).
            cap.geographic = true;
            cap.palette_seen = self.palette_seen.clone();
            cap.set_date(self.date.clone());
            self.caps = Some(Box::new(cap));
        }
        let caps = self
            .caps
            .as_mut()
            .and_then(|caps| caps.update(runtime, view, repaint.clone()));
        let palette_seen = self.palette_seen.load(std::sync::atomic::Ordering::Relaxed);
        if palette_seen && !shared.not_palette.is_empty() {
            // Another day of the layer has sent a palette PNG since.
            let shown: Vec<TileKey> = shared.not_palette.drain().collect();
            for earlier in shown {
                shared.tiles.insert(earlier, retry_soon());
            }
            shared.revision += 1;
        }
        for key in &wanted {
            if shared.running >= MAX_INFLIGHT {
                break;
            }
            let due = match shared.tiles.get(key) {
                None => true,
                Some(Entry::Failed { at }) => now.duration_since(*at) >= RETRY,
                Some(_) => false,
            };
            if !due {
                continue;
            }
            shared.tiles.insert(*key, Entry::Loading);
            shared.running += 1;
            let url = super::tile_url(&template, key.z, key.x, key.y, &self.date);
            let (state, key, repaint) = (self.shared.clone(), *key, repaint.clone());
            let archive = self.archive.clone();
            let palette = self.palette_seen.clone();
            let day = shared.day;
            runtime.spawn(async move {
                let result = match archive {
                    Some(archive) => archive_tile(&archive, key)
                        .await
                        .map(|image| image.map(|image| (image, false))),
                    None => fetch_tile_not_palette(url).await.map(Some),
                };
                if let Ok(mut shared) = state.lock() {
                    shared.running = shared.running.saturating_sub(1);
                    if shared.day != day {
                        // Another day is showing by now.
                        return;
                    }
                    match result {
                        // The archive has no tile here: coarser ones stand in.
                        Ok(None) => {
                            shared
                                .tiles
                                .insert(key, Entry::Failed { at: Instant::now() });
                        }
                        Ok(Some((image, not_palette)))
                            if gibs
                                && not_palette
                                && (palette.load(std::sync::atomic::Ordering::Relaxed)
                                    || damaged(&image))
                                && shared.suspect.get(&key).copied().unwrap_or(0)
                                    < MAX_SUSPECT_TRIES =>
                        {
                            // Asked for again a few times, then shown as it is: a
                            // layer whose tiles always look this way was asked for
                            // every 2 s for good (audit 2026-12-01).
                            *shared.suspect.entry(key).or_default() += 1;
                            shared.tiles.insert(key, retry_soon());
                        }
                        Ok(Some((image, not_palette))) => {
                            if gibs && not_palette {
                                // Once given up on, it stays as it is.
                                if shared.suspect.get(&key).copied().unwrap_or(0)
                                    < MAX_SUSPECT_TRIES
                                {
                                    shared.not_palette.insert(key);
                                }
                            } else if gibs
                                && !palette.swap(true, std::sync::atomic::Ordering::Relaxed)
                            {
                                let shown: Vec<TileKey> = shared.not_palette.drain().collect();
                                for earlier in shown {
                                    shared.tiles.insert(earlier, retry_soon());
                                }
                            }
                            shared.tiles.insert(
                                key,
                                Entry::Loaded {
                                    image: Arc::new(image),
                                    used: Instant::now(),
                                },
                            );
                            shared.loaded_any = true;
                            shared.error = None;
                        }
                        Err(error) => {
                            shared
                                .tiles
                                .insert(key, Entry::Failed { at: Instant::now() });
                            shared.error = Some(error.to_string());
                        }
                    }
                    shared.revision += 1;
                    evict(&mut shared.tiles);
                }
                repaint();
            });
        }
        let revision = shared.revision;
        let under_ptr = under
            .as_ref()
            .map_or(0, |under| Arc::as_ptr(under) as usize);
        let caps_ptr = caps.as_ref().map_or(0, |caps| Arc::as_ptr(caps) as usize);
        if let Some((keys, built, snapshot)) = &self.snapshot
            && *keys == wanted
            && *built == (revision, under_ptr, caps_ptr)
        {
            return Some(snapshot.clone());
        }
        // The wanted tiles and every loaded ancestor of them, for the fallback; an
        // earlier day's tile where this day's has not arrived.
        let mut tiles = HashMap::new();
        for key in &wanted {
            if !matches!(shared.tiles.get(key), Some(Entry::Loaded { .. }))
                && let Some(image) = shared.previous.get(key)
            {
                tiles.insert(*key, image.clone());
            }
        }
        for key in &wanted {
            let mut at = Some(*key);
            while let Some(k) = at {
                if let Some(Entry::Loaded { image, used }) = shared.tiles.get_mut(&k) {
                    *used = now;
                    tiles.entry(k).or_insert_with(|| image.clone());
                }
                at = k.parent().filter(|parent| parent.z >= self.min_zoom);
            }
        }
        let snapshot = Arc::new(RasterSnapshot {
            tiles,
            zoom,
            min_zoom: self.min_zoom,
            under,
            // Only a photograph of the Earth: a map of something, drawn over the imagery,
            // leaves its gaps clear (smoke and dust hid the Earth under black, Julien,
            // 26 Dec 2026).
            opaque_gaps: dated && is_photograph(&self.template),
            geographic: self.geographic,
            caps,
        });
        self.snapshot = Some((wanted, (revision, under_ptr, caps_ptr), snapshot.clone()));
        Some(snapshot)
    }

    /// Why tiles fail, when they do and none has loaded.
    pub fn error(&self) -> Option<String> {
        let shared = self.shared.lock().ok()?;
        (!shared.loaded_any).then(|| shared.error.clone()).flatten()
    }

    pub fn loading(&self) -> bool {
        self.shared.lock().is_ok_and(|shared| {
            shared
                .tiles
                .values()
                .any(|entry| matches!(entry, Entry::Loading))
        })
    }
}

fn evict(tiles: &mut HashMap<TileKey, Entry>) {
    if tiles.len() <= MAX_TILES {
        return;
    }
    let mut loaded: Vec<(Instant, TileKey)> = tiles
        .iter()
        .filter_map(|(key, entry)| match entry {
            Entry::Loaded { used, .. } => Some((*used, *key)),
            Entry::Failed { at } => Some((*at, *key)),
            Entry::Loading => None,
        })
        .collect();
    loaded.sort();
    for (_, key) in loaded.into_iter().take(tiles.len() - MAX_TILES) {
        tiles.remove(&key);
    }
}

/// GIBS's list of a layer's days (DescribeDomains) for a template asking for its
/// newest day (`…/best/{layer}/default/default/{matrix set}/{z}/{y}/{x}.png`).
fn gibs_domains_url(template: &str) -> Option<String> {
    if !template.starts_with("https://gibs.earthdata.nasa.gov/wmts/") {
        return None;
    }
    let (before, after) = template.split_once("/default/default/")?;
    let (base, layer) = before.rsplit_once('/')?;
    let matrix_set = after.split('/').next()?;
    Some(format!(
        "{base}/1.0.0/{layer}/default/{matrix_set}/all/all.xml"
    ))
}

/// Whether a template asks for JPEGs: photographs, which cannot say where they have no data.
fn is_photograph(template: &str) -> bool {
    [".jpg", ".jpeg"].iter().any(|end| template.ends_with(end))
}

/// Whether a GIBS tile is garbage (`DAMAGED_PARTLY_TRANSPARENT_SHARE`).
fn damaged(image: &RgbaImage) -> bool {
    let partly = image
        .pixels()
        .filter(|pixel| !matches!(pixel.0[3], 0 | 255))
        .count();
    partly as f64 > DAMAGED_PARTLY_TRANSPARENT_SHARE * f64::from(image.width() * image.height())
}

/// The day `days` from `day` (`YYYY-MM-DD`).
fn shifted_day(day: &str, days: i32) -> Option<String> {
    let secs = globecraft_core::time::parse_iso(day)?;
    Some(globecraft_core::time::date_utc(
        secs + f64::from(days) * globecraft_core::time::DAY_SECS,
    ))
}

/// The day before the newest in GIBS's list of a layer's days, or the newest when it
/// stands alone.
fn day_before_newest(domains: &str) -> Option<String> {
    let start = domains.find("<Domain>")? + "<Domain>".len();
    let end = start + domains[start..].find("</Domain>")?;
    let last = domains[start..end].split(',').next_back()?.trim();
    let mut parts = last.split('/');
    let (first, newest) = match (parts.next(), parts.next()) {
        (Some(first), Some(newest)) => (first, newest),
        (Some(only), None) => (only, only),
        _ => return None,
    };
    let newest_secs = globecraft_core::time::parse_iso(newest.get(..10)?)?;
    let first_secs = globecraft_core::time::parse_iso(first.get(..10)?)?;
    let before = newest_secs - globecraft_core::time::DAY_SECS;
    Some(globecraft_core::time::date_utc(if before >= first_secs {
        before
    } else {
        newest_secs
    }))
}

async fn gibs_day_before_newest(url: String) -> Option<String> {
    let client = crate::http::client(crate::http::Policy::UserData).ok()?;
    let bytes = crate::http::body(client.get(&url), MAX_DOMAINS_BYTES)
        .await
        .ok()?;
    day_before_newest(&String::from_utf8_lossy(&bytes))
}

async fn archive_tile(
    archive: &super::archive::TileArchive,
    key: TileKey,
) -> Result<Option<RgbaImage>, crate::Error> {
    let Some(bytes) = archive.tile(key).await? else {
        return Ok(None);
    };
    crate::cpu::run(crate::cpu::Service::Tiles, move || decode(&bytes))
        .await
        .map(Some)
}

async fn fetch_tile(url: String) -> Result<RgbaImage, crate::Error> {
    fetch_tile_not_palette(url).await.map(|(image, _)| image)
}

/// A tile, and whether it came as anything but a palette PNG (colour type 3).
async fn fetch_tile_not_palette(url: String) -> Result<(RgbaImage, bool), crate::Error> {
    let client = crate::http::client(crate::http::Policy::UserData)?;
    let url = crate::keys::fill(&url)?;
    let bytes = crate::http::body(client.get(&url), MAX_TILE_BYTES)
        .await
        .map_err(crate::keys::redact_error)?;
    let not_palette = !png_is_palette(&bytes);
    let no_data_black = url.starts_with(GIBS_WMTS) && bytes.starts_with(&[0xff, 0xd8]);
    crate::cpu::run(crate::cpu::Service::Tiles, move || {
        let mut image = decode(&bytes)?;
        if no_data_black {
            transparent_black(&mut image);
        }
        Ok(image)
    })
    .await
    .map(|image| (image, not_palette))
}

/// GIBS's JPEG layers draw no data (between orbits, in polar night) black: a pixel
/// with every channel at most this is none. The darkest open ocean in MODIS true
/// colour reaches 21 in some channel (three tiles of 2026-11-12, 3.5–7.8 % of their
/// pixels gaps); JPEG's ringing at a gap's edge, 9–20, leaves a thin dark fringe.
const NO_DATA_MAX: u8 = 12;

/// No data made transparent, so the days either side show through.
fn transparent_black(image: &mut RgbaImage) {
    for pixel in image.pixels_mut() {
        if pixel.0[..3].iter().all(|&channel| channel <= NO_DATA_MAX) {
            pixel.0[3] = 0;
        }
    }
}

/// Whether bytes are a PNG of colour type 3 (palette), read from its header.
fn png_is_palette(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(25) == Some(&3)
}

/// A tile that looks damaged is asked for again this many times, then shown.
const MAX_SUSPECT_TRIES: u8 = 3;

/// A failed tile asked for again `DAMAGED_RETRY` from now.
fn retry_soon() -> Entry {
    let now = Instant::now();
    Entry::Failed {
        at: now.checked_sub(RETRY - DAMAGED_RETRY).unwrap_or(now),
    }
}

pub(crate) fn decode(bytes: &[u8]) -> Result<RgbaImage, crate::Error> {
    // A WMS answers an error as XML with status 200, ArcGIS as JSON.
    if bytes.starts_with(b"<") || bytes.starts_with(b"{") || bytes.starts_with(b"\xef\xbb\xbf<") {
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(400)]);
        return Err(crate::Error::msg(format!(
            "the server answered with text, not an image: {}",
            text.trim()
        )));
    }
    Ok(crate::bounded::image(bytes, crate::bounded::ImageLimit::TILE)?.into_rgba8())
}

/// Fetches one tile of a template (the form's "Test"): its size in pixels.
pub async fn test_tile(template: String, zoom: u8) -> Result<(u32, u32), crate::Error> {
    // The tile under 0°, 0° at `zoom`, or the world tile.
    let key = TileKey::at(zoom, 0.0, 0.0);
    let date = super::day_before(globecraft_core::math::now_unix());
    let image = fetch_tile(super::tile_url(&template, key.z, key.x, key.y, &date)).await?;
    Ok(image.dimensions())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_without_tiles_shows_the_days_under_it_and_its_caps() {
        let tile = |colour: [u8; 4]| {
            let mut tiles = HashMap::new();
            tiles.insert(
                TileKey { z: 0, x: 0, y: 0 },
                Arc::new(RgbaImage::from_pixel(4, 4, image::Rgba(colour))),
            );
            tiles
        };
        let mut caps = HashMap::new();
        caps.insert(
            TileKey {
                z: caps::CAP_LEVEL,
                x: 5,
                y: 0,
            },
            Arc::new(RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255]))),
        );
        let snapshot = |tiles, geographic| RasterSnapshot {
            tiles,
            zoom: 0,
            min_zoom: 0,
            under: None,
            opaque_gaps: false,
            geographic,
            caps: None,
        };
        let empty_day = RasterSnapshot {
            under: Some(Arc::new(snapshot(tile([9, 9, 9, 255]), false))),
            caps: Some(Arc::new(snapshot(caps, true))),
            ..snapshot(HashMap::new(), false)
        };
        assert!(!empty_day.is_empty());
        assert_eq!(empty_day.sample(10.0, 10.0), Some([9, 9, 9, 255]));
        // Past 85.05° from the geographic tile over 0° to 36° east.
        assert_eq!(empty_day.sample(88.0, 10.0), Some([1, 2, 3, 255]));
        assert!(snapshot(HashMap::new(), false).is_empty());
    }

    #[test]
    fn a_point_takes_the_finest_loaded_tile() {
        let mut coarse = RgbaImage::new(2, 2);
        coarse.fill(10);
        let mut fine = RgbaImage::new(2, 2);
        fine.fill(200);
        let mut tiles = HashMap::new();
        tiles.insert(TileKey { z: 0, x: 0, y: 0 }, Arc::new(coarse));
        // Zoom 1, top-left tile: north-west quarter.
        tiles.insert(TileKey { z: 1, x: 0, y: 0 }, Arc::new(fine));
        let snapshot = RasterSnapshot {
            tiles,
            zoom: 1,
            min_zoom: 0,
            under: None,
            opaque_gaps: false,
            geographic: false,
            caps: None,
        };
        assert_eq!(snapshot.sample(40.0, -90.0), Some([200; 4]));
        assert_eq!(snapshot.sample(-40.0, 90.0), Some([10; 4]));
        assert_eq!(snapshot.sample(89.0, 0.0), None);
    }

    #[test]
    fn a_gibs_layers_newest_day_is_read_from_its_list_of_days() {
        let template = "https://gibs.earthdata.nasa.gov/wmts/epsg3857/best/\
                        OMPS_Ozone_Total_Column/default/default/\
                        GoogleMapsCompatible_Level6/{z}/{y}/{x}.png";
        assert_eq!(
            gibs_domains_url(template).as_deref(),
            Some(
                "https://gibs.earthdata.nasa.gov/wmts/epsg3857/best/1.0.0/\
                 OMPS_Ozone_Total_Column/default/GoogleMapsCompatible_Level6/all/all.xml"
            )
        );
        assert_eq!(
            gibs_domains_url("https://gibs.earthdata.nasa.gov/wmts/x/{date}/{z}"),
            None
        );
        assert_eq!(
            gibs_domains_url("https://example.com/default/default/a/{z}"),
            None
        );
        // As GIBS answered on 2026-11-24: the newest day held a few orbits.
        let domains = "<Domains><DimensionDomain><ows:Identifier>time</ows:Identifier>\
                       <Domain>2012-01-26/2012-01-28/P1D,2022-08-10/2026-07-10/P1D,\
                       2026-07-17/2026-11-02/P1D</Domain></DimensionDomain></Domains>";
        assert_eq!(day_before_newest(domains).as_deref(), Some("2026-11-01"));
        let alone = "<Domain>2026-07-10/2026-07-10/P1D,2026-11-02</Domain>";
        assert_eq!(day_before_newest(alone).as_deref(), Some("2026-11-02"));
        assert_eq!(day_before_newest("no list"), None);
        assert_eq!(shifted_day("2026-03-01", -1).as_deref(), Some("2026-02-28"));
        assert_eq!(shifted_day("2026-12-31", 1).as_deref(), Some("2027-01-01"));
    }

    #[test]
    fn garbage_from_gibs_is_told_from_its_maps() {
        // A map: opaque colours and clear pixels.
        let map = RgbaImage::from_fn(16, 16, |x, _| {
            image::Rgba(if x < 8 {
                [0, 0, 0, 0]
            } else {
                [210, 237, 156, 255]
            })
        });
        assert!(!damaged(&map));
        // RGB bytes read as RGBA, as GIBS sent them: the alpha is any byte.
        let garbage = RgbaImage::from_fn(16, 16, |x, y| {
            let n = (x + y * 16) as u8;
            image::Rgba([63, 21, 39, n.wrapping_mul(37)])
        });
        assert!(damaged(&garbage));
        // Colour type at byte 25 of the header: 3 palette; 6 RGBA and 4 grey and
        // alpha, both of which GIBS sent as garbage.
        let mut header = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\0\0\0\x01\0\x08\x06".to_vec();
        assert!(!png_is_palette(&header));
        header[25] = 4;
        assert!(!png_is_palette(&header));
        header[25] = 3;
        assert!(png_is_palette(&header));
        assert!(!png_is_palette(b"\xff\xd8\xff jpeg"));
    }

    #[test]
    fn a_gap_in_a_day_shows_the_day_before() {
        let tile = |colour: [u8; 4]| {
            let mut tiles = HashMap::new();
            tiles.insert(
                TileKey { z: 0, x: 0, y: 0 },
                Arc::new(RgbaImage::from_pixel(4, 4, image::Rgba(colour))),
            );
            tiles
        };
        let before = Arc::new(RasterSnapshot {
            tiles: tile([10, 20, 30, 255]),
            zoom: 0,
            min_zoom: 0,
            under: None,
            opaque_gaps: false,
            geographic: false,
            caps: None,
        });
        let gap = RasterSnapshot {
            tiles: tile([0, 0, 0, 0]),
            zoom: 0,
            min_zoom: 0,
            under: Some(before.clone()),
            opaque_gaps: false,
            geographic: false,
            caps: None,
        };
        assert_eq!(gap.sample(10.0, 10.0), Some([10, 20, 30, 255]));
        let filled = RasterSnapshot {
            tiles: tile([200, 0, 0, 255]),
            zoom: 0,
            min_zoom: 0,
            under: Some(before),
            opaque_gaps: false,
            geographic: false,
            caps: None,
        };
        assert_eq!(filled.sample(10.0, 10.0), Some([200, 0, 0, 255]));
    }

    /// A picked day's gaps between orbits show the day after, then the day before;
    /// where neither has data (polar night) it stays black, as GIBS draws it.
    #[test]
    fn a_dated_days_gaps_show_the_days_either_side() {
        let snapshot = |colour: [u8; 4], under: Option<Arc<RasterSnapshot>>, opaque| {
            let mut tiles = HashMap::new();
            tiles.insert(
                TileKey { z: 0, x: 0, y: 0 },
                Arc::new(RgbaImage::from_pixel(4, 4, image::Rgba(colour))),
            );
            Arc::new(RasterSnapshot {
                tiles,
                zoom: 0,
                min_zoom: 0,
                under,
                opaque_gaps: opaque,
                geographic: false,
                caps: None,
            })
        };
        let gap = [0, 0, 0, 0];
        let before = snapshot([10, 20, 30, 255], None, false);
        let after = snapshot([40, 50, 60, 255], Some(before.clone()), false);
        assert_eq!(
            snapshot(gap, Some(after), true).sample(10.0, 10.0),
            Some([40, 50, 60, 255])
        );
        let after_gap = snapshot(gap, Some(before), false);
        assert_eq!(
            snapshot(gap, Some(after_gap), true).sample(10.0, 10.0),
            Some([10, 20, 30, 255])
        );
        let night = snapshot(gap, Some(snapshot(gap, None, false)), true);
        assert_eq!(night.sample(10.0, 10.0), Some([0, 0, 0, 255]));
        // GIBS's black is no data; the darkest ocean is not.
        let mut image = RgbaImage::from_pixel(2, 1, image::Rgba([3, 5, 2, 255]));
        image.put_pixel(1, 0, image::Rgba([9, 14, 30, 255]));
        transparent_black(&mut image);
        assert_eq!(image.get_pixel(0, 0).0[3], 0);
        assert_eq!(image.get_pixel(1, 0).0[3], 255);
    }

    /// Smoke and dust, sea ice: what they leave out shows the Earth.
    #[test]
    fn only_photographs_have_black_gaps() {
        let template = |code: &str| {
            let preset = crate::user_data::presets::find(code).expect(code);
            match preset.source() {
                crate::user_data::UserSource::Tiles { template, .. } => template,
                _ => panic!("{code} is tiles"),
            }
        };
        assert!(is_photograph(&template("gibs_true_colour")));
        for code in ["aerosols", "sea_ice", "ozone", "gibs_imerg"] {
            assert!(!is_photograph(&template(code)), "{code}");
        }
    }

    #[test]
    fn another_day_keeps_the_earlier_tiles_until_its_own_arrive() {
        let mut layer = RasterTiles::new("https://gibs.example/{date}/{z}/{y}/{x}.jpg", 0, 9, 256);
        layer.set_date("2026-11-01".into());
        let key = TileKey { z: 1, x: 0, y: 0 };
        {
            let mut shared = layer.shared.lock().unwrap();
            shared.tiles.insert(
                key,
                Entry::Loaded {
                    image: Arc::new(RgbaImage::new(1, 1)),
                    used: Instant::now(),
                },
            );
            shared
                .tiles
                .insert(TileKey { z: 1, x: 1, y: 0 }, Entry::Loading);
        }
        let day = layer.shared.lock().unwrap().day;
        layer.set_date("2026-11-02".into());
        let shared = layer.shared.lock().unwrap();
        // Nothing of the earlier day counts as this day's, its downloads are dropped,
        // and its loaded tile stands in.
        assert!(shared.tiles.is_empty());
        assert_eq!(shared.day, day + 1);
        assert!(shared.previous.contains_key(&key));
    }

    #[test]
    fn zoom_levels_out_of_range_are_brought_into_it() {
        // From a hand-edited settings file or an imported source list.
        let layer = RasterTiles::new("https://t.example/{z}/{x}/{y}.png", 40, 3, 256);
        assert_eq!((layer.min_zoom, layer.max_zoom), (22, 22));
        let layer = RasterTiles::new("https://t.example/{z}/{x}/{y}.png", 5, 200, 256);
        assert_eq!((layer.min_zoom, layer.max_zoom), (5, 22));
        let layer = RasterTiles::new("https://t.example/{z}/{x}/{y}.png", 9, 2, 256);
        assert_eq!((layer.min_zoom, layer.max_zoom), (9, 9));
    }

    #[test]
    fn service_errors_in_place_of_an_image_are_reported() {
        let error = decode(b"<?xml version=\"1.0\"?><ServiceExceptionReport/>").unwrap_err();
        assert!(error.to_string().contains("ServiceException"), "{error}");
    }
}
