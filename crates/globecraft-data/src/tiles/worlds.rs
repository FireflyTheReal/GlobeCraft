//! The tiles of the Moon, Mars and the other worlds (`globecraft_core::body`). Their
//! public maps come in plain latitude and longitude (WMTS "EQ" tiles of NASA's Solar
//! System Treks, Esri's planetary services); the globe is drawn from Web Mercator tiles
//! and, round the poles, stereographic ones. So every tile the renderer asks for is made
//! here from the map tiles under it, once, and kept on disk as any other.
//!
//! Heights are handed over divided by the world's scale: the renderer draws every world
//! at the Earth's size (`globecraft_core::body`).
use super::{Elevation, Provider, Tile, TileKey, unkey};
use crate::pmtiles::Archive;
use globecraft_core::body::Body;
use globecraft_core::polar::Pole;
use std::collections::HashSet;
use std::sync::{Arc, LazyLock};
use tokio::sync::OnceCell;

mod maps;
use maps::{Colours, EqMap, From, Laid, WORLDS, World};

fn find(body: Body) -> Option<&'static World> {
    WORLDS.iter().find(|world| world.body == body)
}

/// Whether a world has a map to draw a globe from.
pub fn has_map(body: Body) -> bool {
    find(body).is_some()
}

/// Whether a world has heights.
pub fn has_heights(body: Body) -> bool {
    find(body).is_some_and(|world| world.heights.is_some())
}

/// The finest level of a world's elevation tiles; `None` for the Earth and for worlds
/// without heights.
pub fn finest_heights(body: Body) -> Option<u8> {
    find(body)?.heights.as_ref().map(|map| map.max_level + 1)
}

/// The finest level of a world's imagery tiles made of maps that may be kept; `None` for
/// the Earth and for worlds without a map.
pub fn finest_kept(body: Body) -> Option<u8> {
    Some(find(body)?.finest(true).finest_zoom())
}

/// How fine a world's finest imagery is: its pixels' size at the equator, km.
pub fn pixel_km(body: Body) -> Option<f64> {
    let map = find(body)?.finest(false);
    let across = ((2 * map.side) << map.max_level) as f64;
    Some(std::f64::consts::TAU * body.radius_km() / across)
}

/// Whose maps a world's are.
pub fn credit(body: Body) -> Option<&'static str> {
    find(body).map(|world| world.credit)
}

/// Where a world's heights are kept: Mars' anew since they are our own archive's.
pub(super) fn heights_folder(body: Body) -> &'static str {
    match body {
        Body::Mars => "mars-2",
        other => other.code(),
    }
}

/// The release index of the elevation tiles of the world shown (0: the Earth's).
pub fn elevation_release() -> u16 {
    globecraft_core::body::shown().index()
}

/// The world a tile is of, if not the Earth.
pub(super) fn of_key(key: TileKey) -> Option<Body> {
    let (provider, .., release) = unkey(key);
    let world = provider == Provider::Worlds
        || release > 0
            && matches!(
                provider,
                Provider::TerrainDem | Provider::PolarNorth | Provider::PolarSouth
            );
    world.then(|| Body::from_index(release)).flatten()
}

/// Map tiles that failed: not asked for again for a while.
static FAILED: LazyLock<moka::sync::Cache<String, ()>> = LazyLock::new(|| {
    (moka::sync::Cache::builder().max_capacity(4_000))
        .time_to_live(std::time::Duration::from_secs(120))
        .build()
});

/// Whether a tile of a map that mixes them up was of another place, by its address.
static JUDGED: LazyLock<moka::sync::Cache<String, bool>> =
    LazyLock::new(|| moka::sync::Cache::new(20_000));

/// What a map has for a tile.
enum Answer {
    Tile(Arc<Source>),
    Nothing,
    /// The server mixed it up with another's: as good as nothing, but there is a coarser.
    AnotherPlace,
}

/// Whether the server said no, so that asking at once again is of no use.
fn answered(error: &crate::Error) -> bool {
    matches!(error, crate::Error::Http(error) if error.status().is_some())
}

/// A decoded tile of a map: colours or heights.
enum Source {
    Colours(image::RgbImage),
    Heights(Vec<f32>),
}

/// Map tiles decoded lately: a tile made shares most of its own with its neighbours.
/// Each is asked for once, whoever needs it first.
type Kept = moka::sync::Cache<String, Arc<OnceCell<Option<Arc<Source>>>>>;
static KEPT: LazyLock<Kept> = LazyLock::new(|| moka::sync::Cache::new(MOST_KEPT));
/// Of 200 kB (colours) or 1 MB (heights) each.
const MOST_KEPT: u64 = 160;
const MAX_MAP_TILE_BYTES: u64 = 4_000_000;
/// A map tile is asked for this often, waiting a little longer each time.
const MOST_TRIES: u32 = 3;
const TRIED_AGAIN_AFTER: std::time::Duration = std::time::Duration::from_millis(250);
/// A polar tile would need every column of the maps' first row at their finest level:
/// the maps' level is lowered until it needs no more tiles than this.
const MOST_MAP_TILES: usize = 60;
/// Polar tiles are drawn only this near the poles, degrees from the equator; outside
/// they are left black.
const POLAR_FROM_DEG: f64 = 82.0;

impl EqMap {
    /// How wide a pixel of its finest level is, degrees.
    fn pixel_deg(&self) -> f64 {
        360.0 / ((2 * self.side) << self.max_level) as f64
    }

    /// The level of the imagery's tiles, 256 pixels a side, that is as fine as this map.
    fn finest_zoom(&self) -> u8 {
        self.max_level + if self.side == 512 { 2 } else { 1 }
    }

    async fn tile(&self, at: (u8, u32, u32)) -> Result<Answer, crate::Error> {
        let Some(tile) = self.asked(at).await? else {
            return Ok(Answer::Nothing);
        };
        if self.mixed_up && self.is_of_another_place(&tile, at).await {
            return Ok(Answer::AnotherPlace);
        }
        Ok(Answer::Tile(tile))
    }

