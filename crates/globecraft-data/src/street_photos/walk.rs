//! Walking from photo to photo: which ones lie around the one shown, one for each
//! direction, and which is meant by a point on the street.
use super::{METRES_PER_DEGREE, Photo, PhotoSource};

/// Photos nearer than this stand on the same spot (metres), and farther than this
/// are not a step away.
const MIN_STEP_M: f64 = 2.5;
const MAX_STEP_M: f64 = 35.0;
/// The next photo of the same drive is a way even this far on: a drive that takes one now
/// and then has no nearer one (metres).
pub(super) const MAX_DRIVE_STEP_M: f64 = 250.0;
/// Photos this near are kept to choose from (metres).
pub const AROUND_M: f64 = 60.0;
/// Two ways are at least this far apart (degrees), and there are at most this many.
const MIN_APART_DEG: f64 = 45.0;
const MAX_WAYS: usize = 8;
/// What counts against a photo, in metres of distance: a flat one beside a 360° one,
/// another service, each year between them (up to the most); and for the same drive.
const FLAT_M: f64 = 15.0;
const OTHER_SOURCE_M: f64 = 3.0;
const YEAR_APART_M: f64 = 1.5;
const MOST_YEARS_M: f64 = 9.0;
const SAME_DRIVE_M: f64 = -4.0;
/// Photos of one service taken this close together are of one drive.
const SAME_DRIVE_MS: i64 = 10 * 60 * 1000;
/// A good step: photos nearer than this count as if they were twice as much farther, or
/// one would creep along where they are dense.
const GOOD_STEP_M: f64 = 6.0;
const YEAR_MS: f64 = 365.25 * 86_400_000.0;
/// A point on the street means a photo within this angle of its direction (degrees),
/// and within this distance of it: at least so many metres, or this share of the way.
const MAX_ASIDE_DEG: f64 = 50.0;
const MIN_REACH_M: f64 = 8.0;
const REACH_SHARE: f64 = 0.6;

/// A photo to walk to.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub photo: Photo,
    /// From the photo shown: degrees clockwise from north, and metres.
    pub bearing_deg: f64,
    pub metres: f64,
}

/// From `from` to `to`: metres east and north.
pub(super) fn offset(from: &Photo, to: &Photo) -> (f64, f64) {
    let east = (to.lon - from.lon + 180.0).rem_euclid(360.0) - 180.0;
    (
        east * from.lat.to_radians().cos() * METRES_PER_DEGREE,
        (to.lat - from.lat) * METRES_PER_DEGREE,
    )
}

fn bearing((east, north): (f64, f64)) -> f64 {
    east.atan2(north).to_degrees().rem_euclid(360.0)
}

/// Which way the camera of `photo` looked: as its service says, else along the drive or
/// walk between the photos before and after it, as cameras mostly do.
pub fn facing(photo: &Photo, previous: Option<&Photo>, next: Option<&Photo>) -> Option<f64> {
    if let Some(heading) = photo.heading_deg {
        return Some(heading.into());
    }
    let along = |from: &Photo, to: &Photo| {
        let way = offset(from, to);
        // Some services name a neighbour without its place.
        (way.0.hypot(way.1) >= 1.0).then(|| bearing(way))
    };
    next.and_then(|next| along(photo, next))
        .or_else(|| previous.and_then(|previous| along(previous, photo)))
}

/// How far apart two bearings are (0 to 180 degrees).
pub fn apart(a: f64, b: f64) -> f64 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

/// How much worse than its distance says `to` is after `from` (metres).
pub(super) fn handicap(from: &Photo, to: &Photo) -> f64 {
    if let (Some(here), Some(there)) = (from.taken_ms, to.taken_ms)
        && from.source == to.source
        && from.panorama == to.panorama
        && (here - there).abs() <= SAME_DRIVE_MS
    {
        return SAME_DRIVE_M;
    }
    let mut metres = 0.0;
    if from.panorama && !to.panorama {
        metres += FLAT_M;
    }
    if from.source != to.source {
        metres += OTHER_SOURCE_M;
    }
    if let (Some(here), Some(there)) = (from.taken_ms, to.taken_ms) {
        let years = (here - there).abs() as f64 / YEAR_MS;
        metres += (years * YEAR_APART_M).min(MOST_YEARS_M);
    }
    metres
}

