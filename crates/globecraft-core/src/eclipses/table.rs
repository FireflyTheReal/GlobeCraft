//! Where the Sun and the Moon stand at every eclipse from 1900 to 2100, from JPL's DE440
//! ephemeris, and the Moon's edge with its mountains (`scripts/eclipses.py`).
use glam::DVec3;
use std::sync::LazyLock;

static TABLE: &[u8] = include_bytes!("table.bin");
/// The hours to either side of an eclipse's middle its places are told for.
const HOURS: f64 = 5.0;
const MOON_TERMS: usize = 9;
const SUN_TERMS: usize = 5;
/// Heights round the Moon.
pub const EDGE: usize = 1_440;
const NO_EDGE: u32 = u32::MAX;

/// An eclipse's Sun and Moon.
pub struct Known {
    /// Days TT after J2000.
    pub middle: f64,
    pub lunar: bool,
    moon: [[f64; MOON_TERMS]; 3],
    sun: [[f64; SUN_TERMS]; 3],
    /// The Moon's edge: heights in steps of 40 m from 5 km under its radius.
    pub edge: Option<&'static [u8]>,
}

/// The sum of a Chebyshev polynomial's terms (Clenshaw).
fn sum(terms: &[f64], at: f64) -> f64 {
    let (mut one, mut two) = (0.0, 0.0);
    for term in terms[1..].iter().rev() {
        (one, two) = (2.0 * at * one - two + term, one);
    }
    at * one - two + terms[0]
}

impl Known {
    /// The Sun and the Moon as they are seen from the Earth's middle, km on the celestial
    /// axes; none too long before or after.
    pub fn places(&self, tt: f64) -> Option<(DVec3, DVec3)> {
        let at = (tt - self.middle) * 24.0 / HOURS;
        (at.abs() <= 1.0).then(|| {
            let sun = DVec3::from_array(self.sun.each_ref().map(|terms| sum(terms, at)));
            let moon = DVec3::from_array(self.moon.each_ref().map(|terms| sum(terms, at)));
            (sun, moon)
        })
    }
}

pub static ALL: LazyLock<Vec<Known>> = LazyLock::new(|| {
    let number = |at: usize| {
        TABLE[at..]
            .first_chunk()
            .map(|four| u32::from_le_bytes(*four))
    };
    let real = |at: usize| {
        TABLE[at..]
            .first_chunk()
            .map(|eight| f64::from_le_bytes(*eight))
    };
    let count = number(0).unwrap_or(0) as usize;
    let long = 16 + (MOON_TERMS + SUN_TERMS) * 3 * 8;
    let edges = 4 + count * long;
    (0..count)
        .filter_map(|index| {
            let at = 4 + index * long;
            let terms = |from: usize| real(at + 16 + from * 8).unwrap_or(0.0);
            let own = number(at + 12)?;
            Some(Known {
                middle: real(at)?,
                lunar: number(at + 8)? == 1,
                moon: std::array::from_fn(|axis| {
                    std::array::from_fn(|term| terms(axis * MOON_TERMS + term))
                }),
                sun: std::array::from_fn(|axis| {
                    std::array::from_fn(|term| terms(3 * MOON_TERMS + axis * SUN_TERMS + term))
                }),
                edge: (own != NO_EDGE)
                    .then(|| TABLE.get(edges + own as usize * EDGE..)?.get(..EDGE))
                    .flatten(),
            })
        })
        .collect()
});

/// The eclipse whose window holds a moment.
pub fn at(tt: f64) -> Option<(usize, &'static Known)> {
    let after = ALL.partition_point(|known| known.middle < tt);
    [after.checked_sub(1), Some(after)]
        .into_iter()
        .flatten()
        .filter_map(|index| Some((index, ALL.get(index)?)))
        .find(|(_, known)| (known.middle - tt).abs() * 24.0 <= HOURS)
}

/// The height of the Moon's edge over its mean radius, km, in a direction round it
/// (radians from the Earth's north over the east), the lowest near there.
pub fn height(edge: &[u8], index: usize) -> f64 {
    f64::from(edge[index]) * 0.04 - 5.0
}
