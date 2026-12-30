//! Names in a street-level photo: the streets' lying on the ground along them, and shops
//! and sights where they stand, as far as a building does not hide them.
use super::Look;
use super::around::Around;
use super::ground::CAMERA_HEIGHT_M;
use crate::street_plan::PlanFrame;
use emath::{Pos2, Rect, Vec2};
use glam::DVec3;
use globecraft_data::poi::{PoiTile, PointKind};
use globecraft_data::roads::Road;
use std::sync::Arc;

/// A street's name lies this far away at least and at most, best at the third (metres).
const STREET_NEAREST_M: f64 = 7.5;
const STREET_FARTHEST_M: f64 = 34.0;
const STREET_BEST_M: f64 = 13.0;
/// How far apart places for it are tried (metres).
const STREET_STEP_M: f64 = 2.5;
/// Its letters' height: this share of the distance, within these bounds (metres).
const LETTER_SHARE: f64 = 0.085;
const LETTER_M: (f64, f64) = (0.8, 2.4);
/// About how wide a letter is, as a share of its height.
const LETTER_WIDE: f64 = 0.55;
/// A name of so many streets shows at most.
const MOST_STREETS: usize = 4;

/// Shops show within this distance, sights within that one (metres).
const SHOP_WITHIN_M: f64 = 60.0;
const SIGHT_WITHIN_M: f64 = 220.0;
/// A place stands in its building: so far behind the wall it still belongs to it
/// (metres), a sight in its larger one farther.
const BEHIND_WALL_M: f64 = 14.0;
const SIGHT_BEHIND_WALL_M: f64 = 45.0;
/// Its name hangs so high over the street (metres): over a shop's window, on a sight's
/// front.
const SHOP_NAME_M: f64 = 3.6;
const SIGHT_NAME_M: f64 = 7.0;
/// Labels at most, and about how large they are (points for each letter, and high).
const MOST_PLACES: usize = 14;
const LABEL_LETTER_POINTS: f32 = 7.6;
const LABEL_POINTS: Vec2 = Vec2::new(26.0, 24.0);

/// A photo as it is looked at.
#[derive(Clone, Copy)]
pub struct View<'a> {
    /// Where it was taken.
    pub at: (f64, f64),
    /// Where its middle looks, degrees clockwise from north.
    pub facing_deg: f64,
    pub look: Look,
    /// The rectangle `look` is drawn in (of an enlarged flat photo the whole of it), and
    /// the part of it one sees.
    pub rect: Rect,
    pub seen: Rect,
    pub around: &'a Around,
}

impl View<'_> {
    /// A point in the photo's frame: metres east and north of the photo, and over the
    /// street.
    fn toward(&self, east: f64, north: f64, over_m: f64) -> DVec3 {
        let (sine, cosine) = self.facing_deg.to_radians().sin_cos();
        DVec3::new(
            east * cosine - north * sine,
            over_m - CAMERA_HEIGHT_M,
            east * sine + north * cosine,
        )
    }

    fn on_screen(&self, point: DVec3) -> Option<Pos2> {
        self.look.project(self.rect, point)
    }
}

/// A street's name to lay on the ground: the host writes it centred on the origin,
/// `letter_m` high, and carries every point of it over with `to_screen`.
#[derive(Clone, Debug, PartialEq)]
pub struct StreetName {
    pub name: String,
    pub letter_m: f32,
    /// Row after row: from metres to the right and down in the writing to the screen, by
    /// homogeneous coordinates.
    pub to_screen: [f32; 9],
}

impl StreetName {
    /// Where a point of the writing (metres right and down of its middle) shows.
    pub fn carried(&self, at: Vec2) -> Pos2 {
        let m = &self.to_screen;
        let row = |r: usize| m[3 * r] * at.x + m[3 * r + 1] * at.y + m[3 * r + 2];
        let w = row(2);
        Pos2::new(row(0) / w, row(1) / w)
    }
}

