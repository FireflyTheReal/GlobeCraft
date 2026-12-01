//! Street-level photos (D4, Julien 2026-11-29: "Both"): where photos were taken, from
//! Panoramax's federated catalogue (built in, no key; mostly CC BY-SA 4.0), and from
//! Mapillary once the user sets a key (Settings -> Keys). Both serve vector tiles of
//! their photos' places; a photo itself is fetched only when it is picked.
use crate::mvt::{self, GeomType};
use crate::tile_grid::TileKey;
use crate::vector_tiles::{Snapshot, Source, Spec, TiledLayer};
use std::sync::Arc;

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
/// The photos a tile keeps after thinning; a busier tile keeps the first.
const MAX_PHOTOS_PER_TILE: usize = 8_000;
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
}

impl PhotoSource {
    pub fn name(self) -> &'static str {
        match self {
            Self::Panoramax => "Panoramax",
            Self::Mapillary => "Mapillary",
        }
    }
}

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
    /// The photo on its service's own web page.
    pub fn page(&self) -> String {
        match self.source {
            PhotoSource::Panoramax => {
                format!("https://api.panoramax.xyz/?focus=pic&pic={}", self.id)
            }
            PhotoSource::Mapillary => format!("https://www.mapillary.com/app/?pKey={}", self.id),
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
}

impl Default for PhotoTiles {
    fn default() -> Self {
        Self {
            panoramax: TiledLayer::with_spec(&PANORAMAX),
            panoramax_fine: TiledLayer::with_spec(&PANORAMAX_FINE),
            mapillary: TiledLayer::with_spec(&MAPILLARY),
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
            path
        })
        .filter(|path| path.len() >= 2)
        .collect()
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
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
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
    /// Who took or shared it, as the service names them.
    pub author: Option<String>,
    pub licence: String,
}

/// A picked photo's details, fetched in the background (by default: none coming).
#[derive(Default)]
pub struct PhotoPick {
    arrived: Arc<std::sync::Mutex<Arrived>>,
}

type Arrived = Option<Result<PhotoDetails, crate::Error>>;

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
            let result = details(photo).await;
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
    pub fn take(&self) -> Option<Result<PhotoDetails, crate::Error>> {
        self.arrived.lock().ok()?.take()
    }
}

/// Fetches a picked photo and its author and licence.
async fn details(photo: Photo) -> Result<PhotoDetails, crate::Error> {
    if !valid_id(&photo.id) {
        return Err(crate::Error::msg("not a photo id"));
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
    let (address, author, licence) = match photo.source {
        PhotoSource::Panoramax => {
            let found = json(format!(
                "https://api.panoramax.xyz/api/search?ids={}",
                photo.id
            ))
            .await?;
            panoramax_details(&found)
                .ok_or_else(|| crate::Error::msg("Panoramax does not know this photo"))?
        }
        PhotoSource::Mapillary => {
            let found = json(format!(
                "https://graph.mapillary.com/{}?fields=thumb_2048_url,creator&access_token={{key:mapillary}}",
                photo.id
            ))
            .await?;
            mapillary_details(&found)
                .ok_or_else(|| crate::Error::msg("Mapillary does not know this photo"))?
        }
    };
    let bytes = crate::http::body(client.get(&address), MAX_PICTURE_BYTES).await?;
    let picture = crate::cpu::run(crate::cpu::Service::Files, move || picture(&bytes)).await?;
    Ok(PhotoDetails {
        picture,
        author,
        licence,
    })
}

/// From a Panoramax search answer: the standard-size picture's address, the names
/// of its producers (the account, and the camera's owner when the account is a
/// service), and its licence.
fn panoramax_details(found: &serde_json::Value) -> Option<(String, Option<String>, String)> {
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
    Some((
        address,
        (!names.is_empty()).then(|| names.join(", ")),
        licence,
    ))
}

/// From Mapillary's answer: the picture's address, its creator, the licence.
fn mapillary_details(found: &serde_json::Value) -> Option<(String, Option<String>, String)> {
    let address = found.get("thumb_2048_url")?.as_str()?.to_owned();
    if !address.starts_with("https://") {
        return None;
    }
    let author = found
        .get("creator")
        .and_then(|creator| creator.get("username")?.as_str())
        .map(str::to_owned);
    Some((address, author, MAPILLARY_LICENCE.to_owned()))
}

/// A JPEG (or PNG, WebP) as RGBA pixels, scaled down to [`MAX_PICTURE_SIDE`].
fn picture(bytes: &[u8]) -> Result<Picture, crate::Error> {
    // Within the size limit of every untrusted picture: the address comes from any
    // server of the federation (audit 2026-12-01). A 360° photo is at most a world's
    // picture.
    let mut image = crate::bounded::image(bytes, crate::bounded::ImageLimit::WORLD)?;
    if image.width().max(image.height()) > MAX_PICTURE_SIDE {
        image = image.resize(
            MAX_PICTURE_SIDE,
            MAX_PICTURE_SIDE,
            image::imageops::FilterType::Triangle,
        );
    }
    let rgba = image.to_rgba8();
    Ok(Picture {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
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
        // Points a metre apart are thinned to one every 8 m.
        let close = [TestFeature {
            tags: Vec::new(),
            kind: 2,
            parts: vec![(0..400).map(|step| (step, 0)).collect()],
        }];
        let thinned = decode_panoramax(KEY, &tile(&[layer("sequences", 4096, &close)])).unwrap();
        // 400 units of a 770 m tile's 4096 are about 75 m.
        assert!(
            (9..=12).contains(&thinned.paths[0].len()),
            "{}",
            thinned.paths[0].len()
        );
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

    #[test]
    fn details_name_the_picture_its_producers_and_licence() {
        let found = serde_json::json!({"features": [{
            "assets": {
                "sd": {"href": "https://panoramax.mapcomplete.org/derivatives/a/sd.jpg"},
                "hd": {"href": "https://panoramax.mapcomplete.org/permanent/a.jpg"}
            },
            "providers": [{"name": "mapcomplete"}, {"name": "5R-MFT"}],
            "properties": {"license": "CC-BY-SA-4.0"}
        }]});
        assert_eq!(
            panoramax_details(&found),
            Some((
                "https://panoramax.mapcomplete.org/derivatives/a/sd.jpg".to_owned(),
                Some("mapcomplete, 5R-MFT".to_owned()),
                "CC BY-SA 4.0".to_owned()
            ))
        );
        let found = serde_json::json!({
            "thumb_2048_url": "https://scontent.example/x.jpg",
            "creator": {"username": "someone", "id": "1"}
        });
        assert_eq!(
            mapillary_details(&found),
            Some((
                "https://scontent.example/x.jpg".to_owned(),
                Some("someone".to_owned()),
                MAPILLARY_LICENCE.to_owned()
            ))
        );
        // A picture's address that is not HTTPS is refused.
        assert_eq!(
            mapillary_details(&serde_json::json!({"thumb_2048_url": "file:///etc/passwd"})),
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
}
