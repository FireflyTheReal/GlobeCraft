//! One's own photos on the map: files on this computer, placed by what the camera wrote
//! into them (its GPS place, the way it looked, the time) or by hand. They stay where they
//! are; only the list of them is kept (`own-street-photos.json` beside the settings).
use super::{Photo, PhotoSnapshot, PhotoSource, PhotoTile};
use exif::{In, Tag, Value};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// A photo's file is at most this large, and so many are kept.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_PHOTOS: usize = 5_000;
/// The camera's notes on an all-round photo (Google's GPano) stand near the file's start.
const NOTES_WITHIN_BYTES: usize = 512 * 1024;
/// An all-round picture is twice as wide as high, to within this share, and at least so
/// wide: a cropped ordinary one can be too.
const ROUND_SIDES: std::ops::RangeInclusive<f64> = 1.98..=2.02;
const ROUND_LEAST_PX: u32 = 2_000;
/// The photos before and after one lie within this distance and time of it.
const SAME_WALK_M: f64 = 250.0;
const SAME_WALK_MS: i64 = 15 * 60 * 1000;

/// One of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnPhoto {
    pub id: String,
    pub path: PathBuf,
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub heading_deg: Option<f32>,
    #[serde(default)]
    pub panorama: bool,
    #[serde(default)]
    pub taken_ms: Option<i64>,
    /// Its place was given by hand: the file has none.
    #[serde(default)]
    pub placed: bool,
    /// Its page on Panoramax, once it was sent there.
    #[serde(default)]
    pub sent: Option<String>,
}

impl OwnPhoto {
    /// The file's name.
    pub fn title(&self) -> String {
        let name = self.path.file_name().unwrap_or(self.path.as_os_str());
        name.to_string_lossy().into_owned()
    }

    fn photo(&self) -> Photo {
        Photo {
            source: PhotoSource::Own,
            id: self.id.as_str().into(),
            lat: self.lat,
            lon: self.lon,
            heading_deg: self.heading_deg,
            panorama: self.panorama,
            taken_ms: self.taken_ms,
        }
    }
}

/// What a photo's file says of itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Said {
    pub place: Option<(f64, f64)>,
    pub heading_deg: Option<f32>,
    pub panorama: bool,
    pub taken_ms: Option<i64>,
}

/// Reads what the camera wrote into the picture `bytes`.
pub fn said(bytes: &[u8]) -> Result<Said, crate::Error> {
    let (width, height) = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_dimensions()?;
    let mut said = Said::default();
    if let Ok(notes) = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)) {
        said.place = place(&notes);
        said.heading_deg = number(&notes, Tag::GPSImgDirection)
            .filter(|degrees| (0.0..=360.0).contains(degrees))
            .map(|degrees| degrees as f32);
        said.taken_ms = taken_ms(&notes);
    }
    let start = &bytes[..bytes.len().min(NOTES_WITHIN_BYTES)];
    let round = f64::from(width) / f64::from(height.max(1));
    said.panorama = note(start, "GPano:ProjectionType").map_or_else(
        || ROUND_SIDES.contains(&round) && width >= ROUND_LEAST_PX,
        |kind| kind.eq_ignore_ascii_case("equirectangular"),
    );
    if said.panorama
        && let Some(heading) = note(start, "GPano:PoseHeadingDegrees")
            .and_then(|degrees| degrees.parse::<f32>().ok())
            .filter(|degrees| degrees.is_finite())
    {
        said.heading_deg = Some(heading.rem_euclid(360.0));
    }
    Ok(said)
}

/// The value of an XMP note, written `name="value"` or `<name>value</name>`.
fn note(bytes: &[u8], name: &str) -> Option<String> {
    let at = bytes
        .windows(name.len())
        .position(|window| window == name.as_bytes())?;
    let rest = &bytes[at + name.len()..];
    let rest = &rest[..rest.len().min(120)];
    let begin = rest.iter().position(|&b| b == b'"' || b == b'>')?;
    let value = &rest[begin + 1..];
    let end = value.iter().position(|&b| b == b'"' || b == b'<')?;
    Some(String::from_utf8_lossy(&value[..end]).trim().to_owned())
}

fn number(notes: &exif::Exif, tag: Tag) -> Option<f64> {
    match &notes.get_field(tag, In::PRIMARY)?.value {
        Value::Rational(values) => values.first().map(|value| value.to_f64()),
        _ => None,
    }
    .filter(|value| value.is_finite())
}

