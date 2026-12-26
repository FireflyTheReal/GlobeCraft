//! Saturn's rings: how dense they are, how they look from somewhere, and where the
//! planet's shadow falls on them.
use crate::celestial::SkyBodyKind;
use crate::planets::radii_km;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Where the table begins and ends, km from Saturn's middle (`scripts/saturn_rings.py`).
pub const FROM_KM: f64 = 74_400.0;
pub const TO_KM: f64 = 140_600.0;
/// Optical depths in thousandths, measured by Cassini.
static DEPTHS: &[u8] = include_bytes!("saturn-rings.bin");
/// Their colour in the Sun's light.
const ICE: [f64; 3] = [232.0, 214.0, 184.0];
/// Nothing is reckoned flatter than this over the rings' plane (a sine).
const FLATTEST: f64 = 0.03;

/// How dense the rings are at a distance from Saturn's middle: their optical depth seen
/// from straight above.
pub fn depth(km: f64) -> f64 {
    let values = DEPTHS.as_chunks::<2>().0;
    let at = (km - FROM_KM) / (TO_KM - FROM_KM) * values.len() as f64;
    if !(0.0..values.len() as f64).contains(&at) {
        return 0.0;
    }
    f64::from(u16::from_le_bytes(values[at as usize])) / 1_000.0
}

/// How much of the light the ice gives back: the C ring and the Cassini Division are dirtier.
fn bright(km: f64) -> f64 {
    let between = |from: f64, to: f64| ((km - from) / (to - from)).clamp(0.0, 1.0);
    if km < 105_000.0 {
        0.42 + 0.58 * between(90_500.0, 96_000.0)
    } else if km < 120_000.0 {
        1.0 - 0.5 * between(117_300.0, 117_900.0)
    } else {
        0.5 + 0.34 * between(121_200.0, 122_400.0)
    }
}

/// How a place in the rings looks: its light (0 to 255, already as much of it as covers)
/// and how much of what is behind it stops. `eye` and `sun` are the sines of how high
/// they stand over the rings' plane, one of them below it if they are on two sides.
pub fn look(km: f64, eye: f64, sun: f64) -> ([f64; 3], f64) {
    let depth = depth(km);
    if depth <= 0.0 {
        return ([0.0; 3], 0.0);
    }
    let (from, light) = (eye.abs().max(FLATTEST), sun.abs().max(FLATTEST));
    let stops = 1.0 - (-depth / from).exp();
    // Light turned back once (Chandrasekhar's single scattering), an opaque ring as 1.
    let lit = if eye * sun >= 0.0 {
        2.0 * light / (light + from) * (1.0 - (-depth * (1.0 / from + 1.0 / light)).exp())
    } else {
        // What comes through to the dark side: nothing where they are dense.
        let through = if (from - light).abs() < 1e-3 {
            depth / from * (-depth / from).exp()
        } else {
            light / (from - light) * ((-depth / from).exp() - (-depth / light).exp())
        };
        1.6 * through + 0.03 * stops
    };
    // The nearer to the horizon the Sun, the more the ice blocks shine on each other.
    let lit = (lit * bright(km)).clamp(0.0, 1.0);
    (ICE.map(|channel| channel * lit), stops)
}

/// Half the angle, seen from Saturn's middle, over which the rings are in its shadow at a
/// distance from it; the Sun `sun` radians over their plane.
pub fn shadow_half(km: f64, sun: f64) -> f64 {
    let (wide, high) = radii_km(SkyBodyKind::Saturn);
    // Drawn out to a ball, Saturn's shadow is a round beam.
    let (sin, cos) = (sun.tan() * wide / high).atan().sin_cos();
    let squared = ((wide / km).powi(2) - sin * sin) / (cos * cos);
    squared.clamp(0.0, 1.0).sqrt().asin()
}

/// A corner of a piece of the rings: its angle round Saturn (radians), its distance from
/// Saturn's middle, and how much of the Sun's light it has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub angle: f64,
    pub km: f64,
    pub light: f32,
}

