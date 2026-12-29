//! The sky over a place at a moment, as someone standing there sees it: how bright it is
//! in every direction by twilight, the Moon, cities and its own faint light, and the
//! stars that still show against it. A town hides all but the brightest; in the
//! mountains without a moon some 4,000 are seen.
//!
//! Brightness is reckoned in mcd/m². Twilight at the zenith after Patat et al. (2006),
//! moonlight after Krisciunas and Schaefer (1991), the faintest star seen after
//! Schaefer (1990), the airmass after Kasten and Young (1989).
use crate::horizon::Land;
use glam::{DMat3, DVec3, Vec3};
use globecraft_core::celestial::{CelestialFrame, CelestialTimeError, SkyBodyKind, equatorial_uv};
use globecraft_core::earth_model::EarthModel;
use globecraft_core::{
    EARTH_RADIUS_KM,
    math::{in_earths_shadow, ll_to_v3},
};
use globecraft_data::deep_sky::{DeepObject, OBJECTS, ObjectKind, faint_stars};
use globecraft_data::light_pollution::{NATURAL_MCD, luminance, magnitudes};
use globecraft_data::night_sky::{CONSTELLATIONS, MILKY_WAY, STARS};

/// Who looks: where, how high (metres), when (Unix seconds), and how bright cities make
/// the sky straight up there (mcd/m²).
#[derive(Clone, Copy, Debug)]
pub struct Watcher {
    pub lat: f64,
    pub lon: f64,
    pub height_m: f64,
    pub unix: f64,
    pub city_mcd: f64,
    /// How many magnitudes fainter things show through the glass looked through; 0 for
    /// the naked eye.
    pub gain: f64,
    /// The ground is of glass: what is behind the land is told, too, as dark as the sky is
    /// without light.
    pub through_ground: bool,
}

/// A direction: the bearing from north and the height over the level, degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Direction {
    pub bearing: f32,
    pub up: f32,
}

/// A star that shows.
#[derive(Clone, Copy, Debug)]
pub struct SeenStar {
    /// Its place in [`STARS`].
    pub index: usize,
    pub at: Direction,
    /// How many magnitudes brighter it is than the faintest seen there.
    pub over_faintest: f32,
}

/// A galaxy, nebula or cluster over the horizon.
#[derive(Clone, Copy, Debug)]
pub struct SeenObject {
    /// Its place in [`OBJECTS`].
    pub index: usize,
    pub at: Direction,
    /// A place a little north of it in the sky: which way it is turned.
    pub north: Direction,
    /// As [`SeenStar::over_faintest`], by its light alone.
    pub bright: f32,
    /// How many magnitudes it stands out from the sky's own light; less than none, it is
    /// lost in it, whatever the glass.
    pub stands_out: f32,
}

impl SeenObject {
    /// As [`SeenStar::over_faintest`], and it stands out from the sky's light.
    pub fn over_faintest(&self) -> f32 {
        self.bright.min(self.stands_out)
    }
}

/// [`SeenObject::north`] is this far from it, degrees.
pub const NORTH_STEP_DEG: f64 = 0.2;

/// The Sun, the Moon or a planet; those under the horizon, too.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// `None`: the Sun.
    pub kind: Option<SkyBodyKind>,
    pub at: Direction,
    /// As [`SeenObject::north`].
    pub north: Direction,
    pub magnitude: f32,
    pub distance_km: f64,
    /// As [`SeenStar::over_faintest`].
    pub over_faintest: f32,
    /// The share of its disc the Sun lights, and which way its lit side faces: degrees
    /// clockwise from up.
    pub lit: f32,
    pub lit_towards: f32,
}

/// The air's colours are told on this many bearings and at these heights, degrees.
pub const AIR_BEARINGS: usize = 48;
pub const AIR_HEIGHTS: [f32; 12] = [
    -2.0, 0.0, 2.0, 5.0, 9.0, 14.0, 21.0, 30.0, 41.0, 54.0, 70.0, 90.0,
];

/// The sky over a watcher.
pub struct NightSky {
    pub stars: Vec<SeenStar>,
    pub objects: Vec<SeenObject>,
    /// The Sun first, then the Moon and the planets.
    pub bodies: Vec<Body>,
    /// The constellations' lines, from one end to the other, each with its place in
    /// [`CONSTELLATIONS`].
    pub lines: Vec<(usize, [Direction; 2])>,
    /// Where each of [`CONSTELLATIONS`] has its name.
    pub names: Vec<Direction>,
    /// The air's colour (0 to 1), height by height from [`AIR_HEIGHTS`], in each all
    /// round from north.
    pub air: Vec<Vec3>,
    /// How dark it is straight up, magnitudes a square arcsecond: now, and on a night
    /// there without a moon.
    pub darkness: f64,
    pub darkest: f64,
    /// The faintest star seen straight up.
    pub faintest: f64,
    /// From the watcher's east, north and up to the stars' own axes.
    pub to_stars: DMat3,
}

/// How bright the Milky Way's brightest part shows in the darkest sky (0 to 1).
const MILKY_WAY_GLOW: f32 = 0.4;
const MILKY_WAY_COLOUR: Vec3 = Vec3::new(0.82, 0.88, 1.0);
/// The Milky Way's table: columns and rows, two degrees each.
const MILKY_WAY_SIZE: (usize, usize) = (180, 90);

impl NightSky {
    /// The sky without its stars as a picture, a degree a column from north round and
    /// `rows` of them from the zenith down to the first of [`AIR_HEIGHTS`]: its colour,
    /// and the Milky Way where the sky is dark enough.
    pub fn picture(&self, rows: usize) -> Vec<[u8; 3]> {
        let (highest, lowest) = (AIR_HEIGHTS[AIR_HEIGHTS.len() - 1], AIR_HEIGHTS[0]);
        // Against twice the light it shows less than half.
        let shows = (NATURAL_MCD / luminance(self.darkness)).powf(1.3) as f32;
        let mut picture = Vec::with_capacity(PICTURE_COLUMNS * rows);
        for row in 0..rows {
            let up = highest - (row as f32 + 0.5) / rows as f32 * (highest - lowest);
            // Low down the air dims it.
            let clear = (up.to_radians().sin().max(0.0) * 1.6).min(1.0);
            for column in 0..PICTURE_COLUMNS {
                let at = Direction {
                    bearing: column as f32 + 0.5,
                    up,
                };
                let mut colour = self.air_at(at);
                if shows * clear > 0.02 {
                    let band = milky_way(self.to_stars * local(at));
                    colour += MILKY_WAY_COLOUR * (MILKY_WAY_GLOW * shows * clear * band);
                }
                let bytes = (colour.min(Vec3::ONE) * 255.0 + 0.5).to_array();
                picture.push(bytes.map(|channel| channel as u8));
            }
        }
        picture
    }

