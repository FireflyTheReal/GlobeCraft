//! Street-level photos (D4, Julien 2026-11-29: "Both"): where photos were taken, from
//! Panoramax's federated catalogue (built in, no key; mostly CC BY-SA 4.0), and from
//! Mapillary once the user sets a key (Settings -> Keys). Both serve vector tiles of
//! their photos' places; a photo itself is fetched only when it is picked.
use crate::mvt::{self, GeomType};
use crate::tile_grid::TileKey;
use crate::vector_tiles::{Snapshot, Source, Spec, TiledLayer};
use std::sync::Arc;

mod commons;
pub mod coverage;
pub mod dates;
pub mod drive;
pub mod filter;
pub mod near;
pub mod own;
mod recent;
mod sharp;
pub mod standing;
pub mod upload;
pub mod walk;
pub use recent::{forget_recent, prefetch};
pub use sharp::{Grid, Piece, Sharp, SharpPhoto, gather};

/// Photos are shown only below this altitude: higher, their markers crowd the view.
pub const MAX_ALTITUDE_KM: f64 = 2.0;
/// Panoramax's tiles carry each photo from this level (coarser ones a grid of counts)
/// where photos are sparse; where they are dense (Paris, Lyon) only from its finest,
/// [`PANORAMAX_FINE_ZOOM`], and the coarser ones hold the sequences' lines alone.
const PANORAMAX_ZOOM: u8 = 15;
const PANORAMAX_FINE_ZOOM: u8 = 17;
/// Below this altitude the finest level is read where level 15 is too dense.
const PANORAMAX_FINE_MAX_ALTITUDE_KM: f64 = 1.0;
const PANORAMAX_TILES: &str = "https://api.panoramax.xyz/api/map/2/{z}/{x}/{y}.mvt";
/// Mapillary's tiles carry each photo only at this level.
const MAPILLARY_ZOOM: u8 = 14;
/// A picture is scaled down to at most this many pixels on its longer side.
const MAX_PICTURE_SIDE: u32 = 2048;
/// The most a photo's description or picture may hold.
const MAX_DETAILS_BYTES: u64 = 256 * 1024;
const MAX_PICTURE_BYTES: u64 = 16 * 1024 * 1024;
/// The photos read from one tile at most (a busy Mapillary tile holds tens of
/// thousands, one every few metres along each street driven).
const MAX_READ_PER_TILE: usize = 60_000;
/// Of the photos within this distance of each other (metres) one is kept: a 360°
/// photo before a flat one, then the newest.
const THIN_CELL_M: f64 = 8.0;
/// Lines are straightened within this much (metres), in pieces of at most this length.
const STRAIGHT_WITHIN_M: f64 = 1.5;
const STRAIGHT_MAX_M: f64 = 120.0;
/// The photos a tile keeps after thinning; a busier tile keeps the first.
const MAX_PHOTOS_PER_TILE: usize = 24_000;
/// The sequence lines a tile without photos keeps, and their points each.
const MAX_PATHS_PER_TILE: usize = 2_000;
const MAX_PATH_POINTS: usize = 2_000;
const METRES_PER_DEGREE: f64 = globecraft_core::METERS_PER_DEGREE;
/// Mapillary's photos are all under this licence (its terms).
const MAPILLARY_LICENCE: &str = "CC BY-SA 4.0";

/// Who holds a photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PhotoSource {
    Panoramax,
    Mapillary,
    /// Wikimedia Commons: photos of places, not along streets.
    Commons,
    /// A file on this computer (`own`).
    Own,
}

impl PhotoSource {
    pub fn name(self) -> &'static str {
        match self {
            Self::Panoramax => "Panoramax",
            Self::Mapillary => "Mapillary",
            Self::Commons => "Wikimedia Commons",
            Self::Own => "GlobeCraft",
        }
    }

    /// Its name in commands and links.
    pub fn code(self) -> &'static str {
        match self {
            Self::Panoramax => "panoramax",
            Self::Mapillary => "mapillary",
            Self::Commons => "commons",
            Self::Own => "own",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let code = code.to_ascii_lowercase();
        [Self::Panoramax, Self::Mapillary, Self::Commons, Self::Own]
            .into_iter()
            .find(|source| source.code() == code)
    }
}

/// How one looks at a photo, for a link to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Looking {
    /// Degrees clockwise from north, when that is known.
    pub bearing_deg: Option<f64>,
    /// Degrees right of the photo's middle, and up from the horizon.
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    /// From top to bottom of the view, degrees.
    pub field_deg: f64,
}

/// The widest and narrowest view of Panoramax's own viewer (degrees).
const VIEWER_FIELD_DEG: (f64, f64) = (90.0, 30.0);

/// Where one photo was taken.
#[derive(Clone, Debug, PartialEq)]
pub struct Photo {
    pub source: PhotoSource,
    pub id: Arc<str>,
    pub lat: f64,
    pub lon: f64,
    /// The direction the camera looked (degrees clockwise from north), when known.
    pub heading_deg: Option<f32>,
    /// A 360° panorama.
    pub panorama: bool,
    /// When it was taken (Unix milliseconds), when known.
    pub taken_ms: Option<i64>,
}

impl Photo {
    /// A photo of `source` known by its id alone, somewhere near a place.
    pub fn named(source: PhotoSource, id: &str, (lat, lon): (f64, f64)) -> Option<Self> {
        neighbour(source, id, (lat, lon))
    }

    /// Its page, looked at as `looking` (as the services' own web viewers write it).
    pub fn page_looking(&self, looking: Looking) -> String {
        let page = self.page();
        if !self.panorama {
            return page;
        }
        match self.source {
            PhotoSource::Panoramax => {
                let Some(bearing) = looking.bearing_deg else {
                    return page;
                };
                let (wide, narrow) = VIEWER_FIELD_DEG;
                let zoom = ((wide - looking.field_deg) / (wide - narrow)).clamp(0.0, 1.0);
                let (bearing, pitch) = (bearing.rem_euclid(360.0), looking.pitch_deg);
                format!("{page}&xyz={bearing:.1}/{pitch:.1}/{:.0}", zoom * 100.0)
            }
            PhotoSource::Mapillary => {
                let across = (looking.yaw_deg / 360.0 + 0.5).rem_euclid(1.0);
                let down = (0.5 - looking.pitch_deg / 180.0).clamp(0.0, 1.0);
                format!("{page}&focus=photo&x={across:.4}&y={down:.4}")
            }
            PhotoSource::Commons | PhotoSource::Own => page,
        }
    }