fn text(notes: &exif::Exif, tag: Tag) -> Option<String> {
    match &notes.get_field(tag, In::PRIMARY)?.value {
        Value::Ascii(lines) => {
            let line = String::from_utf8_lossy(lines.first()?);
            Some(line.trim_matches(['\0', ' ']).to_owned())
        }
        _ => None,
    }
}

fn place(notes: &exif::Exif) -> Option<(f64, f64)> {
    let angle = |tag: Tag, side: Tag, other: char| {
        let Value::Rational(parts) = &notes.get_field(tag, In::PRIMARY)?.value else {
            return None;
        };
        let part = |index: usize| parts.get(index).map_or(0.0, |part| part.to_f64());
        let degrees = part(0) + part(1) / 60.0 + part(2) / 3600.0;
        let turned = text(notes, side)?.starts_with(other);
        Some(if turned { -degrees } else { degrees })
    };
    let lat = angle(Tag::GPSLatitude, Tag::GPSLatitudeRef, 'S')?;
    let lon = angle(Tag::GPSLongitude, Tag::GPSLongitudeRef, 'W')?;
    // Cameras without a fix write zeros.
    let known = lat.abs() <= 90.0 && lon.abs() <= 180.0 && (lat, lon) != (0.0, 0.0);
    known.then_some((lat, lon))
}

fn taken_ms(notes: &exif::Exif) -> Option<i64> {
    let local = text(notes, Tag::DateTimeOriginal)?;
    let local = chrono::NaiveDateTime::parse_from_str(&local, "%Y:%m:%d %H:%M:%S").ok()?;
    let offset = text(notes, Tag::OffsetTimeOriginal)
        .and_then(|offset| offset.parse::<chrono::FixedOffset>().ok());
    let time = match offset {
        Some(offset) => local
            .and_local_timezone(offset)
            .single()?
            .timestamp_millis(),
        None => local.and_utc().timestamp_millis(),
    };
    Some(time)
}

#[derive(Default)]
struct Kept {
    photos: Vec<OwnPhoto>,
    /// The same ones as the map reads them.
    snapshot: Option<Arc<PhotoSnapshot>>,
}

impl Kept {
    fn changed(&mut self) {
        self.snapshot = (!self.photos.is_empty()).then(|| {
            Arc::new(PhotoSnapshot {
                tiles: vec![Arc::new(PhotoTile {
                    photos: self.photos.iter().map(OwnPhoto::photo).collect(),
                    paths: Vec::new(),
                })],
                zoom: 0,
                fades: Vec::new(),
            })
        });
    }
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

fn list_file() -> PathBuf {
    crate::paths::config_dir().join("own-street-photos.json")
}

fn kept() -> MutexGuard<'static, Option<Kept>> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Works with the list, read from its file the first time.
fn with<T>(work: impl FnOnce(&mut Kept) -> T) -> T {
    let mut held = kept();
    let list = held.get_or_insert_with(|| {
        let photos = std::fs::read(list_file())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let mut list = Kept {
            photos,
            snapshot: None,
        };
        list.changed();
        list
    });
    work(list)
}

fn save(list: &mut Kept) -> Result<(), crate::Error> {
    list.changed();
    let bytes = serde_json::to_vec_pretty(&list.photos)?;
    Ok(crate::paths::write_atomic(&list_file(), &bytes, false)?)
}

/// All of them.
pub fn list() -> Vec<OwnPhoto> {
    with(|list| list.photos.clone())
}

pub fn get(id: &str) -> Option<OwnPhoto> {
    with(|list| list.photos.iter().find(|photo| photo.id == id).cloned())
}

/// As the map's photo layer reads them; the same one while nothing changes.
pub fn snapshot() -> Option<Arc<PhotoSnapshot>> {
    with(|list| list.snapshot.clone())
}

/// What became of the files added.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Added {
    /// Those on the map now.
    pub photos: Vec<OwnPhoto>,
    /// How many of them have no place of their own and stand at the one given.
    pub placed: usize,
    /// Files that are no photos, with what is wrong with them.
    pub refused: Vec<(PathBuf, String)>,
}

/// An id made of the file's path: the same file is one photo.
fn id_of(path: &Path) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    format!("own-{:016x}", hasher.finish())
}

