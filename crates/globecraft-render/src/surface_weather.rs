//! The weather at the ground (`WTH-11`): NOAA GFS's 2 m temperature as colour over the
//! globe, and its sea-level pressure as isobars with the highs and lows marked
//! (`globecraft_data::surface_weather`). Without GUI types: the app draws them.
use emath::{Pos2, Rect};
use globecraft_core::camera::Basis;
use globecraft_data::gfs::{LATITUDES, LONGITUDES};
use globecraft_data::surface_weather::ScalarField;

/// Kelvin at 0 °C.
pub const ZERO_CELSIUS_K: f32 = 273.15;
/// The colour scale: the cold of a polar winter to a desert's heat (°C and colour),
/// as the legend shows it.
pub const TEMPERATURE_SCALE: [(f32, [u8; 3]); 8] = [
    (-40.0, [150, 80, 200]),
    (-25.0, [60, 90, 220]),
    (-10.0, [70, 170, 240]),
    (0.0, [200, 235, 245]),
    (10.0, [120, 205, 120]),
    (20.0, [245, 225, 90]),
    (30.0, [245, 135, 50]),
    (40.0, [190, 30, 45]),
];
/// The pressure's colour scale (hPa at sea level and colour): deep lows purple to
/// strong highs red, ordinary pressure pale, as the legend shows it.
pub const PRESSURE_SCALE: [(f32, [u8; 3]); 7] = [
    (960.0, [110, 40, 160]),
    (985.0, [50, 90, 210]),
    (1000.0, [80, 175, 225]),
    (1013.0, [215, 230, 215]),
    (1025.0, [245, 210, 90]),
    (1035.0, [240, 130, 50]),
    (1050.0, [190, 35, 40]),
];
/// Pascal per hectopascal: isobars and their labels are in hectopascals.
pub const PA_PER_HPA: f32 = 100.0;
/// A high or a low stands out this much (Pa) from the lowest or highest pressure
/// around it.
const CENTRE_PROMINENCE_PA: f32 = 400.0;
/// How far around a high or a low it is the highest or lowest (grid nodes, degrees
/// of latitude).
const CENTRE_REACH_NODES: usize = 7;
/// Highs and lows are not marked nearer the poles than this (degrees of latitude),
/// where the grid's nodes crowd together.
const CENTRE_MAX_LATITUDE_DEG: f64 = 80.0;

/// The colour of a temperature of `celsius`, between the scale's steps.
pub fn temperature_colour(celsius: f32) -> [u8; 3] {
    on_scale(&TEMPERATURE_SCALE, celsius)
}

/// More isobars than this through one cell of the 1° grid (400 hPa at a 4 hPa step) can
/// only come from a broken value: such a cell is left out.
const MAX_ISOBARS_PER_CELL: f32 = 100.0;

/// The precipitation's colour scale (mm of water an hour and colour with its
/// opacity, as radar maps show rain): none clear, drizzle a faint blue, downpours red.
pub const PRECIPITATION_SCALE: [(f32, [u8; 4]); 7] = [
    (0.05, [90, 170, 255, 0]),
    (0.2, [90, 170, 255, 120]),
    (1.0, [40, 120, 240, 190]),
    (3.0, [40, 200, 90, 215]),
    (8.0, [250, 220, 50, 230]),
    (20.0, [245, 110, 40, 240]),
    (50.0, [200, 30, 60, 250]),
];
/// Seconds in an hour: the model gives the rate per second.
const SECS_PER_HOUR: f32 = 3600.0;

/// The colour and opacity of precipitation falling at `kg_m2_s` (a millimetre of
/// water per second), between the scale's steps.
pub fn precipitation_colour(kg_m2_s: f32) -> [u8; 4] {
    let mm_per_hour = kg_m2_s * SECS_PER_HOUR;
    let scale = &PRECIPITATION_SCALE;
    if mm_per_hour <= scale[0].0 {
        return [0; 4];
    }
    let upper = scale
        .iter()
        .position(|&(at, _)| at > mm_per_hour)
        .unwrap_or(scale.len() - 1)
        .max(1);
    let ((from, low), (to, high)) = (scale[upper - 1], scale[upper]);
    let share = ((mm_per_hour - from) / (to - from)).clamp(0.0, 1.0);
    std::array::from_fn(|channel| {
        (f32::from(low[channel]) + (f32::from(high[channel]) - f32::from(low[channel])) * share)
            .round() as u8
    })
}

/// `colour` drawn fully (for `project_field`).
pub fn opaque([r, g, b]: [u8; 3]) -> [u8; 4] {
    [r, g, b, 255]
}