    /// The photo on its service's own web page; of one's own the page it was sent to, or
    /// nothing.
    pub fn page(&self) -> String {
        match self.source {
            PhotoSource::Panoramax => {
                format!("https://api.panoramax.xyz/?focus=pic&pic={}", self.id)
            }
            PhotoSource::Mapillary => format!("https://www.mapillary.com/app/?pKey={}", self.id),
            PhotoSource::Commons => format!("https://commons.wikimedia.org/?curid={}", self.id),
            PhotoSource::Own => (own::get(&self.id))
                .and_then(|photo| photo.sent)
                .unwrap_or_default(),
        }
    }
}

/// One tile's photos; where a coarse tile holds none (too dense for its level), the
/// lines its photos were taken along, to show where to come closer.
#[derive(Debug, Default)]
pub struct PhotoTile {
    pub photos: Vec<Photo>,
    /// Each line as places `(lat, lon)`.
    pub paths: Vec<Vec<(f64, f64)>>,
}

fn size_bytes(tile: &PhotoTile) -> usize {
    std::mem::size_of::<PhotoTile>()
        + tile
            .photos
            .iter()
            .map(|photo| std::mem::size_of::<Photo>() + photo.id.len())
            .sum::<usize>()
        + tile
            .paths
            .iter()
            .map(|path| std::mem::size_of_val(path.as_slice()))
            .sum::<usize>()
}

static PANORAMAX: Spec<PhotoTile> = Spec {
    set: "photos-panoramax",
    source: Source::Web(PANORAMAX_TILES),
    bands: &[],
    min_zoom: PANORAMAX_ZOOM,
    max_zoom: PANORAMAX_ZOOM,
    max_altitude_km: MAX_ALTITUDE_KM,
    skip_zoom: None,
    tiles_across_view: 3.0,
    min_radius_km: 0.5,
    max_tiles: 16,
    max_floor_tiles: 16,
    max_cached_tiles: 48,
    max_cached_bytes: crate::vector_tiles::MAX_VECTOR_CACHE_BYTES,
    size_bytes,
    decode: decode_panoramax,
};

/// Panoramax's finest level, where its level-15 tiles are too dense to hold photos:
/// the tiles nearest the view only (a whole low view takes 36 to 400).
static PANORAMAX_FINE: Spec<PhotoTile> = Spec {
    set: "photos-panoramax-fine",
    source: Source::Web(PANORAMAX_TILES),
    bands: &[],
    min_zoom: PANORAMAX_FINE_ZOOM,
    max_zoom: PANORAMAX_FINE_ZOOM,
    max_altitude_km: PANORAMAX_FINE_MAX_ALTITUDE_KM,
    skip_zoom: None,
    tiles_across_view: 3.0,
    min_radius_km: 0.3,
    max_tiles: 25,
    max_floor_tiles: 25,
    max_cached_tiles: 75,
    max_cached_bytes: crate::vector_tiles::MAX_VECTOR_CACHE_BYTES,
    size_bytes,
    decode: decode_panoramax,
};

static MAPILLARY: Spec<PhotoTile> = Spec {
    set: "photos-mapillary",
    source: Source::Web(
        "https://tiles.mapillary.com/maps/vtp/mly1_public/2/{z}/{x}/{y}?access_token={key:mapillary}",
    ),
    bands: &[],
    min_zoom: MAPILLARY_ZOOM,
    max_zoom: MAPILLARY_ZOOM,
    max_altitude_km: MAX_ALTITUDE_KM,
    skip_zoom: None,
    tiles_across_view: 3.0,
    min_radius_km: 0.5,
    max_tiles: 9,
    max_floor_tiles: 9,
    max_cached_tiles: 24,
    max_cached_bytes: crate::vector_tiles::MAX_VECTOR_CACHE_BYTES,
    size_bytes,
    decode: decode_mapillary,
};

/// The photo tiles around the view, as the markers read them.
pub type PhotoSnapshot = Snapshot<PhotoTile>;

/// The street-level photo layer: Panoramax always (its finest level near the view
/// where it is dense), Mapillary while a key is set.
pub struct PhotoTiles {
    panoramax: TiledLayer<PhotoTile>,
    panoramax_fine: TiledLayer<PhotoTile>,
    mapillary: TiledLayer<PhotoTile>,
    /// A layer of its own, with its own switch.
    commons: TiledLayer<PhotoTile>,
}

impl Default for PhotoTiles {
    fn default() -> Self {
        Self {
            panoramax: TiledLayer::with_spec(&PANORAMAX),
            panoramax_fine: TiledLayer::with_spec(&PANORAMAX_FINE),
            mapillary: TiledLayer::with_spec(&MAPILLARY),
            commons: TiledLayer::with_spec(&commons::COMMONS),
        }
    }
}

impl PhotoTiles {
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        view: crate::ViewQuery,
        repaint: impl Fn() + Send + Sync + Clone + 'static,
    ) {
        let keyed = crate::keys::get(crate::keys::MAPILLARY).is_some();
        // A level-15 tile with lines and no photos: the photos are a level finer.
        let dense = self.panoramax.shared_snapshot().is_some_and(|snapshot| {
            snapshot
                .tiles
                .iter()
                .any(|tile| tile.photos.is_empty() && !tile.paths.is_empty())
        });
        self.panoramax
            .update(runtime, enabled, view, repaint.clone());
        self.panoramax_fine
            .update(runtime, enabled && dense, view, repaint.clone());
        self.mapillary
            .update(runtime, enabled && keyed, view, repaint);
    }

    /// Loads the photos on Wikimedia Commons around the view.
    pub fn update_commons(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        view: crate::ViewQuery,
        repaint: impl Fn() + Send + Sync + Clone + 'static,
    ) {
        self.commons.update(runtime, enabled, view, repaint);
    }

    /// Those photos, while they are asked for.
    pub fn commons(&self) -> Option<Arc<PhotoSnapshot>> {
        self.commons.shared_snapshot()
    }

    /// What the wiki has of a view from `altitude_km`.
    pub fn commons_status(&self, altitude_km: f64) -> crate::vector_tiles::LayerStatus {
        crate::vector_tiles::LayerStatus::of(
            MAX_ALTITUDE_KM,
            altitude_km,
            self.commons.error(),
            self.commons.loading(),
        )
    }

    /// The user's own photos.
    pub fn own(&self) -> Option<Arc<PhotoSnapshot>> {
        own::snapshot()
    }

    fn layers(&self) -> [&TiledLayer<PhotoTile>; 3] {
        [&self.panoramax, &self.panoramax_fine, &self.mapillary]
    }

    /// The tiles to draw, per service; the same snapshots while they do not change.
    pub fn shared_snapshots(&self) -> Vec<Arc<PhotoSnapshot>> {
        self.layers()
            .into_iter()
            .filter_map(TiledLayer::shared_snapshot)
            .collect()
    }

    pub fn loading(&self) -> bool {
        self.layers().into_iter().any(TiledLayer::loading)
    }

    /// The last error of either service.
    pub fn error(&self) -> Option<String> {
        self.layers().into_iter().find_map(TiledLayer::error)
    }

    /// What they have of a view from `altitude_km`.
    pub fn status(&self, altitude_km: f64) -> crate::vector_tiles::LayerStatus {
        crate::vector_tiles::LayerStatus::of(
            MAX_ALTITUDE_KM,
            altitude_km,
            self.error(),
            self.loading(),
        )
    }
}

