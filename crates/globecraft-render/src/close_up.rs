//! The disc of the Sun, the Moon or a planet as a glass shows it: its map, turned and lit
//! as it is at the moment, Saturn's rings, the shadows of its moons, and where these stand
//! about it. For the hosts to lay on their sky, north up and east left as there.
use glam::{DMat3, DVec3, Vec3};
use globecraft_core::EARTH_RADIUS_KM;
use globecraft_core::celestial::{CelestialFrame, SkyBodyKind};
use globecraft_core::earth_model::EarthModel;
use globecraft_core::planets::{
    MOONS, Moon, body_from_celestial, great_red_spot_west_deg, radii_km,
};
use globecraft_core::rings;
use std::sync::{Arc, Mutex};

const SUN_RADIUS_KM: f64 = 695_700.0;
const LIGHT_KM_A_DAY: f64 = 299_792.458 * 86_400.0;
const RADIANS_AN_ARCSECOND: f64 = std::f64::consts::PI / 648_000.0;
/// The picture reaches a little past the disc or the rings.
const ROOM: f64 = 1.04;
/// The most pixels a side.
pub const MOST_PIXELS: usize = 1_536;
/// Up to so many pixels a side each is looked at four times.
const FINE_PIXELS: usize = 768;

/// A disc and what stands about it.
pub struct CloseUp {
    /// From the middle of the picture to its side, seconds of arc.
    pub half_arcsec: f64,
    /// The disc's own radius.
    pub radius_arcsec: f64,
    /// Pixels a side.
    pub side: usize,
    /// Its light on black, row by row from the north, east to the left; `covers` tells
    /// how much of what lies behind each pixel it hides (255: all).
    pub light: Vec<[u8; 3]>,
    pub covers: Vec<u8>,
    pub moons: Vec<MoonSeen>,
}