/// The names of `roads` (each its name and line) as they lie in `view`: each once.
pub fn streets<'a>(
    view: &View<'_>,
    roads: impl Iterator<Item = (&'a str, &'a [(f64, f64)])>,
) -> Vec<StreetName> {
    let frame = PlanFrame::at(view.at);
    // For each name its best place, and how good that is.
    let mut best: Vec<(f64, StreetName)> = Vec::new();
    for (name, line) in roads.filter(|(name, _)| !name.is_empty()) {
        for ends in line.windows(2) {
            let metres = |place: (f64, f64)| {
                let at = frame.point(place);
                (f64::from(at.x), -f64::from(at.y))
            };
            let (from, to) = (metres(ends[0]), metres(ends[1]));
            let (east, north) = (to.0 - from.0, to.1 - from.1);
            let length = east.hypot(north);
            if length < 1.0 || !length.is_finite() {
                continue;
            }
            let along = (east / length, north / length);
            for step in 0..=(length / STREET_STEP_M) as usize {
                let gone = step as f64 * STREET_STEP_M;
                let middle = (from.0 + along.0 * gone, from.1 + along.1 * gone);
                let away = middle.0.hypot(middle.1);
                if !(STREET_NEAREST_M..=STREET_FARTHEST_M).contains(&away) {
                    continue;
                }
                let worse = (away - STREET_BEST_M).abs();
                let known = best.iter().position(|(_, other)| other.name == name);
                if known.is_some_and(|index| best[index].0 <= worse) {
                    continue;
                }
                let Some(laid) = lay(view, name, middle, along, away) else {
                    continue;
                };
                match known {
                    Some(index) => best[index] = (worse, laid),
                    None => best.push((worse, laid)),
                }
            }
        }
    }
    best.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut taken: Vec<Rect> = Vec::new();
    (best.into_iter())
        .map(|(_, name)| name)
        .filter(|name| {
            let place = bounds(name);
            let free = taken.iter().all(|other| !other.intersects(place));
            taken.push(place);
            free
        })
        .take(MOST_STREETS)
        .collect()
}

/// Half of what a name takes up, metres.
fn half_size(name: &str, letter_m: f64) -> Vec2 {
    let letters = name.chars().count() as f64;
    Vec2::new(
        (0.5 * letters * LETTER_WIDE * letter_m) as f32,
        (0.5 * letter_m) as f32,
    )
}

fn corners(name: &StreetName) -> [Pos2; 4] {
    let half = half_size(&name.name, name.letter_m.into());
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .map(|(x, y)| name.carried(Vec2::new(x * half.x, y * half.y)))
}

fn bounds(name: &StreetName) -> Rect {
    Rect::from_points(&corners(name))
}

/// `name` on the ground at `middle` (metres east and north), written along `along`; `None`
/// where not all of it is before the camera and in view, or something hides it.
fn lay(
    view: &View<'_>,
    name: &str,
    middle: (f64, f64),
    along: (f64, f64),
    away: f64,
) -> Option<StreetName> {
    let bearing = middle.0.atan2(middle.1).to_degrees();
    if view.around.known() && (view.around.toward(bearing).first()).is_some_and(|w| w.metres < away)
    {
        return None;
    }
    let letter_m = (away * LETTER_SHARE).clamp(LETTER_M.0, LETTER_M.1);
    let half = f64::from(half_size(name, letter_m).x);
    let ground = |east: f64, north: f64| view.toward(east, north, 0.0);
    let end = |sign: f64| {
        view.on_screen(ground(
            middle.0 + sign * along.0 * half,
            middle.1 + sign * along.1 * half,
        ))
    };
    let (start, stop) = (end(-1.0)?, end(1.0)?);
    // Read from left to right, or away from the camera where it leads straight on.
    let forward = (stop.x - start.x) - 0.25 * (stop.y - start.y) >= 0.0;
    let along = if forward { along } else { (-along.0, -along.1) };
    let centre = ground(middle.0, middle.1);
    let right = view.toward(along.0, along.1, CAMERA_HEIGHT_M);
    let down = view.toward(along.1, -along.0, CAMERA_HEIGHT_M);
    let (x, y, forward) = view.look.axes();
    let focal = view.look.focal(view.rect);
    let screen = view.rect.center();
    let rows = [
        x * focal + forward * f64::from(screen.x),
        y * -focal + forward * f64::from(screen.y),
        forward,
    ];
    let mut to_screen = [0.0; 9];
    for (index, row) in rows.iter().enumerate() {
        for (column, axis) in [right, down, centre].iter().enumerate() {
            to_screen[3 * index + column] = row.dot(*axis) as f32;
        }
    }
    let laid = StreetName {
        name: name.to_owned(),
        letter_m: letter_m as f32,
        to_screen,
    };
    let depth = |at: Vec2| to_screen[6] * at.x + to_screen[7] * at.y + to_screen[8];
    let half = half_size(name, letter_m);
    let before = [-1.0, 1.0]
        .iter()
        .all(|side| depth(Vec2::new(side * half.x, 0.0)) > 1.0);
    (before && view.seen.contains_rect(bounds(&laid))).then_some(laid)
}