/// The points of `layer` inside the tile, as photos made by `photo` from the feature's
/// index and its place.
fn points(
    key: TileKey,
    layer: &mvt::Layer,
    mut photo: impl FnMut(&mvt::Feature, f64, f64) -> Option<Photo>,
) -> Vec<Photo> {
    let extent = f64::from(layer.extent.max(1));
    let inside = |&(x, y): &(f64, f64)| (0.0..extent).contains(&x) && (0.0..extent).contains(&y);
    let mut photos = Vec::new();
    'features: for feature in &layer.features {
        if feature.kind != GeomType::Point {
            continue;
        }
        for point in feature.parts.iter().flatten().copied().filter(inside) {
            if photos.len() >= MAX_READ_PER_TILE {
                break 'features;
            }
            let (lat, lon) = key.point(point.0 / extent, point.1 / extent);
            photos.extend(photo(feature, lat, lon));
        }
    }
    thinned(photos)
}

/// One photo per [`THIN_CELL_M`] square: a 360° photo before a flat one, then the
/// newest; at most [`MAX_PHOTOS_PER_TILE`].
fn thinned(photos: Vec<Photo>) -> Vec<Photo> {
    let Some(first) = photos.first() else {
        return photos;
    };
    let metres_per_lon = METRES_PER_DEGREE * first.lat.to_radians().cos().max(1e-6);
    let cell = |photo: &Photo| {
        (
            (photo.lon * metres_per_lon / THIN_CELL_M).floor() as i64,
            (photo.lat * METRES_PER_DEGREE / THIN_CELL_M).floor() as i64,
        )
    };
    let better = |a: &Photo, b: &Photo| (a.panorama, a.taken_ms) > (b.panorama, b.taken_ms);
    let mut kept: std::collections::HashMap<(i64, i64), Photo> =
        std::collections::HashMap::with_capacity(photos.len().min(MAX_PHOTOS_PER_TILE));
    for photo in photos {
        match kept.entry(cell(&photo)) {
            std::collections::hash_map::Entry::Occupied(mut held) => {
                if better(&photo, held.get()) {
                    held.insert(photo);
                }
            }
            std::collections::hash_map::Entry::Vacant(free) => {
                free.insert(photo);
            }
        }
    }
    let mut photos: Vec<Photo> = kept.into_values().collect();
    // The same order whatever the map's: by place.
    photos.sort_by(|a, b| a.lat.total_cmp(&b.lat).then(a.lon.total_cmp(&b.lon)));
    photos.truncate(MAX_PHOTOS_PER_TILE);
    photos.shrink_to_fit();
    photos
}

/// A text or number tag as text (ids come as either).
fn id_tag(layer: &mvt::Layer, feature: &mvt::Feature, name: &str) -> Option<Arc<str>> {
    match layer.tag(feature, name)? {
        mvt::Value::Text(text) => Some(text.as_str().into()),
        mvt::Value::Number(number) if number.fract() == 0.0 && *number >= 0.0 => {
            Some(format!("{}", *number as u64).into())
        }
        _ => None,
    }
    .filter(|id: &Arc<str>| valid_id(id))
}

/// An id that can be put into an address as it is: letters, digits and dashes.
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// A heading in degrees from north, when it is one.
fn heading(value: Option<f64>) -> Option<f32> {
    value
        .filter(|degrees| degrees.is_finite() && (0.0..=360.0).contains(degrees))
        .map(|degrees| degrees as f32)
}

/// A Panoramax tile (`/api/map/2`, layer `pictures`): id, `ts` (`2023-09-15
/// 11:13:51+00`), `heading`, `type` (`flat` or `equirectangular`).
pub(crate) fn decode_panoramax(key: TileKey, bytes: &[u8]) -> Option<PhotoTile> {
    let layers = mvt::decode(bytes, |name| name == "pictures" || name == "sequences")?;
    let photos: Vec<Photo> = layers
        .iter()
        .filter(|layer| layer.name == "pictures")
        .flat_map(|layer| {
            points(key, layer, |feature, lat, lon| {
                Some(Photo {
                    source: PhotoSource::Panoramax,
                    id: id_tag(layer, feature, "id")?,
                    lat,
                    lon,
                    heading_deg: heading(
                        layer
                            .tag(feature, "heading")
                            .and_then(mvt::Value::as_number),
                    ),
                    panorama: layer.tag(feature, "type").and_then(mvt::Value::as_text)
                        == Some("equirectangular"),
                    taken_ms: layer
                        .tag(feature, "ts")
                        .and_then(mvt::Value::as_text)
                        .and_then(panoramax_time),
                })
            })
        })
        .collect();
    let paths = if photos.is_empty() {
        layers
            .iter()
            .filter(|layer| layer.name == "sequences")
            .flat_map(|layer| lines(key, layer))
            .collect()
    } else {
        Vec::new()
    };
    Some(PhotoTile { photos, paths })
}

/// The lines of `layer` as places, each at most [`MAX_PATH_POINTS`] long; at most
/// [`MAX_PATHS_PER_TILE`].
fn lines(key: TileKey, layer: &mvt::Layer) -> Vec<Vec<(f64, f64)>> {
    let extent = f64::from(layer.extent.max(1));
    layer
        .features
        .iter()
        .filter(|feature| feature.kind == GeomType::Line)
        .flat_map(|feature| &feature.parts)
        .filter(|part| part.len() >= 2)
        .take(MAX_PATHS_PER_TILE)
        .map(|part| {
            // A point every few metres at most: the line is a hint, not a survey.
            let mut path: Vec<(f64, f64)> = Vec::new();
            for (index, &(x, y)) in part.iter().enumerate() {
                let (lat, lon) = key.point(x / extent, y / extent);
                let last = index + 1 == part.len();
                let apart = path.last().is_none_or(|&(held_lat, held_lon)| {
                    let east = (lon - held_lon) * held_lat.to_radians().cos();
                    (lat - held_lat).hypot(east) * METRES_PER_DEGREE >= THIN_CELL_M
                });
                if (apart || last) && path.len() < MAX_PATH_POINTS {
                    path.push((lat, lon));
                }
            }
            straightened(&path)
        })
        .filter(|path| path.len() >= 2)
        .collect()
}

