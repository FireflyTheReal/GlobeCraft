//! Street view: a street-level photo to look around in and to walk on from. The host
//! says where it looks and draws what comes back: the photo as triangles with their
//! places in its pictures, its sharper pieces as they arrive, and the arrows on the
//! street. Taps and steps go on to the next photo here.
mod aids;
mod drive;
mod eyes;
mod keep;
pub(crate) mod own;

pub use eyes::Head;

use crate::Globe;
use aids::{Measuring, Surroundings, Target};
use drive::Driving;
use emath::{Pos2, Rect, Vec2};
use globecraft_core::held::Held;
use globecraft_core::math::wrap_lon;
use globecraft_data::ViewQuery;
use globecraft_data::buildings::BuildingTiles;
use globecraft_data::poi::PoiTiles;
use globecraft_data::runtime::ServiceRuntime;
use globecraft_data::settings::street_view::StreetViewPreferences;
use globecraft_data::street_photos::coverage::{Coverage, Network};
use globecraft_data::street_photos::dates::{Dates, day};
use globecraft_data::street_photos::drive::{Drive, Route};
use globecraft_data::street_photos::filter::PhotoFilter;
use globecraft_data::street_photos::near::{NearPick, Wish, bearing};
use globecraft_data::street_photos::walk::{self, Way};
use globecraft_data::street_photos::{
    self, Photo, PhotoDetails, PhotoPick, PhotoSource, PhotoTiles, Picture, Piece, SharpPhoto,
};
use globecraft_render::panorama::step::{Stand, Step};
use globecraft_render::panorama::tone::Tone;
use globecraft_render::panorama::{self, Look, ground};
use globecraft_render::street_plan::{PlanFrame, StreetPlan, street_plan};
use keep::{Compare, Still};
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
/// The number of the whole picture among the pieces, and of the photo come from.
const WHOLE: i32 = -1;
const LEAVING: i32 = -2;
/// The photo of another day beside the one shown, and the picture to share.
const OTHER_DAY: i32 = -3;
const STILL: i32 = -4;
/// A house or a sight is looked up at a little (degrees).
const LOOK_UP_DEG: f64 = 6.0;
/// The plan reaches this far (metres), a little past what the host shows of it.
const PLAN_REACH_M: f32 = 130.0;
/// What a line of the plan is, for the host.
const PLAN_HOUSE: f32 = 0.0;
const PLAN_ROAD: f32 = 1.0;
const PLAN_FLAT: f32 = 2.0;
const PLAN_ROUND: f32 = 3.0;

/// Where the host looks, and how large it shows it.
#[derive(Clone, Copy)]
pub struct Seen {
    /// Degrees right of the picture's middle, up from the horizon, and from top to
    /// bottom of the view. In a photo that is not all round: the place of it in the
    /// view's middle (0 to 1 across and down), and how many times it is enlarged.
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

    /// Where the whole of a flat photo of `size` lies, most of it off screen enlarged.
    fn flat_rect(self, size: Vec2) -> Rect {
        let view = self.rect();
        let fit = (view.width() / size.x.max(1.0)).min(view.height() / size.y.max(1.0));
        let whole = size * fit * self.field_deg.max(1.0) as f32;
        let middle = Vec2::new(self.yaw_deg as f32, self.pitch_deg as f32);
        Rect::from_min_size(view.center() - middle * whole, whole)
    }
}

/// How a photo is looked at first.
#[derive(Clone, Copy)]
struct Aim {
    /// Clockwise from north, up from the horizon, and from top to bottom of the view.
    bearing_deg: f64,
    pitch_deg: f64,
    field_deg: Option<f64>,
}

/// The photo come from, while it goes.
struct Leaving {
    /// Where its middle looked, and where the new one's looks.
    facing: (f64, f64),
    /// The way between the two, when it is shown.
    step: Option<Step>,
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
    /// How its brightness is evened out.
    tone: Option<Tone>,
}

