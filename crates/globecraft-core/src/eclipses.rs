//! Eclipses of the Sun and of the Moon, and where on the Earth the Moon's shadow falls.
//!
//! From 1900 to 2100 the Sun and the Moon stand where JPL's DE440 has them (`table`), to
//! some metres; at other times where `CelestialFrame` does, to 10 seconds of arc. The path
//! is that of a Moon as round as its deepest valleys, at sea level, as NASA draws it
//! (within 2 km of it); what is seen at a place counts with the Moon's mountains, the
//! place's height and the Sun's size as eclipses show it. What is left is the Earth's
//! turning: a second in 2030, half a minute in 2100 (`earth_turn`).
mod table;

use crate::celestial::{CelestialFrame, MOON_RADIUS_KM};
use crate::earth_turn::Moment;
use crate::math::ll_to_v3;
use crate::time::DAY_SECS;
use glam::{DMat3, DVec3};
use std::f64::consts::TAU;
use std::sync::{LazyLock, OnceLock};

/// 959.63 seconds of arc from 1 au, by which the almanacs reckon.
const SUN_RADIUS_KM: f64 = 696_000.0;
/// 959.95: as large as the Sun looks at an eclipse (Quaglia et al. 2021).
const SUN_AT_ECLIPSES_KM: f64 = 696_232.0;
/// The Moon with its valleys, through which the last sunlight comes, and with its mean
/// edge: 0.272281 and 0.2725076 of the Earth's radius (NASA, IAU).
const MOON_VALLEYS_KM: f64 = 1_736.65;
const MOON_EDGE_KM: f64 = 1_738.09;
const LIGHT_KM_PER_SECOND: f64 = 299_792.458;
/// The Earth's equator and how much its poles are nearer (WGS 84).
const EQUATOR_KM: f64 = 6_378.137;
const FLATTENING: f64 = 1.0 / 298.257_223_563;
/// A new moon known, and from one to the next on average, days.
const NEW_MOON_UNIX: f64 = 947_182_440.0;
const MONTH_DAYS: f64 = 29.530_588_853;

/// The Sun and the Moon as they stand over the turning Earth, km from its middle on its
/// own axes.
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    pub sun: DVec3,
    /// Where its shadow comes from: where it was when the light that arrives now passed it.
    pub moon: DVec3,
    /// The Moon's edge with its mountains, if it is known.
    edge: Option<&'static [u8]>,
}

/// The turn from the celestial axes to the Earth's own, but for its daily turn, for each
/// eclipse of the table: it hardly changes in some hours.
static TURNS: LazyLock<Vec<OnceLock<DMat3>>> =
    LazyLock::new(|| table::ALL.iter().map(|_| OnceLock::new()).collect());

/// The Sun and the Moon on the celestial axes, from the Earth's middle, km.
fn places(unix: f64) -> Option<(Moment, DVec3, DVec3)> {
    let moment = Moment::at_unix(unix)?;
    if let Some((_, known)) = table::at(moment.tt)
        && let Some((sun, moon)) = known.places(moment.tt)
    {
        return Some((moment, sun, moon));
    }
    const STEP_SECS: f64 = 60.0;
    let places = |unix: f64| {
        let frame = CelestialFrame::at_unix(unix).ok()?;
        Some((frame.sun_km()?, frame.moon_km()))
    };
    let (sun, moon) = places(unix)?;
    let (sun_later, moon_later) = places(unix + STEP_SECS)?;
    let sun_speed = (sun_later - sun) / STEP_SECS;
    let moon_speed = (moon_later - moon) / STEP_SECS;
    // Seen from the Sun the Earth goes the other way than the Sun seen from it.
    let took = moon.length() / LIGHT_KM_PER_SECOND;
    Some((moment, sun, moon - (moon_speed - sun_speed) * took))
}

/// How far the shadow's axis passes the Earth's middle, km, and how wide the half shadow is
/// there.
fn misses_by(sun: DVec3, moon: DVec3) -> (f64, f64) {
    let way = moon - sun;
    let between = way.length();
    let axis = way / between;
    let spread = (SUN_RADIUS_KM + MOON_EDGE_KM) / between;
    let wide = MOON_EDGE_KM + moon.dot(-axis) * spread;
    (moon.cross(axis).length(), wide)
}

impl Stand {
    pub fn at(unix: f64) -> Option<Self> {
        let (moment, sun, moon) = places(unix)?;
        let known = table::at(moment.tt);
        let turn = || {
            let rows = sofars::pnp::c2i06a(2_451_545.0, moment.tt);
            DMat3::from_cols_array_2d(&rows).transpose()
        };
        let celestial = match known {
            Some((index, _)) => *TURNS[index].get_or_init(turn),
            None => turn(),
        };
        let own = DMat3::from_rotation_z(-moment.turned()) * celestial;
        Some(Self {
            sun: own * sun,
            moon: own * moon,
            edge: known.and_then(|(_, known)| known.edge),
        })
    }

