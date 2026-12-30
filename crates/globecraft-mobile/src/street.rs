//! Street view: a street-level photo to look around in and to walk on from. The host
//! says where it looks and draws what comes back: the photo as triangles with their
//! places in its pictures, its sharper pieces as they arrive, and the arrows on the
//! street. Taps and steps go on to the next photo here.
use crate::Globe;
use emath::{Pos2, Rect, Vec2};
use globecraft_core::math::wrap_lon;
use globecraft_data::ViewQuery;
use globecraft_data::runtime::ServiceRuntime;
use globecraft_data::street_photos::dates::{Dates, day};
use globecraft_data::street_photos::near::NearPick;
use globecraft_data::street_photos::walk::{self, Way};
use globecraft_data::street_photos::{
    self, Photo, PhotoDetails, PhotoPick, PhotoSource, PhotoTiles, Picture, Piece, SharpPhoto,
};
use globecraft_render::panorama::{self, Look, ground};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The photos around are read for a view this high over the one shown (km), about so
/// many of whose tiles matter.
const TILES_FROM_KM: f64 = 0.12;
/// Sharper pieces are asked for once a photo has shown this long, so walking on fast
/// does not fetch them; a photo that comes whole later, unless one zooms in.
const PIECES_AFTER: Duration = Duration::from_millis(250);
const WHOLE_AFTER: Duration = Duration::from_millis(1_500);
const WHOLE_BELOW_DEG: f64 = 60.0;
/// They are asked for when a screen pixel is smaller than this share of the picture's.
const SOFT: f64 = 0.9;
/// Pieces the host holds: about twice what a view shows.
const MAX_HELD_PIECES: usize = 24;
/// The photo ahead is fetched before it is asked for after this long, when it lies
/// within this angle of where one looks (degrees).
const AHEAD_AFTER: Duration = Duration::from_millis(400);
const AHEAD_WITHIN_DEG: f64 = 50.0;
/// The number of the whole picture among the pieces.
const WHOLE: i32 = -1;

/// Where the host looks, and how large it shows it.
#[derive(Clone, Copy)]
pub struct Seen {
    /// Degrees right of the picture's middle, up from the horizon, and from top to
    /// bottom of the view.
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub field_deg: f64,
    pub width: f32,
    pub height: f32,
}

impl Seen {
    fn look(self) -> Look {
        Look {
            yaw_deg: self.yaw_deg,
            pitch_deg: self.pitch_deg,
            field_deg: self.field_deg,
        }
    }

    fn rect(self) -> Rect {
        Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(self.width.max(1.0), self.height.max(1.0)),
        )
    }
}

/// The photo shown and what is known of it.
struct Shown {
    details: Arc<PhotoDetails>,
    since: Instant,
    sharp: Option<SharpPhoto>,
    /// The pieces the host holds, each with the look it was last seen in.
    held: BTreeMap<Piece, u64>,
    /// Pieces that arrived and that the host has not taken yet.
    fresh: BTreeMap<Piece, Picture>,
    looks: u64,
    near: Vec<Photo>,
    dates: Option<Dates>,
}

impl Shown {
    fn new(details: Arc<PhotoDetails>) -> Self {
        Self {
            sharp: details.sharp.clone().map(SharpPhoto::new),
            details,
            since: Instant::now(),
            held: BTreeMap::new(),
            fresh: BTreeMap::new(),
            looks: 0,
            near: Vec::new(),
            dates: None,
        }
    }

    fn photo(&self) -> &Photo {
        &self.details.photo
    }

    fn ways(&self) -> Vec<Way> {
        let same_drive: Vec<&Photo> = (self.details.previous.iter())
            .chain(&self.details.next)
            .collect();
        walk::ways(self.photo(), &self.near, &same_drive)
    }