    /// Whether a tile is outvoted: it looks like none of the coarser ones over it, and two
    /// of those are alike. One against one tells nothing: either may be the wrong one.
    async fn is_of_another_place(&self, tile: &Arc<Source>, (z, x, y): (u8, u32, u32)) -> bool {
        /// So many levels above are asked, the nearest first.
        const MOST_ABOVE: u8 = 4;
        let name = self.name((z, x, y));
        if let Some(judged) = JUDGED.get(&name) {
            return judged;
        }
        let same = async |fine: &Arc<Source>, coarse: &Arc<Source>, up: u8, at: (u32, u32)| {
            let (fine, coarse) = (Arc::clone(fine), Arc::clone(coarse));
            let compare = move || Ok(alike(&fine, &coarse, up, at));
            crate::cpu::run(crate::cpu::Service::Tiles, compare)
                .await
                .unwrap_or(None)
        };
        let mut against: Vec<(u8, Arc<Source>)> = Vec::new();
        for up in 1..=z.min(MOST_ABOVE) {
            let Ok(Some(coarse)) = self.asked((z - up, x >> up, y >> up)).await else {
                continue;
            };
            match same(tile, &coarse, up, (x, y)).await {
                Some(true) => {
                    JUDGED.insert(name, false);
                    return false;
                }
                Some(false) => {}
                None => continue,
            }
            for (below, finer) in &against {
                let at = (x >> below, y >> below);
                if same(finer, &coarse, up - below, at).await == Some(true) {
                    JUDGED.insert(name, true);
                    return true;
                }
            }
            against.push((up, coarse));
        }
        false
    }

    fn name(&self, (z, x, y): (u8, u32, u32)) -> String {
        match self.from {
            From::Address(template) => template
                .replace("{z}", &z.to_string())
                .replace("{x}", &x.to_string())
                .replace("{y}", &y.to_string()),
            From::Archive(address) => format!("{address}#{z}/{x}/{y}"),
            From::Picture(bytes) => format!("{:p}#{z}/{x}/{y}", bytes.as_ptr()),
        }
    }

    /// A tile as the server has it.
    async fn asked(&self, (z, x, y): (u8, u32, u32)) -> Result<Option<Arc<Source>>, crate::Error> {
        let name = self.name((z, x, y));
        let cell = KEPT.get_with(name.clone(), Arc::default);
        let side = self.side;
        let read = cell.get_or_try_init(|| async move {
            let bytes = match self.from {
                From::Picture(bytes) => {
                    let cut = move || cut(bytes, side as u32, (z, x, y));
                    let cut = crate::cpu::run(crate::cpu::Service::Tiles, cut).await?;
                    return Ok(Some(Arc::new(Source::Colours(cut))));
                }
                From::Address(_) => {
                    let client = crate::http::client(crate::http::Policy::Tile)?;
                    if FAILED.contains_key(&name) {
                        return Err(crate::Error::msg("a map tile that failed lately"));
                    }
                    let mut tries = 1;
                    loop {
                        let asked = crate::http::body(client.get(&name), MAX_MAP_TILE_BYTES);
                        match or_none(asked.await) {
                            Ok(answer) => break answer,
                            Err(error) if tries == MOST_TRIES || answered(&error) => {
                                FAILED.insert(name, ());
                                return Err(error);
                            }
                            // A line that broke: many tiles would wait for this one.
                            Err(_) => tokio::time::sleep(TRIED_AGAIN_AFTER * tries).await,
                        }
                        tries += 1;
                    }
                }
                From::Archive(address) => match archive(address).await? {
                    Some(archive) => archive.tile(z + 1, x, y).await?,
                    None => None,
                },
            };
            let Some(bytes) = bytes else {
                return Ok(None);
            };
            crate::cpu::run(crate::cpu::Service::Tiles, move || decode(&bytes, side))
                .await
                .map(|source| Some(Arc::new(source)))
        });
        read.await.cloned()
    }
}

/// Whether a tile shows what the part of a coarser one over it does, `up` levels above.
/// `None`: too little can be seen to tell.
fn alike(fine: &Source, coarse: &Source, up: u8, (x, y): (u32, u32)) -> Option<bool> {
    /// They are compared in so many squares a side.
    const SQUARES: u32 = 32;
    /// Squares that both have something in.
    const LEAST_SEEN: usize = 300;
    /// Under this spread of brightness a tile is plain.
    const LEAST_SPREAD: f64 = 2.0;
    /// Two of one place are above 0.6 (103 of 111 pairs), of two places below 0.25.
    const LEAST_ALIKE: f64 = 0.4;
    let (Source::Colours(fine), Source::Colours(coarse)) = (fine, coarse) else {
        return None;
    };
    let mean = |image: &image::RgbImage, left: u32, top: u32, size: u32| {
        let mut sum = 0.0;
        for row in top..top + size {
            for column in left..left + size {
                let light = f32::from(image.get_pixel(column, row).0[1]);
                if light <= GAP {
                    return None;
                }
                sum += f64::from(light);
            }
        }
        Some(sum / f64::from(size * size))
    };
    let part = coarse.width() >> up;
    let mask = (1 << up) - 1;
    let (left, top) = ((x & mask) * part, (y & mask) * part);
    let (own, theirs) = (fine.width() / SQUARES, part / SQUARES);
    if own == 0 || theirs == 0 {
        return None;
    }
    let pairs: Vec<(f64, f64)> = (0..SQUARES * SQUARES)
        .filter_map(|square| {
            let (i, j) = (square % SQUARES, square / SQUARES);
            let over = mean(coarse, left + i * theirs, top + j * theirs, theirs)?;
            Some((mean(fine, i * own, j * own, own)?, over))
        })
        .collect();
    if pairs.len() < LEAST_SEEN {
        return None;
    }
    let count = pairs.len() as f64;
    let sum = |of: fn(&(f64, f64)) -> f64| pairs.iter().map(of).sum::<f64>() / count;
    let (a, b) = (sum(|pair| pair.0), sum(|pair| pair.1));
    let spread_a = (sum(|pair| pair.0 * pair.0) - a * a).max(0.0).sqrt();
    let spread_b = (sum(|pair| pair.1 * pair.1) - b * b).max(0.0).sqrt();
    if spread_a < LEAST_SPREAD || spread_b < LEAST_SPREAD {
        return None;
    }
    let together = sum(|pair| pair.0 * pair.1) - a * b;
    Some(together / (spread_a * spread_b) > LEAST_ALIKE)
}