/// `path` without the points that lie on the way between others (within
/// `STRAIGHT_WITHIN_M`): a drive has one every few metres, and a dense city's tiles held
/// 190,000 of them, projected again on every frame. No piece gets longer than
/// `STRAIGHT_MAX_M`, so a line still follows the relief.
fn straightened(path: &[(f64, f64)]) -> Vec<(f64, f64)> {
    straightened_within(path, STRAIGHT_WITHIN_M, STRAIGHT_MAX_M)
}

/// [`straightened`] within so many metres, in pieces of at most `longest_m`.
fn straightened_within(path: &[(f64, f64)], within_m: f64, longest_m: f64) -> Vec<(f64, f64)> {
    let Some(&(first_lat, _)) = path.first() else {
        return Vec::new();
    };
    let across = first_lat.to_radians().cos();
    let metres =
        |(lat, lon): (f64, f64)| (lon * across * METRES_PER_DEGREE, lat * METRES_PER_DEGREE);
    let mut kept = vec![path[0]];
    let mut spans = vec![(0, path.len() - 1)];
    while let Some((start, end)) = spans.pop() {
        let (from, to) = (metres(path[start]), metres(path[end]));
        let (east, north) = (to.0 - from.0, to.1 - from.1);
        let length = east.hypot(north);
        let farthest = (start + 1..end)
            .map(|index| {
                let at = metres(path[index]);
                let (x, y) = (at.0 - from.0, at.1 - from.1);
                let along = ((x * east + y * north) / (length * length).max(1e-9)).clamp(0.0, 1.0);
                (index, (x - along * east).hypot(y - along * north))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let split = match farthest {
            Some((index, off)) if off > within_m => Some(index),
            Some(_) if length > longest_m => Some(start.midpoint(end)),
            _ => None,
        };
        match split {
            // The first half is looked at first: the points come in order.
            Some(split) => spans.extend([(split, end), (start, split)]),
            None => kept.push(path[end]),
        }
    }
    kept
}

/// `2023-09-15 11:13:51+00` (or with `T`, minutes in the offset, fractions) in Unix ms.
fn panoramax_time(text: &str) -> Option<i64> {
    let text = text.trim().replacen(' ', "T", 1);
    ["%Y-%m-%dT%H:%M:%S%.f%#z", "%Y-%m-%dT%H:%M:%S%#z"]
        .iter()
        .find_map(|format| chrono::DateTime::parse_from_str(&text, format).ok())
        .map(|time| time.timestamp_millis())
}

/// A Mapillary coverage tile (layer `image`): `id`, `captured_at` (Unix ms),
/// `compass_angle`, `is_pano`.
pub(crate) fn decode_mapillary(key: TileKey, bytes: &[u8]) -> Option<PhotoTile> {
    let layers = mvt::decode(bytes, |name| name == "image")?;
    let photos = layers
        .iter()
        .flat_map(|layer| {
            points(key, layer, |feature, lat, lon| {
                let number = |name| layer.tag(feature, name).and_then(mvt::Value::as_number);
                Some(Photo {
                    source: PhotoSource::Mapillary,
                    id: id_tag(layer, feature, "id")?,
                    lat,
                    lon,
                    heading_deg: heading(number("compass_angle")),
                    panorama: number("is_pano").is_some_and(|pano| pano > 0.0),
                    taken_ms: number("captured_at")
                        .filter(|ms| ms.is_finite() && *ms > 0.0)
                        .map(|ms| ms as i64),
                })
            })
        })
        .collect();
    Some(PhotoTile {
        photos,
        paths: Vec::new(),
    })
}

/// A picture as RGBA pixels, row by row.
#[derive(Clone)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl From<image::RgbaImage> for Picture {
    fn from(image: image::RgbaImage) -> Self {
        Self {
            width: image.width(),
            height: image.height(),
            rgba: image.into_raw(),
        }
    }
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}×{})", self.width, self.height)
    }
}

/// A picked photo, with what its service says of it.
#[derive(Debug)]
pub struct PhotoDetails {
    pub picture: Picture,
    /// Where it is had sharper than `picture`.
    pub sharp: Option<Sharp>,
    /// Who took or shared it, as the service names them.
    pub author: Option<String>,
    pub licence: String,
    /// How much a flat photo takes in along its longer side (degrees), when known.
    pub field_deg: Option<f32>,
    /// The photo as its service describes it: a neighbour stepped to comes with only
    /// its id.
    pub photo: Photo,
    /// The photos taken before and after it on the same drive or walk.
    pub previous: Option<Photo>,
    pub next: Option<Photo>,
    /// Photos around it, as far as its service told along with it: the ways on do not
    /// wait for the map's tiles, which are large where photos are many.
    pub near: Vec<Photo>,
}

/// What a service says of a photo (`PhotoDetails` without its picture).
#[derive(Debug, PartialEq)]
struct Found {
    address: String,
    sharp: Option<Sharp>,
    author: Option<String>,
    licence: String,
    field_deg: Option<f32>,
    photo: Photo,
    previous: Option<Photo>,
    next: Option<Photo>,
}

/// A picked photo's details, fetched in the background (by default: none coming).
#[derive(Default)]
pub struct PhotoPick {
    arrived: Arc<std::sync::Mutex<Arrived>>,
}

type Arrived = Option<Result<Arc<PhotoDetails>, crate::Error>>;

impl PhotoPick {
    /// Starts fetching `photo`; `repaint` is called when it is done, either way.
    pub fn start(
        runtime: &crate::runtime::ServiceRuntime,
        photo: Photo,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let arrived: Arc<std::sync::Mutex<Arrived>> = Arc::default();
        let slot = Arc::clone(&arrived);
        runtime.spawn(async move {
            let result = recent::or_fetch(photo).await;
            if let Err(error) = &result {
                crate::log_line!("A street-level photo did not load: {error}");
            }
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(result);
            }
            repaint();
        });
        Self { arrived }
    }

    /// The details once they have arrived, handed over once.
    pub fn take(&self) -> Option<Result<Arc<PhotoDetails>, crate::Error>> {
        self.arrived.lock().ok()?.take()
    }
}