    /// The way the shadow goes.
    fn axis(&self) -> DVec3 {
        (self.moon - self.sun).normalize()
    }

    /// Where the axis meets the ground first: latitude and longitude.
    pub fn centre(&self) -> Option<(f64, f64)> {
        meets(self.moon, self.axis())
    }

    /// The place on the ground nearest to the shadow's axis.
    pub fn nearest_ground(&self) -> (f64, f64) {
        self.centre().unwrap_or_else(|| {
            let axis = self.axis();
            let foot = (self.moon - axis * self.moon.dot(axis)).normalize();
            (
                foot.z.asin().to_degrees(),
                foot.y.atan2(foot.x).to_degrees(),
            )
        })
    }

    /// How the Sun looks from a place: how much of its width the Moon hides (1 and more:
    /// all of it), how much of its light's disc, and whether it is up.
    pub fn seen_from(&self, lat: f64, lon: f64) -> Seen {
        self.seen_at(lat, lon, 0.0, None)
    }

    /// The same from a place so high, km, with the Moon's mountains (`edge`) or without.
    fn seen_at(&self, lat: f64, lon: f64, high: f64, edge: Option<&[u8]>) -> Seen {
        let place = ground(lat, lon) + ll_to_v3(lat, lon) * high;
        let (sun, moon) = (self.sun - place, self.moon - place);
        let sun_size = (SUN_RADIUS_KM / sun.length()).asin();
        let moon_size = (MOON_EDGE_KM / moon.length()).asin();
        let valleys = (MOON_VALLEYS_KM / moon.length()).asin();
        let apart = sun.angle_between(moon);
        let covered = (sun_size + moon_size - apart) / (2.0 * sun_size);
        let (total, annular) = match edge {
            Some(edge) => rough(sun, moon, edge),
            None => (
                valleys > sun_size && apart < valleys - sun_size,
                valleys <= sun_size && apart < sun_size - valleys,
            ),
        };
        Seen {
            // Where it is wholly hidden: how much larger the Moon is.
            magnitude: if apart < (valleys - sun_size).abs() {
                valleys / sun_size
            } else {
                covered.max(0.0)
            },
            hidden: hidden_share(sun_size, moon_size, apart),
            total,
            annular,
            sun_up: sun.normalize().dot(ll_to_v3(lat, lon)).asin().to_degrees(),
        }
    }

    /// How high the Moon stands over a place, degrees.
    pub fn moon_up(&self, lat: f64, lon: f64) -> f64 {
        let up = ll_to_v3(lat, lon);
        let to = (self.moon - ground(lat, lon)).normalize();
        to.dot(up).asin().to_degrees()
    }

    /// The edge of the shadow in which the Sun is hidden wholly or but for a ring, on the
    /// ground: `count` places round it. Parts that miss the Earth are left out.
    pub fn umbra(&self, count: usize) -> Vec<(f64, f64)> {
        (0..count)
            .filter_map(|index| self.umbra_edge(index as f64 / count as f64))
            .collect()
    }

    /// One place of that edge, `turn` (0 to 1) of the way round the shadow.
    fn umbra_edge(&self, turn: f64) -> Option<(f64, f64)> {
        let axis = self.axis();
        // Square to the Earth's axis, so that they turn evenly with time.
        let a = DVec3::Z.cross(axis).normalize();
        let b = axis.cross(a);
        let between = (self.moon - self.sun).length();
        // The cone round both bodies: its tip lies behind the Moon.
        let sin = (SUN_RADIUS_KM - MOON_VALLEYS_KM) / between;
        let tip = self.moon + axis * (MOON_VALLEYS_KM / sin);
        let cos = (1.0 - sin * sin).sqrt();
        let turn = turn * std::f64::consts::TAU;
        let side = a * turn.cos() + b * turn.sin();
        // Along the cone from the Moon's edge to the tip, and on beyond it.
        let along = axis * cos - side * sin;
        let from = tip - along * (tip - self.moon).length();
        meets(from, along)
    }
}