/// Those of `photos` near enough to `from` to walk to. Commons' are of places, some of
/// them indoors: nobody walks from one to the next.
pub fn around<'a>(from: &Photo, photos: impl Iterator<Item = &'a Photo>) -> Vec<Photo> {
    photos
        .filter(|photo| {
            let (east, north) = offset(from, photo);
            let walked = |photo: &Photo| photo.source != PhotoSource::Commons;
            east.hypot(north) <= AROUND_M && photo.id != from.id && walked(photo) && walked(from)
        })
        .cloned()
        .collect()
}

/// The ways from `from`: for each direction the best photo of `near`. `same_drive` are
/// the ones taken just before and after it.
pub fn ways(from: &Photo, near: &[Photo], same_drive: &[&Photo]) -> Vec<Way> {
    let mut rated: Vec<(f64, Way)> = near
        .iter()
        .chain(same_drive.iter().copied())
        .filter_map(|photo| {
            let to = offset(from, photo);
            let metres = to.0.hypot(to.1);
            let neighbour = same_drive.iter().any(|next| next.id == photo.id);
            let farthest = if neighbour {
                MAX_DRIVE_STEP_M
            } else {
                MAX_STEP_M
            };
            if !(MIN_STEP_M..=farthest).contains(&metres) {
                return None;
            }
            // A neighbour known by its place alone has no more to rate.
            let short = (GOOD_STEP_M - metres).max(0.0);
            let stride = metres + 3.0 * short;
            let rating = stride
                + if neighbour {
                    SAME_DRIVE_M
                } else {
                    handicap(from, photo)
                };
            Some((
                rating,
                Way {
                    photo: photo.clone(),
                    bearing_deg: bearing(to),
                    metres,
                },
            ))
        })
        .collect();
    rated.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut ways: Vec<Way> = Vec::new();
    for (_, way) in rated {
        let clear = ways
            .iter()
            .all(|taken| apart(taken.bearing_deg, way.bearing_deg) >= MIN_APART_DEG);
        if clear && ways.len() < MAX_WAYS {
            ways.push(way);
        }
    }
    ways
}

/// Driving along by itself goes on within this angle of the way so far (degrees); each
/// degree aside counts as so many metres.
pub(super) const ONWARD_WITHIN_DEG: f64 = 80.0;
const ASIDE_M_PER_DEG: f64 = 0.3;
/// A step of a drive is best this long (metres).
const DRIVE_STEP_M: f64 = 11.0;

/// The photo a drive toward `bearing_deg` goes on to from `from`, within so many degrees
/// of that: straight on rather than aside, on the same drive rather than another, and none it has `been` at.
pub fn onward(
    from: &Photo,
    near: &[Photo],
    same_drive: &[&Photo],
    (bearing_deg, within_deg): (f64, f64),
    been: &[std::sync::Arc<str>],
) -> Option<Way> {
    (near.iter())
        .chain(same_drive.iter().copied())
        .filter(|photo| !been.contains(&photo.id))
        .filter_map(|photo| {
            let to = offset(from, photo);
            let metres = to.0.hypot(to.1);
            let neighbour = same_drive.iter().any(|next| next.id == photo.id);
            let farthest = if neighbour {
                MAX_DRIVE_STEP_M
            } else {
                MAX_STEP_M
            };
            let aside = apart(bearing(to), bearing_deg);
            if !(MIN_STEP_M..=farthest).contains(&metres) || aside > within_deg {
                return None;
            }
            let extra = if neighbour {
                SAME_DRIVE_M
            } else {
                handicap(from, photo)
            };
            let rating = (metres - DRIVE_STEP_M).abs() + aside * ASIDE_M_PER_DEG + extra;
            let way = Way {
                photo: photo.clone(),
                bearing_deg: bearing(to),
                metres,
            };
            Some((rating, way))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, way)| way)
}

/// The photo of `near` meant by the point `metres` away in the direction `bearing_deg`.
pub fn toward(from: &Photo, near: &[Photo], bearing_deg: f64, metres: f64) -> Option<Way> {
    let angle = bearing_deg.to_radians();
    let target = (angle.sin() * metres, angle.cos() * metres);
    let reach = (metres * REACH_SHARE).max(MIN_REACH_M);
    near.iter()
        .filter_map(|photo| {
            let to = offset(from, photo);
            let (away, at) = (to.0.hypot(to.1), bearing(to));
            let miss = (to.0 - target.0).hypot(to.1 - target.1);
            let meant =
                away >= MIN_STEP_M && apart(at, bearing_deg) <= MAX_ASIDE_DEG && miss <= reach;
            meant.then(|| {
                (
                    miss + handicap(from, photo),
                    Way {
                        photo: photo.clone(),
                        bearing_deg: at,
                        metres: away,
                    },
                )
            })
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, way)| way)
}