    /// Asks for the sharper pieces `seen` shows and does not have, the middle first.
    fn sharpen(&mut self, runtime: &ServiceRuntime, seen: Seen) {
        let Some(sharp) = &self.sharp else {
            return;
        };
        for (piece, picture) in sharp.take() {
            self.held.insert(piece, self.looks);
            self.fresh.insert(piece, picture);
        }
        let zoomed_in = seen.field_deg <= WHOLE_BELOW_DEG;
        let picture_px = f64::from(self.details.picture.width) / 360.0;
        let soft = picture_px < f64::from(seen.height) / seen.field_deg * SOFT;
        let wait = if sharp.whole() && !zoomed_in {
            WHOLE_AFTER
        } else {
            PIECES_AFTER
        };
        if !soft || self.since.elapsed() < wait {
            return;
        }
        let Some(grid) = sharp.grid() else {
            sharp.fetch_whole(runtime, || {});
            return;
        };
        let (look, rect) = (seen.look(), seen.rect());
        let middle = Pos2::new(
            (look.yaw_deg / 360.0 + 0.5).rem_euclid(1.0) as f32,
            (0.5 - look.pitch_deg / 180.0) as f32,
        );
        let mut wanted: Vec<(f32, Piece)> = Vec::new();
        for piece in panorama::pieces(grid) {
            let part = panorama::part(grid, piece);
            if panorama::mesh(look, rect, part).1.is_empty() {
                continue;
            }
            if let Some(seen_in) = self.held.get_mut(&piece) {
                *seen_in = self.looks;
                continue;
            }
            // Nearest first, across the seam too.
            let mut aside = part.center() - middle;
            aside.x -= aside.x.round();
            wanted.push((aside.length(), piece));
        }
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
        let wanted: Vec<Piece> = wanted.into_iter().map(|(_, piece)| piece).collect();
        sharp.want(runtime, &wanted, || {});
    }

    /// Lets go of the pieces not seen for longest once there are too many.
    fn forget(&mut self) {
        let Some(sharp) = &self.sharp else {
            return;
        };
        if self.held.len() <= MAX_HELD_PIECES {
            return;
        }
        let mut oldest: Vec<(u64, Piece)> = self
            .held
            .iter()
            .map(|(piece, look)| (*look, *piece))
            .collect();
        oldest.sort_unstable();
        let dropped: BTreeSet<Piece> = oldest[..self.held.len() - MAX_HELD_PIECES]
            .iter()
            .filter(|(look, _)| look + 1 < self.looks)
            .map(|(_, piece)| *piece)
            .collect();
        self.held.retain(|piece, _| !dropped.contains(piece));
        self.fresh.retain(|piece, _| !dropped.contains(piece));
        sharp.forget(&dropped);
    }
}

/// Street view while it is open.
#[derive(Default)]
pub(crate) struct Street {
    tiles: PhotoTiles,
    /// The photo nearest to a place is looked for.
    finding: Option<NearPick>,
    /// The next photo is on its way.
    coming: Option<PhotoPick>,
    shown: Option<Shown>,
    /// What went wrong last: "none" (no photos here) or the error.
    trouble: Option<String>,
    /// Counts the photos shown: the host takes the picture again when it changes.
    revision: u32,
}

/// A piece's number for the host: its place row after row.
fn number(piece: Piece, columns: u32) -> i32 {
    (piece.1 * columns + piece.0) as i32
}

impl Street {
    fn show(&mut self, runtime: &ServiceRuntime, photo: Photo) {
        self.trouble = None;
        self.coming = Some(PhotoPick::start(runtime, photo, || {}));
    }

    /// Takes what has arrived, and reads the photos around.
    fn update(&mut self, runtime: &ServiceRuntime) {
        if let Some(found) = self.finding.as_ref().and_then(NearPick::take) {
            self.finding = None;
            match found {
                Ok(Some(photo)) => self.show(runtime, photo),
                Ok(None) => self.trouble = Some("none".into()),
                Err(error) => self.trouble = Some(error.to_string()),
            }
        }
        if let Some(arrived) = self.coming.as_ref().and_then(PhotoPick::take) {
            self.coming = None;
            match arrived {
                Ok(details) => {
                    let mut shown = Shown::new(details);
                    // The other days of a spot stay known on that spot.
                    if let Some(before) = self.shown.take()
                        && before.photo().id == shown.photo().id
                    {
                        shown.dates = before.dates;
                    }
                    self.shown = Some(shown);
                    self.revision += 1;
                }
                Err(error) => self.trouble = Some(error.to_string()),
            }
        }
        let Some(shown) = &mut self.shown else {
            return;
        };
        let photo = shown.details.photo.clone();
        let view = ViewQuery {
            latitude: photo.lat,
            longitude: photo.lon,
            altitude_km: TILES_FROM_KM,
            tilt_deg: 0.0,
            heading_deg: 0.0,
        };
        self.tiles.update(runtime, true, view, || {});
        let snapshots = self.tiles.shared_snapshots();
        let photos = (snapshots.iter())
            .flat_map(|snapshot| &snapshot.tiles)
            .flat_map(|tile| &tile.photos);
        shown.near = walk::around(&photo, photos);
    }