/// Whether a Moon with this edge hides the whole Sun, or leaves a whole ring of it.
fn rough(sun: DVec3, moon: DVec3, edge: &[u8]) -> (bool, bool) {
    let far = moon.length();
    let to = moon / far;
    let east = DVec3::Z.cross(to).normalize();
    let north = to.cross(east);
    let sun_size = SUN_AT_ECLIPSES_KM / sun.length();
    // The Sun's middle from the Moon's, on the sky.
    let sun = sun.normalize();
    let ahead = sun.dot(to);
    let (x, y) = (sun.dot(east) / ahead, sun.dot(north) / ahead);
    let apart = x.hypot(y);
    if ahead <= 0.0 || apart > sun_size {
        return (false, false);
    }
    let towards = x.atan2(y);
    let (mut hidden, mut ring) = (true, true);
    for index in 0..table::EDGE {
        let turn = (index as f64 + 0.5) / table::EDGE as f64 * TAU;
        let (sin, cos) = (turn - towards).sin_cos();
        // How far the Sun reaches that way from the Moon's middle.
        let reaches = apart * cos + (sun_size * sun_size - (apart * sin).powi(2)).sqrt();
        let moon = (MOON_RADIUS_KM + table::height(edge, index)) / far;
        hidden &= moon >= reaches;
        ring &= moon < reaches;
        if !hidden && !ring {
            break;
        }
    }
    (hidden, ring)
}

/// How an eclipse of the Sun looks from a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub magnitude: f64,
    /// Of the Sun's disc, 0 to 1.
    pub hidden: f64,
    pub total: bool,
    pub annular: bool,
    /// The Sun's height, degrees.
    pub sun_up: f64,
}

/// How much of a disc of size `sun` one of size `moon` hides whose middle is `apart`.
fn hidden_share(sun: f64, moon: f64, apart: f64) -> f64 {
    if apart >= sun + moon {
        return 0.0;
    }
    if apart <= (sun - moon).abs() {
        return (moon / sun).powi(2).min(1.0);
    }
    let corner = |a: f64, b: f64| {
        let cos = (apart * apart + a * a - b * b) / (2.0 * apart * a);
        a * a * cos.clamp(-1.0, 1.0).acos()
    };
    let kite = ((-apart + sun + moon)
        * (apart + sun - moon)
        * (apart - sun + moon)
        * (apart + sun + moon))
        .max(0.0)
        .sqrt()
        / 2.0;
    ((corner(sun, moon) + corner(moon, sun) - kite) / (std::f64::consts::PI * sun * sun))
        .clamp(0.0, 1.0)
}

/// A place at sea level, km.
fn ground(lat: f64, lon: f64) -> DVec3 {
    let (sin, cos) = lat.to_radians().sin_cos();
    let squared = FLATTENING * (2.0 - FLATTENING);
    let down = EQUATOR_KM / (1.0 - squared * sin * sin).sqrt();
    let (east, first) = lon.to_radians().sin_cos();
    DVec3::new(
        down * cos * first,
        down * cos * east,
        down * (1.0 - squared) * sin,
    )
}

/// Where a line first meets the ground.
fn meets(from: DVec3, along: DVec3) -> Option<(f64, f64)> {
    // With the poles drawn out the Earth is a ball.
    let out = DVec3::new(1.0, 1.0, 1.0 / (1.0 - FLATTENING));
    let (from, along) = (from * out, along * out);
    let (a, half_b) = (along.length_squared(), from.dot(along));
    let c = from.length_squared() - EQUATOR_KM * EQUATOR_KM;
    let inside = half_b * half_b - a * c;
    if inside < 0.0 {
        return None;
    }
    let at = from + along * ((-half_b - inside.sqrt()) / a);
    let flat = at.x.hypot(at.y);
    let lat = (at.z / (1.0 - FLATTENING)).atan2(flat);
    Some((lat.to_degrees(), at.y.atan2(at.x).to_degrees()))
}

/// What sort of eclipse it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Total,
    Annular,
    /// Annular at its ends, total between.
    Hybrid,
    Partial,
    /// Of the Moon, in the Earth's half shadow only.
    Penumbral,
}

/// An eclipse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eclipse {
    /// Of the Moon, not of the Sun.
    pub lunar: bool,
    pub kind: Kind,
    /// When it is greatest.
    pub unix: f64,
    /// How much of the Sun's or the Moon's width is hidden where it is greatest.
    pub magnitude: f64,
    /// Where it is greatest: of the Sun, where most is hidden; of the Moon, where it
    /// stands at the zenith.
    pub at: (f64, f64),
    /// When it begins and ends anywhere on the Earth.
    pub lasts: (f64, f64),
}

/// Every eclipse from 1900 to 2100, in order. Worked out once, in some tenths of a second.
pub fn all() -> &'static [Eclipse] {
    static ALL: LazyLock<Vec<Eclipse>> = LazyLock::new(|| {
        (table::ALL.iter())
            .filter_map(|known| {
                let about = Moment::unix_of(known.middle);
                if known.lunar {
                    of_moon(about, NEAR_SECS)
                } else {
                    of_sun(about, NEAR_SECS)
                }
            })
            .collect()
    });
    &ALL
}

/// The table's middles are the greatest moments but for a second.
const NEAR_SECS: f64 = 30.0;
/// The true new moon is up to 14 hours from the mean one.
const FAR_SECS: f64 = 20.0 * HOURS;