/// Fetches a picked photo and its author and licence.
async fn details(photo: Photo) -> Result<PhotoDetails, crate::Error> {
    if !valid_id(&photo.id) {
        return Err(crate::Error::msg("not a photo id"));
    }
    if photo.source == PhotoSource::Own {
        return own_details(photo).await;
    }
    let client = crate::http::client(crate::http::Policy::StreetPhotos)?;
    let json = |address: String| {
        let client = client.clone();
        async move {
            let address = crate::keys::fill(&address)?;
            let bytes = crate::http::body(client.get(&address), MAX_DETAILS_BYTES)
                .await
                .map_err(crate::keys::redact_error)?;
            crate::http::parse_json(bytes).await
        }
    };
    let mut near = Vec::new();
    let found = match photo.source {
        PhotoSource::Panoramax => {
            let found = json(format!(
                "https://api.panoramax.xyz/api/search?ids={}",
                photo.id
            ))
            .await?;
            panoramax_details(&found, &photo)
                .ok_or_else(|| crate::Error::msg("Panoramax does not know this photo"))?
        }
        PhotoSource::Mapillary => {
            let found = json(format!(
                "https://graph.mapillary.com/{}?fields=thumb_2048_url,thumb_original_url,creator,sequence,computed_geometry,geometry,computed_compass_angle,compass_angle,camera_type,camera_parameters,captured_at&access_token={{key:mapillary}}",
                photo.id
            ))
            .await?;
            let sequence = found
                .get("sequence")
                .and_then(serde_json::Value::as_str)
                .filter(|id| valid_id(id))
                .map(str::to_owned);
            let mut found = mapillary_details(&found, &photo)
                .ok_or_else(|| crate::Error::msg("Mapillary does not know this photo"))?;
            // What is around it is a bonus: without it the photo still shows.
            let ids = async {
                let sequence = sequence?;
                json(format!(
                    "https://graph.mapillary.com/image_ids?sequence_id={sequence}&access_token={{key:mapillary}}"
                ))
                .await
                .ok()
            };
            let (ids, around) = tokio::join!(ids, json(mapillary_around(&found.photo)));
            if let Ok(around) = around {
                near = dates::mapillary(&around);
            }
            let (previous, next) =
                ids.map_or((None, None), |ids| mapillary_neighbours(&ids, &found.photo));
            // They come without their places: a way on needs one.
            let placed = |id: Option<Arc<str>>| {
                let known = near.iter().find(|photo| Some(&photo.id) == id.as_ref());
                let known = known.cloned();
                let json = &json;
                async move {
                    if known.is_some() {
                        return known;
                    }
                    let found = json(mapillary_image(&id?)).await.ok()?;
                    dates::mapillary_photo(&found)
                }
            };
            (found.previous, found.next) = tokio::join!(placed(previous), placed(next));
            found
        }
        PhotoSource::Own => return own_details(photo).await,
        PhotoSource::Commons => {
            let found = json(commons::address(&photo.id)).await?;
            commons::details(&found, &photo)
                .ok_or_else(|| crate::Error::msg("Wikimedia Commons does not have this photo"))?
        }
    };
    let bytes = crate::http::body(client.get(&found.address), MAX_PICTURE_BYTES).await?;
    let picture = crate::cpu::run(crate::cpu::Service::Files, move || picture(&bytes)).await?;
    Ok(PhotoDetails {
        picture,
        sharp: found.sharp,
        author: found.author,
        licence: found.licence,
        field_deg: found.field_deg,
        photo: found.photo,
        previous: found.previous,
        next: found.next,
        near,
    })
}

/// One of the user's own photos, from its file.
async fn own_details(photo: Photo) -> Result<PhotoDetails, crate::Error> {
    if let Some(known) = standing::known(&photo.id) {
        return standing::details(photo, known).await;
    }
    let own = own::get(&photo.id).ok_or_else(|| crate::Error::msg("no such photo"))?;
    let path = own.path.clone();
    let picture = crate::cpu::run(crate::cpu::Service::Files, move || {
        picture(&std::fs::read(path)?)
    })
    .await?;
    let (previous, next) = own::neighbours(&photo);
    Ok(PhotoDetails {
        picture,
        sharp: Some(Sharp::File { path: own.path }),
        author: None,
        licence: String::new(),
        field_deg: None,
        photo,
        previous,
        next,
        near: Vec::new(),
    })
}

/// A photo of `source` known by its id and place alone (a neighbour to step to).
fn neighbour(source: PhotoSource, id: &str, (lat, lon): (f64, f64)) -> Option<Photo> {
    valid_id(id).then(|| Photo {
        source,
        id: id.into(),
        lat,
        lon,
        heading_deg: None,
        panorama: false,
        taken_ms: None,
    })
}

/// A GeoJSON point's place (latitude, longitude).
fn place(geometry: Option<&serde_json::Value>) -> Option<(f64, f64)> {
    let at = |index: usize| geometry?.get("coordinates")?.get(index)?.as_f64();
    let (lon, lat) = (at(0)?, at(1)?);
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some((lat, lon))
}

/// How far around a photo Mapillary is asked for others (metres), and for how many.
const MAPILLARY_AROUND_M: f64 = 40.0;
const MAX_MAPILLARY_AROUND: usize = 400;

/// The address of Mapillary's photos around `photo`.
fn mapillary_around(photo: &Photo) -> String {
    let up = MAPILLARY_AROUND_M / METRES_PER_DEGREE;
    let aside = up / photo.lat.to_radians().cos().max(0.01);
    let (lat, lon) = (photo.lat, photo.lon);
    dates::mapillary_images(
        [lon - aside, lat - up, lon + aside, lat + up],
        MAX_MAPILLARY_AROUND,
    )
}

/// The address of one of Mapillary's photos: where it is, and how it looks.
fn mapillary_image(id: &str) -> String {
    format!(
        "https://graph.mapillary.com/{id}?fields={}&access_token={{key:mapillary}}",
        dates::MAPILLARY_FIELDS
    )
}

/// The ids before and after `photo` in a Mapillary sequence's list.
fn mapillary_neighbours(
    ids: &serde_json::Value,
    photo: &Photo,
) -> (Option<Arc<str>>, Option<Arc<str>>) {
    let ids: Vec<&str> = ids
        .get("data")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|image| image.get("id")?.as_str())
        .collect();
    let Some(at) = ids.iter().position(|id| *id == &*photo.id) else {
        return (None, None);
    };
    let known = |index: Option<usize>| {
        let id = *ids.get(index?)?;
        valid_id(id).then(|| id.into())
    };
    (known(at.checked_sub(1)), known(Some(at + 1)))
}