/// The colour of a pressure of `pa` at sea level, between the scale's steps.
pub fn pressure_colour(pa: f32) -> [u8; 3] {
    on_scale(&PRESSURE_SCALE, pa / PA_PER_HPA)
}

/// The colour of `value` on `scale` (values rising), between its steps.
fn on_scale(scale: &[(f32, [u8; 3])], value: f32) -> [u8; 3] {
    let upper = scale
        .iter()
        .position(|&(at, _)| at > value)
        .unwrap_or(scale.len() - 1)
        .max(1);
    let ((low, from), (high, to)) = (scale[upper - 1], scale[upper]);
    let share = ((value - low) / (high - low)).clamp(0.0, 1.0);
    std::array::from_fn(|channel| {
        (f32::from(from[channel]) + (f32::from(to[channel]) - f32::from(from[channel])) * share)
            .round() as u8
    })
}

/// `field` seen from `basis` in the colours `colour` gives its values, at `alpha`, as
/// a `width` × `height` straight-alpha RGBA image of `rect`.
pub fn project_field(
    basis: &Basis,
    rect: Rect,
    width: usize,
    height: usize,
    field: &ScalarField,
    colour: impl Fn(f32) -> [u8; 4] + Sync,
    alpha: f32,
) -> Vec<u8> {
    use rayon::prelude::*;
    let mut rgba = vec![0u8; width * height * 4];
    let size = rect.size();
    let alpha = alpha.clamp(0.0, 1.0);
    // On the interface's own pool: it waits for this.
    crate::on_interface_pool(|| {
        rgba.par_chunks_mut(width * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let sy = rect.top() + (y as f32 + 0.5) / height as f32 * size.y;
                for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
                    let sx = rect.left() + (x as f32 + 0.5) / width as f32 * size.x;
                    let Some((lat, lon)) = basis.pick(rect, Pos2::new(sx, sy)) else {
                        continue;
                    };
                    let [r, g, b, a] = colour(field.at(lat, lon));
                    pixel.copy_from_slice(&[r, g, b, (f32::from(a) * alpha).round() as u8]);
                }
            });
    });
    rgba
}

/// `field` smoothed by `passes` of a 3 × 3 mean (longitude wrapping, latitude kept at
/// the poles): the pressure reduced to sea level is noisy over mountains, and drawn
/// as it is its isobars there were tangles of small rings and false highs and lows.
pub fn smoothed(field: &ScalarField, passes: usize) -> ScalarField {
    let mut values: Vec<f32> = (0..LATITUDES)
        .flat_map(|row| (0..LONGITUDES).map(move |column| (row, column)))
        .map(|(row, column)| field.node(row, column))
        .collect();
    let mut next = values.clone();
    for _ in 0..passes {
        for row in 0..LATITUDES {
            for column in 0..LONGITUDES {
                let mut sum = 0.0;
                for r in row.saturating_sub(1)..=(row + 1).min(LATITUDES - 1) {
                    for c in [
                        (column + LONGITUDES - 1) % LONGITUDES,
                        column,
                        (column + 1) % LONGITUDES,
                    ] {
                        sum += values[r * LONGITUDES + c];
                    }
                }
                let rows = (row + 1).min(LATITUDES - 1) - row.saturating_sub(1) + 1;
                next[row * LONGITUDES + column] = sum / (3 * rows) as f32;
            }
        }
        std::mem::swap(&mut values, &mut next);
    }
    let mut smooth = ScalarField::new(field.time, values).expect("the grid's nodes");
    smooth.run = field.run;
    smooth
}

/// A piece of an isobar across one grid cell: its pressure (Pa) and its ends
/// (latitude, longitude in degrees).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IsobarSegment {
    pub pa: f32,
    pub from: (f64, f64),
    pub to: (f64, f64),
}