/// A tile of a picture of a whole world.
fn cut(
    bytes: &[u8],
    side: u32,
    (z, x, y): (u8, u32, u32),
) -> Result<image::RgbImage, crate::Error> {
    let whole = crate::bounded::image(bytes, crate::bounded::ImageLimit::TILE)?.into_rgb8();
    let (width, height) = (f64::from(whole.width()), f64::from(whole.height()));
    let (columns, rows) = (f64::from(2_u32 << z), f64::from(1_u32 << z));
    let mut tile = image::RgbImage::new(side, side);
    // Each pixel the mean of those it covers.
    let covered = |index: u32, tile: u32, tiles: f64, size: f64| {
        let at = |index: u32| (f64::from(tile) + f64::from(index) / f64::from(side)) / tiles;
        let from = (at(index) * size) as u32;
        let to = ((at(index + 1) * size).ceil() as u32).min(size as u32);
        from.min(size as u32 - 1)..to.max(from + 1)
    };
    for (i, j, pixel) in tile.enumerate_pixels_mut() {
        let (across, down) = (covered(i, x, columns, width), covered(j, y, rows, height));
        let mut sum = [0_u32; 3];
        let mut count = 0;
        for row in down {
            for column in across.clone() {
                let from = whole.get_pixel(column, row).0;
                for (sum, channel) in sum.iter_mut().zip(from) {
                    *sum += u32::from(channel);
                }
                count += 1;
            }
        }
        *pixel = image::Rgb(sum.map(|sum| (sum / count) as u8));
    }
    Ok(tile)
}

/// An answer, or `None` where the server has nothing.
fn or_none<T>(answer: Result<T, crate::Error>) -> Result<Option<T>, crate::Error> {
    match answer {
        Err(crate::Error::Http(error))
            if error.status() == Some(reqwest::StatusCode::NOT_FOUND) =>
        {
            Ok(None)
        }
        answer => answer.map(Some),
    }
}

/// Names a folder the archives are read from instead, before they are published.
const ARCHIVES_VAR: &str = "GLOBECRAFT_WORLD_MAPS";

/// An archive, opened once; `None` where it is not published.
async fn archive(address: &'static str) -> Result<Option<Arc<Archive>>, crate::Error> {
    type Opened = std::collections::HashMap<&'static str, Arc<OnceCell<Option<Arc<Archive>>>>>;
    static OPENED: LazyLock<std::sync::Mutex<Opened>> = LazyLock::new(Default::default);
    let cell = {
        let mut opened = OPENED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::clone(opened.entry(address).or_default())
    };
    let open = || async {
        let own = std::env::var_os(ARCHIVES_VAR).and_then(|folder| {
            let file = std::path::Path::new(&folder).join(address.rsplit('/').next()?);
            file.is_file().then(|| file.to_string_lossy().into_owned())
        });
        let address = own.as_deref().unwrap_or(address);
        let opened = Archive::open(address, crate::http::Policy::UserData).await;
        or_none(opened).map(|archive| archive.map(Arc::new))
    };
    cell.get_or_try_init(open).await.cloned()
}

fn decode(bytes: &[u8], side: usize) -> Result<Source, crate::Error> {
    if bytes.starts_with(HEIGHTS_MAGIC) {
        return unpack(bytes)
            .map(Source::Heights)
            .ok_or_else(|| crate::Error::msg("heights cut short"));
    }
    let image = crate::bounded::image(bytes, crate::bounded::ImageLimit::TILE)?.into_rgb8();
    if (image.width() as usize, image.height() as usize) != (side, side) {
        return Err(crate::Error::msg("a map tile of an odd size"));
    }
    Ok(Source::Colours(image))
}

/// Where a tile's pixels are on the ground: latitude and longitude, row by row.
struct Places {
    side: usize,
    at: Vec<Option<(f64, f64)>>,
    /// Degrees of latitude a pixel takes.
    pixel_deg: f64,
}

impl Places {
    /// A Web Mercator tile's.
    fn mercator((z, x, y): (u8, u32, u32), side: usize) -> Self {
        let n = f64::from(1_u32 << z) * side as f64;
        let place = |index: usize| {
            let (column, row) = (index % side, index / side);
            let across = (f64::from(x) * side as f64 + column as f64 + 0.5) / n;
            let down = (f64::from(y) * side as f64 + row as f64 + 0.5) / n;
            let lat = (std::f64::consts::PI * (1.0 - 2.0 * down)).sinh().atan();
            Some((lat.to_degrees(), across * 360.0 - 180.0))
        };
        Self {
            side,
            at: (0..side * side).map(place).collect(),
            pixel_deg: 360.0 / n,
        }
    }

    /// A polar tile's, in the grid of NASA's GIBS (`globecraft_render::polar`).
    fn polar(pole: Pole, (z, x, y): (u8, u32, u32), side: usize) -> Self {
        const HALF_EXTENT_M: f64 = 4_194_304.0;
        const METRES_PER_DEG: f64 = 111_319.5;
        let pixel_m = HALF_EXTENT_M / (f64::from(1_u32 << z) * side as f64);
        let place = |index: usize| {
            let (column, row) = (index % side, index / side);
            let east = (f64::from(x) * side as f64 + column as f64 + 0.5) * pixel_m - HALF_EXTENT_M;
            let north = HALF_EXTENT_M - (f64::from(y) * side as f64 + row as f64 + 0.5) * pixel_m;
            let (lat, lon) = pole.unproject(east, north);
            (lat.abs() >= POLAR_FROM_DEG).then_some((lat, lon))
        };
        Self {
            side,
            at: (0..side * side).map(place).collect(),
            pixel_deg: pixel_m / METRES_PER_DEG,
        }
    }
}

/// A map read at places: the level fitting them, its tiles there.
struct Read {
    level: u8,
    side: usize,
    /// The map's values stand on its grid's crossings.
    crossings: bool,
    tiles: std::collections::HashMap<(u32, u32), Arc<Source>>,
    /// Every tile there is was had; else the picture is made anew another time.
    whole: bool,
    /// Some were of another place: a coarser level stands in.
    mixed_up: bool,
}

impl Read {
    /// Asks a map for the tiles under `places`. `None`: it has none there.
    async fn of(map: &EqMap, places: &Places) -> Result<Option<Self>, crate::Error> {
        Self::to_level(map, places, map.max_level).await
    }