    /// Goes on to `photo`, unless one is on its way.
    fn go(&mut self, runtime: &ServiceRuntime, photo: Option<Photo>) -> bool {
        match photo.filter(|_| self.coming.is_none()) {
            Some(photo) => {
                self.show(runtime, photo);
                true
            }
            None => false,
        }
    }
}

impl Globe {
    /// Opens street view at the photo nearest to a place, or at the one the photos'
    /// layer shows there under `id`.
    pub fn open_street(&mut self, lat: f64, lon: f64, id: &str) -> bool {
        if !(lat.abs() <= 85.0 && lon.is_finite()) {
            return false;
        }
        let lon = wrap_lon(lon);
        let mut street = Street::default();
        let known = self.extras.photos();
        let picked = known
            .iter()
            .find(|photo| *photo.id == *id && !id.is_empty());
        match picked.cloned() {
            Some(photo) => street.show(&self.runtime, photo),
            None => street.finding = Some(NearPick::start(&self.runtime, (lat, lon), || {})),
        }
        self.street = Some(street);
        true
    }

    pub fn close_street(&mut self) {
        self.street = None;
        street_photos::forget_recent();
    }

    /// What street view shows now: `{"revision", "busy", "trouble", "photo": {…}}`.
    pub fn street_state(&mut self) -> Option<Value> {
        let street = self.street.as_mut()?;
        street.update(&self.runtime);
        let photo = street.shown.as_ref().map(|shown| {
            let photo = shown.photo();
            json!({
                "source": photo.source.name(),
                "mapillary": photo.source == PhotoSource::Mapillary,
                "page": photo.page(),
                "lat": photo.lat,
                "lon": photo.lon,
                "heading": photo.heading_deg,
                "round": photo.panorama,
                "day": day(photo),
                "author": shown.details.author,
                "licence": shown.details.licence,
                "previous": shown.details.previous.is_some(),
                "next": shown.details.next.is_some(),
            })
        });
        Some(json!({
            "revision": street.revision,
            "busy": street.finding.is_some() || street.coming.is_some(),
            "trouble": street.trouble,
            "photo": photo,
        }))
    }

    /// A picture as Android's colours, after its width and height: the whole photo
    /// (-1), or a sharper piece, handed over once.
    pub fn street_picture(&mut self, piece: i32) -> Vec<i32> {
        let Some(shown) = self
            .street
            .as_mut()
            .and_then(|street| street.shown.as_mut())
        else {
            return Vec::new();
        };
        let columns = (shown.sharp.as_ref())
            .and_then(SharpPhoto::grid)
            .map(|grid| grid.columns);
        let taken;
        let picture = if piece == WHOLE {
            &shown.details.picture
        } else {
            let Some(at) = columns.filter(|_| piece >= 0).map(|columns| {
                let piece = piece as u32;
                (piece % columns, piece / columns)
            }) else {
                return Vec::new();
            };
            let Some(picture) = shown.fresh.remove(&at) else {
                return Vec::new();
            };
            taken = picture;
            &taken
        };
        let mut out = Vec::with_capacity(2 + picture.rgba.len() / 4);
        out.extend([picture.width as i32, picture.height as i32]);
        let pixels = picture.rgba.as_chunks::<4>().0.iter();
        out.extend(pixels.map(|&[r, g, b, a]| i32::from_be_bytes([a, r, g, b])));
        out
    }