/// What one goes to see, or finds one's way by.
const SIGHTS: [&str; 16] = [
    "attraction",
    "art_gallery",
    "castle",
    "cathedral",
    "church",
    "college",
    "library",
    "monument",
    "museum",
    "place_of_worship",
    "railway",
    "stadium",
    "theatre",
    "town_hall",
    "university",
    "zoo",
];
/// Things with a name that nobody looks for in a photo.
const LEFT_OUT: [&str; 14] = [
    "atm",
    "bicycle_parking",
    "bicycle_rental",
    "bollard",
    "bus_stop",
    "drinking_water",
    "entrance",
    "gate",
    "information",
    "parking",
    "post_box",
    "recycling",
    "toilets",
    "waste_basket",
];

/// The streets and places near a photo that have names: gathered once for it.
#[derive(Clone, Debug, Default)]
pub struct Nearby {
    roads: Vec<(String, Vec<(f64, f64)>)>,
    places: Vec<Owned>,
}

#[derive(Clone, Debug)]
struct Owned {
    name: String,
    lat: f64,
    lon: f64,
    rank: u32,
    sight: bool,
}

impl Nearby {
    /// Those within sight of `at`.
    pub fn new<'a>(
        at: (f64, f64),
        roads: impl Iterator<Item = &'a Road>,
        tiles: &[Arc<PoiTile>],
    ) -> Self {
        let frame = PlanFrame::at(at);
        let within = |place: (f64, f64), metres: f64| {
            let at = frame.point(place);
            f64::from(at.x).hypot(f64::from(at.y)) <= metres
        };
        // A long road's piece can pass by between two far points.
        let passes = |line: &[(f64, f64)]| {
            let points: Vec<Pos2> = line.iter().map(|&place| frame.point(place)).collect();
            crate::street_photos::nearest_on(&points, Pos2::ZERO)
                .is_some_and(|near| f64::from(near.to_vec2().length()) <= STREET_FARTHEST_M)
        };
        let roads = roads
            .filter(|road| !road.name.is_empty() && passes(&road.points))
            .map(|road| (road.name.clone(), road.points.clone()))
            .collect();
        let places = (tiles.iter())
            .flat_map(|tile| &tile.points)
            .filter(|point| {
                let class = point.class.as_str();
                let subclass = point.subclass.as_str();
                point.kind == PointKind::Poi
                    && !point.name.is_empty()
                    && !LEFT_OUT.contains(&class)
                    && !LEFT_OUT.contains(&subclass)
                    && within((point.lat, point.lon), SIGHT_WITHIN_M)
            })
            .map(|point| Owned {
                name: point.name.clone(),
                lat: point.lat,
                lon: point.lon,
                rank: point.rank,
                sight: SIGHTS.contains(&point.class.as_str())
                    || SIGHTS.contains(&point.subclass.as_str()),
            })
            .collect();
        Self { roads, places }
    }

    /// The streets' names on the ground.
    pub fn streets(&self, view: &View<'_>) -> Vec<StreetName> {
        let roads = self.roads.iter();
        streets(view, roads.map(|(name, line)| (name.as_str(), &line[..])))
    }

    /// The places' names, points `scale` times as large as usual.
    pub fn places(&self, view: &View<'_>, scale: f32) -> Vec<PlaceName> {
        let all = self.places.iter().map(|place| Place {
            name: &place.name,
            lat: place.lat,
            lon: place.lon,
            rank: place.rank,
            sight: place.sight,
        });
        places(view, all, scale)
    }
}