/// The `count` eclipses that end after `unix`, the Sun's and the Moon's.
pub fn next(unix: f64, count: usize) -> Vec<Eclipse> {
    let known = all();
    let after = known.partition_point(|eclipse| eclipse.lasts.1 <= unix);
    if after > 0 && known.len() >= after + count {
        return known[after..after + count].to_vec();
    }
    let months = ((unix - NEW_MOON_UNIX) / DAY_SECS / MONTH_DAYS).floor();
    let mut found = Vec::new();
    for half in 0.. {
        if found.len() >= count || half > 60 * count {
            break;
        }
        let about = NEW_MOON_UNIX + (months + f64::from(half as u32) / 2.0) * MONTH_DAYS * DAY_SECS;
        let eclipse = if half % 2 == 0 {
            of_sun(about, FAR_SECS)
        } else {
            of_moon(about, FAR_SECS)
        };
        found.extend(eclipse.filter(|eclipse| eclipse.lasts.1 > unix));
    }
    found
}

/// The time within `reach` seconds of `about` at which `far` is least.
fn least(about: f64, reach: f64, far: impl Fn(f64) -> Option<f64>) -> Option<(f64, f64)> {
    const GOLDEN: f64 = 0.381_966;
    // First coarsely: the Moon's path has one nearest point in some days.
    let mut best = (about, far(about)?);
    let steps = 16;
    for step in -steps..=steps {
        let unix = about + reach * f64::from(step) / f64::from(steps);
        let there = far(unix)?;
        if there < best.1 {
            best = (unix, there);
        }
    }
    let step = reach / f64::from(steps);
    let (mut from, mut to) = (best.0 - step, best.0 + step);
    while to - from > 0.1 {
        let (a, b) = (from + GOLDEN * (to - from), to - GOLDEN * (to - from));
        if far(a)? < far(b)? {
            to = b;
        } else {
            from = a;
        }
    }
    let unix = (from + to) / 2.0;
    Some((unix, far(unix)?))
}

/// When something that holds at `inside` stops doing so, within `reach` seconds on.
fn edge(inside: f64, reach: f64, holds: impl Fn(f64) -> bool) -> f64 {
    let (mut inside, mut outside) = (inside, inside + reach);
    while (outside - inside).abs() > 0.05 {
        let middle = (inside + outside) / 2.0;
        if holds(middle) {
            inside = middle;
        } else {
            outside = middle;
        }
    }
    inside
}

const HOURS: f64 = 3_600.0;

fn of_sun(about: f64, reach: f64) -> Option<Eclipse> {
    let miss = |unix: f64| {
        let (_, sun, moon) = places(unix)?;
        Some(misses_by(sun, moon))
    };
    let (unix, _) = least(about, reach, |unix| Some(miss(unix)?.0))?;
    let touches = |unix: f64| miss(unix).is_some_and(|(by, wide)| by < EQUATOR_KM + wide);
    if !touches(unix) {
        return None;
    }
    let stand = Stand::at(unix)?;
    let at = stand.nearest_ground();
    let seen = stand.seen_from(at.0, at.1);
    let kind = if stand.centre().is_none() && !(seen.total || seen.annular) {
        Kind::Partial
    } else if seen.annular {
        Kind::Annular
    } else if ends_annular(unix) {
        Kind::Hybrid
    } else {
        Kind::Total
    };
    Some(Eclipse {
        lunar: false,
        kind,
        unix,
        magnitude: seen.magnitude,
        at,
        lasts: (
            edge(unix, -4.0 * HOURS, touches),
            edge(unix, 4.0 * HOURS, touches),
        ),
    })
}

/// Whether the shadow is too short where it first touches the Earth.
fn ends_annular(unix: f64) -> bool {
    let first = edge(unix, -4.0 * HOURS, |unix| {
        Stand::at(unix).is_some_and(|stand| stand.centre().is_some())
    });
    let stand = Stand::at(first + 5.0);
    let there = stand.and_then(|stand| Some((stand, stand.centre()?)));
    there.is_some_and(|(stand, (lat, lon))| stand.seen_from(lat, lon).annular)
}