/// The isobars of `field` every `step_pa`, cell by cell (marching squares).
pub fn isobars(field: &ScalarField, step_pa: f32) -> Vec<IsobarSegment> {
    let mut segments = Vec::new();
    let place = |row: f64, column: f64| (90.0 - row, column);
    for row in 0..LATITUDES - 1 {
        for column in 0..LONGITUDES {
            let next = (column + 1) % LONGITUDES;
            // Corners counter-clockwise from the top left: their values and places.
            let corners = [
                (field.node(row, column), (row as f64, column as f64)),
                (field.node(row, next), (row as f64, column as f64 + 1.0)),
                (
                    field.node(row + 1, next),
                    (row as f64 + 1.0, column as f64 + 1.0),
                ),
                (
                    field.node(row + 1, column),
                    (row as f64 + 1.0, column as f64),
                ),
            ];
            let (low, high) = corners
                .iter()
                .fold((f32::MAX, f32::MIN), |(low, high), &(v, _)| {
                    (low.min(v), high.max(v))
                });
            // A broken value (1e10 Pa from a damaged file) would ask for millions of
            // levels in one cell, or none that end: past 2^33 adding a step to an f32
            // leaves it as it was and the loop ran for ever (audit 2026-12-01).
            let levels = (high - low) / step_pa;
            if levels.is_nan() || levels > MAX_ISOBARS_PER_CELL {
                continue;
            }
            let first = (low / step_pa).ceil();
            for index in 0..=((high / step_pa).floor() - first).max(-1.0) as i64 {
                let level = (first + index as f32) * step_pa;
                // Where the level crosses each edge.
                let mut crossings = [(0.0, 0.0); 4];
                let mut crossed = 0;
                for edge in 0..4 {
                    let (a, (ar, ac)) = corners[edge];
                    let (b, (br, bc)) = corners[(edge + 1) % 4];
                    if (a < level) != (b < level) {
                        let share = f64::from((level - a) / (b - a));
                        crossings[crossed] = (ar + (br - ar) * share, ac + (bc - ac) * share);
                        crossed += 1;
                    }
                }
                let mut add = |from: (f64, f64), to: (f64, f64)| {
                    segments.push(IsobarSegment {
                        pa: level,
                        from: place(from.0, from.1),
                        to: place(to.0, to.1),
                    });
                };
                match &crossings[..crossed] {
                    [from, to] => add(*from, *to),
                    // A saddle: the cell's middle value says which corners join.
                    [first, second, third, fourth] => {
                        let middle = corners.iter().map(|&(v, _)| v).sum::<f32>() / 4.0;
                        if (middle < level) == (corners[0].0 < level) {
                            add(*first, *fourth);
                            add(*second, *third);
                        } else {
                            add(*first, *second);
                            add(*third, *fourth);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    segments
}

/// A high or a low: where, which, and its pressure (Pa).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PressureCentre {
    pub lat: f64,
    pub lon: f64,
    pub high: bool,
    pub pa: f32,
}

/// The highs and lows of `field`: nodes higher (or lower) than every other within
/// `CENTRE_REACH_NODES` degrees, standing out by `CENTRE_PROMINENCE_PA`.
pub fn pressure_centres(field: &ScalarField) -> Vec<PressureCentre> {
    let mut centres = Vec::new();
    let reach = CENTRE_REACH_NODES;
    for row in reach..LATITUDES - reach {
        let lat = 90.0 - row as f64;
        if lat.abs() > CENTRE_MAX_LATITUDE_DEG {
            continue;
        }
        // As many degrees of longitude as reach the same distance.
        let across = ((reach as f64 / lat.to_radians().cos()).round() as usize).min(LONGITUDES / 4);
        for column in 0..LONGITUDES {
            let value = field.node(row, column);
            let (mut highest, mut lowest) = (true, true);
            let (mut low, mut high) = (value, value);
            'around: for r in row - reach..=row + reach {
                for offset in 0..=2 * across {
                    let c = (column + LONGITUDES + offset - across) % LONGITUDES;
                    if (r, c) == (row, column) {
                        continue;
                    }
                    let other = field.node(r, c);
                    highest &= other < value;
                    lowest &= other > value;
                    low = low.min(other);
                    high = high.max(other);
                    if !highest && !lowest {
                        break 'around;
                    }
                }
            }
            let centre = |high| PressureCentre {
                lat,
                lon: column as f64,
                high,
                pa: value,
            };
            if highest && value - low >= CENTRE_PROMINENCE_PA {
                centres.push(centre(true));
            } else if lowest && high - value >= CENTRE_PROMINENCE_PA {
                centres.push(centre(false));
            }
        }
    }
    centres
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A field from a function of latitude and longitude (degrees).
    fn field(value: impl Fn(f64, f64) -> f32) -> ScalarField {
        let values = (0..LATITUDES)
            .flat_map(|row| (0..LONGITUDES).map(move |column| (row, column)))
            .map(|(row, column)| value(90.0 - row as f64, column as f64))
            .collect();
        ScalarField::new(0.0, values).unwrap()
    }

    #[test]
    fn the_temperature_scale_runs_from_cold_to_hot() {
        assert_eq!(temperature_colour(-60.0), TEMPERATURE_SCALE[0].1);
        assert_eq!(temperature_colour(0.0), TEMPERATURE_SCALE[3].1);
        assert_eq!(temperature_colour(55.0), TEMPERATURE_SCALE[7].1);
        assert_eq!(temperature_colour(5.0), [160, 220, 183]);
        assert_eq!(pressure_colour(101_300.0), PRESSURE_SCALE[3].1);
        assert_eq!(pressure_colour(90_000.0), PRESSURE_SCALE[0].1);
        // No rain is clear; a downpour beyond the scale its last colour.
        assert_eq!(precipitation_colour(0.0), [0; 4]);
        assert_eq!(precipitation_colour(1.0 / 3600.0), PRECIPITATION_SCALE[2].1);
        assert_eq!(precipitation_colour(1.0), PRECIPITATION_SCALE[6].1);
    }

    /// A low in the middle of rising pressure: its isobars are rings around it, and it
    /// is the one low; a high is found the same way.
    #[test]
    fn isobars_ring_a_low_and_it_is_marked() {
        let (centre_lat, centre_lon) = (50.0, 20.0);
        let low = field(|lat, lon| {
            let distance = (lat - centre_lat).hypot(lon - centre_lon);
            (98_000.0 + 200.0 * distance.min(30.0)) as f32
        });
        let rings = isobars(&low, 400.0);
        // 980 hPa is the low itself; 984 hPa is a ring 20° around (2° from it).
        let ring: Vec<_> = rings.iter().filter(|s| s.pa == 98_400.0).collect();
        assert!(ring.len() >= 8, "{} pieces", ring.len());
        for piece in &ring {
            for (lat, lon) in [piece.from, piece.to] {
                let distance = (lat - centre_lat).hypot(lon - centre_lon);
                assert!((1.5..2.5).contains(&distance), "{lat} {lon}");
            }
        }
        // One broken node (a damaged file) leaves its cells out instead of hanging.
        let broken = field(|lat, lon| {
            if lat == 10.0 && lon == 10.0 {
                1e10
            } else {
                (98_000.0 + 200.0 * (lat - centre_lat).hypot(lon - centre_lon).min(30.0)) as f32
            }
        });
        let pieces = isobars(&broken, 400.0);
        assert!(pieces.len() <= rings.len() && pieces.len() + 64 > rings.len());
        let centres = pressure_centres(&low);
        assert_eq!(
            centres,
            [PressureCentre {
                lat: centre_lat,
                lon: centre_lon,
                high: false,
                pa: 98_000.0,
            }]
        );
        let high = field(|lat, lon| {
            let distance = (lat + 30.0).hypot(lon - 200.0);
            (104_000.0 - 150.0 * distance.min(20.0)) as f32
        });
        let centres = pressure_centres(&high);
        assert_eq!(centres.len(), 1);
        assert!(centres[0].high && centres[0].lat == -30.0 && centres[0].lon == 200.0);
        // Smoothing keeps an even field and softens a spike.
        let mut spike = field(|_, _| 101_300.0);
        spike = smoothed(&spike, 2);
        assert_eq!(spike.node(40, 10), 101_300.0);
        let peaked = field(|lat, lon| {
            if (lat, lon) == (40.0, 10.0) {
                102_200.0
            } else {
                101_300.0
            }
        });
        let soft = smoothed(&peaked, 1);
        assert_eq!(soft.node(50, 10), 101_400.0);
        assert_eq!(soft.node(50, 11), 101_400.0);
        // An even field has none.
        assert!(pressure_centres(&field(|_, _| 101_300.0)).is_empty());
        assert!(isobars(&field(|_, _| 101_300.0), 400.0).len() <= LONGITUDES * LATITUDES);
    }

    #[test]
    fn the_temperature_shows_where_the_globe_is() {
        use globecraft_core::camera::Cam;
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), emath::Vec2::splat(400.0));
        let basis = Cam {
            lat: 0.0,
            lon: 0.0,
            alt: 14_000.0,
            heading: 0.0,
            tilt: 0.0,
            look_up: 0.0,
        }
        .basis(1.0);
        let warm = field(|_, _| ZERO_CELSIUS_K + 20.0);
        let pixels = project_field(
            &basis,
            rect,
            9,
            9,
            &warm,
            |kelvin| opaque(temperature_colour(kelvin - ZERO_CELSIUS_K)),
            0.5,
        );
        let [r, g, b] = TEMPERATURE_SCALE[5].1;
        assert_eq!(&pixels[(4 * 9 + 4) * 4..(4 * 9 + 5) * 4], &[r, g, b, 128]);
        assert_eq!(&pixels[..4], &[0, 0, 0, 0]);
    }
}