    /// Asks for what `seen` needs, and tells the pieces the host should hold: each
    /// one's number, and whether it is new to it (1) or not (0).
    pub fn street_pieces(&mut self, seen: Seen) -> Vec<i32> {
        let Some(shown) = self
            .street
            .as_mut()
            .and_then(|street| street.shown.as_mut())
        else {
            return Vec::new();
        };
        if !shown.photo().panorama {
            return Vec::new();
        }
        shown.looks += 1;
        shown.sharpen(&self.runtime, seen);
        if let Some(heading) = shown.photo().heading_deg
            && shown.since.elapsed() >= AHEAD_AFTER
            && let Some(ahead) = (shown.ways().into_iter())
                .map(|way| {
                    (
                        walk::apart(way.bearing_deg, f64::from(heading) + seen.yaw_deg),
                        way,
                    )
                })
                .filter(|(aside, _)| *aside <= AHEAD_WITHIN_DEG)
                .min_by(|a, b| a.0.total_cmp(&b.0))
        {
            street_photos::prefetch(&self.runtime, &ahead.1.photo);
        }
        shown.forget();
        let Some(grid) = shown.sharp.as_ref().and_then(SharpPhoto::grid) else {
            return Vec::new();
        };
        (shown.held.keys())
            .flat_map(|piece| {
                let fresh = i32::from(shown.fresh.contains_key(piece));
                [number(*piece, grid.columns), fresh]
            })
            .collect()
    }

    /// The photo (-1) or one of its pieces as `seen` shows it: triangles, first all
    /// their corners on the screen (x, y), then the corners' places in the picture (0 to
    /// 1 across and down). Empty out of view.
    pub fn street_mesh(&self, piece: i32, seen: Seen) -> Vec<f32> {
        let Some(shown) = self
            .street
            .as_ref()
            .and_then(|street| street.shown.as_ref())
        else {
            return Vec::new();
        };
        let part = if piece == WHOLE {
            panorama::WHOLE
        } else {
            let Some(grid) = shown.sharp.as_ref().and_then(SharpPhoto::grid) else {
                return Vec::new();
            };
            let Ok(piece) = u32::try_from(piece) else {
                return Vec::new();
            };
            let at = (piece % grid.columns, piece / grid.columns);
            panorama::part(grid, at)
        };
        let (corners, triangles) = panorama::mesh(seen.look(), seen.rect(), part);
        let mut out = Vec::with_capacity(triangles.len() * 4);
        let corner = |index: &u32| corners[*index as usize];
        out.extend(
            triangles
                .iter()
                .map(corner)
                .flat_map(|(at, _)| [at.x, at.y]),
        );
        out.extend(triangles.iter().map(corner).flat_map(|(_, place)| place));
        out
    }

    /// The arrows on the street, six corners (x, y) each.
    pub fn street_arrows(&self, seen: Seen) -> Vec<f32> {
        let arrows = self.arrows(seen);
        arrows
            .iter()
            .flat_map(|(_, corners)| corners)
            .flat_map(|at| [at.x, at.y])
            .collect()
    }

    fn arrows(&self, seen: Seen) -> Vec<(Way, ground::Corners)> {
        let shown = self
            .street
            .as_ref()
            .and_then(|street| street.shown.as_ref());
        let Some((shown, heading)) = shown.and_then(|shown| {
            let photo = shown.photo();
            Some((
                shown,
                f64::from(photo.heading_deg.filter(|_| photo.panorama)?),
            ))
        }) else {
            return Vec::new();
        };
        (shown.ways().into_iter())
            .filter_map(|way| {
                let corners = ground::arrow(seen.look(), seen.rect(), way.bearing_deg - heading)?;
                Some((way, corners))
            })
            .collect()
    }

    /// A tap on the photo: along an arrow, or to the point of the street under it.
    /// An arrow within `reach` of it is meant. Whether there is a photo to go to.
    pub fn tap_street(&mut self, seen: Seen, x: f32, y: f32, reach: f32) -> bool {
        let at = Pos2::new(x, y);
        let meant = (self.arrows(seen).into_iter())
            .find(|(_, corners)| ground::means(corners, at, reach))
            .map(|(way, _)| way.photo);
        let Some(street) = &mut self.street else {
            return false;
        };
        let to = meant.or_else(|| {
            let shown = street.shown.as_ref()?;
            let photo = shown.photo();
            let heading = f64::from(photo.heading_deg.filter(|_| photo.panorama)?);
            let (yaw_deg, pitch_deg) = seen.look().toward(seen.rect(), at);
            let metres = ground::street(pitch_deg)?;
            Some(walk::toward(photo, &shown.near, yaw_deg + heading, metres)?.photo)
        });
        street.go(&self.runtime, to)
    }