fn of_moon(about: f64, reach: f64) -> Option<Eclipse> {
    // The angles by which the Moon's middle is from the shadow's, and the shadows' sizes.
    let look = |unix: f64| {
        let (_, sun, moon) = places(unix)?;
        let apart = moon.angle_between(-sun);
        let far = moon.length();
        // The shadow is the flattened Earth's with 87 km of its air (Herald and Sinnott
        // 2014, from the times of 22,539 craters).
        const AIR_KM: f64 = 87.0;
        let axis = -sun.normalize();
        let beside = (moon - axis * moon.dot(axis)).normalize();
        let earth = EQUATOR_KM * (1.0 - FLATTENING * beside.z * beside.z) + AIR_KM;
        let parallax = (earth / far).asin();
        let (sun_size, sun_parallax) = (SUN_RADIUS_KM / sun.length(), earth / sun.length());
        let moon_size = (MOON_EDGE_KM / far).asin();
        let full = parallax + sun_parallax - sun_size;
        let half = parallax + sun_parallax + sun_size;
        Some((apart, moon_size, full, half))
    };
    let (unix, _) = least(about, reach, |unix| Some(look(unix)?.0))?;
    let (apart, moon_size, full, half) = look(unix)?;
    let moon = Stand::at(unix)?.moon;
    if apart > half + moon_size {
        return None;
    }
    let in_full = (full + moon_size - apart) / (2.0 * moon_size);
    let in_half = (half + moon_size - apart) / (2.0 * moon_size);
    let (kind, magnitude) = if in_full >= 1.0 {
        (Kind::Total, in_full)
    } else if in_full > 0.0 {
        (Kind::Partial, in_full)
    } else {
        (Kind::Penumbral, in_half)
    };
    // One sees it begin when the Moon goes into the full shadow, if it does.
    let touches = |unix: f64| {
        look(unix).is_some_and(|(apart, moon_size, full, half)| {
            let shadow = if in_full > 0.0 { full } else { half };
            apart < shadow + moon_size
        })
    };
    let over = moon.normalize();
    Some(Eclipse {
        lunar: true,
        kind,
        unix,
        magnitude,
        at: (
            over.z.asin().to_degrees(),
            over.y.atan2(over.x).to_degrees(),
        ),
        lasts: (
            edge(unix, -4.0 * HOURS, touches),
            edge(unix, 4.0 * HOURS, touches),
        ),
    })
}

/// A place, latitude and longitude, and when the shadow is there.
pub type Timed = (f64, (f64, f64));

/// The path of the full shadow (or of the ring) over the Earth: its middle line with the
/// time at each place, and its two edges.
#[derive(Clone, Debug, Default)]
pub struct Path {
    pub middle: Vec<Timed>,
    pub edges: [Vec<Timed>; 2],
}

/// The path of an eclipse of the Sun; none for a partial one and for the Moon's.
pub fn path(eclipse: &Eclipse) -> Option<Path> {
    const STEP_SECS: f64 = 60.0;
    // Where the Sun rises and sets the shadow goes hundreds of kilometres in seconds.
    const ENDS_SECS: f64 = 420.0;
    const ENDS_STEP_SECS: f64 = 2.0;
    if eclipse.lunar || eclipse.kind == Kind::Partial {
        return None;
    }
    let central = |unix: f64| Stand::at(unix).is_some_and(|stand| stand.centre().is_some());
    if !central(eclipse.unix) {
        return None;
    }
    let from = edge(eclipse.unix, -4.0 * HOURS, central);
    let to = edge(eclipse.unix, 4.0 * HOURS, central);
    let every = |from: f64, to: f64| {
        let mut unix = from;
        std::iter::from_fn(move || {
            let now = unix;
            let to_end = (now - from).min(to - now);
            unix += if to_end < ENDS_SECS {
                ENDS_STEP_SECS
            } else {
                STEP_SECS
            };
            (now < to).then_some(now)
        })
        .chain(std::iter::once(to))
    };
    let mut path = Path {
        middle: every(from, to)
            .filter_map(|unix| Some((unix, Stand::at(unix)?.centre()?)))
            .collect(),
        ..Path::default()
    };
    // A side of the shadow is on the ground before its middle is, and after.
    let touches = |unix: f64| Stand::at(unix).is_some_and(|stand| !stand.umbra(24).is_empty());
    let (first, last) = (
        edge(from, -0.5 * HOURS, touches),
        edge(to, 0.5 * HOURS, touches),
    );
    // From the middle to either end: near the ends the shadow's tip at the Earth's rim looks
    // like another side, and the one that goes on from the last place is the true one.
    type Sides = (f64, Vec<(usize, (f64, f64))>);
    let (before, after): (Vec<Sides>, Vec<Sides>) = every(first, last)
        .map(|unix| (unix, farthest_sides(unix)))
        .partition(|(unix, _)| *unix < eclipse.unix);
    for (side, edge) in path.edges.iter_mut().enumerate() {
        let follow = |times: &mut dyn Iterator<Item = &Sides>| {
            let mut found: Vec<Timed> = Vec::new();
            for (unix, sides) in times {
                let last = found.last().map(|(_, at)| ll_to_v3(at.0, at.1));
                let far =
                    |at: &(f64, f64)| last.map_or(0.0, |last| last.distance(ll_to_v3(at.0, at.1)));
                let places = sides.iter().copied();
                let next = (places.filter(|(of, _)| *of == side))
                    .min_by(|(_, a), (_, b)| far(a).total_cmp(&far(b)));
                found.extend(next.map(|(_, at)| (*unix, at)));
            }
            found
        };
        *edge = follow(&mut before.iter().rev());
        edge.reverse();
        edge.extend(follow(&mut after.iter()));
    }
    path.edges = path.edges.map(without_loose_ends);
    Some(path)
}