    /// The air's colour between its four nearest known ones.
    fn air_at(&self, at: Direction) -> Vec3 {
        let above = AIR_HEIGHTS.iter().position(|up| *up >= at.up);
        let above = above.unwrap_or(AIR_HEIGHTS.len() - 1).max(1);
        let (low, high) = (AIR_HEIGHTS[above - 1], AIR_HEIGHTS[above]);
        let up = ((at.up - low) / (high - low)).clamp(0.0, 1.0);
        let round = at.bearing / 360.0 * AIR_BEARINGS as f32;
        let (first, on) = (round as usize % AIR_BEARINGS, round.fract());
        let known = |height: usize, bearing: usize| {
            self.air[height * AIR_BEARINGS + bearing % AIR_BEARINGS]
        };
        let row = |height: usize| known(height, first).lerp(known(height, first + 1), on);
        row(above - 1).lerp(row(above), up)
    }
}

/// The columns of [`NightSky::picture`].
pub const PICTURE_COLUMNS: usize = 360;

/// The Milky Way's brightness (0 to 1) in a direction on the stars' axes.
fn milky_way(direction: DVec3) -> f32 {
    let (columns, rows) = MILKY_WAY_SIZE;
    let uv = equatorial_uv(direction).as_vec2();
    let (x, y) = (uv.x * columns as f32 - 0.5, uv.y * rows as f32 - 0.5);
    let known = |column: f32, row: f32| {
        let column = column.rem_euclid(columns as f32) as usize % columns;
        let row = row.clamp(0.0, rows as f32 - 1.0) as usize;
        f32::from(MILKY_WAY[row * columns + column]) / 255.0
    };
    let (left, top) = (x.floor(), y.floor());
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let row = |row: f32| mix(known(left, row), known(left + 1.0, row), x - left);
    mix(row(top), row(top + 1.0), y - top)
}

/// A star's colour (0 to 1) by its colour index B−V.
pub fn star_colour(index: Option<f32>) -> Vec3 {
    const COLOURS: [(f32, [f32; 3]); 7] = [
        (-0.3, [0.66, 0.76, 1.0]),
        (0.0, [0.82, 0.88, 1.0]),
        (0.4, [0.98, 0.98, 1.0]),
        (0.65, [1.0, 0.96, 0.89]),
        (1.0, [1.0, 0.87, 0.7]),
        (1.5, [1.0, 0.77, 0.52]),
        (2.0, [1.0, 0.68, 0.42]),
    ];
    let index = index.unwrap_or(0.4);
    let above = COLOURS.iter().position(|(at, _)| *at >= index);
    let above = above.unwrap_or(COLOURS.len() - 1).max(1);
    let ((from, low), (to, high)) = (COLOURS[above - 1], COLOURS[above]);
    let on = ((index - from) / (to - from)).clamp(0.0, 1.0);
    Vec3::from(low).lerp(Vec3::from(high), on)
}

/// A star this much fainter than the faintest is still told, for a smooth fading.
const FADING_MAGNITUDES: f64 = 0.4;
/// How many magnitudes clear air over the sea takes from a star at the zenith, by the
/// height of the ground (metres): `least + rest · e^(−height / scale)`.
const EXTINCTION: (f64, f64, f64) = (0.1, 0.23, 1_300.0);

fn extinction(height_m: f64) -> f64 {
    let (least, rest, scale) = EXTINCTION;
    least + rest * (-height_m.max(0.0) / scale).exp()
}

/// How many times the air of the zenith lies in a direction this high (degrees).
fn airmass(up: f64) -> f64 {
    let up = up.max(-1.0);
    1.0 / (up.to_radians().sin() + 0.50572 * (up + 6.07995).powf(-1.6364))
}

/// How much higher the air lifts what stands `up` degrees high (Sæmundsson).
fn refraction(up: f64) -> f64 {
    /// Under the horizon nothing is seen, unless the ground is of glass. The formula ends
    /// there: its last lift goes back to none over so many degrees. Ended at once, it left
    /// a strip without stars (Julien, 26 Dec 2026).
    const ENDS: (f64, f64) = (-1.0, -5.0);
    let lift = |up: f64| 1.02 / 60.0 / (up + 10.3 / (up + 5.11)).to_radians().tan();
    let left = ((up - ENDS.1) / (ENDS.0 - ENDS.1)).clamp(0.0, 1.0);
    lift(up.max(ENDS.0)) * left
}

/// The sky's brightness straight up with the Sun `sun_up` degrees high, by daylight
/// alone: astronomers' magnitudes between these heights.
const TWILIGHT: [(f64, f64); 11] = [
    (-18.0, 28.0),
    (-15.0, 22.5),
    (-12.0, 19.67),
    (-10.0, 18.0),
    (-8.0, 15.88),
    (-6.0, 13.3),
    (-5.0, 11.84),
    (-3.0, 9.2),
    (0.0, 6.4),
    (10.0, 4.7),
    (45.0, 3.8),
];

fn daylight_mcd(sun_up: f64) -> f64 {
    if sun_up <= TWILIGHT[0].0 {
        return 0.0;
    }
    let after = TWILIGHT.iter().position(|(up, _)| *up >= sun_up);
    let magnitude = match after {
        Some(n) => {
            let ((from, dark), (to, bright)) = (TWILIGHT[n - 1], TWILIGHT[n]);
            dark + (bright - dark) * (sun_up - from) / (to - from)
        }
        None => TWILIGHT[TWILIGHT.len() - 1].1,
    };
    luminance(magnitude)
}

/// How much brighter twilight is towards the Sun and low than straight up.
fn towards_the_sun(up: f64, from_sun_bearing_deg: f64) -> f64 {
    let low = (1.0 - up.clamp(0.0, 90.0) / 90.0).powi(2);
    let facing = from_sun_bearing_deg.to_radians().cos();
    10f64.powf(0.4 * low * (1.0 + 1.6 * facing))
}

/// How much brighter a city's glow is this high than straight up.
fn city_glow(up: f64) -> f64 {
    let depth = |up: f64| 1.0 / (up.to_radians().sin() + 0.15).powf(0.9);
    depth(up.clamp(0.0, 90.0)) / depth(90.0)
}