impl Shown {
    fn new(details: Arc<PhotoDetails>, even_light: bool) -> Self {
        Self {
            tone: even_light.then(|| Tone::of(&details.picture)),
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

    /// Where its middle looks, clockwise from north, as far as that is known.
    fn facing(&self) -> Option<f64> {
        let details = &self.details;
        walk::facing(
            self.photo(),
            details.previous.as_ref(),
            details.next.as_ref(),
        )
    }

    /// How the host sees it: the look and the rectangle the street in it is laid out for.
    fn laid(&self, seen: Seen) -> (Look, Rect) {
        if self.photo().panorama {
            return (seen.look(), seen.rect());
        }
        let picture = &self.details.picture;
        let size = Vec2::new(picture.width as f32, picture.height as f32);
        (
            ground::flat_look(size, self.details.field_deg),
            seen.flat_rect(size),
        )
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
    leaving: Option<Leaving>,
    /// The buildings around, which going on to the next photo passes by.
    houses: BuildingTiles,
    /// The roads around, and which have photos.
    coverage: Coverage,
    plan: StreetPlan,
    /// What the plan was made from, and how often it was.
    planned: Option<(std::sync::Arc<str>, Option<Held<Network>>, usize)>,
    plan_revision: u32,
    /// What went wrong last: "none" (no photos here) or the error.
    trouble: Option<String>,
    /// Which photos are wanted.
    filter: PhotoFilter,
    /// The shops and sights around, for their names, and what stands there.
    places: PoiTiles,
    surroundings: Surroundings,
    /// The place one came to look at, and how the photo shown and the next one is looked
    /// at first.
    target: Option<Target>,
    aim: Option<Aim>,
    next_aim: Option<Aim>,
    /// Driving along; the line a drive begins on once its first photo is there; and
    /// whether the last one came to its end.
    driving: Option<Driving>,
    route: Option<Route>,
    ended: bool,
    compare: Option<Compare>,
    measuring: Option<Measuring>,
    still: Option<Still>,
    /// The photo on its way.
    going: Option<Photo>,
    /// Counts the photos shown: the host takes the picture again when it changes.
    revision: u32,
}

/// A mesh for the host: where its triangles' corners show, then their places in the picture.
fn flat_mesh((corners, triangles): &(Vec<panorama::Corner>, Vec<u32>)) -> Vec<f32> {
    let mut out = Vec::with_capacity(triangles.len() * 5);
    let corner = |index: &u32| corners[*index as usize];
    let on_screen = triangles.iter().map(corner);
    out.extend(on_screen.flat_map(|(at, _, _)| [at.x, at.y]));
    out.extend(triangles.iter().map(corner).flat_map(|(_, place, _)| place));
    out
}

/// A piece's number for the host: its place row after row.
fn number(piece: Piece, columns: u32) -> i32 {
    (piece.1 * columns + piece.0) as i32
}

impl Street {
    fn show(&mut self, runtime: &ServiceRuntime, photo: Photo) {
        self.trouble = None;
        self.ended = false;
        self.going = Some(photo.clone());
        self.coming = Some(PhotoPick::start(runtime, photo, || {}));
    }

    /// Looks for the photo that `wish` asks for.
    fn find(&mut self, runtime: &ServiceRuntime, wish: Wish) {
        let filter = self.filter;
        self.finding = Some(NearPick::start(runtime, Wish { filter, ..wish }, || {}));
    }

    /// The photo that arrived takes the place of the one before.
    fn arrive(&mut self, details: Arc<PhotoDetails>, even_light: bool) {
        let mut shown = Shown::new(details, even_light);
        let before = self.shown.take();
        let first = before.is_none();
        self.leaving = (before.as_ref()).and_then(|before| self.leave(before, &shown));
        self.aim = self.next_aim.take();
        // The other days of a spot stay known on that spot.
        if let Some(before) = before
            && before.photo().id == shown.photo().id
        {
            shown.dates = before.dates;
        } else {
            self.compare = None;
            self.measuring = (self.measuring.take()).map(|_| Measuring::default());
        }
        let photo = shown.photo();
        if let Some(target) = self.target.as_ref().filter(|_| first) {
            self.aim = Some(Aim {
                bearing_deg: bearing((photo.lat, photo.lon), target.place),
                pitch_deg: LOOK_UP_DEG,
                field_deg: None,
            });
        }
        if let Some(route) = self.route.take() {
            let drive = Drive::along(route, Some(photo));
            self.aim = Some(Aim {
                bearing_deg: drive.bearing_deg,
                pitch_deg: 0.0,
                field_deg: None,
            });
            self.driving = Some(Driving::new(drive));
        }
        if let Some(driving) = &mut self.driving {
            driving.arrived(photo);
        }
        self.shown = Some(shown);
        self.revision += 1;
    }

    /// Takes what has arrived, and reads the photos around.
    fn update(&mut self, runtime: &ServiceRuntime, options: &StreetViewPreferences) {
        let even_light = options.even_light;
        self.filter = options.filter;
        self.coverage.set_filter(self.filter);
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
                Ok(details) => self.arrive(details, even_light),
                Err(error) => {
                    let missed = self.going.take();
                    let on = (self.driving.as_mut().zip(missed))
                        .is_some_and(|(driving, missed)| driving.missed(&missed));
                    if !on || self.shown.is_none() {
                        self.driving = None;
                        self.trouble = Some(error.to_string());
                    }
                }
            }
        }
        if let Some(compare) = &mut self.compare {
            compare.update(even_light);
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
        self.houses.update(runtime, true, view, || {});
        self.places.update(runtime, options.names, view, || {});
        self.coverage.update(runtime, true, view, || {});
        let snapshots = self.tiles.shared_snapshots();
        let photos = (snapshots.iter())
            .flat_map(|snapshot| &snapshot.tiles)
            .flat_map(|tile| &tile.photos);
        // Those its service told along with it are there before the tiles.
        let told = shown.details.near.iter();
        let own = globecraft_data::street_photos::own::snapshot();
        let own = (own.iter())
            .flat_map(|snapshot| &snapshot.tiles)
            .flat_map(|tile| &tile.photos);
        let filter = self.filter;
        let wanted = (photos.chain(told).chain(own)).filter(|photo| filter.takes(photo));
        shown.near = walk::around(&photo, wanted);
        let facing = shown.facing();
        self.draw_plan(&photo);
        let houses = (self.houses.shared_snapshot())
            .map(|houses| houses.tiles.clone())
            .unwrap_or_default();
        let places = self.places.shared_snapshot().filter(|_| options.names);
        self.surroundings
            .gather(&photo, facing, &houses, &self.coverage, places.as_ref());
        self.drive_on(runtime, options.stay_s());
    }

    /// Makes the plan again when the photo or what is around it changed.
    fn draw_plan(&mut self, photo: &Photo) {
        let houses = (self.houses.shared_snapshot())
            .map(|houses| houses.tiles.clone())
            .unwrap_or_default();
        let network = self.coverage.network().as_ref().map(Held::of);
        let from = Some((photo.id.clone(), network, houses.len()));
        if self.planned == from {
            return;
        }
        let at = (photo.lat, photo.lon);
        self.plan = street_plan(at, PLAN_REACH_M, &self.coverage, &houses);
        self.planned = from;
        self.plan_revision += 1;
    }

    /// How one goes from a 360° photo to the next.
    fn leave(&self, before: &Shown, shown: &Shown) -> Option<Leaving> {
        if !before.photo().panorama || !shown.photo().panorama {
            return None;
        }
        let facing = (before.facing()?, shown.facing()?);
        let houses = (self.houses.shared_snapshot())
            .map(|houses| houses.tiles.clone())
            .unwrap_or_default();
        let stand = |photo: &Photo, facing_deg| Stand {
            lat: photo.lat,
            lon: photo.lon,
            facing_deg,
        };
        let step = Step::new(
            stand(before.photo(), facing.0),
            stand(shown.photo(), facing.1),
            &houses,
        );
        Some(Leaving { facing, step })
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

/// A picture as Android's colours, after its width and height, its light evened by `tone`.
fn colours(picture: &Picture, tone: Option<&Tone>) -> Vec<i32> {
    let evened;
    let rgba = match tone {
        Some(tone) => {
            let mut rgba = picture.rgba.clone();
            tone.apply(&mut rgba);
            evened = rgba;
            &evened
        }
        None => &picture.rgba,
    };
    let mut out = Vec::with_capacity(2 + rgba.len() / 4);
    out.extend([picture.width as i32, picture.height as i32]);
    let pixels = rgba.as_chunks::<4>().0.iter();
    out.extend(pixels.map(|&[r, g, b, a]| i32::from_be_bytes([a, r, g, b])));
    out
}

impl Globe {
    fn new_street(&self) -> Street {
        Street {
            filter: self.street_view.filter,
            ..Street::default()
        }
    }

    /// Which photos are wanted: only 360° ones, only those since a year.
    pub fn filter_street(&mut self, round_only: bool, since_year: Option<i32>) {
        self.street_view.filter = PhotoFilter {
            round_only,
            since_year,
        }
        .sane();
        self.extras.filter_photos(self.street_view.filter);
        self.changed = true;
    }

    /// Whether names are written in the photo, and whether its light is evened out: the
    /// photo comes to the host once more then.
    pub fn dress_street(&mut self, names: bool, even_light: bool) {
        self.street_view.names = names;
        if std::mem::replace(&mut self.street_view.even_light, even_light) == even_light {
            return;
        }
        let Some(street) = &mut self.street else {
            return;
        };
        if let Some(before) = street.shown.take() {
            street.shown = Some(Shown {
                dates: before.dates,
                near: before.near,
                since: before.since,
                ..Shown::new(before.details, even_light)
            });
            street.leaving = None;
            street.aim = None;
            street.revision += 1;
        }
    }

    /// Opens street view at the best photo of a house or a sight, looking at it.
    pub fn look_at_street(&mut self, lat: f64, lon: f64, name: &str) -> bool {
        if !(lat.abs() <= 85.0 && lon.is_finite()) {
            return false;
        }
        let place = (lat, wrap_lon(lon));
        let mut street = self.new_street();
        street.target = Some(Target {
            place,
            name: name.to_owned(),
        });
        let wish = Wish {
            look: true,
            ..Wish::stand(place)
        };
        street.find(&self.runtime, wish);
        self.street = Some(street);
        true
    }

    /// Opens street view at the photo nearest to a place, or at the one the photos'
    /// layer shows there under `id`.
    pub fn open_street(&mut self, lat: f64, lon: f64, id: &str) -> bool {
        if !(lat.abs() <= 85.0 && lon.is_finite()) {
            return false;
        }
        let lon = wrap_lon(lon);
        let mut street = self.new_street();
        let mut known = self.extras.photos();
        let own = globecraft_data::street_photos::own::snapshot();
        let own = (own.iter()).flat_map(|snapshot| &snapshot.tiles);
        known.extend(own.flat_map(|tile| tile.photos.iter().cloned()));
        let picked = known
            .iter()
            .find(|photo| *photo.id == *id && !id.is_empty());
        match picked.cloned() {
            Some(photo) => street.show(&self.runtime, photo),
            None => street.find(&self.runtime, Wish::stand((lat, lon))),
        }
        self.street = Some(street);
        true
    }

    /// Shows the roads with photos to choose one from, whether or not their layer is on.
    pub fn choose_street(&mut self, on: bool) {
        self.extras.choose_street(on);
        self.changed = true;
    }

    /// The place on a road with photos nearest to the point (`x`, `y`), within `reach`
    /// points of it, and where it is on the screen.
    pub fn street_at(&self, x: f32, y: f32, reach: f32) -> Option<((f64, f64), Pos2)> {
        let placer = self.placer()?;
        let at = Pos2::new(x, y);
        let on_screen = |&(lat, lon): &(f64, f64)| {
            let (x, y) = placer.anywhere(lat, lon)?;
            Some(Pos2::new(x, y))
        };
        let nearest = (self.extras.roads_with_photos().iter())
            .flat_map(|road| {
                let points: Vec<Option<Pos2>> = road.points.iter().map(on_screen).collect();
                (points.split(Option::is_none))
                    .filter_map(|run| {
                        let run: Vec<Pos2> = run.iter().copied().flatten().collect();
                        globecraft_render::street_photos::nearest_on(&run, at)
                    })
                    .collect::<Vec<_>>()
            })
            .filter(|on| on.distance(at) <= reach)
            .min_by(|a, b| a.distance_sq(at).total_cmp(&b.distance_sq(at)))?;
        Some((placer.pick(nearest)?, nearest))
    }

    pub fn close_street(&mut self) {
        self.street = None;
        street_photos::forget_recent();
    }

    /// What street view shows now: `{"revision", "busy", "trouble", "photo": {…}}`.
    pub fn street_state(&mut self) -> Option<Value> {
        let street = self.street.as_mut()?;
        street.update(&self.runtime, &self.street_view);
        let photo = street.shown.as_ref().map(|shown| {
            let photo = shown.photo();
            json!({
                "source": photo.source.name(),
                "mapillary": photo.source == PhotoSource::Mapillary,
                "own": photo.source == PhotoSource::Own,
                "page": photo.page(),
                "lat": photo.lat,
                "lon": photo.lon,
                "heading": shown.facing(),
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
            // Ways on arrive after the photo: the host draws it again.
            "ways": street.shown.as_ref().map_or(0, |shown| shown.ways().len()),
            "street": street.shown.as_ref().and_then(|shown| {
                street.coverage.street(shown.photo().lat, shown.photo().lon)
            }),
            "plan": street.plan_revision,
            "aim": street.aim.map(|aim| json!({
                "bearing": aim.bearing_deg, "pitch": aim.pitch_deg, "field": aim.field_deg,
            })),
            "names": street.surroundings.revision,
            // Which way a drive goes, and how much of its line is gone.
            "drive": street.driving.as_ref().map(|driving| json!({
                "toward": driving.drive.bearing_deg, "gone": driving.drive.gone(),
            })),
            "ended": street.ended,
            "compare": street.compare.as_ref().map(Compare::told),
            "still": street.still.as_ref().and_then(Still::done),
            "steps": street.leaving.as_ref().is_some_and(|leaving| leaving.step.is_some()),
            "photo": photo,
        }))
    }

    /// A picture as Android's colours, after its width and height: the whole photo
    /// (-1), a sharper piece, handed over once, the photo of the other day (-3), or the
    /// picture to share (-4), handed over once.
    pub fn street_picture(&mut self, piece: i32) -> Vec<i32> {
        let Some(street) = self.street.as_mut() else {
            return Vec::new();
        };
        if piece == STILL {
            let still = street.still.take().and_then(|still| still.take());
            return still.map_or(Vec::new(), |picture| colours(&picture, None));
        }
        if piece == OTHER_DAY {
            let other = (street.compare.as_ref()).and_then(|compare| compare.shown.as_ref());
            return other.map_or(Vec::new(), |other| {
                colours(&other.details.picture, other.tone.as_ref())
            });
        }
        let Some(shown) = street.shown.as_mut() else {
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
        colours(picture, shown.tone.as_ref())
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
        if let Some(heading) = shown.facing()
            && shown.since.elapsed() >= AHEAD_AFTER
            && let Some(ahead) = (shown.ways().into_iter())
                .map(|way| (walk::apart(way.bearing_deg, heading + seen.yaw_deg), way))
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

    /// The photo (-1) or one of its pieces as `seen` shows it, when `gone` (0 to 1) of
    /// the way to it is behind one: triangles, first all their corners on the screen (x,
    /// y), then the corners' places in the picture (0 to 1 across and down). For the
    /// photo come from (-2) then how much of it still shows at each corner. Empty out of
    /// view.
    pub fn street_mesh(&self, piece: i32, seen: Seen, gone: f64) -> Vec<f32> {
        let Some((street, shown)) =
            (self.street.as_ref()).and_then(|street| Some((street, street.shown.as_ref()?)))
        else {
            return Vec::new();
        };
        let leaving = street.leaving.as_ref();
        let step = leaving.and_then(|leaving| leaving.step.as_ref());
        let mut look = seen.look();
        if piece == OTHER_DAY {
            let other = (street.compare.as_ref()).and_then(|compare| compare.shown.as_ref());
            let Some(other) = other else {
                return Vec::new();
            };
            if let Some((then, now)) = other.facing().zip(shown.facing()) {
                look = look.in_photo_facing(now, then);
            }
            let mesh = panorama::mesh_from(look, seen.rect(), panorama::WHOLE, None);
            return flat_mesh(&mesh);
        }
        let mut moved = step.filter(|_| gone < 1.0).map(|step| step.to(gone));
        if piece == LEAVING {
            let Some(leaving) = leaving else {
                return Vec::new();
            };
            look = look.in_photo_facing(leaving.facing.1, leaving.facing.0);
            moved = step.map(|step| step.from(gone));
        }
        let part = if piece == WHOLE || piece == LEAVING {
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
        let mesh = panorama::mesh_from(look, seen.rect(), part, moved);
        let mut out = flat_mesh(&mesh);
        if piece == LEAVING {
            let (corners, triangles) = &mesh;
            let corner = |index: &u32| corners[*index as usize];
            // Without a way between them the whole of it fades.
            let even = (1.0 - gone) as f32;
            let shows = triangles.iter().map(corner).map(|(_, _, shows)| shows);
            out.extend(shows.map(|shows| if step.is_some() { shows } else { even }));
        }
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
        let Some((shown, heading)) = shown.and_then(|shown| Some((shown, shown.facing()?))) else {
            return Vec::new();
        };
        let (look, rect) = shown.laid(seen);
        (shown.ways().into_iter())
            .filter_map(|way| {
                let yaw_deg = way.bearing_deg - heading;
                let corners = if shown.photo().panorama {
                    ground::arrow(look, rect, yaw_deg)?
                } else {
                    ground::flat_arrow(look, rect, yaw_deg)?
                };
                Some((way, corners))
            })
            .collect()
    }

    /// A tap on the photo: along an arrow, or to the point of the street under it.
    /// An arrow within `reach` of it is meant. Whether there is a photo to go to.
    pub fn tap_street(&mut self, seen: Seen, x: f32, y: f32, reach: f32) -> bool {
        let at = Pos2::new(x, y);
        if self.touch_measuring(seen, at) {
            return true;
        }
        let mut arrows = self.arrows(seen);
        let meant = ground::meant(arrows.iter().map(|(_, corners)| corners), at, reach)
            .map(|index| arrows.swap_remove(index).0.photo);
        let Some(street) = &mut self.street else {
            return false;
        };
        let to = meant.or_else(|| {
            let shown = street.shown.as_ref()?;
            let (look, rect) = shown.laid(seen);
            if !rect.contains(at) {
                return None;
            }
            let (yaw_deg, pitch_deg) = look.toward(rect, at);
            let metres = ground::street(pitch_deg)?;
            let bearing_deg = yaw_deg + shown.facing()?;
            Some(walk::toward(shown.photo(), &shown.near, bearing_deg, metres)?.photo)
        });
        street.go(&self.runtime, to)
    }

    /// The plan of the streets around the photo: for each line what it is (0 a house's
    /// outline, 1 a road, 2 one with photos, 3 with 360° ones), its width (metres), how
    /// many points it has, and those: metres east and south of the photo.
    pub fn street_plan(&self) -> Vec<f32> {
        let Some(plan) = self.street.as_ref().map(|street| &street.plan) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut line = |kind: f32, width: f32, points: &[Pos2]| {
            out.extend([kind, width, points.len() as f32]);
            out.extend(points.iter().flat_map(|at| [at.x, at.y]));
        };
        for house in &plan.houses {
            line(PLAN_HOUSE, 0.0, house);
        }
        for road in &plan.roads {
            line(PLAN_ROAD, road.width_m, &road.points);
        }
        for (road, round) in &plan.covered {
            line(if *round { PLAN_ROUND } else { PLAN_FLAT }, 0.0, road);
        }
        out
    }

    /// Goes to the road with photos meant by a touch on the plan (metres east and south
    /// of the photo).
    pub fn go_on_plan(&mut self, east: f32, south: f32) -> bool {
        let Some(street) = &mut self.street else {
            return false;
        };
        let Some(photo) = street.shown.as_ref().map(Shown::photo) else {
            return false;
        };
        let frame = PlanFrame::at((photo.lat, photo.lon));
        let meant = street.plan.meant(Pos2::new(east, south));
        let Some(meant) = meant.filter(|_| street.coming.is_none()) else {
            return false;
        };
        street.trouble = None;
        let place = frame.place(meant);
        street.find(&self.runtime, Wish::stand(place));
        true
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
        assert!(globe.street_mesh(WHOLE, seen, 1.0).is_empty());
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
            field_deg: None,
            photo: photo("here", 0.0),
            previous: None,
            next: Some(photo("north", 10.0)),
            near: Vec::new(),
        };
        globe.street = Some(Street {
            shown: Some(Shown::new(Arc::new(details), false)),
            ..Street::default()
        });
        assert_eq!(
            globe.street_picture(WHOLE),
            [2, 1, 0xff01_0203_u32 as i32, 0xff04_0506_u32 as i32]
        );
        // Triangles: six numbers of corners for each, and as many of places.
        let mesh = globe.street_mesh(WHOLE, seen, 1.0);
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
    fn a_photo_that_is_not_all_round_has_its_arrow_too() {
        let dir = std::env::temp_dir().join(format!("gc-street-flat-{}", std::process::id()));
        let mut globe = Globe::new(dir, 4 << 30, "en").unwrap();
        let flat = |id, north_m| Photo {
            panorama: false,
            heading_deg: Some(0.0),
            ..photo(id, north_m)
        };
        let details = PhotoDetails {
            picture: Picture {
                width: 4,
                height: 3,
                rgba: vec![0; 48],
            },
            sharp: None,
            author: None,
            licence: "CC0".into(),
            field_deg: Some(70.0),
            photo: flat("here", 0.0),
            previous: None,
            next: Some(flat("north", 10.0)),
            near: Vec::new(),
        };
        globe.street = Some(Street {
            shown: Some(Shown::new(Arc::new(details), false)),
            ..Street::default()
        });
        // Its middle in the middle of the screen, as it comes: 400 by 300.
        let seen = Seen {
            yaw_deg: 0.5,
            pitch_deg: 0.5,
            field_deg: 1.0,
            width: 400.0,
            height: 800.0,
        };
        let arrow = globe.street_arrows(seen);
        assert_eq!(arrow.len(), 12);
        let (x, y) = (arrow[0], arrow[1]);
        assert!(
            (x - 200.0).abs() < 1.0 && (400.0..550.0).contains(&y),
            "{y}"
        );
        // Enlarged, it lies where the photo's street does.
        let nearer = Seen {
            field_deg: 2.0,
            pitch_deg: 0.75,
            ..seen
        };
        let large = globe.street_arrows(nearer);
        assert!((large[1] - (400.0 + 2.0 * (y - 475.0))).abs() < 1.0);
        // Beside the photo nothing is meant.
        assert!(!globe.tap_street(seen, 200.0, 700.0, 5.0));
        assert!(globe.tap_street(seen, x, y + 3.0, 20.0));
    }

    #[test]
    fn the_photo_come_from_goes_past_on_the_way() {
        let dir = std::env::temp_dir().join(format!("gc-street-step-{}", std::process::id()));
        let mut globe = Globe::new(dir, 4 << 30, "en").unwrap();
        let shown = |id, north_m| {
            Shown::new(
                Arc::new(PhotoDetails {
                    picture: Picture {
                        width: 2,
                        height: 1,
                        rgba: vec![0; 8],
                    },
                    sharp: None,
                    author: None,
                    licence: "CC0".into(),
                    field_deg: None,
                    photo: photo(id, north_m),
                    previous: None,
                    next: None,
                    near: Vec::new(),
                }),
                false,
            )
        };
        let (here, north) = (shown("here", 0.0), shown("north", 10.0));
        let mut street = Street::default();
        street.leaving = street.leave(&here, &north);
        street.shown = Some(north);
        globe.street = Some(street);
        let state = globe.street_state().unwrap();
        assert_eq!(state["steps"], true);
        let seen = Seen {
            yaw_deg: -90.0,
            pitch_deg: -10.0,
            field_deg: 88.0,
            width: 400.0,
            height: 800.0,
        };
        // Five numbers a corner: where, which place, how much of it shows.
        let going = globe.street_mesh(LEAVING, seen, 0.4);
        assert!(!going.is_empty() && going.len().is_multiple_of(15));
        let shows = &going[going.len() / 5 * 4..];
        assert!(shows.iter().all(|shows| (0.0..=1.0).contains(shows)));
        assert!(shows.iter().any(|shows| (shows - 0.6).abs() < 1e-6));
        // The one gone to is seen from behind its place until one is there.
        let near = globe.street_mesh(WHOLE, seen, 0.4);
        assert_ne!(near, globe.street_mesh(WHOLE, seen, 1.0));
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