/// From a Panoramax search answer: the standard-size picture's address, the names
/// of its producers (the account, and the camera's owner when the account is a
/// service), and its licence.
fn panoramax_details(found: &serde_json::Value, asked: &Photo) -> Option<Found> {
    let feature = found.get("features")?.get(0)?;
    let assets = feature.get("assets")?;
    let address = ["sd", "hd"]
        .iter()
        .find_map(|size| assets.get(size)?.get("href")?.as_str())?
        .to_owned();
    if !address.starts_with("https://") {
        return None;
    }
    let names: Vec<&str> = feature
        .get("providers")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|provider| provider.get("name")?.as_str())
        .filter(|name| !name.trim().is_empty())
        .collect();
    let licence = feature
        .get("properties")
        .and_then(|properties| properties.get("license")?.as_str())
        .map_or_else(|| "?".to_owned(), |licence| licence.replace('-', " "))
        // SPDX's "CC BY SA 4.0" reads "CC BY-SA 4.0".
        .replace("BY SA", "BY-SA")
        .replace("BY NC", "BY-NC");
    let property = |name: &str| feature.get("properties")?.get(name);
    let mut photo = asked.clone();
    if let Some((lat, lon)) = place(feature.get("geometry")) {
        (photo.lat, photo.lon) = (lat, lon);
    }
    photo.heading_deg =
        heading(property("view:azimuth").and_then(serde_json::Value::as_f64)).or(photo.heading_deg);
    let field =
        property("pers:interior_orientation").and_then(|lens| lens.get("field_of_view")?.as_f64());
    if let Some(field) = field {
        photo.panorama = field >= 360.0;
    }
    photo.taken_ms = property("datetime")
        .and_then(serde_json::Value::as_str)
        .and_then(panoramax_time)
        .or(photo.taken_ms);
    // STAC's links to the item before and after it in its sequence.
    let linked = |rel: &str| {
        let link = feature
            .get("links")?
            .as_array()?
            .iter()
            .find(|link| link.get("rel").and_then(serde_json::Value::as_str) == Some(rel))?;
        neighbour(
            asked.source,
            link.get("id")?.as_str()?,
            place(link.get("geometry"))?,
        )
    };
    // A flat photo's original comes in one; a 360° one in pieces.
    let original = || {
        let address = assets.get("hd")?.get("href")?.as_str()?;
        (address.starts_with("https://") && !photo.panorama).then(|| Sharp::Whole {
            address: address.to_owned(),
        })
    };
    Some(Found {
        sharp: Sharp::from_stac(feature).or_else(original),
        address,
        author: (!names.is_empty()).then(|| names.join(", ")),
        licence,
        previous: linked("prev"),
        next: linked("next"),
        field_deg: field.and_then(flat_field),
        photo,
    })
}

/// From Mapillary's answer: the picture's address, its creator, the licence.
fn mapillary_details(found: &serde_json::Value, asked: &Photo) -> Option<Found> {
    let address = found.get("thumb_2048_url")?.as_str()?.to_owned();
    if !address.starts_with("https://") {
        return None;
    }
    let author = found
        .get("creator")
        .and_then(|creator| creator.get("username")?.as_str())
        .map(str::to_owned);
    let number = |name: &str| found.get(name).and_then(serde_json::Value::as_f64);
    let mut photo = asked.clone();
    if let Some((lat, lon)) =
        place(found.get("computed_geometry")).or_else(|| place(found.get("geometry")))
    {
        (photo.lat, photo.lon) = (lat, lon);
    }
    photo.heading_deg =
        heading(number("computed_compass_angle").or(number("compass_angle"))).or(photo.heading_deg);
    if let Some(camera) = found.get("camera_type").and_then(serde_json::Value::as_str) {
        photo.panorama = matches!(camera, "spherical" | "equirectangular");
    }
    photo.taken_ms = found
        .get("captured_at")
        .and_then(serde_json::Value::as_i64)
        .or(photo.taken_ms);
    let sharp = found
        .get("thumb_original_url")
        .and_then(serde_json::Value::as_str)
        .filter(|address| address.starts_with("https://"))
        .map(|address| Sharp::Whole {
            address: address.to_owned(),
        });
    Some(Found {
        address,
        sharp,
        author,
        licence: MAPILLARY_LICENCE.to_owned(),
        // The first is the focal length, as a share of the picture's longer side.
        field_deg: found
            .get("camera_parameters")
            .and_then(|parameters| parameters.get(0)?.as_f64())
            .filter(|_| !photo.panorama)
            .and_then(|focal| flat_field(2.0 * (0.5 / focal).atan().to_degrees())),
        photo,
        previous: None,
        next: None,
    })
}

/// An angle a flat photo can take in.
fn flat_field(degrees: f64) -> Option<f32> {
    (10.0..=150.0).contains(&degrees).then_some(degrees as f32)
}

/// A JPEG (or PNG, WebP) as RGBA pixels, scaled down to [`MAX_PICTURE_SIDE`].
fn picture(bytes: &[u8]) -> Result<Picture, crate::Error> {
    // Within the size limit of every untrusted picture: the address comes from any
    // server of the federation (audit 2026-12-01). A 360° photo is at most a world's
    // picture.
    let image = crate::bounded::image(bytes, crate::bounded::ImageLimit::WORLD)?;
    Ok(within(image, MAX_PICTURE_SIDE).to_rgba8().into())
}