/// The rings in pieces of four corners, those behind Saturn and those before it, seen from
/// the angle `eye`. `sun`: the angle the Sun is at and its height over the rings, radians;
/// none lights all of them. The pieces meet along the shadow's edge.
pub fn pieces(eye: f64, sun: Option<(f64, f64)>) -> [Vec<[Spot; 4]>; 2] {
    const ACROSS: usize = 28;
    const LONG: usize = 44;
    const IN_SHADOW: f32 = 0.05;
    /// Half the width of its edge: the Sun is a disc.
    const SOFT: f64 = 0.004;
    // A half's edges at one distance: where light and shadow meet, in order.
    let edges = |from: f64, km: f64| -> [(f64, f32); 10] {
        let to = from + PI;
        let mut edges = [(from, 1.0); 10];
        edges[9].0 = to;
        if let Some((towards, up)) = sun {
            let half = shadow_half(km, up);
            let middle = from + (towards + PI - from).rem_euclid(TAU);
            for (turn, middle) in [middle - TAU, middle].into_iter().enumerate() {
                let around = [
                    (middle - half - SOFT, 1.0),
                    (middle - half + SOFT, IN_SHADOW),
                    (middle + half - SOFT, IN_SHADOW),
                    (middle + half + SOFT, 1.0),
                ];
                for (at, (angle, light)) in around.into_iter().enumerate() {
                    let light = if half > SOFT { light } else { 1.0 };
                    edges[1 + 4 * turn + at] = (angle.clamp(from, to), light);
                }
            }
        }
        // Of several at a half's end the one next to the rest counts.
        for at in (0..9).rev() {
            if edges[at + 1].0 <= from {
                edges[at].1 = edges[at + 1].1;
            }
        }
        for at in 1..10 {
            if edges[at - 1].0 >= to {
                edges[at].1 = edges[at - 1].1;
            }
        }
        edges
    };
    // The edges of light and shadow take one step, what lies between them many.
    let steps = [1, 1, LONG, 1, LONG, 1, LONG, 1, LONG];
    [eye + FRAC_PI_2, eye - FRAC_PI_2].map(|from| {
        let rows: Vec<(f64, Vec<(f64, f32)>)> = (0..=ACROSS)
            .map(|row| {
                let km = FROM_KM + (TO_KM - FROM_KM) * row as f64 / ACROSS as f64;
                let edges = edges(from, km);
                let mut places = vec![edges[0]];
                for (pair, steps) in edges.windows(2).zip(steps) {
                    let [(a, light_a), (b, light_b)] = [pair[0], pair[1]];
                    places.extend((1..=steps).map(|step| {
                        let share = step as f64 / steps as f64;
                        (
                            a + (b - a) * share,
                            light_a + (light_b - light_a) * share as f32,
                        )
                    }));
                }
                (km, places)
            })
            .collect();
        let mut pieces = Vec::new();
        for rows in rows.windows(2) {
            let [(inner, near), (outer, far)] = rows else {
                continue;
            };
            for at in 1..near.len() {
                let flat = |row: &[(f64, f32)]| row[at].0 - row[at - 1].0 < 1e-9;
                if flat(near) && flat(far) {
                    continue;
                }
                let spot = |km: f64, (angle, light): (f64, f32)| Spot { angle, km, light };
                pieces.push([
                    spot(*inner, near[at - 1]),
                    spot(*inner, near[at]),
                    spot(*outer, far[at]),
                    spot(*outer, far[at - 1]),
                ]);
            }
        }
        pieces
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rings_are_as_dense_as_measured() {
        // The C ring, the B ring's middle, the Cassini Division, the A ring, and the gaps
        // of Encke and beyond.
        assert!((0.03..0.2).contains(&depth(80_000.0)));
        assert!(depth(105_000.0) > 3.0);
        assert!((0.02..0.2).contains(&depth(119_500.0)));
        assert!((0.4..0.9).contains(&depth(128_000.0)));
        assert!(depth(133_580.0) < 0.05 && depth(138_000.0) == 0.0);
        assert_eq!(depth(60_000.0), 0.0);
        assert_eq!(depth(TO_KM + 1.0), 0.0);
    }

    #[test]
    fn dense_rings_are_bright_on_the_sunny_side_and_dark_on_the_other() {
        let light = |km: f64, sun: f64| look(km, 0.4, sun).0[0];
        assert!(light(105_000.0, 0.4) > 200.0);
        assert!(light(105_000.0, 0.4) > 3.0 * light(80_000.0, 0.4));
        assert!(light(105_000.0, -0.4) < 25.0);
        assert!(light(119_500.0, -0.4) > light(105_000.0, -0.4));
        let (_, stops) = look(105_000.0, 0.4, 0.4);
        assert!(stops > 0.99 && look(80_000.0, 1.0, 0.4).1 < 0.2);
    }

    #[test]
    fn the_shadow_is_as_wide_as_saturn_and_its_edge_is_met() {
        // The Sun in the rings' plane: a beam as wide as Saturn.
        let half = shadow_half(100_000.0, 0.0);
        assert!((100_000.0 * half.sin() - 60_268.0).abs() < 1.0);
        // Over the poles in summer the shadow no longer reaches the A ring.
        assert!(shadow_half(136_000.0, 26.7_f64.to_radians()) < 1e-9);
        for eye in [0.0, 1.3, 2.9, 4.4, 6.0] {
            let halves = pieces(eye, Some((0.7, 0.1)));
            for (pieces, side) in halves.iter().zip([-1.0, 1.0]) {
                for spot in pieces.iter().flatten() {
                    assert!((spot.angle - eye).cos() * side > -1e-9);
                    let from_shadow = (spot.angle - 0.7 - PI + PI).rem_euclid(TAU) - PI;
                    let inside = shadow_half(spot.km, 0.1) - from_shadow.abs();
                    if inside > 0.01 {
                        assert!(spot.light < 0.1, "{spot:?} {eye}");
                    } else if inside < -0.01 {
                        assert!(spot.light > 0.99, "{spot:?} {eye}");
                    }
                }
            }
        }
        assert!(
            pieces(1.0, None)
                .iter()
                .flatten()
                .flatten()
                .all(|spot| spot.light == 1.0)
        );
    }
}