/// The Moon's light in the sky: `phase` degrees from full, `apart` degrees from the
/// Moon, looking `up` high with the Moon at `moon_up`; mcd/m².
fn moonlight_mcd(phase: f64, apart: f64, up: f64, moon_up: f64, extinction: f64) -> f64 {
    if moon_up < -0.5 {
        return 0.0;
    }
    let shine = 10f64.powf(-0.4 * (3.84 + 0.026 * phase + 4e-9 * phase.powi(4)));
    let scattered = 10f64.powf(5.36) * (1.06 + apart.to_radians().cos().powi(2))
        + 10f64.powf(6.15 - apart / 40.0);
    let through = |up: f64| 10f64.powf(-0.4 * extinction * airmass(up));
    let nanolamberts = scattered * shine * through(moon_up) * (1.0 - through(up));
    nanolamberts * MCD_PER_NANOLAMBERT
}
const MCD_PER_NANOLAMBERT: f64 = 3.183e-3;

/// The faintest star the eye sees against a sky this bright, magnitudes: after
/// Schaefer (1990) with the eye adapted to the dark, and by the cones in twilight.
/// There, few find a star at the very limit: up to a magnitude is taken off.
fn faintest(sky_mcd: f64) -> f64 {
    let nanolamberts = sky_mcd / MCD_PER_NANOLAMBERT;
    let twilight = nanolamberts > CONES_FROM_NANOLAMBERTS;
    // The least light seen against black, and how the sky raises it (powers of ten).
    let (least, raised) = if twilight {
        (-8.35, -5.9)
    } else {
        (-9.8, -1.9)
    };
    let times = 1.0 + (10f64.powf(raised) * nanolamberts).sqrt();
    let hard_to_find = (nanolamberts / CONES_FROM_NANOLAMBERTS).log10() / 2.0;
    -16.57 - 2.5 * least - 5.0 * times.log10() - hard_to_find.clamp(0.0, 1.0)
}
/// In a sky brighter than this the cones see.
const CONES_FROM_NANOLAMBERTS: f64 = 1_479.0;

/// The glow of a sky this bright (mcd/m²) on the screen, 0 to 1: the eye adapts, a
/// thousand times the light looks some ten times as bright.
fn glow(mcd: f64) -> f32 {
    (0.27 * (mcd / (mcd + 6.0)).powf(0.6)) as f32
}
const CITY_COLOUR: Vec3 = Vec3::new(1.0, 0.74, 0.5);
const MOON_COLOUR: Vec3 = Vec3::new(0.6, 0.74, 1.0);
/// The darkest sky is not black.
const NIGHT_COLOUR: Vec3 = Vec3::new(0.018, 0.026, 0.05);

/// Turns directions fixed to the Earth into a watcher's.
struct Level {
    east: DVec3,
    north: DVec3,
    up: DVec3,
}

impl Level {
    fn at(lat: f64, lon: f64) -> Self {
        let up = ll_to_v3(lat, lon);
        let east = DVec3::Z.cross(up).normalize_or(DVec3::Y);
        Self {
            east,
            north: up.cross(east),
            up,
        }
    }

    fn local(&self, earth_fixed: DVec3) -> DVec3 {
        DVec3::new(
            earth_fixed.dot(self.east),
            earth_fixed.dot(self.north),
            earth_fixed.dot(self.up),
        )
    }

    /// Where a unit direction is seen, lifted by the air.
    fn seen(&self, earth_fixed: DVec3) -> Direction {
        let local = self.local(earth_fixed);
        let up = local.z.clamp(-1.0, 1.0).asin().to_degrees();
        Direction {
            bearing: local.x.atan2(local.y).to_degrees().rem_euclid(360.0) as f32,
            up: (up + refraction(up)) as f32,
        }
    }
}

/// How bright the sky is in every direction.
struct Brightness {
    sun: Direction,
    moon: Option<(DVec3, f64, f64)>,
    city_mcd: f64,
    extinction: f64,
    gain: f64,
    /// The ground is of glass (`Watcher::through_ground`).
    glass: bool,
    land: Land,
}

/// How many more airs than overhead the sky's edge takes light away for, over a ground
/// of glass.
const GLASS_HAZE: f64 = 0.8;

impl Brightness {
    /// Twilight, the Moon's light and the cities', mcd/m².
    fn parts(&self, at: Direction) -> [f64; 3] {
        // From a summit there is sky a little under the level, too.
        let up = f64::from(at.up).max(0.0);
        let from_sun = f64::from(at.bearing - self.sun.bearing);
        let daylight = daylight_mcd(f64::from(self.sun.up)) * towards_the_sun(up, from_sun);
        let moonlight = self.moon.map_or(0.0, |(moon, moon_up, phase)| {
            let apart = local(at).angle_between(moon).to_degrees();
            moonlight_mcd(phase, apart, up.max(0.5), moon_up, self.extinction)
        });
        [daylight, moonlight, self.city_mcd * city_glow(up)]
    }

    /// Whether the land stands before what is there.
    fn behind_land(&self, at: Direction) -> bool {
        at.up < self.land.up(at.bearing)
    }

    /// Whether something there is told at all.
    fn shows(&self, at: Direction) -> bool {
        self.glass || !self.behind_land(at)
    }

    /// Seen through the land there is no light but the sky's own: not the day's or a city's.
    fn all(&self, at: Direction) -> f64 {
        if self.behind_land(at) {
            return NATURAL_MCD;
        }
        NATURAL_MCD + self.parts(at).iter().sum::<f64>()
    }

    /// How many magnitudes something of this `magnitude` is over the faintest seen.
    fn over_faintest(&self, magnitude: f64, at: Direction) -> f64 {
        let deep = if self.behind_land(at) {
            0.0
        } else {
            airmass(f64::from(at.up).max(0.0)) - 1.0
        };
        // Stars stand thick under a ground of glass: the haze over it would be an empty
        // strip between them and the sky.
        let deep = if self.glass {
            deep.min(GLASS_HAZE)
        } else {
            deep
        };
        faintest(self.all(at)) + self.gain - magnitude - self.extinction * deep
    }

    /// The same for something as large as a galaxy, and how it stands out from the sky's
    /// own light: spread as it is it must, and no glass helps.
    fn object(&self, object: &DeepObject, at: Direction) -> (f64, f64) {
        let (wide, narrow) = (f64::from(object.size.0), f64::from(object.size.1));
        // Square seconds of arc of the ellipse.
        let area = std::f64::consts::FRAC_PI_4 * (wide * narrow).max(0.01) * 3_600.0;
        let spread = 2.5 * area.log10();
        let magnitude = object.magnitude.map_or(UNKNOWN_SURFACE - spread, f64::from);
        // A cluster is its stars; its light together makes it found.
        if object.kind == ObjectKind::Cluster {
            return (
                self.over_faintest(magnitude, at) - SPREAD_DIMS,
                f64::from(f32::MAX),
            );
        }
        let surface = magnitude + spread - CORE_BRIGHTER;
        let stands_out = magnitudes(self.all(at)) + LEAST_CONTRAST - surface;
        (self.over_faintest(magnitude, at) - SPREAD_DIMS, stands_out)
    }
}