    /// To the photo taken before or after the one shown.
    pub fn step_street(&mut self, forward: bool) -> bool {
        let Some(street) = &mut self.street else {
            return false;
        };
        let to = street.shown.as_ref().and_then(|shown| {
            let details = &shown.details;
            if forward {
                details.next.clone()
            } else {
                details.previous.clone()
            }
        });
        street.go(&self.runtime, to)
    }

    /// The days there are photos of the same spot from, newest first; with `date`, on
    /// to that day's.
    pub fn street_dates(&mut self, date: Option<&str>) -> Value {
        let Some(street) = &mut self.street else {
            return Value::Null;
        };
        let Some(shown) = &mut street.shown else {
            return Value::Null;
        };
        let photo = shown.details.photo.clone();
        let dates = shown
            .dates
            .get_or_insert_with(|| Dates::start(&self.runtime, photo, || {}));
        match (dates.get(), date) {
            (None, _) => json!({ "loading": true }),
            (Some(Err(error)), _) => {
                // Asked for again the next time.
                shown.dates = None;
                json!({ "error": error })
            }
            (Some(Ok(photos)), None) => {
                json!({ "days": photos.iter().filter_map(day).collect::<Vec<_>>() })
            }
            (Some(Ok(photos)), Some(date)) => {
                let photo =
                    (photos.into_iter()).find(|photo| day(photo).is_some_and(|day| day == date));
                json!({ "ok": street.go(&self.runtime, photo) })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_data::street_photos::Grid;

    fn photo(id: &str, north_m: f64) -> Photo {
        Photo {
            source: PhotoSource::Panoramax,
            id: id.into(),
            lat: 48.0 + north_m / globecraft_core::METERS_PER_DEGREE,
            lon: 11.0,
            heading_deg: Some(90.0),
            panorama: true,
            taken_ms: None,
        }
    }

    #[test]
    fn a_photo_is_looked_at_and_its_arrow_is_touched() {
        let dir = std::env::temp_dir().join(format!("gc-street-{}", std::process::id()));
        let mut globe = Globe::new(dir, 4 << 30, "en").unwrap();
        // Looking north in a photo whose middle looks east.
        let seen = Seen {
            yaw_deg: -90.0,
            pitch_deg: 0.0,
            field_deg: 88.0,
            width: 400.0,
            height: 800.0,
        };
        assert!(globe.street_mesh(WHOLE, seen).is_empty());
        assert!(!globe.open_street(f64::NAN, 0.0, ""));
        let details = PhotoDetails {
            picture: Picture {
                width: 2,
                height: 1,
                rgba: vec![1, 2, 3, 255, 4, 5, 6, 255],
            },
            sharp: None,
            author: None,
            licence: "CC0".into(),
            photo: photo("here", 0.0),
            previous: None,
            next: Some(photo("north", 10.0)),
        };
        globe.street = Some(Street {
            shown: Some(Shown::new(Arc::new(details))),
            ..Street::default()
        });
        assert_eq!(
            globe.street_picture(WHOLE),
            [2, 1, 0xff01_0203_u32 as i32, 0xff04_0506_u32 as i32]
        );
        // Triangles: six numbers of corners for each, and as many of places.
        let mesh = globe.street_mesh(WHOLE, seen);
        assert!(!mesh.is_empty() && mesh.len().is_multiple_of(12));
        assert!(
            mesh[mesh.len() / 2..]
                .iter()
                .all(|at| (0.0..=1.0).contains(at))
        );
        // One way, straight ahead; its arrow is meant by a touch on it.
        let arrow = globe.street_arrows(seen);
        assert_eq!(arrow.len(), 12);
        assert!((arrow[0] - 200.0).abs() < 1.0 && arrow[1] > 400.0);
        assert!(!globe.tap_street(seen, 200.0, 20.0, 20.0));
        assert!(globe.tap_street(seen, arrow[0], arrow[1] + 5.0, 20.0));
        // One on its way, the next touch waits.
        assert!(!globe.step_street(true));
    }

    #[test]
    fn a_piece_has_one_number() {
        let grid = Grid {
            columns: 8,
            rows: 4,
        };
        let numbers: Vec<i32> = panorama::pieces(grid)
            .map(|piece| number(piece, grid.columns))
            .collect();
        assert_eq!(numbers, (0..32).collect::<Vec<_>>());
    }
}