fn read(path: &Path) -> Result<Vec<u8>, crate::Error> {
    if std::fs::metadata(path)?.len() > MAX_FILE_BYTES {
        return Err(crate::Error::msg("the picture is larger than 64 MB"));
    }
    Ok(std::fs::read(path)?)
}

/// Adds the pictures in `files`; one that does not know its place stands `at`. Reads the
/// files: not for the interface's own thread.
pub fn add(files: &[PathBuf], at: (f64, f64)) -> Result<Added, crate::Error> {
    let mut added = Added::default();
    for path in files {
        match read(path).and_then(|bytes| said(&bytes)) {
            Ok(said) => {
                let (lat, lon) = said.place.unwrap_or(at);
                added.placed += usize::from(said.place.is_none());
                added.photos.push(OwnPhoto {
                    id: id_of(path),
                    path: path.clone(),
                    lat,
                    lon,
                    heading_deg: said.heading_deg,
                    panorama: said.panorama,
                    taken_ms: said.taken_ms,
                    placed: said.place.is_none(),
                    sent: None,
                });
            }
            Err(error) => added.refused.push((path.clone(), error.to_string())),
        }
    }
    with(|list| {
        for photo in &added.photos {
            list.photos.retain(|known| known.id != photo.id);
            if list.photos.len() < MAX_PHOTOS {
                list.photos.push(photo.clone());
            }
        }
        save(list)
    })?;
    Ok(added)
}

/// Changes one of them; `None` when there is none such.
fn change(id: &str, change: impl FnOnce(&mut OwnPhoto)) -> Result<Option<OwnPhoto>, crate::Error> {
    with(|list| {
        let Some(photo) = list.photos.iter_mut().find(|photo| photo.id == id) else {
            return Ok(None);
        };
        change(photo);
        let photo = photo.clone();
        save(list)?;
        Ok(Some(photo))
    })
}

/// Puts one at a place, and turns it when `heading_deg` is given.
pub fn place_at(
    id: &str,
    (lat, lon): (f64, f64),
    heading_deg: Option<f32>,
) -> Result<Option<OwnPhoto>, crate::Error> {
    change(id, |photo| {
        (photo.lat, photo.lon, photo.placed) = (lat, lon, true);
        if let Some(heading) = heading_deg {
            photo.heading_deg = Some(heading.rem_euclid(360.0));
        }
    })
}

/// Notes the page of one that was sent to Panoramax.
pub fn sent(id: &str, page: &str) -> Result<Option<OwnPhoto>, crate::Error> {
    change(id, |photo| photo.sent = Some(page.to_owned()))
}

/// Takes one off the map; its file stays. Whether there was one.
pub fn remove(id: &str) -> Result<bool, crate::Error> {
    with(|list| {
        let before = list.photos.len();
        list.photos.retain(|photo| photo.id != id);
        let removed = list.photos.len() < before;
        if removed {
            save(list)?;
        }
        Ok(removed)
    })
}

