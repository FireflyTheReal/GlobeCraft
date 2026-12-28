//! The true shapes of moons, asteroids and comets that are no balls, as spacecraft measured
//! them (`scripts/shapes.py`), for the solar system view.
use glam::Vec3;
use std::collections::HashMap;
use std::io::Read;
use std::sync::LazyLock;

static PACKED: &[u8] = include_bytes!("shapes.bin");

/// Those there are, by the names of moons and the designations of small bodies, the
/// better known ones first.
pub const NAMES: [&str; 28] = [
    "phobos",
    "deimos",
    "hyperion",
    "phoebe",
    "janus",
    "epimetheus",
    "prometheus",
    "pandora",
    "helene",
    "atlas",
    "pan",
    "telesto",
    "calypso",
    "daphnis",
    "433",
    "101955",
    "67P",
    "486958",
    "25143",
    "21",
    "16",
    "65803",
    "dimorphos",
    "52246",
    "2867",
    "99942",
    "9P",
    "103P",
];

/// A corner of a shape.
#[derive(Clone, Copy)]
pub struct Point {
    /// From the body's middle; 1 is [`Shape::reach_km`].
    pub at: Vec3,
    pub normal: Vec3,
    /// How bright the ground is there, 1 where it is plain and open to the sky.
    pub light: f32,
}

pub struct Shape {
    /// That of a ball as large.
    pub radius_km: f64,
    /// The farthest any of it is from its middle along an axis.
    pub reach_km: f64,
    pub points: Vec<Point>,
    pub triangles: Vec<[u16; 3]>,
}

static SHAPES: LazyLock<HashMap<String, Shape>> =
    LazyLock::new(|| read_all(PACKED).unwrap_or_default());

/// The shape of a body, if it was measured and comes with the app.
pub fn of(name: &str) -> Option<&'static Shape> {
    SHAPES.get(name)
}

fn read_all(packed: &[u8]) -> Option<HashMap<String, Shape>> {
    let mut raw = Vec::new();
    flate2::read::DeflateDecoder::new(packed)
        .read_to_end(&mut raw)
        .ok()?;
    let mut rest = raw.as_slice();
    let mut all = HashMap::new();
    while !rest.is_empty() {
        let (name, shape) = read_one(&mut rest)?;
        all.insert(name, shape);
    }
    Some(all)
}

fn read_one(rest: &mut &[u8]) -> Option<(String, Shape)> {
    let mut take = |bytes: usize| {
        let (front, back) = rest.split_at_checked(bytes)?;
        *rest = back;
        Some(front)
    };
    let long = usize::from(*take(1)?.first()?);
    let name = std::str::from_utf8(take(long)?).ok()?.to_owned();
    let mut kilometres = || Some(f64::from(f32::from_le_bytes(take(4)?.try_into().ok()?)));
    let (radius_km, reach_km) = (kilometres()?, kilometres()?);
    let mut count = || Some(usize::from(u16::from_le_bytes(take(2)?.try_into().ok()?)));
    let (points, triangles) = (count()?, count()?);
    let shorts = |bytes: &[u8]| -> Vec<[u8; 2]> { bytes.as_chunks::<2>().0.to_vec() };
    let places = shorts(take(points * 6)?);
    let normals = take(points * 3)?;
    let light = take(points)?;
    let corners = shorts(take(triangles * 6)?);
    let points = (0..points)
        .map(|index| {
            let along = |axis: usize| index + axis * points;
            let at = [0, 1, 2].map(|axis| f32::from(i16::from_le_bytes(places[along(axis)])));
            let normal = [0, 1, 2].map(|axis| f32::from(normals[along(axis)] as i8));
            Point {
                at: Vec3::from(at) / 32_767.0,
                normal: Vec3::from(normal).normalize_or_zero(),
                light: f32::from(light[index]) / 170.0,
            }
        })
        .collect::<Vec<_>>();
    let triangles = (0..triangles)
        .map(|index| [0, 1, 2].map(|k| u16::from_le_bytes(corners[index + k * triangles])))
        .collect::<Vec<_>>();
    let inside = |corner: &u16| usize::from(*corner) < points.len();
    if !triangles.iter().flatten().all(inside) {
        return None;
    }
    let shape = Shape {
        radius_km,
        reach_km,
        points,
        triangles,
    };
    Some((name, shape))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Triangles folded over their neighbours lie before others that are nearer: streaks at
    /// some angles (Julien, 28 Dec 2026; Saturn's small moons had 80 to 220 each).
    #[test]
    fn no_shape_is_folded() {
        const FACING_AWAY: f32 = -0.2;
        for name in NAMES {
            let shape = of(name).unwrap();
            let mut beside: HashMap<[u16; 2], Vec3> = HashMap::new();
            let mut folds = 0;
            for three in &shape.triangles {
                let [a, b, c] = three.map(|corner| shape.points[usize::from(corner)].at);
                let ahead = (b - a).cross(c - a).normalize_or_zero();
                for (from, to) in [(0, 1), (1, 2), (2, 0)] {
                    let edge = [three[from].min(three[to]), three[from].max(three[to])];
                    let other = beside.insert(edge, ahead);
                    folds += usize::from(other.is_some_and(|it| it.dot(ahead) < FACING_AWAY));
                }
            }
            // Bennu's boulders overhang in some sixty places.
            assert!(folds < shape.triangles.len() / 150, "{name}: {folds}");
        }
    }

    #[test]
    fn every_shape_is_there_and_as_large_as_it_was_measured() {
        for name in NAMES {
            let shape = of(name).unwrap_or_else(|| panic!("{name}"));
            assert!(shape.triangles.len() > 3_000 && shape.points.len() > 1_600);
            assert!(shape.radius_km < shape.reach_km && shape.reach_km < 180.0);
        }
        assert_eq!(SHAPES.len(), NAMES.len());
        let bennu = of("101955").unwrap();
        assert!((bennu.radius_km - 0.2445).abs() < 0.002);
        // What JPL gives: 133 and 106.6 km.
        assert!((of("hyperion").unwrap().radius_km - 133.0).abs() < 8.0);
        assert!((of("phoebe").unwrap().radius_km - 106.6).abs() < 1.1);
        assert!((of("janus").unwrap().radius_km - 89.0).abs() < 1.0);
        assert!((of("pan").unwrap().radius_km - 14.0).abs() < 0.5);
        // Eros is twice as long as it is wide.
        let eros = of("433").unwrap();
        let widest = |axis: usize| {
            let along = eros.points.iter().map(|point| point.at[axis].abs());
            along.fold(0.0, f32::max)
        };
        assert!(widest(0) > 0.99 && widest(1) < 0.6);
    }
}
