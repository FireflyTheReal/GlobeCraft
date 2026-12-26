//! Eclipses of the Sun and of the Moon, and where on the Earth the Moon's shadow falls.
//!
//! The Moon's place is good to about 10 seconds of arc (`CelestialFrame::sky_bodies`): a
//! path of totality lies within some 10 to 20 km of the published one, its times within
//! half a minute. The Moon counts as a ball without mountains.
use crate::celestial::{CelestialFrame, MOON_RADIUS_KM};
use crate::math::ll_to_v3;
use crate::time::DAY_SECS;
use glam::DVec3;

const SUN_RADIUS_KM: f64 = 695_700.0;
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
}

impl Stand {
    pub fn at(unix: f64) -> Option<Self> {
        const STEP_SECS: f64 = 60.0;
        let places = |unix: f64| {
            let frame = CelestialFrame::at_unix(unix).ok()?;
            Some((frame, frame.sun_km()?, frame.moon_km()))
        };
        let (frame, sun, moon) = places(unix)?;
        let (_, sun_later, moon_later) = places(unix + STEP_SECS)?;
        let sun_speed = (sun_later - sun) / STEP_SECS;
        let moon_speed = (moon_later - moon) / STEP_SECS;
        // Seen from the Sun the Earth goes the other way than the Sun seen from it.
        let took = moon.length() / LIGHT_KM_PER_SECOND;
        let moon = moon - (moon_speed - sun_speed) * took;
        Some(Self {
            sun: frame.earth_fixed(sun),
            moon: frame.earth_fixed(moon),
        })
    }

    /// The way the shadow goes.
    fn axis(&self) -> DVec3 {
        (self.moon - self.sun).normalize()
    }

