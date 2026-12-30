//! Driving along by itself: from photo to photo down the street, or along a line one drew.
use super::near::bearing;
use super::walk::{self, Way};
use super::{METRES_PER_DEGREE, Photo};
use std::sync::Arc;

/// How long each photo shows (seconds), by the speed picked: slow, usual, fast.
pub const STAYS_S: [f64; 3] = [3.2, 1.7, 0.8];
/// The next photo of a line lies about this far along it (metres), so far aside of it at
/// most, and this far on at most.
const ALONG_STEP_M: f64 = 11.0;
const BESIDE_LINE_M: f64 = 16.0;
const ALONG_MOST_M: f64 = 60.0;
/// Where a line has no photos in memory the services are asked at a place this far on;
/// after so many places without one the drive ends.
pub const LOOK_AHEAD_M: f64 = 45.0;
const MOST_LOOKS: u32 = 12;
/// How near such a place a photo must be (metres).
pub const LOOK_WITHIN_M: f64 = 25.0;
/// The photos remembered, so that it does not go in circles.
const REMEMBERED: usize = 400;

/// A line to drive along.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    points: Vec<(f64, f64)>,
    /// How far along each point lies (metres).
    along: Vec<f64>,
}

impl Route {
    /// `None` for less than a line of a few metres.
    pub fn new(points: Vec<(f64, f64)>) -> Option<Self> {
        let mut along = Vec::with_capacity(points.len());
        let mut gone = 0.0;
        for (index, point) in points.iter().enumerate() {
            if index > 0 {
                gone += globecraft_core::math::haversine_km(points[index - 1], *point) * 1000.0;
            }
            along.push(gone);
        }
        (gone >= 5.0 && gone.is_finite()).then_some(Self { points, along })
    }

    pub fn length_m(&self) -> f64 {
        self.along.last().copied().unwrap_or_default()
    }

    /// The place `metres` along it, and which way it leads there.
    pub fn at(&self, metres: f64) -> ((f64, f64), f64) {
        let last = self.points.len() - 1;
        let next = (self.along.partition_point(|&along| along <= metres)).clamp(1, last);
        let (from, to) = (self.points[next - 1], self.points[next]);
        let length = (self.along[next] - self.along[next - 1]).max(1e-6);
        let share = ((metres - self.along[next - 1]) / length).clamp(0.0, 1.0);
        let place = (
            from.0 + (to.0 - from.0) * share,
            from.1 + globecraft_core::math::wrap_lon(to.1 - from.1) * share,
        );
        (place, bearing(from, to))
    }