    /// The same, and where tiles could not be had, coarser ones: Esri's server fails on
    /// some for hours. Without heights the ground would stand at the zero level,
    /// kilometres off, without its picture as a patch of another map.
    async fn all(map: &EqMap, places: &Places) -> Result<Vec<Self>, crate::Error> {
        let mut reads = Vec::new();
        let mut failed = None;
        for level in (0..=map.fitting(places)).rev() {
            match Self::to_level(map, places, level).await {
                Ok(Some(read)) => {
                    let enough = read.whole && !read.mixed_up;
                    reads.push(read);
                    if enough {
                        break;
                    }
                }
                Ok(None) => break,
                Err(error) => failed = Some(error),
            }
        }
        match failed {
            Some(error) if reads.is_empty() => Err(error),
            _ => Ok(reads),
        }
    }

    /// The same from a level no finer than `finest`.
    async fn to_level(
        map: &EqMap,
        places: &Places,
        finest: u8,
    ) -> Result<Option<Self>, crate::Error> {
        let mut level = map.fitting(places).min(finest);
        let wanted = loop {
            let wanted = map.tiles_under(places, level);
            if wanted.len() <= MOST_MAP_TILES {
                break wanted;
            }
            if level == 0 {
                return Ok(None);
            }
            level -= 1;
        };
        if wanted.is_empty() {
            return Ok(None);
        }
        let asked = wanted.iter().map(|(x, y)| map.tile((level, *x, *y)));
        let answers = futures_util::future::join_all(asked).await;
        // One tile a server cannot give does not take the others with it (Esri's CTX map
        // of Mars has some it always fails on, and the ground round them stayed blurred).
        let mut failed = None;
        let mut mixed_up = false;
        let mut tiles = std::collections::HashMap::new();
        for (at, answer) in wanted.into_iter().zip(answers) {
            match answer {
                Ok(Answer::Tile(tile)) => {
                    tiles.insert(at, tile);
                }
                Ok(Answer::Nothing) => {}
                Ok(Answer::AnotherPlace) => mixed_up = true,
                Err(error) => failed = Some(error),
            }
        }
        if tiles.is_empty() && !mixed_up {
            return failed.map_or(Ok(None), Err);
        }
        Ok(Some(Self {
            level,
            side: map.side,
            crossings: map.crossings,
            tiles,
            whole: failed.is_none(),
            mixed_up,
        }))
    }

    /// The four pixels round a place and how near it is to each.
    fn around(&self, (lat, lon): (f64, f64)) -> [((i64, i64), f32); 4] {
        let per_degree = (self.side << self.level) as f64 / 180.0;
        let middle = if self.crossings { 0.0 } else { 0.5 };
        let x = (lon + 180.0) * per_degree - middle;
        let y = (90.0 - lat) * per_degree - middle;
        let (left, top) = (x.floor(), y.floor());
        let (right, below) = ((x - left) as f32, (y - top) as f32);
        let (left, top) = (left as i64, top as i64);
        [
            ((left, top), (1.0 - right) * (1.0 - below)),
            ((left + 1, top), right * (1.0 - below)),
            ((left, top + 1), (1.0 - right) * below),
            ((left + 1, top + 1), right * below),
        ]
    }

    /// The tile holding a pixel of the map and the pixel's place in it; it goes round
    /// the world and stops at the poles.
    fn pixel(&self, (x, y): (i64, i64)) -> Option<(&Source, usize)> {
        let side = self.side as i64;
        let x = x.rem_euclid((2 * side) << self.level);
        let y = y.clamp(0, (side << self.level) - 1);
        let tile = self.tiles.get(&((x / side) as u32, (y / side) as u32))?;
        Some((tile, (y % side * side + x % side) as usize))
    }

    /// The colour at a place, 0 to 255; black, which is a gap, only where all round it is.
    fn colour(&self, place: (f64, f64)) -> Option<[f32; 3]> {
        let mut sum = [0.0; 3];
        let mut whole = 0.0;
        let mut any = false;
        for (at, share) in self.around(place) {
            if share > 1e-4
                && let Some((Source::Colours(image), index)) = self.pixel(at)
            {
                let pixel = &image.as_raw()[index * 3..][..3];
                any = true;
                if pixel.iter().all(|channel| f32::from(*channel) <= GAP) {
                    continue;
                }
                for (sum, channel) in sum.iter_mut().zip(pixel) {
                    *sum += f32::from(*channel) * share;
                }
                whole += share;
            }
        }
        any.then(|| sum.map(|channel| channel / whole.max(1e-6)))
    }

    fn height(&self, place: (f64, f64)) -> Option<f32> {
        let (mut sum, mut whole) = (0.0, 0.0);
        for (at, share) in self.around(place) {
            if share > 1e-4
                && let Some((Source::Heights(heights), index)) = self.pixel(at)
            {
                sum += heights[index] * share;
                whole += share;
            }
        }
        (whole > 0.0).then(|| sum / whole)
    }
}

impl EqMap {
    /// The level as fine as `places`.
    fn fitting(&self, places: &Places) -> u8 {
        let across = 360.0 / places.pixel_deg;
        // A hair coarser is as sharp: tiles of the two schemes line up exactly there.
        let fits = (across / (2 * self.side) as f64).log2() - 0.01;
        (fits.ceil().max(0.0) as u8).min(self.max_level)
    }

    /// The columns and rows of the tiles that hold what is round `places`.
    fn tiles_under(&self, places: &Places, level: u8) -> HashSet<(u32, u32)> {
        let read = Read {
            level,
            side: self.side,
            crossings: self.crossings,
            tiles: Default::default(),
            whole: true,
            mixed_up: false,
        };
        let side = self.side as i64;
        let (columns, rows) = (2_i64 << level, 1_i64 << level);
        let inside = |(lat, _): &&(f64, f64)| lat.abs() <= self.within_deg;
        let mut wanted = HashSet::new();
        for place in places.at.iter().flatten().filter(inside) {
            for ((x, y), share) in read.around(*place) {
                if share > 1e-4 {
                    let column = x.div_euclid(side).rem_euclid(columns);
                    let row = y.div_euclid(side).clamp(0, rows - 1);
                    wanted.insert((column as u32, row as u32));
                }
            }
        }
        wanted
    }
}

/// How bright a colour is, 0 to 255.
fn brightness([red, green, blue]: [f32; 3]) -> f32 {
    0.30 * red + 0.59 * green + 0.11 * blue
}

/// `colour` as bright as `grey` is.
fn lit_as(colour: [f32; 3], grey: f32) -> [f32; 3] {
    let times = grey / brightness(colour).max(1.0);
    colour.map(|channel| channel * times)
}

