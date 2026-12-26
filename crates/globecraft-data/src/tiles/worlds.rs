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

/// A map in latitude and longitude: two tiles across at level 0, from 180° west and
/// 90° north.
struct EqMap {
    from: From,
    /// The coarsest level it is served in.
    min_level: u8,
    max_level: u8,
    /// Pixels a tile's side.
    side: usize,
    /// Its values stand on its grid's crossings (heights), not in its cells (colours).
    crossings: bool,
    /// Where it has nothing, degrees from the equator: it is not asked there.
    within_deg: f64,
}

/// Where a map's tiles are.
enum From {
    /// `{z}`, `{y}` and `{x}` are a tile's level, row and column.
    Address(&'static str),
    /// In an archive of ours: its level counts from the whole square, one more than the
    /// map's.
    Archive(&'static str),
    /// Cut from a picture of the whole world that comes with the app.
    Picture(&'static [u8]),
}

/// What is known of a world's surface.
struct World {
    body: Body,
    imagery: EqMap,
    /// A finer map in grey, which takes its colours from `imagery`.
    detail: Option<EqMap>,
    /// The colour a grey map is drawn in, its middle grey (white: as it is).
    tone: [u8; 3],
    heights: Option<EqMap>,
    /// A coarse map that comes with the app, shown while the maps cannot be had.
    stand_in: Option<EqMap>,
    credit: &'static str,
}

macro_rules! trek {
    ($body:literal, $map:literal, $kind:literal) => {
        concat!(
            "https://trek.nasa.gov/tiles/",
            $body,
            "/EQ/",
            $map,
            "/1.0.0/default/default028mm/{z}/{y}/{x}.",
            $kind
        )
    };
}

const fn map(template: &'static str, max_level: u8) -> EqMap {
    EqMap {
        from: From::Address(template),
        min_level: 0,
        max_level,
        side: 256,
        crossings: false,
        within_deg: 90.0,
    }
}

/// Heights stand on the grid's crossings, colours fill its cells.
const fn heights(from: From, max_level: u8) -> EqMap {
    EqMap {
        from,
        min_level: 0,
        max_level,
        side: 512,
        crossings: true,
        within_deg: 90.0,
    }
}

const fn world(body: Body, imagery: EqMap, tone: [u8; 3], credit: &'static str) -> World {
    World {
        body,
        imagery,
        detail: None,
        tone,
        heights: None,
        stand_in: None,
        credit,
    }
}

const GREY: [u8; 3] = [128, 128, 128];

/// The Moon's heights (NASA LOLA, 118 m, public domain) as `scripts/moon_heights.py`
/// makes them, every 330 m: nobody else serves them.
const MOON_HEIGHTS: &str = "https://github.com/FireflyTheReal/GlobeCraft/releases/download/map-data/globecraft-moon-heights.pmtiles";

/// The picture of a planet that has no ground, as the night sky draws its disc.
const fn picture(bytes: &'static [u8], max_level: u8) -> EqMap {
    EqMap {
        from: From::Picture(bytes),
        min_level: 0,
        max_level,
        side: 256,
        crossings: false,
        within_deg: 90.0,
    }
}

/// Names another place of that archive (`scripts/moon_heights.py`).
const MOON_HEIGHTS_VAR: &str = "GLOBECRAFT_MOON_HEIGHTS";

static WORLDS: [World; 19] = [
    World {
        heights: Some(heights(From::Archive(MOON_HEIGHTS), 5)),
        stand_in: Some(picture(
            include_bytes!("../../../globecraft-render/assets/planets/moon.webp"),
            3,
        )),
        ..world(
            Body::Moon,
            map(trek!("Moon", "LRO_WAC_Mosaic_Global_303ppd_v02", "jpg"), 8),
            GREY,
            "NASA/GSFC/Arizona State University (LRO) · Relief: NASA LOLA",
        )
    },
    World {
        detail: Some(EqMap {
            side: 512,
            within_deg: 88.0,
            ..map(
                "https://astro.arcgis.com/arcgis/rest/services/OnMars/CTX/MapServer/tile/{z}/{y}/{x}",
                12,
            )
        }),
        heights: Some(EqMap {
            min_level: 3,
            ..heights(
                From::Address(
                    "https://astro.arcgis.com/arcgis/rest/services/OnMars/MDEM200M/ImageServer/tile/{z}/{y}/{x}",
                ),
                7,
            )
        }),
        stand_in: Some(picture(
            include_bytes!("../../../globecraft-render/assets/planets/mars.webp"),
            1,
        )),
        ..world(
            Body::Mars,
            map(
                trek!("Mars", "Mars_Viking_MDIM21_ClrMosaic_global_232m", "jpg"),
                7,
            ),
            [172, 122, 94],
            "NASA/JPL/USGS (Viking) · NASA/JPL/MSSS/The Murray Lab (CTX) · Relief: NASA MOLA, ESA HRSC, USGS, Esri",
        )
    },
    world(
        Body::Mercury,
        map(
            trek!(
                "Mercury",
                "Mercury_MESSENGER_MDIS_Basemap_BDR_Mosaic_Global_166m",
                "jpg"
            ),
            7,
        ),
        [134, 128, 121],
        "NASA/JHUAPL/Carnegie Institution (MESSENGER)",
    ),
    world(
        Body::Venus,
        map(
            trek!(
                "Venus",
                "Venus_Magellan_C3-MDIR_Colorized_Global_Mosaic_4641m",
                "png"
            ),
            4,
        ),
        GREY,
        "NASA/JPL/USGS (Magellan radar)",
    ),
    world(
        Body::Ceres,
        map(
            trek!("Ceres", "Ceres_Dawn_FC_DLR_global_59ppd_Feb2016", "jpg"),
            5,
        ),
        GREY,
        "NASA/JPL-Caltech/UCLA/MPS/DLR/IDA (Dawn)",
    ),
    world(
        Body::Vesta,
        map(
            trek!("Vesta", "Vesta_Dawn_FC_HAMO_Mosaic_Global_74ppd", "jpg"),
            6,
        ),
        [134, 128, 122],
        "NASA/JPL-Caltech/UCLA/MPS/DLR/IDA (Dawn)",
    ),
    world(
        Body::Jupiter,
        picture(
            include_bytes!("../../../globecraft-render/assets/planets/jupiter.webp"),
            2,
        ),
        GREY,
        "NASA/JPL/Space Science Institute (Cassini)",
    ),
    world(
        Body::Saturn,
        picture(
            include_bytes!("../../../globecraft-render/assets/planets/saturn.webp"),
            1,
        ),
        GREY,
        "Solar System Scope (CC BY 4.0)",
    ),
    world(
        Body::Io,
        map(
            trek!("Io", "Io_GalileoSSI_Voyager_Global_Mosaic_1km", "png"),
            5,
        ),
        [172, 150, 92],
        "NASA/JPL/USGS (Galileo, Voyager)",
    ),
    world(
        Body::Europa,
        map(
            trek!(
                "Europa",
                "Europa_Voyager_GalileoSSI_global_mosaic_500m",
                "png"
            ),
            5,
        ),
        [138, 128, 116],
        "NASA/JPL/USGS (Galileo, Voyager)",
    ),
    world(
        Body::Ganymede,
        map(
            trek!(
                "Ganymede",
                "Ganymede_Voyager_GalileoSSI_Global_ClrMosaic_1435m",
                "png"
            ),
            4,
        ),
        GREY,
        "NASA/JPL/USGS (Galileo, Voyager)",
    ),
    world(
        Body::Callisto,
        map(
            trek!(
                "Callisto",
                "Callisto_Voyager_GalileoSSI_global_mosaic_1km",
                "png"
            ),
            5,
        ),
        [134, 128, 119],
        "NASA/JPL/USGS (Galileo, Voyager)",
    ),
    world(
        Body::Mimas,
        map(trek!("Mimas", "MI_170630_DLR_basemap", "jpg"), 4),
        GREY,
        "NASA/JPL-Caltech/SSI/DLR (Cassini)",
    ),
    world(
        Body::Enceladus,
        map(
            trek!(
                "Enceladus",
                "Enceladus_Cassini_ISS_Global_Mosaic_100m_HPF",
                "png"
            ),
            5,
        ),
        GREY,
        "NASA/JPL-Caltech/SSI/LPI (Cassini)",
    ),
    world(
        Body::Tethys,
        map(trek!("Tethys", "TE_131203_DLR_basemap", "jpg"), 4),
        GREY,
        "NASA/JPL-Caltech/SSI/DLR (Cassini)",
    ),
    world(
        Body::Dione,
        map(trek!("Dione", "DI_120723_DLR_basemap", "png"), 5),
        GREY,
        "NASA/JPL-Caltech/SSI/DLR (Cassini)",
    ),
    world(
        Body::Rhea,
        map(trek!("Rhea", "RH_120803_DLR_basemap", "jpg"), 4),
        GREY,
        "NASA/JPL-Caltech/SSI/DLR (Cassini)",
    ),
    world(
        Body::Titan,
        map(trek!("Titan", "TitanISS2018June.proj.scale", "jpg"), 3),
        [168, 128, 72],
        "NASA/JPL-Caltech/Univ. Arizona (Cassini, near infrared)",
    ),
    world(
        Body::Iapetus,
        map(trek!("Iapetus", "IA_080529_DLR_basemap", "jpg"), 4),
        [134, 128, 120],
        "NASA/JPL-Caltech/SSI/DLR (Cassini)",
    ),
];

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

/// How fine a world's finest imagery is: its pixels' size at the equator, km.
pub fn pixel_km(body: Body) -> Option<f64> {
    let world = find(body)?;
    let map = world.detail.as_ref().unwrap_or(&world.imagery);
    let across = ((2 * map.side) << map.max_level) as f64;
    Some(std::f64::consts::TAU * body.radius_km() / across)
}

/// Whose maps a world's are.
pub fn credit(body: Body) -> Option<&'static str> {
    find(body).map(|world| world.credit)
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
/// A polar tile would need every column of the maps' first row at their finest level:
/// the maps' level is lowered until it needs no more tiles than this.
const MOST_MAP_TILES: usize = 40;
/// Polar tiles are drawn only this near the poles, degrees from the equator; outside
/// they are left black.
const POLAR_FROM_DEG: f64 = 82.0;

impl EqMap {
    /// The level of the imagery's tiles, 256 pixels a side, that is as fine as this map.
    fn finest_zoom(&self) -> u8 {
        self.max_level + if self.side == 512 { 2 } else { 1 }
    }

    async fn tile(&self, (z, x, y): (u8, u32, u32)) -> Result<Option<Arc<Source>>, crate::Error> {
        let name = match self.from {
            From::Address(template) => template
                .replace("{z}", &z.to_string())
                .replace("{x}", &x.to_string())
                .replace("{y}", &y.to_string()),
            From::Archive(address) => format!("{address}#{z}/{x}/{y}"),
            From::Picture(bytes) => format!("{:p}#{z}/{x}/{y}", bytes.as_ptr()),
        };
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
                    let asked = crate::http::body(client.get(&name), MAX_MAP_TILE_BYTES);
                    or_none(asked.await)?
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

/// The one archive there is, opened once; `None` where it is not published.
async fn archive(address: &'static str) -> Result<Option<&'static Archive>, crate::Error> {
    static OPENED: OnceCell<Option<Archive>> = OnceCell::const_new();
    let open = || async {
        // Before an archive is published it is tried from this computer.
        let elsewhere = std::env::var(MOON_HEIGHTS_VAR);
        let address = elsewhere.as_deref().unwrap_or(address);
        or_none(Archive::open(address, crate::http::Policy::UserData).await)
    };
    Ok(OPENED.get_or_try_init(open).await?.as_ref())
}

fn decode(bytes: &[u8], side: usize) -> Result<Source, crate::Error> {
    if bytes.starts_with(b"Lerc") || bytes.starts_with(b"CntZImage") {
        return read_lerc(bytes, side).map(Source::Heights);
    }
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

/// A LERC tile's heights, `side` × `side`: Esri's are a row and a column larger.
fn read_lerc(bytes: &[u8], side: usize) -> Result<Vec<f32>, crate::Error> {
    let bad = |what: String| crate::Error::msg(format!("LERC heights: {what}"));
    let known = lerc::decode_info(bytes).map_err(|error| bad(error.to_string()))?;
    let (width, height) = (known.width as usize, known.height as usize);
    if !(side..=side + 1).contains(&width) || !(side..=side + 1).contains(&height) {
        return Err(bad(format!("{width} by {height}")));
    }
    // The size is known to be small. Esri's planetary tiles are of the older format, which
    // only this way reads.
    let image = lerc::decode(bytes).map_err(|error| bad(error.to_string()))?;
    let values = match image.data {
        lerc::SampleData::F32(values) if values.len() == width * height => values,
        _ => return Err(bad("not one height each".into())),
    };
    let mut heights = Vec::with_capacity(side * side);
    for row in 0..side {
        heights.extend_from_slice(&values[row * width..][..side]);
    }
    Ok(heights)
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
}

impl Read {
    /// Asks a map for the tiles under `places`. `None`: it has none there.
    async fn of(map: &EqMap, places: &Places) -> Result<Option<Self>, crate::Error> {
        Self::to_level(map, places, map.max_level).await
    }

    /// The same from a level no finer than `finest`.
    async fn to_level(
        map: &EqMap,
        places: &Places,
        finest: u8,
    ) -> Result<Option<Self>, crate::Error> {
        let across = 360.0 / places.pixel_deg;
        // A hair coarser is as sharp: tiles of the two schemes line up exactly there.
        let fits = (across / (2 * map.side) as f64).log2() - 0.01;
        let mut level = (fits.ceil().max(0.0) as u8).min(finest).max(map.min_level);
        let wanted = loop {
            let wanted = map.tiles_under(places, level);
            if wanted.len() <= MOST_MAP_TILES {
                break wanted;
            }
            if level == map.min_level {
                return Ok(None);
            }
            level -= 1;
        };
        if wanted.is_empty() {
            return Ok(None);
        }
        let asked = wanted.iter().map(|(x, y)| map.tile((level, *x, *y)));
        let answers = futures_util::future::try_join_all(asked).await?;
        let tiles: std::collections::HashMap<_, _> = (wanted.into_iter().zip(answers))
            .filter_map(|(at, tile)| Some((at, tile?)))
            .collect();
        Ok((!tiles.is_empty()).then_some(Self {
            level,
            side: map.side,
            crossings: map.crossings,
            tiles,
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

    /// The colour at a place, 0 to 255.
    fn colour(&self, place: (f64, f64)) -> Option<[f32; 3]> {
        let mut sum = [0.0; 3];
        let mut whole = 0.0;
        for (at, share) in self.around(place) {
            if share > 1e-4
                && let Some((Source::Colours(image), index)) = self.pixel(at)
            {
                let pixel = &image.as_raw()[index * 3..][..3];
                for (sum, channel) in sum.iter_mut().zip(pixel) {
                    *sum += f32::from(*channel) * share;
                }
                whole += share;
            }
        }
        (whole > 0.0).then(|| sum.map(|channel| channel / whole))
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
    /// The columns and rows of the tiles that hold what is round `places`.
    fn tiles_under(&self, places: &Places, level: u8) -> HashSet<(u32, u32)> {
        let read = Read {
            level,
            side: self.side,
            crossings: self.crossings,
            tiles: Default::default(),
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

/// Makes a world's tile from its maps.
pub(super) async fn make(key: TileKey) -> Result<Made, Missing> {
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
    let finest = world.detail.as_ref().unwrap_or(&world.imagery);
    if provider == Provider::Worlds && z > finest.finest_zoom() {
        return Err(Missing::Never);
    }
    let mut standing_in = false;
    let base = match (Read::of(&world.imagery, &places).await, &world.stand_in) {
        (Ok(read), _) => read,
        (Err(_), Some(coarse)) if z <= coarse.finest_zoom() => {
            standing_in = true;
            Read::of(coarse, &places).await?
        }
        (Err(error), _) => return Err(error.into()),
    };
    let base = base.ok_or(Missing::Never)?;
    let detail = match &world.detail {
        Some(detail) if provider == Provider::Worlds && z > world.imagery.finest_zoom() => {
            // Finer than either map there, the coarser tile stands in.
            Some(Read::of(detail, &places).await?.ok_or(Missing::Never)?)
        }
        _ => None,
    };
    // Finer, the colours of a map put together from pictures in three lights part at every
    // slope: they are taken from a coarse level, and drawn towards the world's own tone.
    let hue = if world.detail.is_some() && !standing_in {
        Read::to_level(&world.imagery, &places, HUE_LEVEL).await?
    } else {
        None
    };
    let tone = world.tone.map(f32::from);
    let made = crate::cpu::run(crate::cpu::Service::Tiles, move || {
        paint(&places, &base, detail.as_ref(), hue.as_ref(), tone)
    });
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

fn paint(
    places: &Places,
    base: &Read,
    detail: Option<&Read>,
    hue: Option<&Read>,
    tone: [f32; 3],
) -> Result<Made, crate::Error> {
    const QUALITY: u8 = 90;
    let toned = tone != GREY.map(f32::from);
    let mut pixels = Vec::with_capacity(places.at.len() * 3);
    for place in &places.at {
        let colour = place.and_then(|place| {
            let colour = base.colour(place)?;
            let fine = detail.and_then(|detail| detail.colour(place));
            // Black is where the finer mosaic has a gap.
            let fine = fine.map(brightness).filter(|light| *light > 2.0);
            let hue = hue.and_then(|hue| hue.colour(place));
            Some(match hue {
                Some(hue) => {
                    let hue = lit_as(hue, 128.0);
                    let tone = lit_as(tone, 128.0);
                    let mixed = std::array::from_fn(|channel| {
                        tone[channel] + (hue[channel] - tone[channel]) * HUE_SHARE
                    });
                    lit_as(mixed, fine.unwrap_or_else(|| brightness(colour)))
                }
                None if toned => lit_as(tone, brightness(colour)),
                None => colour,
            })
        });
        pixels.extend(
            colour
                .unwrap_or_default()
                .map(|channel| channel.min(255.0) as u8),
        );
    }
    let side = places.side as u32;
    let mut bytes = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, QUALITY);
    image::ImageEncoder::write_image(encoder, &pixels, side, side, image::ExtendedColorType::Rgb8)
        .map_err(|error| crate::Error::msg(format!("a world's tile: {error}")))?;
    let tile = Tile::decode(&bytes)?;
    Ok(Made { tile, bytes })
}

/// The heights kept on disk: this, then decimetres (i32) as differences from the texel
/// before, deflated.
const HEIGHTS_MAGIC: &[u8; 4] = b"GCH1";

async fn make_heights(world: &'static World, at: (u8, u32, u32)) -> Result<Made, Missing> {
    let map = world.heights.as_ref().ok_or(Missing::Never)?;
    if at.0 > map.max_level + 1 {
        return Err(Missing::Never);
    }
    let places = Places::mercator(at, super::regional::SIDE);
    let read = Read::of(map, &places).await?.ok_or(Missing::Never)?;
    let made = crate::cpu::run(crate::cpu::Service::Tiles, move || {
        let height = |place: &Option<(f64, f64)>| place.and_then(|place| read.height(place));
        let heights: Vec<f32> = (places.at.iter())
            .map(|place| height(place).unwrap_or_default())
            .collect();
        let bytes = pack(&heights)?;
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
        }
    }

    #[test]
    fn a_mercator_tile_is_read_from_the_maps_under_it() {
        let map = map("", 8);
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
        let map = map("", 8);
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
                let giant = matches!(body, Body::Jupiter | Body::Saturn);
                match world.imagery.from {
                    From::Address(at) => assert!(!giant && at.starts_with("https://")),
                    From::Picture(bytes) => {
                        let tile = cut(bytes, 256, (1, 3, 1)).unwrap();
                        assert!(giant && tile.get_pixel(128, 10).0[0] > 60);
                    }
                    From::Archive(_) => panic!("an archive of colours"),
                }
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
            let made = make(key).await.unwrap_or_else(|missing| match missing {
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

    #[test]
    fn grey_detail_takes_the_colour_under_it() {
        let red = lit_as([200.0, 100.0, 50.0], 60.0);
        assert!((brightness(red) - 60.0).abs() < 0.01 && red[0] > red[1]);
    }
}