    /// How far along the point nearest to `place` lies, and how far `place` is from it
    /// (metres), between `from` and `to` metres along.
    fn nearest(&self, place: (f64, f64), from: f64, to: f64) -> Option<(f64, f64)> {
        let metres_per_lon = METRES_PER_DEGREE * place.0.to_radians().cos().max(0.01);
        let flat = |point: (f64, f64)| {
            (
                globecraft_core::math::wrap_lon(point.1 - place.1) * metres_per_lon,
                (point.0 - place.0) * METRES_PER_DEGREE,
            )
        };
        (0..self.points.len() - 1)
            .filter(|&index| self.along[index] <= to && self.along[index + 1] >= from)
            .map(|index| {
                let (a, b) = (flat(self.points[index]), flat(self.points[index + 1]));
                let way = (b.0 - a.0, b.1 - a.1);
                let length = (way.0 * way.0 + way.1 * way.1).max(1e-9);
                let share = (-(a.0 * way.0 + a.1 * way.1) / length).clamp(0.0, 1.0);
                let off = (a.0 + way.0 * share).hypot(a.1 + way.1 * share);
                let along = self.along[index] + share * (self.along[index + 1] - self.along[index]);
                (along.clamp(from, to), off)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// Where a drive goes on to.
#[derive(Clone, Debug, PartialEq)]
pub enum Onward {
    /// To this photo.
    Photo(Way),
    /// Nothing is known near by: a photo is to be looked for around this place.
    Look((f64, f64)),
    /// It is over.
    End,
}

/// A drive under way.
#[derive(Clone, Debug)]
pub struct Drive {
    /// Which way it goes, degrees clockwise from north.
    pub bearing_deg: f64,
    route: Option<Route>,
    along_m: f64,
    /// Places asked for in a row without a photo.
    looks: u32,
    been: Vec<Arc<str>>,
}

impl Drive {
    /// Straight on toward `bearing_deg`.
    pub fn on(bearing_deg: f64) -> Self {
        Self {
            bearing_deg,
            route: None,
            along_m: 0.0,
            looks: 0,
            been: Vec::new(),
        }
    }

    /// Along `route` from its beginning, or from `start` when that is on it.
    pub fn along(route: Route, start: Option<&Photo>) -> Self {
        let length = route.length_m();
        let along_m = start
            .and_then(|photo| route.nearest((photo.lat, photo.lon), 0.0, length))
            .filter(|(_, off)| *off <= BESIDE_LINE_M)
            .map_or(0.0, |(along, _)| along);
        Self {
            bearing_deg: route.at(along_m).1,
            route: Some(route),
            along_m,
            looks: 0,
            been: Vec::new(),
        }
    }

    /// The share of its line that is gone, when it has one.
    pub fn gone(&self) -> Option<f64> {
        let route = self.route.as_ref()?;
        Some((self.along_m / route.length_m()).clamp(0.0, 1.0))
    }

    /// Notes that `photo` shows now: which way its line leads there.
    pub fn arrived(&mut self, photo: &Photo) {
        self.looks = 0;
        if self.been.len() >= REMEMBERED {
            self.been.remove(0);
        }
        self.been.push(photo.id.clone());
        if let Some(route) = &self.route {
            let to = (self.along_m + 4.0 * LOOK_AHEAD_M).min(route.length_m());
            let place = (photo.lat, photo.lon);
            if let Some((along, _)) = route.nearest(place, self.along_m, to) {
                self.along_m = along;
            }
            self.bearing_deg = route.at(self.along_m).1;
        }
    }

    /// Where it goes on from `photo`, among those `near` and of the `same_drive`.
    pub fn next(&mut self, photo: &Photo, near: &[Photo], same_drive: &[&Photo]) -> Onward {
        let Some(route) = &self.route else {
            // It begins whichever way there are photos: one may look at a house.
            let within = if self.been.len() <= 1 {
                180.0
            } else {
                walk::ONWARD_WITHIN_DEG
            };
            let toward = (self.bearing_deg, within);
            return match walk::onward(photo, near, same_drive, toward, &self.been) {
                Some(way) => {
                    self.bearing_deg = way.bearing_deg;
                    Onward::Photo(way)
                }
                None => Onward::End,
            };
        };
        let length = route.length_m();
        if self.along_m >= length - 3.0 {
            return Onward::End;
        }
        let to = (self.along_m + ALONG_MOST_M).min(length);
        let found = (near.iter())
            .chain(same_drive.iter().copied())
            .filter(|other| !self.been.contains(&other.id) && other.id != photo.id)
            .filter_map(|other| {
                let place = (other.lat, other.lon);
                let (along, off) = route.nearest(place, self.along_m, to)?;
                let on = along - self.along_m;
                (on >= 3.0 && off <= BESIDE_LINE_M).then(|| {
                    let rating =
                        (on - ALONG_STEP_M).abs() + 1.5 * off + walk::handicap(photo, other);
                    let offset = walk::offset(photo, other);
                    let way = Way {
                        photo: other.clone(),
                        bearing_deg: bearing((photo.lat, photo.lon), place),
                        metres: offset.0.hypot(offset.1),
                    };
                    (rating, way)
                })
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, way)) = found {
            return Onward::Photo(way);
        }
        self.looks += 1;
        if self.looks > MOST_LOOKS {
            return Onward::End;
        }
        self.along_m = (self.along_m + LOOK_AHEAD_M).min(length);
        Onward::Look(route.at(self.along_m).0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::PhotoSource;
    use super::*;

    /// A photo so many metres east and north of 50° N, 11° E.
    fn photo(id: &str, east_m: f64, north_m: f64) -> Photo {
        let (lat, lon) = place(east_m, north_m);
        Photo {
            source: PhotoSource::Panoramax,
            id: id.into(),
            lat,
            lon,
            heading_deg: None,
            panorama: true,
            taken_ms: Some(0),
        }
    }

    fn place(east_m: f64, north_m: f64) -> (f64, f64) {
        (
            50.0 + north_m / METRES_PER_DEGREE,
            11.0 + east_m / METRES_PER_DEGREE / 50.0_f64.to_radians().cos(),
        )
    }

    /// The photos a drive shows from the first of `photos` on.
    fn driven(mut drive: Drive, photos: &[Photo]) -> Vec<String> {
        let mut here = photos[0].clone();
        let mut shown = vec![here.id.to_string()];
        drive.arrived(&here);
        for _ in 0..50 {
            let near = walk::around(&here, photos.iter());
            match drive.next(&here, &near, &[]) {
                Onward::Photo(way) => {
                    here = way.photo;
                    drive.arrived(&here);
                    shown.push(here.id.to_string());
                }
                Onward::Look(_) => {}
                Onward::End => break,
            }
        }
        shown
    }

    #[test]
    fn a_drive_follows_its_street_and_ends_with_it() {
        // North, then the street bends to the north-east; a side street leads west.
        let photos = [
            photo("a", 0.0, 0.0),
            photo("b", 0.0, 10.0),
            photo("c", 0.0, 20.0),
            photo("d", 6.0, 29.0),
            photo("e", 13.0, 37.0),
            photo("side", -10.0, 20.0),
            photo("behind", 0.0, -10.0),
        ];
        assert_eq!(driven(Drive::on(0.0), &photos), ["a", "b", "c", "d", "e"]);
        // Begun while one looks at a house beside the street it still goes along it.
        let along = driven(Drive::on(95.0), &photos[..5]);
        assert_eq!(along, ["a", "b", "c", "d", "e"]);
    }

    #[test]
    fn a_drive_along_a_line_turns_where_the_line_does() {
        let photos = [
            photo("a", 0.0, 0.0),
            photo("b", 1.0, 11.0),
            photo("c", 0.0, 22.0),
            photo("straight", 0.0, 33.0),
            photo("left", -11.0, 22.0),
            photo("left 2", -22.0, 23.0),
        ];
        let route = Route::new(vec![place(0.0, 0.0), place(0.0, 22.0), place(-25.0, 22.0)]);
        let drive = Drive::along(route.unwrap(), Some(&photos[0]));
        assert_eq!(driven(drive, &photos), ["a", "b", "c", "left", "left 2"]);
    }

    #[test]
    fn over_a_gap_a_line_is_asked_about_farther_on() {
        let start = photo("a", 0.0, 0.0);
        let route = Route::new(vec![place(0.0, 0.0), place(0.0, 200.0)]).unwrap();
        assert!((route.length_m() - 200.0).abs() < 1.0);
        let mut drive = Drive::along(route, Some(&start));
        drive.arrived(&start);
        let Onward::Look((lat, _)) = drive.next(&start, &[], &[]) else {
            panic!("a place to look at");
        };
        assert!(((lat - 50.0) * METRES_PER_DEGREE - LOOK_AHEAD_M).abs() < 1.0);
        // A photo found there goes on from there.
        let found = photo("b", 3.0, 50.0);
        drive.arrived(&found);
        assert!((drive.gone().unwrap() - 0.25).abs() < 0.02);
        assert!(Route::new(vec![place(0.0, 0.0)]).is_none());
    }
}