/// A tile made: its picture or heights, and as it is kept on disk (empty: not kept).
pub(super) struct Made {
    pub tile: Tile,
    pub bytes: Vec<u8>,
}

/// Why there is no tile.
pub(super) enum Missing {
    /// The world has no map so fine, or none of this: a coarser tile stands in.
    Never,
    Now(crate::Error),
}

impl std::convert::From<crate::Error> for Missing {
    fn from(error: crate::Error) -> Self {
        Self::Now(error)
    }
}

/// Makes a world's tile from its maps; one `to_keep` in an offline region only from those
/// whose owners allow it.
pub(super) async fn make(key: TileKey, to_keep: bool) -> Result<Made, Missing> {
    let (provider, z, x, y, _) = unkey(key);
    let world = of_key(key).and_then(find).ok_or(Missing::Never)?;
    if provider == Provider::TerrainDem {
        return make_heights(world, (z, x, y)).await;
    }
    let side = usize::from(provider.source().tile_px);
    let places = match provider {
        Provider::PolarNorth => Places::polar(Pole::North, (z, x, y), side),
        Provider::PolarSouth => Places::polar(Pole::South, (z, x, y), side),
        _ => Places::mercator((z, x, y), side),
    };
    // Level by level the maps end: past them the last one is enlarged by the renderer.
    if provider == Provider::Worlds && z > world.finest(to_keep).finest_zoom() {
        return Err(Missing::Never);
    }
    let own = match &world.own {
        Some(own) => Read::of(own, &places).await?,
        None => None,
    };
    let mut found = None;
    let mut failed = None;
    for (index, map) in world.imagery.iter().enumerate() {
        match Read::of(map, &places).await {
            Ok(Some(read)) => {
                found = Some((index, map, read));
                break;
            }
            Ok(None) => {}
            Err(error) => failed = Some(error),
        }
    }
    let mut standing_in = !world.imagery.is_empty();
    let mut details = Vec::new();
    let (over, base) = match (found, &world.own) {
        (Some((index, map, base)), _) => {
            standing_in = index > 0;
            (map, Some(base))
        }
        // The picture that comes with the app, as far as it is any good.
        (None, Some(coarse))
            if world.imagery.is_empty()
                || provider != Provider::Worlds
                || z <= coarse.finest_zoom() =>
        {
            (coarse, None)
        }
        (None, _) => return Err(failed.map_or(Missing::Never, Missing::Now)),
    };
    if places.pixel_deg < over.pixel_deg() * 0.99 {
        let (all, had) = Fine::all(world, over, &places, to_keep).await?;
        details = all;
        standing_in |= !had;
        // Finer than any of the maps there, the coarser tile stands in.
        if details.is_empty() && provider == Provider::Worlds {
            return Err(Missing::Never);
        }
    }
    standing_in |= base.as_ref().is_some_and(|base| !base.whole);
    // Finer, the colours of a map put together from pictures in three lights part at every
    // slope: they are taken from a coarse level, and drawn towards the world's own tone.
    let hue = match world.colours {
        Colours::Coarse(_) if standing_in => Read::to_level(over, &places, HUE_LEVEL).await?,
        _ => None,
    };
    let afar = match own {
        Some(_) => Read::to_level(over, &places, HUE_LEVEL)
            .await
            .ok()
            .flatten(),
        None => None,
    };
    let picture = Picture {
        afar,
        base,
        own,
        details,
        hue,
        colours: &world.colours,
    };
    let made = crate::cpu::run(crate::cpu::Service::Tiles, move || picture.paint(&places));
    let mut made = made.await?;
    if standing_in {
        // Asked for again another time.
        made.bytes.clear();
    }
    Ok(made)
}

/// The level the colours of such a map are taken from.
const HUE_LEVEL: u8 = 2;
/// How far they go from the world's own tone.
const HUE_SHARE: f32 = 0.35;
/// The same where only the light of a finer map is laid over.
const EVEN_HUE_SHARE: f32 = 0.65;
/// As dark as this a map has a gap.
const GAP: f32 = 2.0;

/// A finer map laid over a coarser one.
struct Fine {
    /// The finest first; the others stand in where it has holes.
    reads: Vec<Read>,
    /// The same map as coarse as the one it is laid over: what is finer than that is taken
    /// from it, how bright the ground is on the whole from the other.
    coarse: Option<Read>,
    /// The map it is laid over as coarse as that, if it is not as it is there.
    under: Option<Arc<Read>>,
    /// How many times as strong its own lights and shadows are drawn.
    strength: f32,
}

impl Fine {
    /// The finer maps of a world, as many as it takes to have no gaps.
    /// And whether every tile of them was had.
    async fn all(
        world: &World,
        over: &EqMap,
        places: &Places,
        to_keep: bool,
    ) -> Result<(Vec<Self>, bool), crate::Error> {
        let mut all: Vec<Self> = Vec::new();
        let mut had = true;
        let strength = match world.laid {
            Laid::Even => 1.0,
            Laid::EvenFrom(_, strength) => strength,
        };
        let (level, under) = match world.laid {
            Laid::Even => (over.max_level, None),
            Laid::EvenFrom(level, _) => {
                let under = Read::to_level(over, places, level).await?;
                (level, under.map(Arc::new))
            }
        };
        for map in world.details.iter().filter(|map| map.copies || !to_keep) {
            let reads = match Read::all(map, places).await {
                Ok(reads) if reads.is_empty() => continue,
                Ok(reads) => reads,
                Err(_) => {
                    had = false;
                    continue;
                }
            };
            had &= reads.iter().all(|read| read.whole);
            let finer = map.side.ilog2() as i32 - over.side.ilog2() as i32;
            let level = (i32::from(level) - finer).clamp(0, i32::from(map.max_level));
            let coarse = Read::to_level(map, places, level as u8).await?;
            all.push(Self {
                reads,
                coarse,
                under: under.clone(),
                strength,
            });
            // Every so many pixels are looked at: gaps are wider.
            let mut looked = places.at.iter().flatten().step_by(37);
            if looked.all(|place| all.iter().any(|fine| fine.light(*place).is_some())) {
                break;
            }
        }
        Ok((all, had))
    }

    fn light(&self, place: (f64, f64)) -> Option<f32> {
        let mut lights = (self.reads.iter()).filter_map(|read| read.colour(place).map(brightness));
        lights.find(|light| *light > GAP)
    }