/// An object is seen this much worse than a star of its magnitude.
const SPREAD_DIMS: f64 = 0.8;
/// The middle of an object is brighter than its mean by so much.
const CORE_BRIGHTER: f64 = 1.5;
/// So many magnitudes fainter than the sky's own light an object still shows on it.
const LEAST_CONTRAST: f64 = 3.0;
/// A nebula of unknown brightness, magnitudes a square arcsecond.
const UNKNOWN_SURFACE: f64 = 25.0;

fn local(at: Direction) -> DVec3 {
    let (sin_up, cos_up) = f64::from(at.up).to_radians().sin_cos();
    let (east, north) = f64::from(at.bearing).to_radians().sin_cos();
    DVec3::new(cos_up * east, cos_up * north, sin_up)
}

/// The place `step_deg` north of a direction on the stars' axes.
fn north_of(direction: DVec3, step_deg: f64) -> DVec3 {
    let north = (DVec3::Z - direction * direction.z).normalize_or(DVec3::X);
    let (sin, cos) = step_deg.to_radians().sin_cos();
    direction * cos + north * sin
}

/// A star that shows only in a glass.
#[derive(Clone, Copy, Debug)]
pub struct SeenFaintStar {
    pub at: Direction,
    pub over_faintest: f32,
    pub colour_index: f32,
}

/// The faint stars that show about a direction, up to `radius_deg` from it.
pub fn faint_stars_about(
    watcher: &Watcher,
    land: &Land,
    about: Direction,
    radius_deg: f64,
) -> Result<Vec<SeenFaintStar>, CelestialTimeError> {
    let Moment {
        frame,
        level,
        brightness,
        ..
    } = moment(watcher, land)?;
    // Where the view points without the air's lifting: near enough for its middle.
    let to = local(about);
    let towards = level.east * to.x + level.north * to.y + level.up * to.z;
    let limit = brightness.over_faintest(0.0, about) + FADING_MAGNITUDES;
    Ok(
        faint_stars(frame.direction(towards), radius_deg, limit as f32)
            .into_iter()
            .filter_map(|star| {
                let at = level.seen(frame.earth_fixed(star.direction));
                let over = brightness.over_faintest(f64::from(star.magnitude), at);
                (brightness.shows(at) && over > -FADING_MAGNITUDES).then_some(SeenFaintStar {
                    at,
                    over_faintest: over as f32,
                    colour_index: star.colour_index,
                })
            })
            .collect(),
    )
}

/// Something to look for in the sky.
#[derive(Clone, Copy, Debug)]
pub enum Wanted {
    /// It stands still among the stars, in this direction on their axes.
    Fixed(DVec3),
    /// The Sun (`None`), the Moon or a planet.
    Body(Option<SkyBodyKind>),
}

/// Where `wanted` stands over a place, seen or not, under the horizon too.
pub fn whereabouts(lat: f64, lon: f64, unix: f64, wanted: Wanted) -> Option<Direction> {
    let frame = CelestialFrame::at_unix(unix).ok()?;
    let kind = match wanted {
        Wanted::Fixed(direction) => {
            return Some(Level::at(lat, lon).seen(frame.earth_fixed(direction)));
        }
        Wanted::Body(kind) => kind,
    };
    let from_earth_km = match kind {
        None => frame.sun_km()?,
        Some(kind) => {
            let bodies = frame.sky_bodies();
            let body = bodies.into_iter().find(|body| body.kind == kind)?;
            body.position_km
        }
    };
    let stands = EarthModel::default().geometry().position(lat, lon) * EARTH_RADIUS_KM;
    let to = frame.earth_fixed(from_earth_km) - stands;
    Some(Level::at(lat, lon).seen(to.normalize()))
}

/// When `wanted` next passes the horizon within a day, and whether it rises then. What
/// never sets there, or never rises, has no such time.
pub fn next_crossing(lat: f64, lon: f64, unix: f64, wanted: Wanted) -> Option<(f64, bool)> {
    // The Sun and the Moon are up while their upper edge is.
    let half_wide = match wanted {
        Wanted::Body(None | Some(SkyBodyKind::Moon)) => 0.266,
        _ => 0.0,
    };
    let is_up = |unix: f64| Some(whereabouts(lat, lon, unix, wanted)?.up > -half_wide);
    let now = is_up(unix)?;
    let steps = (DAY_SECONDS / CROSSING_STEP_SECONDS) as usize;
    let mut before = unix;
    for step in 1..=steps {
        let mut after = unix + step as f64 * CROSSING_STEP_SECONDS;
        if is_up(after)? != now {
            // Between the two, to the second.
            while after - before > 1.0 {
                let middle = f64::midpoint(before, after);
                if is_up(middle)? == now {
                    before = middle;
                } else {
                    after = middle;
                }
            }
            return Some((after, !now));
        }
        before = after;
    }
    None
}
const DAY_SECONDS: f64 = 86_400.0;
/// What is up for less than this may be missed.
const CROSSING_STEP_SECONDS: f64 = 600.0;

/// What all of a sky has in common: how the watcher stands, the Sun, the Moon and the
/// planets, and how bright the sky is.
struct Moment {
    frame: CelestialFrame,
    level: Level,
    stands_km: DVec3,
    sun_km: DVec3,
    bodies: Vec<Body>,
    brightness: Brightness,
}