/// Where a place looked for is seen, whatever stands before it: its middle, `over_m`
/// metres over the street.
pub fn spot(view: &View<'_>, place: (f64, f64), over_m: f64) -> Option<Pos2> {
    let at = PlanFrame::at(view.at).point(place);
    let point = view.toward(f64::from(at.x), -f64::from(at.y), over_m);
    view.on_screen(point).filter(|at| view.seen.contains(*at))
}

/// A shop, a sight or another place with a name.
#[derive(Clone, Debug, PartialEq)]
pub struct Place<'a> {
    pub name: &'a str,
    pub lat: f64,
    pub lon: f64,
    /// 1 the most important; 0 when nobody says.
    pub rank: u32,
    /// Seen from farther than a shop, and written larger.
    pub sight: bool,
}

/// A place's name in the photo.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceName {
    pub name: String,
    /// Its lower middle on the screen: where the place's front is.
    pub at: Pos2,
    pub metres: f64,
    pub sight: bool,
}

/// Where the front of a place toward (`east`, `north`) metres stands: how far away; `None`
/// when a building hides it.
fn front(around: &Around, (east, north): (f64, f64), sight: bool) -> Option<f64> {
    let away = east.hypot(north);
    let behind = if sight {
        SIGHT_BEHIND_WALL_M
    } else {
        BEHIND_WALL_M
    };
    let walls = around.toward(east.atan2(north).to_degrees());
    match walls.first().filter(|_| around.known()) {
        Some(wall) if wall.metres + behind < away => None,
        Some(wall) => Some(wall.metres.min(away)),
        None => Some(away),
    }
}