    /// How bright a place is, where the coarser map has it at `light`.
    fn over(&self, place: (f64, f64), light: f32) -> Option<f32> {
        const DARK: f32 = 5.0;
        let own = self.light(place)?;
        let Some(coarse) = &self.coarse else {
            return Some(own);
        };
        let whole = coarse.colour(place).map(brightness);
        let under = self.under.as_ref().and_then(|under| under.colour(place));
        // Laid over the ground as it is, a slope is not lit twice as much.
        let (least, most) = if under.is_some() {
            (0.1, 8.0)
        } else {
            (0.3, 2.4)
        };
        let light = under.map_or(light, brightness);
        Some(match whole.filter(|whole| *whole > DARK) {
            Some(whole) => light * (own / whole).powf(self.strength).clamp(least, most),
            None => light,
        })
    }
}

/// What a tile's picture is made from.
struct Picture {
    base: Option<Read>,
    own: Option<Read>,
    details: Vec<Fine>,
    hue: Option<Read>,
    /// The base seen from afar, to tell its shadows from its gaps.
    afar: Option<Read>,
    colours: &'static Colours,
}

impl Picture {
    fn colour(&self, place: (f64, f64)) -> Option<[f32; 3]> {
        let own = || self.own.as_ref()?.colour(place);
        // Black where the same map shows ground from afar, it is a shadow and no gap:
        // patches of the coarse picture lay in the shadows of Mars' craters.
        let shadow = || {
            let afar = self.afar.as_ref().and_then(|afar| afar.colour(place));
            afar.is_some_and(|afar| brightness(afar) > 4.0 * GAP)
        };
        let base = (self.base.as_ref())
            .and_then(|base| base.colour(place))
            .filter(|colour| brightness(*colour) > GAP || self.own.is_none() || shadow());
        // The picture that comes with the app has its colours already.
        let base = base.or_else(own)?;
        self.lit(place, base)
    }

    /// The ground as the coarser map or picture has it, `base`, with what the finer ones
    /// tell and in the world's colours.
    fn lit(&self, place: (f64, f64), base: [f32; 3]) -> Option<[f32; 3]> {
        let own = || self.own.as_ref()?.colour(place);
        let toned = |tone: &[u8; 3]| lit_as(tone.map(f32::from), 128.0);
        let mixed = |from: [f32; 3], to: [f32; 3], share: f32| {
            std::array::from_fn(|channel| from[channel] + (to[channel] - from[channel]) * share)
        };
        let mut light = brightness(base);
        let mut hue = base;
        let over = (self.details.iter()).find_map(|fine| Some((fine, fine.over(place, light)?)));
        if let Some((fine, over)) = over {
            light = over;
            // Lit from another side its shadows lie elsewhere: their colours are left out.
            let even = fine.under.as_ref().and_then(|under| under.colour(place));
            hue = even.map_or(base, |even| match self.colours {
                Colours::Coarse(tone) => mixed(toned(tone), lit_as(even, 128.0), EVEN_HUE_SHARE),
                _ => even,
            });
        }
        let colour = match self.colours {
            Colours::Map(share) => mixed([brightness(base); 3], base, *share),
            Colours::Tone(tone) => toned(tone),
            Colours::Own => own().map_or([128.0; 3], |own| {
                // In its shadows the picture's colours are chance.
                let share = ((brightness(own) - 20.0) / 40.0).clamp(0.0, 1.0);
                mixed([brightness(own); 3], own, share)
            }),
            Colours::Scale(steps) => {
                let at = light.clamp(0.0, 255.0) / 255.0 * (steps.len() - 1) as f32;
                let from = (at as usize).min(steps.len() - 2);
                let [a, b] = [steps[from], steps[from + 1]].map(|step| step.map(f32::from));
                return Some(mixed(a, b, at - from as f32));
            }
            Colours::Coarse(tone) => match &self.hue {
                Some(hue) => {
                    let hue = lit_as(hue.colour(place).unwrap_or(base), 128.0);
                    mixed(toned(tone), hue, HUE_SHARE)
                }
                None => hue,
            },
        };
        Some(lit_as(colour, light))
    }

    fn paint(&self, places: &Places) -> Result<Made, crate::Error> {
        const QUALITY: u8 = 90;
        let mut pixels = Vec::with_capacity(places.at.len() * 3);
        for place in &places.at {
            let colour = place.and_then(|place| self.colour(place));
            let colour = colour.unwrap_or_default();
            pixels.extend(colour.map(|channel| channel.min(255.0) as u8));
        }
        let side = places.side as u32;
        let mut bytes = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, QUALITY);
        let kind = image::ExtendedColorType::Rgb8;
        image::ImageEncoder::write_image(encoder, &pixels, side, side, kind)
            .map_err(|error| crate::Error::msg(format!("a world's tile: {error}")))?;
        let tile = Tile::decode(&bytes)?;
        Ok(Made { tile, bytes })
    }
}

/// The heights kept on disk: this, then decimetres (i32) as differences from the texel
/// before, deflated.
const HEIGHTS_MAGIC: &[u8; 4] = b"GCH1";

async fn make_heights(world: &'static World, at: (u8, u32, u32)) -> Result<Made, Missing> {
    let map = world.heights.as_ref().ok_or(Missing::Never)?;
    if finest_heights(world.body).is_none_or(|finest| at.0 > finest) {
        return Err(Missing::Never);
    }
    let places = Places::mercator(at, super::regional::SIDE);
    let reads = Read::all(map, &places).await?;
    if reads.is_empty() {
        return Err(Missing::Never);
    }
    let made = crate::cpu::run(crate::cpu::Service::Tiles, move || {
        let height = |place: &Option<(f64, f64)>| {
            let place = (*place)?;
            reads.iter().find_map(|read| read.height(place))
        };
        let holes = || crate::Error::msg("heights with a hole");
        let heights: Vec<f32> = (places.at.iter())
            .map(|place| height(place).ok_or_else(holes))
            .collect::<Result<_, _>>()?;
        let bytes = if reads.iter().all(|read| read.whole) {
            pack(&heights)?
        } else {
            // Asked for again another time.
            Vec::new()
        };
        Ok(Made {
            tile: elevation(world.body, heights),
            bytes,
        })
    });
    Ok(made.await?)
}