fn moment(watcher: &Watcher, land: &Land) -> Result<Moment, CelestialTimeError> {
    let frame = CelestialFrame::at_unix(watcher.unix)?;
    let level = Level::at(watcher.lat, watcher.lon);
    let geometry = EarthModel::default().geometry();
    let stands_km = geometry.position(watcher.lat, watcher.lon) * EARTH_RADIUS_KM;
    let sun_km = frame.earth_fixed(frame.sun_km().unwrap_or(DVec3::X * 1.496e8)) - stands_km;
    let sun = level.seen(sun_km.normalize());
    let beside = |to: DVec3| {
        let north = north_of(frame.direction(to.normalize()), NORTH_STEP_DEG);
        level.seen(frame.earth_fixed(north))
    };
    let mut bodies = vec![Body {
        kind: None,
        at: sun,
        north: beside(sun_km),
        magnitude: -26.7,
        distance_km: sun_km.length(),
        over_faintest: f32::MAX,
        lit: 1.0,
        lit_towards: 0.0,
    }];
    for body in frame.sky_bodies() {
        let to = frame.earth_fixed(body.position_km) - stands_km;
        let at = level.seen(to.normalize());
        // The angle at the body between the Sun and the watcher.
        let phase = (sun_km - to).angle_between(-to);
        let (there, sunward) = (local(at), level.local((sun_km - to).normalize()));
        let right = there.cross(DVec3::Z).normalize_or_zero();
        let above = right.cross(there);
        bodies.push(Body {
            kind: Some(body.kind),
            at,
            north: beside(to),
            magnitude: body.magnitude as f32,
            distance_km: to.length(),
            over_faintest: 0.0,
            lit: ((1.0 + phase.cos()) / 2.0) as f32,
            lit_towards: sunward.dot(right).atan2(sunward.dot(above)).to_degrees() as f32,
        });
    }
    let moon = (bodies.iter()).find(|body| body.kind == Some(SkyBodyKind::Moon));
    let extinction = extinction(watcher.height_m);
    let brightness = Brightness {
        sun,
        moon: moon.map(|moon| {
            let phase = f64::from(2.0 * moon.lit - 1.0).acos().to_degrees();
            (local(moon.at), f64::from(moon.at.up), phase)
        }),
        city_mcd: watcher.city_mcd.max(0.0),
        extinction,
        gain: watcher.gain,
        glass: watcher.through_ground,
        land: land.clone(),
    };
    for body in &mut bodies[1..] {
        body.over_faintest = brightness.over_faintest(f64::from(body.magnitude), body.at) as f32;
    }
    Ok(Moment {
        frame,
        level,
        stands_km,
        sun_km,
        bodies,
        brightness,
    })
}

/// A satellite in the sky of a watcher.
#[derive(Clone, Copy, Debug)]
pub struct SeenCraft {
    pub at: Direction,
    pub distance_km: f64,
    /// In sunlight, or in the Earth's shadow and dark.
    pub lit: bool,
    pub magnitude: f64,
    /// As [`SeenStar::over_faintest`].
    pub over_faintest: f64,
}

/// A sky to look for satellites in.
pub struct CraftSky(Moment, f64);

impl CraftSky {
    /// Over flat land.
    pub fn over(watcher: &Watcher) -> Result<Self, CelestialTimeError> {
        Self::over_land(watcher, &Land::default())
    }

    pub fn over_land(watcher: &Watcher, land: &Land) -> Result<Self, CelestialTimeError> {
        Ok(Self(moment(watcher, land)?, watcher.unix))
    }

    /// Whether the land leaves something there to be seen, or one looks through it.
    pub fn shows(&self, at: Direction) -> bool {
        self.0.brightness.shows(at)
    }

    /// How a satellite `altitude_km` over (`lat`, `lon`) looks (from the Earth's
    /// centre, over its mean radius), `standard` magnitudes bright 1,000 km away with
    /// its half lit.
    pub fn craft(&self, (lat, lon, altitude_km): (f64, f64, f64), standard: f64) -> SeenCraft {
        let Self(sky, unix) = self;
        let craft_km = ll_to_v3(lat, lon) * (EARTH_RADIUS_KM + altitude_km);
        let to = craft_km - sky.stands_km;
        let at = sky.level.seen(to.normalize());
        // The angle at it between the Sun and the watcher: 0 fully lit.
        let phase = (sky.sun_km - to).angle_between(-to);
        let share = phase.sin() + (std::f64::consts::PI - phase) * phase.cos();
        let distance_km = to.length();
        let magnitude =
            standard + 5.0 * (distance_km / 1_000.0).log10() - 2.5 * share.max(1e-3).log10();
        SeenCraft {
            at,
            distance_km,
            lit: !in_earths_shadow(lat, lon, altitude_km, *unix),
            magnitude,
            over_faintest: sky.brightness.over_faintest(magnitude, at),
        }
    }
}

/// An asteroid or a comet as it is seen.
#[derive(Clone, Copy, Debug)]
pub struct SeenWanderer {
    pub at: Direction,
    /// A degree further from the Sun: where a comet's tail points.
    pub away: Direction,
    /// Its direction on the stars' axes.
    pub direction: DVec3,
    pub from_earth_au: f64,
    pub from_sun_au: f64,
    pub magnitude: f64,
    pub over_faintest: f64,
}

/// Where an asteroid or a comet stands among the stars at `unix`, seen from the Earth's
/// middle: its direction on their axes, where the Sun is, and its places from the Sun and
/// from the Earth, au.
fn wanderer_place(
    frame: &CelestialFrame,
    unix: f64,
    orbit: &globecraft_core::orbits::Conic,
) -> Option<(DVec3, DVec3, DVec3)> {
    use globecraft_core::orbits::{day_of_unix, ecliptic_from_celestial};
    /// Light takes so many days for an au: it is seen where it was then.
    const LIGHT_DAYS_PER_AU: f64 = 0.005_775_518;
    const KM_PER_AU: f64 = 149_597_870.7;
    let to_celestial = ecliptic_from_celestial().transpose();
    let sun = frame.sun_km()? / KM_PER_AU;
    let day = day_of_unix(unix);
    let late = (sun + to_celestial * orbit.position_au(day)).length() * LIGHT_DAYS_PER_AU;
    let from_sun = to_celestial * orbit.position_au(day - late);
    Some((sun, from_sun, sun + from_sun))
}

/// The direction of an asteroid or a comet on the stars' axes at `unix`.
pub fn wanderer_direction(orbit: &globecraft_core::orbits::Conic, unix: f64) -> Option<DVec3> {
    let frame = CelestialFrame::at_unix(unix).ok()?;
    let (.., to) = wanderer_place(&frame, unix, orbit)?;
    to.try_normalize()
}

impl CraftSky {
    /// How an asteroid or a comet looks; `None` where its brightness is not known.
    pub fn wanderer(
        &self,
        body: &globecraft_data::small_bodies::SmallBody,
    ) -> Option<SeenWanderer> {
        let Self(sky, unix) = self;
        let (sun, from_sun, to) = wanderer_place(&sky.frame, *unix, &body.orbit)?;
        let (from_sun_au, from_earth_au) = (from_sun.length(), to.length());
        let magnitude =
            body.seen_magnitude(from_sun_au, from_earth_au, from_sun.angle_between(to))?;
        let direction = to.try_normalize()?;
        let see = |direction: DVec3| sky.level.seen(sky.frame.earth_fixed(direction));
        let round = sun.cross(direction).normalize_or(DVec3::Z);
        let away = glam::DQuat::from_axis_angle(round, 1.0_f64.to_radians()) * direction;
        let at = see(direction);
        Some(SeenWanderer {
            at,
            away: see(away),
            direction,
            from_earth_au,
            from_sun_au,
            magnitude,
            over_faintest: sky.brightness.over_faintest(magnitude, at),
        })
    }
}