#[cfg(test)]
mod tests {
    use super::super::PhotoSource;
    use super::*;

    /// A 360° photo `east` and `north` metres from the crossing at 50° N, 11° E.
    fn photo(id: &str, east: f64, north: f64) -> Photo {
        Photo {
            source: PhotoSource::Panoramax,
            id: id.into(),
            lat: 50.0 + north / METRES_PER_DEGREE,
            lon: 11.0 + east / METRES_PER_DEGREE / 50.0_f64.to_radians().cos(),
            heading_deg: Some(0.0),
            panorama: true,
            taken_ms: Some(0),
        }
    }

    fn ids(ways: &[Way]) -> Vec<&str> {
        ways.iter().map(|way| &*way.photo.id).collect()
    }

    #[test]
    fn a_crossing_has_a_way_into_each_street() {
        let here = photo("here", 0.0, 0.0);
        let near = [
            photo("north, close", 0.0, 3.0),
            photo("north", 0.5, 10.0),
            photo("north, farther", 0.0, 20.0),
            photo("east", 9.0, 0.0),
            photo("south", 0.0, -11.0),
            photo("same spot", 1.0, 0.5),
            photo("too far", -50.0, 0.0),
        ];
        let ways = ways(&here, &near, &[]);
        assert_eq!(ids(&ways), ["east", "north", "south"]);
        assert!((ways[0].bearing_deg - 90.0).abs() < 0.1);
        assert!((ways[0].metres - 9.0).abs() < 0.05);
    }

    #[test]
    fn a_way_prefers_the_same_drive_and_360_degree_photos() {
        let here = photo("here", 0.0, 0.0);
        let mut round = photo("round", 0.0, 12.0);
        round.taken_ms = Some(YEAR_MS as i64);
        let mut flat = photo("flat", 0.0, 6.0);
        flat.panorama = false;
        let mut old = photo("old", 0.0, 9.0);
        old.taken_ms = Some(-(6.0 * YEAR_MS) as i64);
        let near = [flat, old, round];
        assert_eq!(ids(&ways(&here, &near, &[])), ["round"]);
        let next = photo("next", 1.0, 14.0);
        assert_eq!(ids(&ways(&here, &near, &[&next])), ["next"]);
        // A drive that takes a photo every 50 m has a way on, too.
        let far = photo("far", 0.0, -50.0);
        assert_eq!(ids(&ways(&here, &[], &[&far])), ["far"]);
    }

    #[test]
    fn a_point_on_the_street_means_the_photo_nearest_to_it() {
        let here = photo("here", 0.0, 0.0);
        let near = [
            photo("ten", 0.0, 10.0),
            photo("twenty", 0.0, 20.0),
            photo("east", 12.0, 0.0),
        ];
        let meant = |bearing, metres| {
            toward(&here, &near, bearing, metres).map(|way| way.photo.id.to_string())
        };
        assert_eq!(meant(3.0, 19.0).as_deref(), Some("twenty"));
        assert_eq!(meant(-5.0, 6.0).as_deref(), Some("ten"));
        assert_eq!(meant(80.0, 12.0).as_deref(), Some("east"));
        assert_eq!(meant(200.0, 12.0), None);
    }

    #[test]
    fn a_photo_without_a_heading_looks_along_its_drive() {
        let mut here = photo("here", 0.0, 0.0);
        let (before, after) = (photo("before", -10.0, 0.0), photo("after", 0.0, 10.0));
        assert_eq!(facing(&here, Some(&before), Some(&after)), Some(0.0));
        here.heading_deg = None;
        let looks = |previous, next| facing(&here, previous, next);
        assert!(looks(None, Some(&after)).unwrap() < 0.1);
        assert!((looks(Some(&before), None).unwrap() - 90.0).abs() < 0.1);
        assert_eq!(looks(Some(&here), None), None);
    }

    #[test]
    fn photos_around_are_found_across_the_date_line() {
        let mut here = photo("here", 0.0, 0.0);
        here.lon = 179.9999;
        let mut there = here.clone();
        (there.id, there.lon) = ("there".into(), -179.9999);
        let found = around(&here, [&here, &there].into_iter());
        assert_eq!(found, [there]);
    }
}