/// `image`, scaled down where its longer side is over `side` pixels.
fn within(image: image::DynamicImage, side: u32) -> image::DynamicImage {
    if image.width().max(image.height()) > side {
        image.resize(side, side, image::imageops::FilterType::Triangle)
    } else {
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mvt::encode::{TestFeature, TestValue, layer, tile};

    const KEY: TileKey = TileKey {
        z: 15,
        x: 17387,
        y: 10973,
    };

    #[test]
    fn panoramax_tiles_give_each_photo_its_place_heading_and_time() {
        let features = [
            TestFeature {
                tags: vec![
                    (
                        "id",
                        TestValue::Text("03b71596-f48a-460c-aafe-162edb8dd6a4"),
                    ),
                    ("ts", TestValue::Text("2023-09-15 11:13:51+00")),
                    ("heading", TestValue::Int(36)),
                    ("type", TestValue::Text("flat")),
                ],
                kind: 1,
                parts: vec![vec![(2048, 1024)]],
            },
            TestFeature {
                tags: vec![
                    (
                        "id",
                        TestValue::Text("21152a0e-4a15-46a3-8cd4-7ac8cdef9240"),
                    ),
                    ("type", TestValue::Text("equirectangular")),
                ],
                kind: 1,
                parts: vec![vec![(100, 100)]],
            },
            // An id that could not go into an address, and a photo in the buffer.
            TestFeature {
                tags: vec![("id", TestValue::Text("../../x"))],
                kind: 1,
                parts: vec![vec![(200, 200)]],
            },
            TestFeature {
                tags: vec![("id", TestValue::Text("abc"))],
                kind: 1,
                parts: vec![vec![(-20, 200)]],
            },
        ];
        let bytes = tile(&[layer("pictures", 4096, &features)]);
        let photos = decode_panoramax(KEY, &bytes).unwrap().photos;
        assert_eq!(photos.len(), 2);
        let (lat, lon) = KEY.point(0.5, 0.25);
        assert!((photos[0].lat - lat).abs() < 1e-9 && (photos[0].lon - lon).abs() < 1e-9);
        assert_eq!(photos[0].heading_deg, Some(36.0));
        assert!(!photos[0].panorama);
        assert_eq!(photos[0].taken_ms, Some(1_694_776_431_000));
        assert!(photos[1].panorama);
        assert_eq!(photos[1].heading_deg, None);
        assert_eq!(
            photos[0].page(),
            "https://api.panoramax.xyz/?focus=pic&pic=03b71596-f48a-460c-aafe-162edb8dd6a4"
        );
        // An empty answer is an empty tile.
        assert!(decode_panoramax(KEY, &[]).unwrap().photos.is_empty());
    }

    #[test]
    fn a_dense_panoramax_tile_shows_its_lines_and_a_low_view_takes_the_finest() {
        let line = [TestFeature {
            tags: vec![("id", TestValue::Text("73e58c8c"))],
            kind: 2,
            parts: vec![vec![(0, 0), (4096, 2048)]],
        }];
        let point = [TestFeature {
            tags: vec![("id", TestValue::Text("abc"))],
            kind: 1,
            parts: vec![vec![(10, 10)]],
        }];
        // Paris at level 15: lines alone.
        let dense = decode_panoramax(KEY, &tile(&[layer("sequences", 4096, &line)])).unwrap();
        assert!(dense.photos.is_empty());
        assert_eq!(
            dense.paths,
            vec![vec![KEY.point(0.0, 0.0), KEY.point(1.0, 0.5)]]
        );
        // A drive with a point every metre and one corner: its ends and the corner.
        let street = (0..400).map(|step| (step, 0));
        let corner = [TestFeature {
            tags: Vec::new(),
            kind: 2,
            parts: vec![street.chain((0..400).map(|step| (400, step))).collect()],
        }];
        let bytes = tile(&[layer("sequences", 4096, &corner)]);
        let path = decode_panoramax(KEY, &bytes).unwrap().paths.remove(0);
        // 400 units of a 770 m tile's 4096 are about 75 m, thinned to one every 8 m.
        assert!((3..=5).contains(&path.len()), "{}", path.len());
        assert_eq!(path[0], KEY.point(0.0, 0.0));
        // A long straight street keeps a point every so often, for the relief.
        let long = [TestFeature {
            tags: Vec::new(),
            kind: 2,
            parts: vec![(0..4096).map(|step| (step, 0)).collect()],
        }];
        let bytes = tile(&[layer("sequences", 4096, &long)]);
        let path = decode_panoramax(KEY, &bytes).unwrap().paths.remove(0);
        assert!((7..=12).contains(&path.len()), "{}", path.len());
        // With photos, their lines are not kept.
        let sparse = decode_panoramax(
            KEY,
            &tile(&[
                layer("sequences", 4096, &line),
                layer("pictures", 4096, &point),
            ]),
        )
        .unwrap();
        assert_eq!((sparse.photos.len(), sparse.paths.len()), (1, 0));
        // Its finest tiles: the 25 nearest the view at most, however low and tilted.
        for (altitude_km, tilt_deg) in [(0.1, 0.0), (0.3, 60.0), (1.0, 75.0)] {
            let at = crate::ViewQuery {
                latitude: 48.857,
                longitude: 2.352,
                altitude_km,
                tilt_deg,
                heading_deg: 0.0,
            };
            let (zoom, tiles) = crate::vector_tiles::wanted(
                &PANORAMAX_FINE,
                crate::vector_tiles::View { at, floor: 17 },
            );
            assert_eq!(zoom, 17);
            assert!((9..=25 + 12).contains(&tiles.len()), "{}", tiles.len());
        }
    }

    #[test]
    fn mapillary_tiles_take_numeric_ids_and_their_capture_time() {
        let features = [TestFeature {
            tags: vec![
                ("id", TestValue::Int(498_763_468_214_164)),
                ("captured_at", TestValue::Int(1_694_776_431_000)),
                ("compass_angle", TestValue::Int(270)),
                ("is_pano", TestValue::Int(1)),
            ],
            kind: 1,
            parts: vec![vec![(10, 10)]],
        }];
        let bytes = tile(&[layer("image", 4096, &features)]);
        let key = TileKey {
            z: 14,
            x: KEY.x / 2,
            y: KEY.y / 2,
        };
        let photos = decode_mapillary(key, &bytes).unwrap().photos;
        assert_eq!(photos.len(), 1);
        assert_eq!(&*photos[0].id, "498763468214164");
        assert_eq!(photos[0].heading_deg, Some(270.0));
        assert!(photos[0].panorama);
        assert_eq!(photos[0].taken_ms, Some(1_694_776_431_000));
        assert_eq!(
            photos[0].page(),
            "https://www.mapillary.com/app/?pKey=498763468214164"
        );
    }

    #[test]
    fn photos_a_few_metres_apart_are_thinned_to_the_best() {
        let photo = |lat: f64, panorama: bool, taken_ms: i64| Photo {
            source: PhotoSource::Mapillary,
            id: format!("{taken_ms}").into(),
            lat,
            lon: 11.0,
            heading_deg: None,
            panorama,
            taken_ms: Some(taken_ms),
        };
        // 1 m apart: one kept, the 360° one; then the newest of two flat ones; and
        // one 50 m away on its own.
        let step = 1.0 / METRES_PER_DEGREE;
        let kept = thinned(vec![
            photo(50.0 + 0.5 * step, false, 3),
            photo(50.0 + 1.5 * step, true, 1),
            photo(50.0 + 20.5 * step, false, 1),
            photo(50.0 + 21.5 * step, false, 2),
            photo(50.0 + 50.5 * step, false, 1),
        ]);
        let ids: Vec<&str> = kept.iter().map(|photo| &*photo.id).collect();
        assert_eq!(ids, ["1", "2", "1"]);
        assert!(kept[0].panorama);
    }

    fn asked(source: PhotoSource, id: &str) -> Photo {
        neighbour(source, id, (0.0, 0.0)).unwrap()
    }

    #[test]
    fn details_name_the_picture_its_producers_licence_and_neighbours() {
        // As api.panoramax.xyz answered on 22 Dec 2026, shortened.
        let found = serde_json::json!({"features": [{
            "geometry": {"type": "Point", "coordinates": [2.354798, 48.854787]},
            "assets": {
                "sd": {"href": "https://panoramax.mapcomplete.org/derivatives/a/sd.jpg"},
                "hd": {"href": "https://panoramax.mapcomplete.org/permanent/a.jpg"}
            },
            "links": [
                {"rel": "license", "href": "https://creativecommons.org/licenses/by-sa/4.0/"},
                {"rel": "prev", "id": "3e0a8d5a-b221",
                 "geometry": {"type": "Point", "coordinates": [2.35464, 48.85486]}},
                {"rel": "next", "id": "../../etc",
                 "geometry": {"type": "Point", "coordinates": [2.354826, 48.85476]}}
            ],
            "providers": [{"name": "mapcomplete"}, {"name": "5R-MFT"}],
            "properties": {"license": "CC-BY-SA-4.0", "view:azimuth": 135,
                "datetime": "2024-05-01T10:00:00+00:00",
                "pers:interior_orientation": {"field_of_view": 360}}
        }]});
        let details =
            panoramax_details(&found, &asked(PhotoSource::Panoramax, "37f6c5a0")).unwrap();
        assert_eq!(
            details.address,
            "https://panoramax.mapcomplete.org/derivatives/a/sd.jpg"
        );
        assert_eq!(details.author.as_deref(), Some("mapcomplete, 5R-MFT"));
        assert_eq!(details.licence, "CC BY-SA 4.0");
        let photo = &details.photo;
        assert_eq!((photo.lat, photo.lon), (48.854787, 2.354798));
        assert_eq!((photo.heading_deg, photo.panorama), (Some(135.0), true));
        assert!(photo.taken_ms.is_some());
        let previous = details.previous.unwrap();
        assert_eq!((&*previous.id, previous.lat), ("3e0a8d5a-b221", 48.85486));
        // An id that is none is not stepped to.
        assert_eq!(details.next, None);

        let found = serde_json::json!({
            "thumb_2048_url": "https://scontent.example/x.jpg",
            "creator": {"username": "someone", "id": "1"},
            "computed_geometry": {"type": "Point", "coordinates": [7.0, 50.0]},
            "computed_compass_angle": 90.0, "camera_type": "spherical",
            "camera_parameters": [0.5, 0.0, 0.0],
            "captured_at": 1_700_000_000_000_i64
        });
        let details = mapillary_details(&found, &asked(PhotoSource::Mapillary, "2")).unwrap();
        assert_eq!(details.author.as_deref(), Some("someone"));
        assert_eq!(details.licence, MAPILLARY_LICENCE);
        assert_eq!((details.photo.lat, details.photo.lon), (50.0, 7.0));
        assert!(details.photo.panorama);
        assert_eq!(details.field_deg, None);
        // Half the longer side away from the lens: a quarter turn.
        let mut flat = found.clone();
        flat["camera_type"] = "perspective".into();
        let flat = mapillary_details(&flat, &asked(PhotoSource::Mapillary, "2")).unwrap();
        assert!((flat.field_deg.unwrap() - 90.0).abs() < 1e-3);
        let ids = serde_json::json!({"data": [{"id": "1"}, {"id": "2"}, {"id": "3"}]});
        let (previous, next) = mapillary_neighbours(&ids, &details.photo);
        assert_eq!((&*previous.unwrap(), &*next.unwrap()), ("1", "3"));
        let (first, _) = mapillary_neighbours(&ids, &asked(PhotoSource::Mapillary, "1"));
        assert_eq!(first, None);
        // A picture's address that is not HTTPS is refused.
        assert_eq!(
            mapillary_details(
                &serde_json::json!({"thumb_2048_url": "file:///etc/passwd"}),
                &asked(PhotoSource::Mapillary, "2")
            ),
            None
        );
    }

    #[test]
    fn large_pictures_are_scaled_down() {
        let mut bytes = Vec::new();
        image::RgbImage::new(4096, 2048)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        let picture = picture(&bytes).unwrap();
        assert_eq!((picture.width, picture.height), (2048, 1024));
        assert_eq!(picture.rgba.len(), 2048 * 1024 * 4);
    }

    #[test]
    fn a_mapillary_key_goes_only_to_mapillary() {
        crate::keys::set(crate::keys::MAPILLARY, "secret");
        assert!(crate::keys::fill("https://example.com/?access_token={key:mapillary}").is_err());
        assert!(
            crate::keys::fill(
                "https://tiles.mapillary.com/maps/vtp/mly1_public/2/14/1/2?access_token={key:mapillary}"
            )
            .is_ok_and(|address| address.ends_with("access_token=secret"))
        );
    }

    /// Mapillary's own answers (`MAPILLARY_APP_TOKEN` set while building): a photo in each
    /// of a few towns, and the ways on from it.
    #[tokio::test]
    #[ignore = "manual: asks Mapillary with the app's key"]
    async fn mapillary_ways_live() {
        let mut without = Vec::new();
        for (town, lat, lon) in [
            ("Jena", 50.9271, 11.5892),
            ("Munich", 48.1372, 11.5756),
            ("Berlin", 52.5163, 13.3777),
            ("Amsterdam", 52.3731, 4.8926),
        ] {
            let address = mapillary_around(&Photo {
                lat,
                lon,
                ..asked(PhotoSource::Mapillary, "1")
            });
            let client = crate::http::client(crate::http::Policy::StreetPhotos).unwrap();
            let address = crate::keys::fill(&address).expect("a key");
            let answer = crate::http::body(client.get(&address), 8 << 20).await;
            let answer = answer.map_err(crate::keys::redact_error).unwrap();
            let photos = dates::mapillary(&serde_json::from_slice(&answer).unwrap());
            let round = photos.iter().find(|photo| photo.panorama);
            for photo in round.into_iter().chain(photos.iter().find(|p| !p.panorama)) {
                let details = details(photo.clone()).await.unwrap();
                let here = &details.photo;
                let near = walk::around(here, details.near.iter());
                let drive: Vec<&Photo> = details.previous.iter().chain(&details.next).collect();
                let ways = walk::ways(here, &near, &drive);
                let facing = walk::facing(here, details.previous.as_ref(), details.next.as_ref());
                println!(
                    "{town}: 360° {}, {} around, before and after {}, facing {facing:?}, ways {:?}",
                    here.panorama,
                    near.len(),
                    drive.len(),
                    ways.iter()
                        .map(|way| (way.bearing_deg.round(), way.metres.round()))
                        .collect::<Vec<_>>()
                );
                if ways.is_empty() || facing.is_none() {
                    without.push((town, here.panorama));
                }
            }
        }
        assert!(without.len() < 3, "no way on from {without:?}");
    }
}