/// The names of `places` in `view` (points `scale` times as large as usual), the most
/// important first, none over another.
pub fn places<'a>(
    view: &View<'_>,
    places: impl Iterator<Item = Place<'a>>,
    scale: f32,
) -> Vec<PlaceName> {
    let frame = PlanFrame::at(view.at);
    let mut found: Vec<((bool, u32, u32), PlaceName)> = places
        .filter_map(|place| {
            let at = frame.point((place.lat, place.lon));
            let (east, north) = (f64::from(at.x), -f64::from(at.y));
            let away = east.hypot(north);
            let within = if place.sight {
                SIGHT_WITHIN_M
            } else {
                SHOP_WITHIN_M
            };
            if !(2.0..=within).contains(&away) {
                return None;
            }
            let metres = front(view.around, (east, north), place.sight)?.max(2.0);
            let share = metres / away;
            let over_m = if place.sight {
                SIGHT_NAME_M
            } else {
                SHOP_NAME_M
            };
            let at = view.on_screen(view.toward(east * share, north * share, over_m))?;
            view.seen.contains(at).then(|| {
                let rank = if place.rank == 0 { 99 } else { place.rank };
                (
                    (!place.sight, rank, metres as u32),
                    PlaceName {
                        name: place.name.to_owned(),
                        at,
                        metres,
                        sight: place.sight,
                    },
                )
            })
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
    let mut taken: Vec<Rect> = Vec::new();
    let mut names: Vec<PlaceName> = Vec::new();
    for (_, place) in found {
        let letters = place.name.chars().count() as f32;
        let size = (LABEL_POINTS + Vec2::new(letters * LABEL_LETTER_POINTS, 0.0)) * scale;
        let label = Rect::from_center_size(place.at - Vec2::new(0.0, size.y / 2.0), size);
        // A chain's name in the next tile, and names over each other.
        let again = names
            .iter()
            .any(|other| other.name == place.name && (other.at - place.at).length() < 4.0 * size.y);
        if again || taken.iter().any(|other| other.intersects(label)) {
            continue;
        }
        taken.push(label);
        names.push(place);
        if names.len() == MOST_PLACES {
            break;
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::super::step::tests::house;
    use super::*;

    const METRE: f64 = 1.0 / globecraft_core::METERS_PER_DEGREE;

    fn rect() -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))
    }

    fn view(around: &Around, facing_deg: f64, yaw_deg: f64) -> View<'_> {
        View {
            at: (48.0, 11.0),
            facing_deg,
            look: Look {
                yaw_deg,
                ..Look::default()
            },
            rect: rect(),
            seen: rect(),
            around,
        }
    }

    #[test]
    fn a_street_name_lies_on_the_ground_along_its_street() {
        let around = Around::new(&[], (48.0, 11.0), 0.0);
        let lon = |east_m: f64| 11.0 + east_m * METRE / 48.0_f64.to_radians().cos();
        // Twelve metres north a street leads east, seen in a photo facing east.
        let line = [
            (48.0 + 12.0 * METRE, lon(40.0)),
            (48.0 + 12.0 * METRE, lon(-40.0)),
        ];
        let view = view(&around, 90.0, 270.0);
        let names = streets(&view, [("Gasse", &line[..]), ("", &line[..])].into_iter());
        assert_eq!(names.len(), 1);
        let name = &names[0];
        // Below the horizon, upright and read from left to right.
        let half = half_size("Gasse", name.letter_m.into());
        let (left, right) = (
            name.carried(Vec2::new(-half.x, 0.0)),
            name.carried(Vec2::new(half.x, 0.0)),
        );
        assert!(left.x < right.x && (left.y - right.y).abs() < 3.0);
        assert!(left.y > 300.0);
        let (top, bottom) = (
            name.carried(Vec2::new(0.0, -half.y)),
            name.carried(Vec2::new(0.0, half.y)),
        );
        assert!(top.y < bottom.y);
        // Its middle is where the ground there is seen.
        let middle = name.carried(Vec2::ZERO);
        let down = (CAMERA_HEIGHT_M / 12.0).atan().to_degrees();
        let (_, pitch) = view.look.toward(rect(), middle);
        assert!((pitch + down).abs() < 1.0, "{pitch} {down}");
        // Looking away from the street there is none.
        let away = View {
            look: Look {
                yaw_deg: 90.0,
                ..Look::default()
            },
            ..view
        };
        assert!(streets(&away, [("Gasse", &line[..])].into_iter()).is_empty());
    }

    #[test]
    fn a_place_stands_at_its_front_unless_a_house_hides_it() {
        // The house stands 20 to 40 m to the north.
        let around = Around::new(&house(), (48.0, 11.0), 0.0);
        let view = view(&around, 0.0, 0.0);
        let place = |name, north_m: f64| Place {
            name,
            lat: 48.0 + north_m * METRE,
            lon: 11.0,
            rank: 5,
            sight: false,
        };
        let named = |north_m| places(&view, [place("Bakery", north_m)].into_iter(), 1.0);
        let shop = &named(28.0)[0];
        assert!((shop.metres - 20.0).abs() < 3.0, "{}", shop.metres);
        assert!((shop.at.x - 450.0).abs() < 1.0 && shop.at.y < 300.0);
        // One behind the house is hidden, one in the way before it is not.
        assert!(named(48.0).is_empty());
        assert!((named(10.0)[0].metres - 10.0).abs() < 1.0);
        // Two on one spot: the more important one.
        let two = [
            place("Bakery", 28.0),
            Place {
                rank: 1,
                ..place("Post", 28.0)
            },
        ];
        let names = places(&view, two.into_iter(), 1.0);
        assert_eq!(names.len(), 1);
        assert_eq!(names[0].name, "Post");
    }
}