fn elevation(body: Body, mut heights: Vec<f32>) -> Tile {
    let scale = body.scale() as f32;
    for height in &mut heights {
        *height /= scale;
    }
    Tile::from_elevation(Elevation::from_heights(super::regional::SIDE, heights))
}

fn pack(heights: &[f32]) -> Result<Vec<u8>, crate::Error> {
    use std::io::Write;
    let mut packed =
        flate2::write::DeflateEncoder::new(HEIGHTS_MAGIC.to_vec(), flate2::Compression::new(5));
    let mut before = 0;
    for height in heights {
        let height = (height * 10.0).round() as i32;
        packed.write_all(&height.wrapping_sub(before).to_le_bytes())?;
        before = height;
    }
    Ok(packed.finish()?)
}

fn unpack(bytes: &[u8]) -> Option<Vec<f32>> {
    use std::io::Read;
    const TEXELS: usize = super::regional::SIDE * super::regional::SIDE;
    let packed = bytes.strip_prefix(HEIGHTS_MAGIC)?;
    let mut plain = Vec::with_capacity(TEXELS * 4);
    let limit = (TEXELS * 4 + 1) as u64;
    flate2::read::DeflateDecoder::new(packed)
        .take(limit)
        .read_to_end(&mut plain)
        .ok()?;
    if plain.len() != TEXELS * 4 {
        return None;
    }
    let mut height = 0_i32;
    let heights = plain.as_chunks::<4>().0.iter().map(|bytes| {
        height = height.wrapping_add(i32::from_le_bytes(*bytes));
        height as f32 / 10.0
    });
    Some(heights.collect())
}

/// A world's tile as it was kept on disk.
pub(super) fn read_back(key: TileKey, bytes: &[u8]) -> Option<Tile> {
    let body = of_key(key)?;
    if unkey(key).0 == Provider::TerrainDem {
        return unpack(bytes).map(|heights| elevation(body, heights));
    }
    Tile::decode(bytes).ok()
}