/// A planet's moon beside it.
#[derive(Clone, Copy, Debug)]
pub struct MoonSeen {
    /// Its place in [`MOONS`].
    pub index: usize,
    /// How far east and north of the planet's middle, seconds of arc.
    pub east_arcsec: f64,
    pub north_arcsec: f64,
    pub radius_arcsec: f64,
    pub magnitude: f64,
    pub stands: MoonStands,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoonStands {
    Beside,
    /// Between us and the planet's disc.
    InFront,
    /// Hidden by the planet.
    Behind,
    /// In the planet's shadow, so dark.
    InShadow,
}

/// A body from a place on Earth: all on the celestial axes, km from its middle.
struct View {
    /// From the body to the watcher, and to the Sun.
    watcher: DVec3,
    sun: DVec3,
    /// The way to it, east and north in the sky there.
    ahead: DVec3,
    east: DVec3,
    north: DVec3,
    /// Days from J2000 when the light seen now left it.
    then: f64,
}

fn view(lat: f64, lon: f64, unix: f64, body: Option<SkyBodyKind>) -> Option<View> {
    let frame = CelestialFrame::at_unix(unix).ok()?;
    let stands = EarthModel::default().geometry().position(lat, lon) * EARTH_RADIUS_KM;
    let stands = frame.direction(stands);
    let sun = frame.sun_km()?;
    let place = match body {
        None => sun,
        Some(kind) => {
            let bodies = frame.sky_bodies();
            bodies.iter().find(|one| one.kind == kind)?.position_km
        }
    };
    let to = place - stands;
    let ahead = to.normalize();
    let east = DVec3::Z.cross(ahead).normalize_or(DVec3::X);
    Some(View {
        watcher: -to,
        sun: sun - place,
        ahead,
        east,
        north: ahead.cross(east),
        then: frame.days() - to.length() / LIGHT_KM_A_DAY,
    })
}

/// The disc of `body` (`None`: the Sun) from a place on Earth, `side` pixels wide.
pub fn close_up(
    lat: f64,
    lon: f64,
    unix: f64,
    body: Option<SkyBodyKind>,
    side: usize,
) -> Option<CloseUp> {
    let view = view(lat, lon, unix, body)?;
    let side = side.clamp(8, MOST_PIXELS);
    let far = view.watcher.length();
    let radius = body.map_or(SUN_RADIUS_KM, |kind| radii_km(kind).0);
    let reaches = if body == Some(SkyBodyKind::Saturn) {
        A_RING_KM
    } else {
        radius
    };
    let half = (reaches / far).asin().tan() * ROOM;
    let globe = Globe::new(&view, body, (side as f64 / half * radius / far) as usize);
    let looks: &[(f64, f64)] = if side <= FINE_PIXELS {
        &[(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
    } else {
        &[(0.5, 0.5)]
    };
    let mut light = Vec::with_capacity(side * side);
    let mut covers = Vec::with_capacity(side * side);
    for row in 0..side {
        for column in 0..side {
            let (mut sum, mut hidden) = (Vec3::ZERO, 0.0);
            for (x, y) in looks {
                let east = 1.0 - 2.0 * (column as f64 + x) / side as f64;
                let north = 1.0 - 2.0 * (row as f64 + y) / side as f64;
                let way = view.ahead + (view.east * east + view.north * north) * half;
                let (colour, covered) = globe.seen(way.normalize());
                sum += colour;
                hidden += covered;
            }
            let share = 1.0 / looks.len() as f32;
            light.push(display(sum * share));
            covers.push((hidden * share * 255.0 + 0.5) as u8);
        }
    }
    Some(CloseUp {
        half_arcsec: half.atan() / RADIANS_AN_ARCSECOND,
        radius_arcsec: (radius / far).asin() / RADIANS_AN_ARCSECOND,
        side,
        light,
        covers,
        moons: body.map_or_else(Vec::new, |kind| moons_about(&view, kind)),
    })
}

/// Light as a screen shows it.
fn display(light: Vec3) -> [u8; 3] {
    let shown = light.clamp(Vec3::ZERO, Vec3::ONE).powf(1.0 / 2.2) * 255.0 + 0.5;
    shown.to_array().map(|channel| channel as u8)
}

/// The moons of `planet` as `view` sees them, the nearest to it first.
fn moons_about(view: &View, planet: SkyBodyKind) -> Vec<MoonSeen> {
    let turn = body_from_celestial(planet, view.then);
    let shape = Shape::new(planet);
    let (watcher, sun) = (turn * view.watcher, turn * view.sun);
    let au = 149_597_870.7;
    let dims = 5.0 * (view.sun.length() / au * view.watcher.length() / au).log10();
    (MOONS.iter().enumerate())
        .filter(|(_, moon)| moon.planet == planet)
        .map(|(index, moon)| {
            let place = moon.position_km(view.then);
            let from_us = place - view.watcher;
            let deep = from_us.dot(view.ahead);
            let own = turn * place;
            // Along the line from us: the planet before it, or it before the planet.
            let hit = shape.hit(watcher, (own - watcher).normalize());
            let stands = match hit {
                Some(at) if at < (own - watcher).length() => MoonStands::Behind,
                Some(_) => MoonStands::InFront,
                None if shape.hit(own, (sun - own).normalize()).is_some() => MoonStands::InShadow,
                None => MoonStands::Beside,
            };
            MoonSeen {
                index,
                east_arcsec: from_us.dot(view.east) / deep / RADIANS_AN_ARCSECOND,
                north_arcsec: from_us.dot(view.north) / deep / RADIANS_AN_ARCSECOND,
                radius_arcsec: moon.radius_km / deep / RADIANS_AN_ARCSECOND,
                magnitude: moon.brightness + dims,
                stands,
            }
        })
        .collect()
}

/// An ellipsoid of revolution about z.
#[derive(Clone, Copy)]
struct Shape {
    equator: f64,
    /// How many times wider than high it is.
    flat: f64,
}

impl Shape {
    fn new(body: SkyBodyKind) -> Self {
        let (equator, pole) = radii_km(body);
        Self {
            equator,
            flat: equator / pole,
        }
    }

    /// How far along `way` from `from` it is met first, in front.
    fn hit(self, from: DVec3, way: DVec3) -> Option<f64> {
        let high = DVec3::new(1.0, 1.0, self.flat);
        let (from, way) = (from * high, way * high);
        let (a, b) = (way.length_squared(), from.dot(way));
        let c = from.length_squared() - self.equator * self.equator;
        let root = (b * b - a * c).sqrt();
        let at = (-b - root) / a;
        // Not a number where it is missed.
        (at > 0.0).then_some(at)
    }

    /// The way up from a point of its surface.
    fn up(self, at: DVec3) -> DVec3 {
        DVec3::new(at.x, at.y, at.z * self.flat * self.flat).normalize()
    }
}

/// The body in its own axes.
struct Globe {
    body: Option<SkyBodyKind>,
    turn: DMat3,
    shape: Shape,
    watcher: DVec3,
    /// The way to the Sun.
    sun: DVec3,
    map: Option<Arc<Map>>,
    slopes: Option<Arc<Map>>,
    /// Degrees the map is turned east: Jupiter's by its spot.
    map_turned: f64,
    /// Its moons that may throw a shadow on it: where they stand, and how large they are.
    shades: Vec<(DVec3, f64)>,
    /// The share of the Moon's face in the light: the rest of ours shines on it.
    lit: f64,
}

impl Globe {
    fn new(view: &View, body: Option<SkyBodyKind>, disc_pixels: usize) -> Self {
        let Some(kind) = body else {
            return Self {
                body,
                turn: DMat3::IDENTITY,
                shape: Shape {
                    equator: SUN_RADIUS_KM,
                    flat: 1.0,
                },
                watcher: view.watcher,
                sun: DVec3::X,
                map: None,
                slopes: None,
                map_turned: 0.0,
                shades: Vec::new(),
                lit: 1.0,
            };
        };
        let turn = body_from_celestial(kind, view.then);
        let sun = turn * view.sun.normalize();
        let map_turned = match kind {
            SkyBodyKind::Jupiter => -great_red_spot_west_deg(view.then) - SPOT_ON_MAP_EAST_DEG,
            _ => 0.0,
        };
        let near_the_line = |moon: &&Moon| moon.planet == kind;
        let shades = (MOONS.iter().filter(near_the_line))
            .map(|moon| (turn * moon.position_km(view.then), moon.radius_km))
            .filter(|(place, _)| place.dot(sun) > 0.0);
        Self {
            body,
            turn,
            shape: Shape::new(kind),
            watcher: turn * view.watcher,
            sun,
            map: map_of(kind, disc_pixels),
            slopes: (kind == SkyBodyKind::Moon)
                .then(|| map(Sheet::MoonSlopes, disc_pixels))
                .flatten(),
            map_turned,
            shades: shades.collect(),
            lit: (1.0 + sun.dot(turn * view.watcher.normalize())) / 2.0,
        }
    }

    /// The light from a direction (celestial axes), and how much it hides behind it.
    fn seen(&self, way: DVec3) -> (Vec3, f32) {
        let way = self.turn * way;
        let hit = self.shape.hit(self.watcher, way);
        let disc = hit.map(|far| self.surface(self.watcher + way * far, way));
        if self.body != Some(SkyBodyKind::Saturn) {
            return disc.map_or((Vec3::ZERO, 0.0), |colour| (colour, 1.0));
        }
        // The rings lie in the plane of the equator.
        let far = -self.watcher.z / way.z;
        let at = self.watcher + way * far;
        let ring = ring_at(at.truncate().length());
        let (Some((stops, bright)), true) = (ring, hit.is_none_or(|hit| far < hit)) else {
            return disc.map_or((Vec3::ZERO, 0.0), |colour| (colour, 1.0));
        };
        // Seen from their dark side only what shines through shows.
        let same_side = self.watcher.z * self.sun.z > 0.0;
        let through = if same_side { 1.0 } else { 0.35 * (1.0 - stops) };
        let shaded = self.shape.hit(at, self.sun).is_some();
        let light = if shaded { 0.0 } else { bright * through };
        let colour = RING_COLOUR * light as f32;
        // Looked at from the side they stop more.
        let stops = 1.0 - (1.0 - stops).powf((0.35 / way.z.abs().max(0.02)).clamp(1.0, 4.0));
        let behind = disc.unwrap_or(Vec3::ZERO);
        let covers = if disc.is_some() { 1.0 } else { stops as f32 };
        (colour + behind * (1.0 - stops as f32), covers)
    }

    /// The light of the surface at `at`, looked at along `way`.
    fn surface(&self, at: DVec3, way: DVec3) -> Vec3 {
        let up = self.shape.up(at);
        let towards_us = up.dot(-way).max(1e-3);
        let Some(body) = self.body else {
            // The Sun's edge is dimmer and redder.
            let edge = 1.0 - towards_us as f32;
            return Vec3::new(1.0, 0.93, 0.74) * (Vec3::ONE - Vec3::new(0.42, 0.62, 0.8) * edge);
        };
        let round = at.y.atan2(at.x).to_degrees();
        let above = up.z.asin().to_degrees();
        let u = 0.5 + (round - self.map_turned) / 360.0;
        let v = 0.5 - above / 180.0;
        let ground = self.map.as_ref().map_or(plain(body), |map| map.at(u, v));
        let mut sunward = up.dot(self.sun);
        if body == SkyBodyKind::Moon {
            let mut shown = 0.0;
            if let Some(slopes) = &self.slopes
                && sunward > -0.12
            {
                let east = DVec3::Z.cross(up).normalize_or(DVec3::Y);
                let north = up.cross(east);
                let slope = slopes.raw(u, v);
                let leans = up - east * steep(slope.x) - north * steep(slope.y);
                // Where the plain itself lies in the dark only its heights catch light.
                let reached = ((sunward + 0.03) / 0.05).clamp(0.0, 1.0);
                sunward = leans.normalize().dot(self.sun) * reached;
            }
            if sunward > 0.0 {
                shown = 1.35 * sunward / (sunward + towards_us);
                // Near the edge of the light it falls off faster than dust alone does.
                shown = shown.min(3.2 * sunward);
            }
            let ours = Vec3::new(0.75, 0.9, 1.1) * (EARTHSHINE * (1.0 - self.lit)) as f32;
            return ground * (Vec3::splat(shown as f32) + ours);
        }
        if sunward <= 0.0 {
            return Vec3::ZERO;
        }
        let edge = match body {
            // Dust and rock are bright to the edge, clouds are not.
            SkyBodyKind::Mercury | SkyBodyKind::Mars => 0.7,
            _ => 0.95,
        };
        let mut shown = sunward.powf(edge) * towards_us.powf(edge - 1.0).min(3.0);
        for (moon, radius) in &self.shades {
            shown *= 1.0 - self.shade(at, *moon, *radius);
        }
        if body == SkyBodyKind::Saturn {
            let far = -at.z / self.sun.z;
            let ring = ring_at((at + self.sun * far).truncate().length());
            if let (Some((stops, _)), true) = (ring, far > 0.0) {
                shown *= 1.0 - stops * 0.9;
            }
        }
        ground * shown as f32
    }

    /// How much of the Sun a moon at `moon` hides from `at`.
    fn shade(&self, at: DVec3, moon: DVec3, radius: f64) -> f64 {
        let to = moon - at;
        let far = to.dot(self.sun);
        if far <= 0.0 {
            return 0.0;
        }
        let aside = (to - self.sun * far).length();
        // The Sun is a disc itself: the shadow's edge is soft, the wider the farther.
        let soft = far * SUN_RADIUS_KM / self.sun_far();
        ((radius + soft - aside) / (2.0 * soft.min(radius))).clamp(0.0, 1.0)
    }

    fn sun_far(&self) -> f64 {
        match self.body {
            Some(SkyBodyKind::Jupiter) => 7.78e8,
            Some(SkyBodyKind::Saturn) => 1.43e9,
            Some(SkyBodyKind::Uranus) => 2.87e9,
            _ => 4.5e9,
        }
    }
}

/// Where the Great Red Spot is on Jupiter's map, degrees east of its middle.
const SPOT_ON_MAP_EAST_DEG: f64 = (0.365 - 0.5) * 360.0;
/// How brightly a full Earth lights the Moon's night, against the Sun: more than it does,
/// as an eye that has got used to it sees it.
const EARTHSHINE: f64 = 0.012;
/// Where Saturn's bright rings end, km from its middle.
const A_RING_KM: f64 = 136_775.0;
const RING_COLOUR: Vec3 = Vec3::new(0.80, 0.70, 0.54);

/// How much the ring stops and how bright it is so far from Saturn's middle.
fn ring_at(far_km: f64) -> Option<(f64, f64)> {
    // The Earth and the Sun are never more than 27 degrees over their plane.
    const HIGH: f64 = 0.35;
    let ([light, ..], stops) = rings::look(far_km, HIGH, HIGH);
    (stops > 0.0).then(|| (stops, light / 232.0 / stops))
}

/// The colour of a body without a map: clouds without marks, or none known well enough.
fn plain(body: SkyBodyKind) -> Vec3 {
    match body {
        SkyBodyKind::Mercury => Vec3::new(0.42, 0.38, 0.34),
        SkyBodyKind::Venus => Vec3::new(0.95, 0.89, 0.74),
        SkyBodyKind::Uranus => Vec3::new(0.50, 0.78, 0.82),
        SkyBodyKind::Neptune => Vec3::new(0.42, 0.66, 0.85),
        _ => Vec3::splat(0.6),
    }
}

/// A map of a whole body: longitude 0 in its middle, north up.
struct Map {
    wide: usize,
    high: usize,
    pixels: Vec<[u8; 3]>,
}

impl Map {
    /// Between its four nearest pixels, as they are.
    fn raw(&self, u: f64, v: f64) -> Vec3 {
        let x = u.rem_euclid(1.0) * self.wide as f64 - 0.5;
        let y = (v * self.high as f64 - 0.5).clamp(0.0, self.high as f64 - 1.0);
        let (left, above) = (x.floor(), y.floor());
        let (right, down) = ((x - left) as f32, (y - above) as f32);
        let column = |n: f64| n.rem_euclid(self.wide as f64) as usize;
        let row = |n: usize| {
            let row = n.min(self.high - 1) * self.wide;
            let at = |column: usize| Vec3::from(self.pixels[row + column].map(f32::from));
            at(column(left)).lerp(at(column(left + 1.0)), right)
        };
        row(above as usize).lerp(row(above as usize + 1), down) / 255.0
    }

    /// Its colour as light.
    fn at(&self, u: f64, v: f64) -> Vec3 {
        self.raw(u, v).powf(2.2)
    }

    /// Half as wide and high.
    fn halved(&self) -> Self {
        let (wide, high) = ((self.wide / 2).max(1), (self.high / 2).max(1));
        let mut pixels = Vec::with_capacity(wide * high);
        for row in 0..high {
            for column in 0..wide {
                let mut sum = [0u16; 3];
                for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let row = (2 * row + y).min(self.high - 1);
                    let column = (2 * column + x).min(self.wide - 1);
                    let one = self.pixels[row * self.wide + column];
                    (sum.iter_mut().zip(one)).for_each(|(sum, one)| *sum += u16::from(one));
                }
                pixels.push(sum.map(|sum| (sum / 4) as u8));
            }
        }
        Self { wide, high, pixels }
    }
}

/// How steep a pixel of the slopes' map means: its root is told, as most are gentle.
fn steep(told: f32) -> f64 {
    let told = f64::from(told) * 255.0 / 127.0 - 128.0 / 127.0;
    0.6 * told * told.abs()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sheet {
    Moon,
    MoonSlopes,
    Mars,
    Jupiter,
    Saturn,
}

impl Sheet {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Moon => include_bytes!("../assets/planets/moon.webp"),
            Self::MoonSlopes => include_bytes!("../assets/planets/moon-slopes.webp"),
            Self::Mars => include_bytes!("../assets/planets/mars.webp"),
            Self::Jupiter => include_bytes!("../assets/planets/jupiter.webp"),
            Self::Saturn => include_bytes!("../assets/planets/saturn.webp"),
        }
    }
}

fn map_of(body: SkyBodyKind, disc_pixels: usize) -> Option<Arc<Map>> {
    let sheet = match body {
        SkyBodyKind::Moon => Sheet::Moon,
        SkyBodyKind::Mars => Sheet::Mars,
        SkyBodyKind::Jupiter => Sheet::Jupiter,
        SkyBodyKind::Saturn => Sheet::Saturn,
        _ => return None,
    };
    map(sheet, disc_pixels)
}

/// The maps read, by how often they were halved: only as fine as was asked for.
static MAPS: Mutex<Vec<(Sheet, u32, Arc<Map>)>> = Mutex::new(Vec::new());
/// More of them are not kept.
const MOST_MAPS: usize = 4;

/// `sheet` as fine as a disc of so many pixels shows.
fn map(sheet: Sheet, disc_pixels: usize) -> Option<Arc<Map>> {
    // In its middle a disc shows a map pi times as wide as itself.
    let needed = disc_pixels.max(16) * 3;
    let mut maps = MAPS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let full = image_size(sheet)?;
    let halved = if sheet == Sheet::Saturn {
        0
    } else {
        (full / needed).max(1).ilog2()
    };
    if let Some((.., known)) = maps.iter().find(|one| one.0 == sheet && one.1 == halved) {
        return Some(known.clone());
    }
    let image = image::load_from_memory(sheet.bytes()).ok()?.into_rgb8();
    let mut read = Map {
        wide: image.width() as usize,
        high: image.height() as usize,
        pixels: image.pixels().map(|pixel| pixel.0).collect(),
    };
    for _ in 0..halved {
        read = read.halved();
    }
    let read = Arc::new(read);
    maps.retain(|one| one.0 != sheet);
    if maps.len() >= MOST_MAPS {
        maps.remove(0);
    }
    maps.push((sheet, halved, read.clone()));
    Some(read)
}

fn image_size(sheet: Sheet) -> Option<usize> {
    let bytes = std::io::Cursor::new(sheet.bytes());
    let reader = image::ImageReader::new(bytes).with_guessed_format().ok()?;
    Some(reader.into_dimensions().ok()?.0 as usize)
}

/// Lets go of the maps read: some 40 MB with the Moon's.
pub fn forget_maps() {
    MAPS.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 26 December 2026, 10:30 UTC.
    const THEN: f64 = 1_798_281_000.0;

    /// The University of Granada's table: on 1 December 2026 Europa's shadow comes on
    /// Jupiter at 3:39 UTC, she herself at 6:10.
    #[test]
    fn europa_crosses_jupiter_when_the_table_says() {
        const MIDNIGHT: f64 = 1_796_083_200.0;
        let europa = |hours: f64| {
            let unix = MIDNIGHT + hours * 3_600.0;
            let seen = close_up(37.18, -3.6, unix, Some(SkyBodyKind::Jupiter), 64).unwrap();
            seen.moons.into_iter().find(|moon| moon.index == 1).unwrap()
        };
        assert_eq!(europa(6.0).stands, MoonStands::Beside);
        assert_eq!(europa(6.34).stands, MoonStands::InFront);
        // Her shadow is a dark spot on the disc.
        let dark = |hours: f64| {
            let unix = MIDNIGHT + hours * 3_600.0;
            let side = 256;
            let seen = close_up(37.18, -3.6, unix, Some(SkyBodyKind::Jupiter), side).unwrap();
            let inside = |n: &usize| {
                let (x, y) = (
                    (n % side) as f64 / 128.0 - 1.0,
                    (n / side) as f64 / 128.0 - 1.0,
                );
                x.hypot(y) < 0.75
            };
            let pixels = (0..side * side).filter(inside);
            pixels.filter(|n| seen.light[*n][1] < 40).count()
        };
        assert_eq!(dark(3.0), 0);
        assert!(dark(5.0) > 4, "{}", dark(5.0));
    }

    /// Discs to look at: `cargo test -p globecraft-render --lib close_up -- --ignored`.
    #[test]
    #[ignore = "writes pictures"]
    fn discs_to_look_at() {
        use SkyBodyKind as Kind;
        let hour = 3_600.0;
        for (name, body, unix, side) in [
            ("moon", Some(Kind::Moon), THEN, 1_024),
            (
                "moon-first-quarter",
                Some(Kind::Moon),
                THEN + 20.0 * 24.0 * hour,
                1_024,
            ),
            (
                "moon-crescent",
                Some(Kind::Moon),
                THEN + 15.5 * 24.0 * hour,
                1_024,
            ),
            ("mars", Some(Kind::Mars), THEN, 400),
            ("jupiter", Some(Kind::Jupiter), THEN, 700),
            ("saturn", Some(Kind::Saturn), THEN, 700),
            ("saturn-wide", Some(Kind::Saturn), 2_022_991_200.0, 700),
            ("venus", Some(Kind::Venus), THEN, 400),
            ("uranus", Some(Kind::Uranus), THEN, 200),
            ("sun", None, THEN, 400),
        ] {
            let now = std::time::Instant::now();
            let seen = close_up(50.93, 11.59, unix, body, side).unwrap();
            println!(
                "{name}: {:.2}\" {:?} {:?}",
                seen.radius_arcsec,
                now.elapsed(),
                seen.moons
            );
            let pixels: Vec<u8> = seen.light.into_iter().flatten().collect();
            let image = image::RgbImage::from_raw(side as u32, side as u32, pixels).unwrap();
            std::fs::create_dir_all("/tmp/discs").unwrap();
            image.save(format!("/tmp/discs/{name}.png")).unwrap();
        }
    }
}