/// The sky `watcher` sees.
pub fn night_sky(watcher: &Watcher, land: &Land) -> Result<NightSky, CelestialTimeError> {
    let Moment {
        frame,
        level,
        stands_km,
        sun_km,
        bodies,
        brightness,
    } = moment(watcher, land)?;
    let stars = STARS
        .iter()
        .enumerate()
        .filter_map(|(index, star)| {
            let at = level.seen(frame.earth_fixed(star.direction));
            if !brightness.shows(at) {
                return None;
            }
            let over_faintest = brightness.over_faintest(f64::from(star.magnitude), at);
            (over_faintest > -FADING_MAGNITUDES).then_some(SeenStar {
                index,
                at,
                over_faintest: over_faintest as f32,
            })
        })
        .collect();
    let see = |place: &DVec3| level.seen(frame.earth_fixed(*place));
    let objects = OBJECTS
        .iter()
        .enumerate()
        .filter_map(|(index, object)| {
            let at = see(&object.direction);
            if !brightness.shows(at) {
                return None;
            }
            let (bright, stands_out) = brightness.object(object, at);
            Some(SeenObject {
                index,
                at,
                north: see(&north_of(object.direction, NORTH_STEP_DEG)),
                bright: bright as f32,
                stands_out: stands_out as f32,
            })
        })
        .collect();
    let lines = CONSTELLATIONS
        .iter()
        .enumerate()
        .flat_map(|(index, one)| one.lines.iter().map(move |line| (index, line)))
        .flat_map(|(index, line)| line.windows(2).map(move |ends| (index, ends)))
        .map(|(index, ends)| (index, [see(&ends[0]), see(&ends[1])]))
        .filter(|(_, [a, b])| brightness.shows(*a) || brightness.shows(*b))
        .collect();
    let zenith = Direction {
        bearing: 0.0,
        up: 90.0,
    };
    let now_mcd = brightness.all(zenith);
    let axes = [level.east, level.north, level.up].map(|axis| frame.direction(axis));
    Ok(NightSky {
        stars,
        objects,
        lines,
        names: CONSTELLATIONS.iter().map(|one| see(&one.middle)).collect(),
        air: air(
            &level,
            stands_km,
            watcher.height_m,
            sun_km.normalize(),
            &brightness,
        ),
        darkness: magnitudes(now_mcd),
        darkest: magnitudes(NATURAL_MCD + brightness.city_mcd),
        faintest: faintest(now_mcd),
        to_stars: DMat3::from_cols(axes[0], axes[1], axes[2]),
        bodies,
    })
}