/// An edge from its middle as far to both ends as it goes on forward: where the shadow
/// just touches the Earth's rim, its last places are not in order.
fn without_loose_ends(edge: Vec<Timed>) -> Vec<Timed> {
    let place = |index: usize| {
        let (_, (lat, lon)) = edge[index];
        ll_to_v3(lat, lon)
    };
    let back = |index: usize| {
        let (a, b, c) = (place(index - 1), place(index), place(index + 1));
        (b - a).dot(c - b) <= 0.0
    };
    if edge.len() < 3 {
        return edge;
    }
    let middle = edge.len() / 2;
    let last = edge.len() - 1;
    let first = (1..=middle).rev().find(|index| back(*index)).unwrap_or(0);
    let end = (middle..last).find(|index| back(*index)).unwrap_or(last);
    edge[first..=end].to_vec()
}

/// Where the shadow's edge goes along itself just then: on either side of these places the
/// ground is never within the shadow. With the side it is on, 0 or 1.
fn farthest_sides(unix: f64) -> Vec<(usize, (f64, f64))> {
    const PLACES: usize = 360;
    const SOON_SECS: f64 = 0.5;
    let stand = |by: f64| Stand::at(unix + by);
    let (Some(now), Some(soon), Some(before)) = (stand(0.0), stand(SOON_SECS), stand(-SOON_SECS))
    else {
        return Vec::new();
    };
    // Whether each place of the edge moves out of the shadow or into it.
    let moves: Vec<Option<(DVec3, f64)>> = (0..PLACES)
        .map(|index| {
            let round = |by: f64| (index as f64 + by) / PLACES as f64;
            let place = |stand: &Stand, by: f64| {
                let (lat, lon) = stand.umbra_edge(round(by))?;
                Some(ll_to_v3(lat, lon))
            };
            let (at, next) = (place(&now, 0.0)?, place(&now, 0.02)?);
            // At the Earth's rim one of the two is off it.
            let on = (place(&soon, 0.0).map(|later| later - at))
                .or_else(|| Some(at - place(&before, 0.0)?))?;
            Some((at, (next - at).cross(on).dot(at)))
        })
        .collect();
    (0..PLACES)
        .filter_map(|index| {
            let (a, out_a) = moves[index]?;
            let (b, out_b) = moves[(index + 1) % PLACES]?;
            if (out_a > 0.0) == (out_b > 0.0) {
                return None;
            }
            let at = a.lerp(b, out_a / (out_a - out_b)).normalize();
            let place = (at.z.asin().to_degrees(), at.y.atan2(at.x).to_degrees());
            Some((usize::from(out_a > 0.0), place))
        })
        .collect()
}

/// How an eclipse of the Sun goes at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Here {
    pub begins: f64,
    pub greatest: f64,
    pub ends: f64,
    /// When it is greatest.
    pub seen: Seen,
    /// How long the Sun is hidden wholly, or but for a ring, seconds.
    pub full_secs: f64,
}