    /// How far the shadow's axis passes the Earth's middle, km.
    fn misses_by(&self) -> f64 {
        self.moon.cross(self.axis()).length()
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
        let place = ground(lat, lon);
        let (sun, moon) = (self.sun - place, self.moon - place);
        let sun_size = (SUN_RADIUS_KM / sun.length()).asin();
        let moon_size = (MOON_RADIUS_KM / moon.length()).asin();
        let apart = sun.angle_between(moon);
        let covered = (sun_size + moon_size - apart) / (2.0 * sun_size);
        Seen {
            magnitude: covered.max(0.0),
            hidden: hidden_share(sun_size, moon_size, apart),
            total: moon_size > sun_size && apart < moon_size - sun_size,
            annular: moon_size <= sun_size && apart < sun_size - moon_size,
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
        let sin = (SUN_RADIUS_KM - MOON_RADIUS_KM) / between;
        let tip = self.moon + axis * (MOON_RADIUS_KM / sin);
        let cos = (1.0 - sin * sin).sqrt();
        let turn = turn * std::f64::consts::TAU;
        let side = a * turn.cos() + b * turn.sin();
        // Along the cone from the Moon's edge to the tip, and on beyond it.
        let along = axis * cos - side * sin;
        let from = tip - along * (tip - self.moon).length();
        meets(from, along)
    }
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

/// The `count` eclipses that end after `unix`, the Sun's and the Moon's.
pub fn next(unix: f64, count: usize) -> Vec<Eclipse> {
    let months = ((unix - NEW_MOON_UNIX) / DAY_SECS / MONTH_DAYS).floor();
    let mut found = Vec::new();
    for half in 0.. {
        if found.len() >= count || half > 60 * count {
            break;
        }
        let about = NEW_MOON_UNIX + (months + f64::from(half as u32) / 2.0) * MONTH_DAYS * DAY_SECS;
        let eclipse = if half % 2 == 0 {
            of_sun(about)
        } else {
            of_moon(about)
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
    while to - from > 1.0 {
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
    while (outside - inside).abs() > 1.0 {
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

fn of_sun(about: f64) -> Option<Eclipse> {
    let miss = |unix: f64| Some(Stand::at(unix)?.misses_by());
    // The true new moon is up to 14 hours from the mean one.
    let (unix, misses) = least(about, 20.0 * HOURS, miss)?;
    let stand = Stand::at(unix)?;
    let between = (stand.moon - stand.sun).length();
    // How wide the half shadow is where it passes the Earth's middle.
    let spread = (SUN_RADIUS_KM + MOON_RADIUS_KM) / between;
    let half_shadow = |stand: &Stand| MOON_RADIUS_KM + stand.moon.dot(-stand.axis()) * spread;
    if misses > EQUATOR_KM + half_shadow(&stand) {
        return None;
    }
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
    let touches =
        |unix: f64| Stand::at(unix).is_some_and(|s| s.misses_by() < EQUATOR_KM + half_shadow(&s));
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

fn of_moon(about: f64) -> Option<Eclipse> {
    // The angles by which the Moon's middle is from the shadow's, and the shadows' sizes.
    let look = |unix: f64| {
        let frame = CelestialFrame::at_unix(unix).ok()?;
        let (sun, moon) = (frame.sun_km()?, frame.moon_km());
        let apart = moon.angle_between(-sun);
        let far = moon.length();
        let earth = EQUATOR_KM * (1.0 - FLATTENING / 2.0);
        // Its air makes the Earth's shadow larger (Danjon).
        let parallax = 1.01 * earth / far;
        let (sun_size, sun_parallax) = (SUN_RADIUS_KM / sun.length(), earth / sun.length());
        let moon_size = MOON_RADIUS_KM / far;
        let full = parallax + sun_parallax - sun_size;
        let half = parallax + sun_parallax + sun_size;
        Some((apart, moon_size, full, half, frame.earth_fixed(moon)))
    };
    let (unix, _) = least(about, 20.0 * HOURS, |unix| Some(look(unix)?.0))?;
    let (apart, moon_size, full, half, moon) = look(unix)?;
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
        look(unix).is_some_and(|(apart, moon_size, full, half, _)| {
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

/// An eclipse of the Sun at a place; none where it is not seen or the Sun is down all the
/// while.
pub fn at_place(eclipse: &Eclipse, lat: f64, lon: f64) -> Option<Here> {
    if eclipse.lunar {
        return None;
    }
    let seen = |unix: f64| Stand::at(unix).map(|stand| stand.seen_from(lat, lon));
    let place = ground(lat, lon);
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
        // Finer than the seconds `edge` stops at does not matter.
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

    /// NASA's figures (F. Espenak): when greatest, where, how wide the path is there and
    /// how long the full eclipse lasts.
    const KNOWN: [(Timed, Kind, f64, f64); 4] = [
        // 8 April 2024, 18:17:21 UT.
        (
            (1_712_600_241.0, (25.29, -104.14)),
            Kind::Total,
            197.5,
            268.0,
        ),
        // 12 August 2026, 17:45:51.
        (
            (1_786_556_751.0, (65.22, -25.23)),
            Kind::Total,
            293.9,
            138.0,
        ),
        // 6 February 2027, 15:59:48: a ring.
        (
            (1_801_929_588.0, (-31.3, -48.5)),
            Kind::Annular,
            281.6,
            471.0,
        ),
        // 2 August 2027, 10:06:36.
        ((1_817_201_196.0, (25.5, 33.18)), Kind::Total, 257.7, 383.0),
    ];

    #[test]
    fn eclipses_of_the_sun_are_where_and_when_nasa_has_them() {
        for ((unix, at), kind, wide, lasts) in KNOWN {
            let eclipse = next(unix - 5.0 * DAY_SECS, 1)[0];
            assert!(!eclipse.lunar && eclipse.kind == kind, "{eclipse:?}");
            assert!(
                (eclipse.unix - unix).abs() < 60.0,
                "{}",
                eclipse.unix - unix
            );
            let off = haversine_km(eclipse.at, at);
            assert!(off < 40.0, "{off} km off: {eclipse:?}");
            let path = path(&eclipse).unwrap();
            assert!(path.middle.len() > 85);
            // The shadow comes and goes where the Sun rises and sets, but for its last leap.
            for edge in &path.edges {
                for (when, at) in [edge.first().unwrap(), edge.last().unwrap()] {
                    let up = Stand::at(*when).unwrap().seen_from(at.0, at.1).sun_up;
                    assert!(up.abs() < 3.0, "ends {up} degrees over the horizon");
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
            assert!((width / wide - 1.0).abs() < 0.06, "{width} km wide");
            let here = at_place(&eclipse, eclipse.at.0, eclipse.at.1).unwrap();
            assert!((here.full_secs - lasts).abs() < 8.0, "{}", here.full_secs);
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
            let here = at_place(&eclipse, lat, lon).unwrap();
            assert_eq!(here.seen.total, whole, "{lat} {lon}: {here:?}");
        }
    }

    #[test]
    fn a_place_beside_the_path_sees_part_of_it() {
        // 12 August 2026 from Jena: 84 % of the Sun hidden about 20:14 CEST, low in the
        // west.
        let eclipse = next(1_786_556_751.0 - DAY_SECS, 1)[0];
        let jena = at_place(&eclipse, 50.927, 11.589).unwrap();
        assert!((jena.seen.hidden - 0.86).abs() < 0.04, "{jena:?}");
        assert!((jena.greatest - 1_786_558_440.0).abs() < 240.0, "{jena:?}");
        assert!((0.0..8.0).contains(&jena.seen.sun_up) && jena.full_secs == 0.0);
        assert!(at_place(&eclipse, -40.0, 150.0).is_none());
    }

    #[test]
    fn the_next_eclipses_come_in_their_order() {
        // After 26 December 2026: 6 February (ring), 20 February (Moon, half shadow),
        // 2 August, 17 August (half shadow), 12 January 2028. That of 18 July 2027, when a
        // seven hundredth of the Moon goes into the half shadow, is not found.
        let next = next(1_798_243_200.0, 5);
        let told: Vec<(bool, Kind)> = next.iter().map(|one| (one.lunar, one.kind)).collect();
        assert_eq!(
            told,
            [
                (false, Kind::Annular),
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
}