/// A world's heights near its poles in a coarse grid of `columns` × `rows`, rows from the
/// south and columns eastward from Greenwich, metres; elsewhere 0. The poles are drawn from
/// it (`global_heights`).
pub(super) async fn coarse_heights(
    body: Body,
    (rows, columns): (usize, usize),
    place: impl Fn(usize, usize) -> (f64, f64),
) -> Result<Vec<i16>, crate::Error> {
    let map = find(body).and_then(|world| world.heights.as_ref());
    let map = map.ok_or_else(|| crate::Error::msg("a world without heights"))?;
    let at = (0..rows * columns).map(|index| {
        let (lat, lon) = place(index / columns, index % columns);
        let lon = (lon + 180.0).rem_euclid(360.0) - 180.0;
        (lat.abs() >= POLAR_FROM_DEG - 1.0).then_some((lat, lon))
    });
    let places = Places {
        side: columns,
        at: at.collect(),
        pixel_deg: 360.0 / columns as f64,
    };
    let read = Read::of(map, &places)
        .await?
        .ok_or_else(|| crate::Error::msg("no heights"))?;
    let height = |place: (f64, f64)| read.height(place).unwrap_or_default().round() as i16;
    Ok((places.at.iter())
        .map(|place| place.map_or(0, height))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A map tile whose colour is where it is: red its column, green its row.
    fn read(map: &EqMap, places: &Places, level: u8) -> Read {
        let wanted = map.tiles_under(places, level);
        let tiles = wanted.into_iter().map(|(x, y)| {
            let side = map.side as u32;
            let picture = image::RgbImage::from_fn(side, side, |i, j| {
                let lon = f64::from(x * side + i) / f64::from((2 * side) << level);
                let lat = f64::from(y * side + j) / f64::from(side << level);
                image::Rgb([(lon * 255.0) as u8, (lat * 255.0) as u8, 0])
            });
            ((x, y), Arc::new(Source::Colours(picture)))
        });
        Read {
            level,
            side: map.side,
            crossings: false,
            tiles: tiles.collect(),
            whole: true,
            mixed_up: false,
        }
    }

    #[test]
    fn a_mercator_tile_is_read_from_the_maps_under_it() {
        let map = maps::map("", 8);
        // Tycho's tile: 43.3 S, 11.4 W, in level 5.
        let places = Places::mercator((5, 14, 20), 256);
        let wanted = map.tiles_under(&places, 4);
        assert!(wanted.len() <= 3, "{wanted:?}");
        let read = read(&map, &places, 4);
        let [red, green, _] = read.colour((-43.3, -11.4)).unwrap();
        assert!((red - 255.0 * 168.6 / 360.0).abs() < 1.5, "{red}");
        assert!((green - 255.0 * 133.3 / 180.0).abs() < 1.5, "{green}");
        assert_eq!(places.at.len(), 256 * 256);
    }

    #[test]
    fn a_polar_tile_needs_few_tiles_and_knows_its_places() {
        let map = maps::map("", 8);
        for pole in [Pole::North, Pole::South] {
            let places = Places::polar(pole, (3, 8, 8), 512);
            let near = places.at.iter().flatten().map(|(lat, _)| lat.abs());
            let near = near.fold(0.0, f64::max);
            assert!(near > 89.95, "{near}");
            assert!(map.tiles_under(&places, 3).len() <= 16);
        }
    }

    #[test]
    fn heights_are_kept_to_the_decimetre_and_drawn_at_the_earths_size() {
        let side = super::super::regional::SIDE;
        let heights: Vec<f32> = (0..side * side)
            .map(|index| (index as f32 * 0.37).sin() * 9_000.0)
            .collect();
        let bytes = pack(&heights).unwrap();
        let back = unpack(&bytes).unwrap();
        let off = |(a, b): (&f32, &f32)| (a - b).abs();
        assert!(heights.iter().zip(&back).map(off).fold(0.0, f32::max) < 0.06);
        assert!(unpack(&bytes[..bytes.len() / 2]).is_none());
        assert!(unpack(b"RIFF").is_none());
        let key = super::super::make_key(Provider::TerrainDem, 3, 1, 1, Body::Moon.index());
        let tile = read_back(key, &bytes).unwrap();
        let top = tile.elevation().unwrap().max_m();
        assert!((top - 9_000.0 / 0.272_7).abs() < 20.0, "{top}");
    }

    #[test]
    fn every_world_but_the_earth_has_a_map() {
        for body in Body::WORLDS {
            assert_eq!(has_map(body), body != Body::Earth, "{body:?}");
            if let Some(world) = find(body) {
                for map in world.imagery.iter().chain(world.details) {
                    let (From::Address(at) | From::Archive(at)) = map.from else {
                        panic!("a picture among the maps");
                    };
                    assert!(at.starts_with("https://"));
                }
                // Each is seen without a network too.
                let Some(From::Picture(bytes)) = world.own.as_ref().map(|own| &own.from) else {
                    panic!("{body:?} has no picture of its own");
                };
                let tile = cut(bytes, 256, (0, 1, 0)).unwrap();
                assert!(tile.get_pixel(128, 128).0[1] > 12, "{body:?}");
                assert!(!world.credit.is_empty());
            }
        }
        let key = |provider, body: Body| super::super::make_key(provider, 1, 0, 0, body.index());
        assert_eq!(of_key(key(Provider::Worlds, Body::Io)), Some(Body::Io));
        assert_eq!(of_key(key(Provider::TerrainDem, Body::Earth)), None);
        assert_eq!(of_key(key(Provider::Wayback, Body::Mars)), None);
    }

    /// The services as they answer now.
    #[tokio::test]
    #[ignore = "manual: needs the network"]
    async fn the_heights_served_are_the_known_ones() {
        // Olympus Mons and Hellas; Tycho's floor and its rim (none without its archive).
        for (body, lat, lon, from, to) in [
            (Body::Mars, 18.65, -133.8, 19_000.0, 22_000.0),
            (Body::Mars, -42.0, 70.0, -8_300.0, -5_000.0),
            (Body::Moon, -43.0, -12.5, -3_500.0, 2_500.0),
        ] {
            let level = 6_u8;
            let n = f64::from(1_u32 << level);
            let x = (lon + 180.0) / 360.0 * n;
            let y = (1.0 - f64::to_radians(lat).tan().asinh() / std::f64::consts::PI) / 2.0 * n;
            let release = body.index();
            let key = (Provider::TerrainDem, level, x as u32, y as u32, release);
            let key = super::super::make_key(key.0, key.1, key.2, key.3, key.4);
            let made = make(key, false)
                .await
                .unwrap_or_else(|missing| match missing {
                    Missing::Never => panic!("{body:?}: nothing"),
                    Missing::Now(error) => panic!("{body:?}: {error}"),
                });
            let elevation = made.tile.elevation().unwrap();
            let heights = unpack(&made.bytes).unwrap();
            let side = elevation.size();
            let at = (y.fract() * side as f64) as usize * side + (x.fract() * side as f64) as usize;
            println!(
                "{body:?} {lat} {lon}: {} m, {} bytes",
                heights[at],
                made.bytes.len()
            );
            assert!((from..to).contains(&heights[at]));
        }
    }

    /// Writes the tiles named in `GLOBECRAFT_WORLD_TILES` ("moon/12/1920/2600 …") as JPEG
    /// files into `GLOBECRAFT_SHOTS`.
    #[tokio::test]
    #[ignore = "manual: needs the network and writes pictures"]
    async fn tiles_to_look_at() {
        let wanted = std::env::var("GLOBECRAFT_WORLD_TILES").expect("GLOBECRAFT_WORLD_TILES");
        let folder = std::env::var("GLOBECRAFT_SHOTS").expect("GLOBECRAFT_SHOTS");
        for name in wanted.split_whitespace() {
            let parts: Vec<&str> = name.split('/').collect();
            let body = Body::from_code(parts[0]).expect("a world");
            let number = |at: usize| parts[at].parse::<u32>().expect("a number");
            let (z, x, y) = (number(1) as u8, number(2), number(3));
            let key = super::super::make_key(Provider::Worlds, z, x, y, body.index());
            let file = std::path::Path::new(&folder).join(name.replace('/', "-") + ".jpg");
            match make(key, false).await {
                Ok(made) => {
                    // Without bytes to keep something is still missing in it.
                    println!("{name}: {} bytes", made.bytes.len());
                    let (width, height, pixels) = made.tile.rgba();
                    let picture = image::RgbaImage::from_fn(width as u32, height as u32, |x, y| {
                        let at = (y as usize * width + x as usize) * 4;
                        image::Rgba([pixels[at], pixels[at + 1], pixels[at + 2], 255])
                    });
                    let picture = image::DynamicImage::from(picture).into_rgb8();
                    picture.save(file).expect("written");
                }
                Err(Missing::Never) => println!("{name}: nothing"),
                Err(Missing::Now(error)) => println!("{name}: {error}"),
            }
        }
    }

    #[test]
    fn grey_detail_takes_the_colour_under_it() {
        let red = lit_as([200.0, 100.0, 50.0], 60.0);
        assert!((brightness(red) - 60.0).abs() < 0.01 && red[0] > red[1]);
    }

    /// Ground of hills with a period of its own, from (`left`, `top`) on, `step` a pixel.
    fn ground(seed: f32, (left, top): (f32, f32), step: f32) -> Source {
        Source::Colours(image::RgbImage::from_fn(256, 256, |x, y| {
            let (x, y) = (left + x as f32 * step, top + y as f32 * step);
            let light = 120.0
                + 40.0 * ((x * 0.031 + seed).sin() * (y * 0.043 - seed * 2.0).cos())
                + 25.0 * ((x * 0.011 - y * 0.017) * seed).sin();
            image::Rgb([light as u8; 3])
        }))
    }

    #[test]
    fn a_tile_of_another_place_is_told_from_the_coarser_ones() {
        let coarse = ground(1.0, (0.0, 0.0), 4.0);
        let coarser = ground(1.0, (0.0, 0.0), 8.0);
        // The tile right and below in the coarse one, the second of each in the coarser.
        let fine = ground(1.0, (512.0, 512.0), 2.0);
        assert_eq!(alike(&fine, &coarse, 1, (1, 1)), Some(true));
        assert_eq!(alike(&fine, &coarser, 2, (1, 1)), Some(true));
        assert_eq!(alike(&fine, &coarse, 1, (0, 1)), Some(false));
        assert_eq!(
            alike(&ground(2.7, (0.0, 0.0), 2.0), &coarse, 1, (1, 1)),
            Some(false)
        );
        let plain = Source::Colours(image::RgbImage::from_pixel(256, 256, image::Rgb([90; 3])));
        assert_eq!(alike(&plain, &coarse, 1, (1, 1)), None);
    }
}