/// An eclipse of the Sun at a place so many km over the sea; none where it is not seen or
/// the Sun is down all the while.
pub fn at_place(eclipse: &Eclipse, lat: f64, lon: f64, high: f64) -> Option<Here> {
    if eclipse.lunar {
        return None;
    }
    let seen = |unix: f64| {
        let stand = Stand::at(unix)?;
        Some(stand.seen_at(lat, lon, high, stand.edge))
    };
    let place = ground(lat, lon) + ll_to_v3(lat, lon) * high;
    let apart = |unix: f64| {
        let stand = Stand::at(unix)?;
        Some((stand.sun - place).angle_between(stand.moon - place))
    };
    let (greatest, _) = least(eclipse.unix, 3.0 * HOURS, apart)?;
    let there = seen(greatest).filter(|seen| seen.magnitude > 0.0)?;
    let partly = |unix: f64| seen(unix).is_some_and(|seen| seen.magnitude > 0.0);
    let begins = edge(greatest, -3.0 * HOURS, partly);
    let ends = edge(greatest, 3.0 * HOURS, partly);
    let up = |unix: f64| seen(unix).is_some_and(|seen| seen.sun_up > -0.8);
    if ![begins, greatest, ends].into_iter().any(up) {
        return None;
    }
    let fully = |unix: f64| seen(unix).is_some_and(|seen| seen.total || seen.annular);
    let full_secs = if there.total || there.annular {
        edge(greatest, 0.25 * HOURS, fully) - edge(greatest, -0.25 * HOURS, fully)
    } else {
        0.0
    };
    Some(Here {
        begins,
        greatest,
        ends,
        seen: there,
        full_secs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::haversine_km;

    /// NASA's figures (Eclipse Predictions by Fred Espenak, NASA's GSFC): when greatest
    /// (hours TT from J2000's noon on that day), where, how wide the path is there and how
    /// long the full eclipse lasts.
    const KNOWN: [(Timed, Kind, f64, f64); 6] = [
        // 8 April 2024, 18:18:29 TT.
        ((8_864.262_84, (25.29, -104.14)), Kind::Total, 197.5, 268.0),
        // 12 August 2026, 17:47:06.
        ((9_720.241_04, (65.22, -25.23)), Kind::Total, 293.9, 138.0),
        // 6 February 2027, 16:00:48: a ring.
        ((9_898.167_22, (-31.3, -48.5)), Kind::Annular, 281.6, 471.0),
        // 2 August 2027, 10:07:50.
        ((10_074.922_11, (25.5, 33.18)), Kind::Total, 257.7, 383.0),
        // 26 January 2028, 15:08:59: a ring.
        ((10_252.131_24, (2.96, -51.56)), Kind::Annular, 323.0, 627.0),
        // 22 July 2028, 02:56:40.
        ((10_429.622_69, (-15.6, 126.7)), Kind::Total, 230.0, 310.0),
    ];

    #[test]
    fn eclipses_of_the_sun_are_where_and_when_nasa_has_them() {
        for ((tt, at), kind, wide, lasts) in KNOWN {
            let unix = Moment::unix_of(tt);
            let eclipse = next(unix - 5.0 * DAY_SECS, 1)[0];
            assert!(!eclipse.lunar && eclipse.kind == kind, "{eclipse:?}");
            let late = eclipse.unix - unix;
            assert!(late.abs() < 1.5, "{late} s");
            // NASA's tables turn the Earth by a forecast that is some 6 s too slow.
            let off = haversine_km(eclipse.at, at);
            assert!(off < 8.0, "{off} km off: {eclipse:?}");
            let path = path(&eclipse).unwrap();
            assert!(path.middle.len() > 85);
            // The shadow comes and goes where the Sun rises and sets, but for its last leap.
            for edge in &path.edges {
                for (when, at) in [edge.first().unwrap(), edge.last().unwrap()] {
                    let up = Stand::at(*when).unwrap().seen_from(at.0, at.1).sun_up;
                    assert!(up.abs() < 4.0, "ends {up} degrees over the horizon");
                }
            }
            let [one, other] = &path.edges;
            let there = (one.iter())
                .min_by(|a, b| (a.0 - unix).abs().total_cmp(&(b.0 - unix).abs()))
                .unwrap();
            let width = (other.iter())
                .map(|place| haversine_km(there.1, place.1))
                .fold(f64::MAX, f64::min);
            // Both edges go on smoothly to where the shadow leaves the Earth.
            for edge in &path.edges {
                for pair in edge.windows(3) {
                    let way = |a: usize| {
                        ll_to_v3(pair[a + 1].1.0, pair[a + 1].1.1)
                            - ll_to_v3(pair[a].1.0, pair[a].1.1)
                    };
                    assert!(way(0).dot(way(1)) > 0.0, "turns back at {pair:?}");
                }
            }
            assert!((width / wide - 1.0).abs() < 0.02, "{width} km wide");
            let here = at_place(&eclipse, eclipse.at.0, eclipse.at.1, 0.0).unwrap();
            // The mountains and the Sun's true size make it shorter than NASA's round Moon.
            let longer = here.full_secs - lasts;
            assert!((-12.0..1.0).contains(&longer), "{longer} s, {eclipse:?}");
        }
    }

    #[test]
    fn the_paths_southern_edge_passes_between_madrid_and_soria() {
        // 12 August 2026: Soria and Valencia lie in the path, Madrid just beside it.
        let eclipse = next(1_786_556_751.0 - DAY_SECS, 1)[0];
        let path = path(&eclipse).unwrap();
        let south_at = |lon: f64| {
            let edges = path.edges.iter().map(|edge| {
                let near = |a: &Timed| (a.1.1 - lon).abs();
                let late = edge.iter().filter(|a| a.0 > eclipse.unix);
                late.min_by(|a, b| near(a).total_cmp(&near(b))).unwrap().1.0
            });
            edges.fold(f64::MAX, f64::min)
        };
        assert!((40.2..41.7).contains(&south_at(-3.7)), "{}", south_at(-3.7));
        assert!(
            (38.5..39.45).contains(&south_at(-0.4)),
            "{}",
            south_at(-0.4)
        );
        for (lat, lon, whole) in [
            (41.76, -2.46, true),
            (39.47, -0.38, true),
            (40.0, -4.0, false),
        ] {
            let here = at_place(&eclipse, lat, lon, 0.0).unwrap();
            assert_eq!(here.seen.total, whole, "{lat} {lon}: {here:?}");
        }
    }

    #[test]
    fn a_place_beside_the_path_sees_part_of_it() {
        // 12 August 2026 from Jena: 84 % of the Sun hidden about 20:14 CEST, low in the
        // west.
        let eclipse = next(1_786_556_751.0 - DAY_SECS, 1)[0];
        let jena = at_place(&eclipse, 50.927, 11.589, 0.2).unwrap();
        assert!((jena.seen.hidden - 0.86).abs() < 0.04, "{jena:?}");
        assert!((jena.greatest - 1_786_558_440.0).abs() < 240.0, "{jena:?}");
        assert!((0.0..8.0).contains(&jena.seen.sun_up) && jena.full_secs == 0.0);
        assert!(at_place(&eclipse, -40.0, 150.0, 0.0).is_none());
    }

    #[test]
    fn the_next_eclipses_come_in_their_order() {
        // After 26 December 2026: 6 February (ring), 20 February (Moon, half shadow),
        // 18 July (a seven hundredth of the Moon in the half shadow), 2 August, 17 August
        // (half shadow), 12 January 2028.
        let next = next(1_798_243_200.0, 6);
        let told: Vec<(bool, Kind)> = next.iter().map(|one| (one.lunar, one.kind)).collect();
        assert_eq!(
            told,
            [
                (false, Kind::Annular),
                (true, Kind::Penumbral),
                (true, Kind::Penumbral),
                (false, Kind::Total),
                (true, Kind::Penumbral),
                (true, Kind::Partial),
            ]
        );
        assert!(
            (next[1].unix - 1_803_165_180.0).abs() < 300.0,
            "{}",
            next[1].unix
        );
        // The total one of 3 March 2026: greatest 11:33:46 UT, 1.151.
        let march = super::next(1_772_409_600.0, 1)[0];
        assert!(march.lunar && march.kind == Kind::Total);
        assert!(
            (march.unix - 1_772_537_626.0).abs() < 90.0,
            "{}",
            march.unix
        );
        assert!(
            (march.magnitude - 1.151).abs() < 0.02,
            "{}",
            march.magnitude
        );
    }

    #[test]
    fn there_are_as_many_eclipses_as_in_nasas_catalogues() {
        // 1901 to 2100: 452 of the Sun and 457 of the Moon; 2001 to 2100: 77 partial, 72
        // rings, 68 total and 7 of both.
        let years = |from: f64, to: f64| {
            let [from, to] = [from, to].map(|year| (year - 2_000.0) * 365.25 - 0.5);
            let inside = move |one: &&Eclipse| {
                let tt = Moment::at_unix(one.unix).unwrap().tt;
                (from..to).contains(&tt)
            };
            all().iter().filter(inside)
        };
        assert_eq!(
            years(1_901.0, 2_101.0).filter(|one| !one.lunar).count(),
            452
        );
        assert_eq!(years(1_901.0, 2_101.0).filter(|one| one.lunar).count(), 457);
        let of = |kind: Kind| {
            let suns = years(2_001.0, 2_101.0).filter(|one| !one.lunar);
            suns.filter(|one| one.kind == kind).count()
        };
        let kinds = [Kind::Partial, Kind::Annular, Kind::Total, Kind::Hybrid];
        assert_eq!(kinds.map(of), [77, 72, 68, 7]);
        assert!(all().windows(2).all(|pair| pair[0].unix < pair[1].unix));
    }

    #[test]
    fn beside_the_paths_edge_the_mountains_count() {
        // 2 August 2027: Luxor 6 min 20 s, Malaga under two minutes, Seville none.
        let eclipse = next(1_817_201_196.0 - DAY_SECS, 1)[0];
        let long =
            |lat: f64, lon: f64, high: f64| at_place(&eclipse, lat, lon, high).unwrap().full_secs;
        assert!((long(25.69, 32.64, 0.08) - 380.0).abs() < 6.0);
        assert!((100.0..125.0).contains(&long(36.72, -4.42, 0.01)));
        assert_eq!(long(37.39, -5.99, 0.01), 0.0);
        // A place high up sees the low Sun of 12 August 2026 as from another place.
        let eclipse = next(1_786_556_751.0 - DAY_SECS, 1)[0];
        let long = |high: f64| at_place(&eclipse, 40.42, -3.0, high).unwrap().full_secs;
        assert!((long(0.0) - long(2.0)).abs() > 1.0);
    }
}