/// The photos taken before and after `photo` on the same walk.
pub(super) fn neighbours(photo: &Photo) -> (Option<Photo>, Option<Photo>) {
    let Some(taken) = photo.taken_ms else {
        return (None, None);
    };
    let near = |other: &Photo| {
        let (east, north) = super::walk::offset(photo, other);
        other.id != photo.id && east.hypot(north) <= SAME_WALK_M
    };
    let mut walk: Vec<(i64, Photo)> = (list().iter())
        .map(OwnPhoto::photo)
        .filter(near)
        .filter_map(|other| Some((other.taken_ms? - taken, other)))
        .filter(|(apart, _)| apart.abs() <= SAME_WALK_MS && *apart != 0)
        .collect();
    walk.sort_by_key(|(apart, _)| *apart);
    let after = walk.iter().find(|(apart, _)| *apart > 0);
    let before = walk.iter().rev().find(|(apart, _)| *apart < 0);
    (
        before.map(|(_, photo)| photo.clone()),
        after.map(|(_, photo)| photo.clone()),
    )
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use exif::{Field, Rational, experimental::Writer};

    /// A picture with a camera's notes: at 48.5° N, 7.75° W, looking 123.5°.
    pub fn taken(width: u32, height: u32, xmp: &str) -> Vec<u8> {
        let ratio = |num, denom| Rational { num, denom };
        let field = |tag, value| Field {
            tag,
            ifd_num: In::PRIMARY,
            value,
        };
        let ascii = |text: &str| Value::Ascii(vec![text.as_bytes().to_vec()]);
        let fields = [
            field(Tag::DateTimeOriginal, ascii("2026:05:01 14:30:00")),
            field(Tag::OffsetTimeOriginal, ascii("+02:00")),
            field(Tag::GPSLatitudeRef, ascii("N")),
            field(
                Tag::GPSLatitude,
                Value::Rational(vec![ratio(48, 1), ratio(30, 1), ratio(0, 1)]),
            ),
            field(Tag::GPSLongitudeRef, ascii("W")),
            field(
                Tag::GPSLongitude,
                Value::Rational(vec![ratio(7, 1), ratio(45, 1), ratio(0, 1)]),
            ),
            field(Tag::GPSImgDirection, Value::Rational(vec![ratio(1235, 10)])),
        ];
        let mut writer = Writer::new();
        for field in &fields {
            writer.push_field(field);
        }
        let mut notes = Cursor::new(Vec::new());
        writer.write(&mut notes, false).unwrap();
        let picture = image::RgbImage::from_pixel(width, height, image::Rgb([90, 120, 160]));
        let mut jpeg = Cursor::new(Vec::new());
        picture
            .write_to(&mut jpeg, image::ImageFormat::Jpeg)
            .unwrap();
        let jpeg = jpeg.into_inner();
        let segment = |head: &[u8], body: &[u8]| {
            let length = (2 + head.len() + body.len()) as u16;
            let mut out = vec![0xFF, 0xE1];
            out.extend(length.to_be_bytes());
            out.extend(head);
            out.extend(body);
            out
        };
        let mut out = jpeg[..2].to_vec();
        out.extend(segment(b"Exif\0\0", &notes.into_inner()));
        if !xmp.is_empty() {
            out.extend(segment(b"http://ns.adobe.com/xap/1.0/\0", xmp.as_bytes()));
        }
        out.extend(&jpeg[2..]);
        out
    }

    #[test]
    fn a_photo_tells_its_place_its_direction_and_its_time() {
        let read = said(&taken(400, 300, "")).unwrap();
        assert_eq!(read.place, Some((48.5, -7.75)));
        assert_eq!(read.heading_deg, Some(123.5));
        assert!(!read.panorama);
        // 14:30 in summer time is 12:30 UTC.
        assert_eq!(read.taken_ms, Some(1_777_638_600_000));
        // An all-round one says so, and which way its middle looks.
        let xmp = r#"<rdf:Description GPano:ProjectionType="equirectangular"
            GPano:PoseHeadingDegrees="270.0"/>"#;
        let round = said(&taken(400, 200, xmp)).unwrap();
        assert!(round.panorama);
        assert_eq!(round.heading_deg, Some(270.0));
        // Without a word a large one twice as wide as high is one too.
        assert!(said(&taken(2_000, 1_000, "")).unwrap().panorama);
        assert!(said(b"no picture").is_err());
    }

    #[test]
    fn the_list_keeps_places_and_lets_go() {
        crate::paths::isolate_unless_named();
        let dir = std::env::temp_dir().join(format!("gc-own-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (placed, bare) = (dir.join("placed.jpg"), dir.join("bare.png"));
        std::fs::write(&placed, taken(400, 300, "")).unwrap();
        image::RgbImage::new(20, 10).save(&bare).unwrap();
        let files = [placed.clone(), bare, dir.join("missing.jpg")];
        let added = add(&files, (50.0, 11.0)).unwrap();
        assert_eq!(
            (added.photos.len(), added.placed, added.refused.len()),
            (2, 1, 1)
        );
        let bare = &added.photos[1];
        assert_eq!((bare.lat, bare.placed), (50.0, true));
        // Added again it is the same photo.
        add(&files[..1], (0.0, 0.0)).unwrap();
        let ids: Vec<String> = list().into_iter().map(|photo| photo.id).collect();
        assert_eq!(
            ids.iter().filter(|id| **id == added.photos[0].id).count(),
            1
        );
        let moved = place_at(&bare.id, (51.0, 12.0), Some(-90.0))
            .unwrap()
            .unwrap();
        assert_eq!((moved.lat, moved.heading_deg), (51.0, Some(270.0)));
        assert!(snapshot().unwrap().tiles[0].photos.len() >= 2);
        for photo in &added.photos {
            assert!(remove(&photo.id).unwrap());
        }
        assert!(placed.exists(), "the file stays");
        std::fs::remove_dir_all(dir).ok();
    }
}