/// The air's colours: the globe's own twilight and day, and over them the night's glows.
fn air(
    level: &Level,
    stands_km: DVec3,
    height_m: f64,
    sun: DVec3,
    brightness: &Brightness,
) -> Vec<Vec3> {
    let stands = stands_km / EARTH_RADIUS_KM;
    let radius = 1.0 + height_m / 1000.0 / EARTH_RADIUS_KM;
    let frame = crate::atmosphere::Frame::new(stands, radius, Some(sun), false);
    AIR_HEIGHTS
        .iter()
        .flat_map(|&up| (0..AIR_BEARINGS).map(move |n| (up, n)))
        .map(|(up, n)| {
            let at = Direction {
                bearing: n as f32 * 360.0 / AIR_BEARINGS as f32,
                up,
            };
            let seen = local(Direction {
                up: up.max(0.3),
                ..at
            });
            let direction = level.east * seen.x + level.north * seen.y + level.up * seen.z;
            let lit = frame.sky(direction, seen.z as f32);
            let lit = lit.map_or(Vec3::ZERO, |air| air.behind().truncate());
            let [_, moon, city] = brightness.parts(at);
            let glows = CITY_COLOUR * glow(city) + MOON_COLOUR * glow(moon);
            let colour = NIGHT_COLOUR.max(lit);
            (colour + glows * (Vec3::ONE - colour)).min(Vec3::ONE)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Jena, 50.93° north.
    fn jena(unix: f64, city_mcd: f64) -> NightSky {
        let watcher = Watcher {
            lat: 50.927,
            lon: 11.589,
            height_m: 150.0,
            unix,
            city_mcd,
            gain: 0.0,
            through_ground: false,
        };
        night_sky(&watcher, &Land::default()).unwrap()
    }
    /// 2026-12-10 00:00 UTC: new moon on the 9th.
    const DARK_NIGHT: f64 = 1_796_860_800.0;

    fn star(sky: &NightSky, name: &str) -> Option<SeenStar> {
        let find = |seen: &&SeenStar| STARS[seen.index].name == name;
        sky.stars.iter().find(find).copied()
    }

    #[test]
    fn the_air_lifts_the_stars_without_a_strip_between_them() {
        let place = |tenth: i32| f64::from(tenth) / 10.0 + refraction(f64::from(tenth) / 10.0);
        for tenth in -120..900 {
            let step = place(tenth + 1) - place(tenth);
            assert!((0.02..0.14).contains(&step), "{tenth}: {step}");
        }
        assert_eq!(refraction(-6.0), 0.0);
        assert!((refraction(0.0) - 0.48).abs() < 0.02);
    }

    #[test]
    fn the_pole_star_stands_as_high_as_the_place_is_north() {
        let polaris = star(&jena(DARK_NIGHT, 0.0), "Polaris").unwrap();
        assert!((polaris.at.up - 50.93).abs() < 0.8, "{polaris:?}");
        let off_north = (polaris.at.bearing + 180.0).rem_euclid(360.0) - 180.0;
        assert!(off_north.abs() < 1.2, "{polaris:?}");
    }

    #[test]
    fn rising_and_setting_are_found() {
        let (lat, lon) = (50.927, 11.589);
        // 9 December 2026, noon: by NOAA's equations the Sun sets at 15:07:37 UTC.
        let noon = 1_796_814_000.0;
        let sun = Wanted::Body(None);
        let (sets, rising) = next_crossing(lat, lon, noon, sun).unwrap();
        assert!(!rising && (sets - 1_796_828_857.0).abs() < 40.0, "{sets}");
        let there = whereabouts(lat, lon, sets, sun).unwrap();
        assert!((there.up + 0.266).abs() < 0.01, "{there:?}");
        // Then it rises again, some 15 hours 50 minutes later.
        let (rises, rising) = next_crossing(lat, lon, sets + 60.0, sun).unwrap();
        assert!(
            rising && ((rises - sets) / 3_600.0 - 15.85).abs() < 0.2,
            "{rises}"
        );
        // Polaris never sets there; seen from the south it never rises.
        let find = |name: &str| STARS.iter().find(|star| star.name == name).unwrap();
        let polaris = Wanted::Fixed(find("Polaris").direction);
        assert_eq!(next_crossing(lat, lon, noon, polaris), None);
        assert_eq!(next_crossing(-lat, lon, noon, polaris), None);
        assert!(whereabouts(-lat, lon, noon, polaris).unwrap().up < 0.0);
        // The same place as in the whole sky.
        let sky = jena(DARK_NIGHT, 0.0);
        let (seen, sirius) = (star(&sky, "Sirius").unwrap().at, find("Sirius").direction);
        let alone = whereabouts(lat, lon, DARK_NIGHT, Wanted::Fixed(sirius)).unwrap();
        assert!((seen.up - alone.up).abs() < 1e-3 && (seen.bearing - alone.bearing).abs() < 1e-3);
        let (moon, kind) = (sky.bodies[1].at, Some(SkyBodyKind::Moon));
        let alone = whereabouts(lat, lon, DARK_NIGHT, Wanted::Body(kind)).unwrap();
        assert!((moon.up - alone.up).abs() < 1e-3 && (moon.bearing - alone.bearing).abs() < 1e-3);
    }

    #[test]
    fn through_the_ground_the_other_half_of_the_sky_shows() {
        // Noon in June: no star over Jena, but thousands under it.
        let watcher = Watcher {
            lat: 50.927,
            lon: 11.589,
            height_m: 150.0,
            unix: 1_781_348_400.0,
            city_mcd: 1.0,
            gain: 0.0,
            through_ground: false,
        };
        let plain = night_sky(&watcher, &Land::default()).unwrap();
        assert!(plain.stars.iter().all(|star| star.over_faintest < 1.0));
        let through = Watcher {
            through_ground: true,
            ..watcher
        };
        let glass = night_sky(&through, &Land::default()).unwrap();
        let under = glass.stars.iter().filter(|star| star.at.up < -5.0);
        assert!(under.filter(|star| star.over_faintest > 0.0).count() > 2_000);
        // The Southern Cross never rises there.
        let cross = |sky: &NightSky| {
            let crux = CONSTELLATIONS.iter().position(|one| one.code == "Cru");
            sky.lines.iter().any(|(index, _)| Some(*index) == crux)
        };
        assert!(cross(&glass) && !cross(&plain));
        // In a valley the stars behind its mountains show as those under one's feet do, and
        // the day hides them over the mountains only.
        let valley = Land::new(vec![25.0; crate::horizon::LAND_STEPS]);
        let count = |sky: &NightSky, from: f32, to: f32| {
            let there = |star: &&SeenStar| star.at.up > from && star.at.up < to;
            let shown = sky.stars.iter().filter(there);
            shown.filter(|star| star.over_faintest > 0.0).count()
        };
        assert_eq!(count(&glass, 1.0, 24.0), 0);
        let deep = night_sky(&through, &valley).unwrap();
        assert!(count(&deep, 1.0, 24.0) > 700, "{}", count(&deep, 1.0, 24.0));
        assert_eq!(count(&deep, 26.0, 90.0), 0);
        // Not looked through, they hide them.
        let night = Watcher {
            unix: DARK_NIGHT,
            ..watcher
        };
        let hidden = night_sky(&night, &valley).unwrap();
        assert!(hidden.stars.iter().all(|star| star.at.up >= 25.0));
        // From a summit the sky goes on under the level.
        let summit = Land::new(vec![-2.0; crate::horizon::LAND_STEPS]);
        let high = Watcher {
            height_m: 4_000.0,
            ..night
        };
        let lowest = |land: &Land| {
            let ups = night_sky(&high, land).unwrap().lines;
            let ups = ups.iter().flat_map(|(_, ends)| ends.map(|end| end.up));
            ups.filter(|up| (-2.0..0.0).contains(up)).count()
        };
        assert!(lowest(&summit) > lowest(&Land::default()));
    }

    #[test]
    fn a_satellite_is_bright_near_and_lit_and_dark_in_the_shadow() {
        let over = |unix: f64| {
            let watcher = Watcher {
                lat: 50.927,
                lon: 11.589,
                height_m: 150.0,
                unix,
                city_mcd: 1.0,
                gain: 0.0,
                through_ground: false,
            };
            CraftSky::over(&watcher).unwrap()
        };
        // An hour after sunset the ISS stands in the zenith, 420 km up, still in the sun.
        let dusk = over(1_796_828_857.0 + 3_600.0);
        let iss = dusk.craft((50.74, 11.589, 420.0), -1.8);
        assert!(iss.at.up > 88.0 && iss.lit, "{iss:?}");
        assert!((-4.3..-2.8).contains(&iss.magnitude), "{iss:?}");
        assert!(iss.over_faintest > 5.0, "{iss:?}");
        // Seven degrees further north it is low, further away and fainter.
        let low = dusk.craft((57.74, 11.589, 420.0), -1.8);
        assert!((15.0..35.0).contains(&low.at.up), "{low:?}");
        assert!(low.at.bearing < 1.0 || low.at.bearing > 359.0, "{low:?}");
        assert!(low.distance_km > 800.0 && low.magnitude > iss.magnitude + 0.5);
        // At midnight it is in the shadow; a navigation satellite is not.
        let midnight = over(DARK_NIGHT);
        assert!(!midnight.craft((50.74, 11.589, 420.0), -1.8).lit);
        assert!(midnight.craft((50.74, 60.0, 20_200.0), 4.0).lit);
    }

    #[test]
    fn cities_take_the_stars_away() {
        let seen = |city: f64| {
            let sky = jena(DARK_NIGHT, city);
            let stars = sky.stars.iter().filter(|star| star.over_faintest > 0.0);
            (stars.count(), sky.faintest, sky.darkness)
        };
        let (dark, town, metropolis) = (seen(0.0), seen(1.08), seen(20.0));
        assert!((2_000..5_000).contains(&dark.0), "{dark:?}");
        assert!((6.3..6.8).contains(&dark.1), "{dark:?}");
        assert!((300..1_200).contains(&town.0), "{town:?}");
        assert!((19.5..20.1).contains(&town.2), "{town:?}");
        assert!((10..120).contains(&metropolis.0), "{metropolis:?}");
    }

    #[test]
    fn day_twilight_and_the_moon_hide_stars() {
        // 9 December 2026 in Jena: noon, 20, 45 and 120 minutes after sunset (15:08 UTC).
        let noon = 1_796_814_000.0;
        let sunset = 1_796_828_880.0;
        let count = |unix: f64| jena(unix, 0.0).stars.len();
        assert_eq!(count(noon), 0);
        let (early, later, night) = (
            count(sunset + 1_200.0),
            count(sunset + 2_700.0),
            count(sunset + 7_800.0),
        );
        assert!(
            early < 5 && early < later && later < night,
            "{early} {later} {night}"
        );
        assert!((5..700).contains(&later), "{later}");
        // Full moon on 24 December 2026, high at midnight.
        let moonlit = jena(1_798_070_400.0, 0.0);
        let moon = moonlit.bodies[1];
        assert!(moon.lit > 0.98 && moon.at.up > 40.0, "{moon:?}");
        assert!(moonlit.stars.len() * 2 < night, "{}", moonlit.stars.len());
        assert!(
            (17.0..19.6).contains(&moonlit.darkness),
            "{}",
            moonlit.darkness
        );
    }

    #[test]
    fn the_moons_lit_side_faces_the_sun() {
        // A young moon at dusk, 13 December 2026, 16:30 UTC: a thin crescent in the
        // south-west, lit from below right.
        let sky = jena(1_797_179_400.0, 0.0);
        let moon = sky.bodies[1];
        assert!(moon.at.up > 0.0 && moon.lit < 0.35, "{moon:?}");
        assert!((60.0..180.0).contains(&moon.lit_towards), "{moon:?}");
    }

    #[test]
    fn galaxies_and_faint_stars_show_in_the_dark_and_through_a_glass() {
        // October over Jena, 22:00 UTC: Andromeda stands high.
        let look = |city_mcd: f64, gain: f64| Watcher {
            lat: 50.927,
            lon: 11.589,
            height_m: 150.0,
            unix: 1_791_583_200.0,
            city_mcd,
            gain,
            through_ground: false,
        };
        let over = |watcher: &Watcher, designation: &str| {
            let sky = night_sky(watcher, &Land::default()).unwrap();
            let is_it = |seen: &&SeenObject| OBJECTS[seen.index].designation == designation;
            sky.objects.iter().find(is_it).copied()
        };
        let m31 = |city: f64, gain: f64| over(&look(city, gain), "M31").unwrap().over_faintest();
        assert!(
            m31(0.0, 0.0) > 1.5 && m31(0.7, 0.0) > 0.0,
            "{} {}",
            m31(0.0, 0.0),
            m31(0.7, 0.0)
        );
        assert!(m31(20.0, 0.0) < 0.0, "{}", m31(20.0, 0.0));
        // Bode's Galaxy needs a glass; the Whirlpool a dark sky as well.
        let m81 = |gain: f64| over(&look(0.0, gain), "M81").unwrap().over_faintest();
        assert!(
            m81(0.0) < 0.0 && m81(4.0) > 0.5,
            "{} {}",
            m81(0.0),
            m81(4.0)
        );
        let m51 = over(&look(20.0, 4.0), "M51").unwrap().over_faintest();
        assert!(m51 < 0.3, "{m51}");
        // North of it is higher than south of it while it rises in the east: its place a
        // step north is a step away.
        let seen = over(&look(0.0, 0.0), "M31").unwrap();
        let step = local(seen.at).angle_between(local(seen.north)).to_degrees();
        assert!((step - NORTH_STEP_DEG).abs() < 0.01, "{step}");
        // Around it: more stars the stronger the glass, none without one.
        let stars = |gain: f64| {
            let stars =
                faint_stars_about(&look(0.0, gain), &Land::default(), seen.at, 3.0).unwrap();
            stars.iter().filter(|star| star.over_faintest > 0.0).count()
        };
        assert!(stars(0.0) < 5 && stars(2.0) > 20 && stars(4.0) > 5 * stars(2.0));
    }

    #[test]
    fn the_milky_way_shows_only_in_the_dark() {
        // An August midnight in the Alps: it stands high in the south.
        let summer = 1_786_744_800.0;
        let brightest_over_darkest = |city: f64| {
            let picture = jena(summer, city).picture(92);
            // Half way up, all round.
            let row = &picture[45 * PICTURE_COLUMNS..46 * PICTURE_COLUMNS];
            let blue = |pick: fn(u8, u8) -> u8| row.iter().map(|rgb| rgb[2]).reduce(pick).unwrap();
            i32::from(blue(u8::max)) - i32::from(blue(u8::min))
        };
        let (dark, city) = (brightest_over_darkest(0.0), brightest_over_darkest(10.0));
        assert!(dark > 25 && city < dark / 3, "{dark} {city}");
        // The Eagle's part of it is bright, the Lion's sky is not.
        let towards = |ascension: f64, declination: f64| {
            let (ra, dec) = (ascension.to_radians(), declination.to_radians());
            milky_way(DVec3::new(
                dec.cos() * ra.cos(),
                dec.cos() * ra.sin(),
                dec.sin(),
            ))
        };
        assert!(towards(285.0, -5.0) > 4.0 * towards(165.0, 15.0));
    }

    #[test]
    fn day_is_blue_and_a_citys_night_glows() {
        let middle = |sky: &NightSky| sky.air[9 * AIR_BEARINGS];
        let day = middle(&jena(1_796_814_000.0, 1.0));
        assert!(day.z > 0.4 && day.z > day.x, "{day:?}");
        let (dark, city) = (jena(DARK_NIGHT, 0.0), jena(DARK_NIGHT, 20.0));
        assert!(middle(&dark).max_element() < 0.07, "{:?}", middle(&dark));
        assert!(middle(&city).x > 4.0 * middle(&dark).x);
        // Low down it glows more than overhead.
        assert!(city.air[3 * AIR_BEARINGS].x > city.air[11 * AIR_BEARINGS].x);
    }
}

#[cfg(test)]
mod wanderer_tests {
    use super::*;

    /// Vesta on 10 December 2026 as JPL's Horizons has it: 1 h 0 min 34.59 s, −3° 0′ 42″,
    /// magnitude 7.50, 1.9325 au away.
    #[test]
    fn vesta_stands_where_jpl_has_it() {
        let vesta = globecraft_data::small_bodies::known("4").unwrap();
        let sky = CraftSky::over(&Watcher {
            lat: 50.0,
            lon: 10.0,
            height_m: 0.0,
            unix: 1_796_860_800.0,
            city_mcd: 0.0,
            gain: 0.0,
            through_ground: true,
        })
        .unwrap();
        let seen = sky.wanderer(&vesta).unwrap();
        let (dec, ra): (f64, f64) = (-3.011_75_f64.to_radians(), 15.144_125_f64.to_radians());
        let there = DVec3::new(dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin());
        let aside = seen.direction.angle_between(there).to_degrees() * 60.0;
        assert!(
            aside < 10.0,
            "{aside} arc minutes aside, {:?}",
            seen.direction
        );
        assert!(
            (seen.from_earth_au - 1.9325).abs() < 0.003,
            "{}",
            seen.from_earth_au
        );
        assert!((seen.magnitude - 7.50).abs() < 0.25, "{}", seen.magnitude);
    }
}
