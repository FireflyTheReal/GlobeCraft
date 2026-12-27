//! Bodies that are no balls (`globecraft_data::shapes`) as the solar system view draws them.
use crate::space_view::{Corner, KM_PER_AU, SpaceView};
use glam::{DMat3, DVec3, Vec3};
use globecraft_core::body;
use globecraft_core::celestial::CelestialFrame;
use globecraft_core::orbits::{day_of_unix, ecliptic_from_celestial};
use globecraft_core::planets::MOONS;
use globecraft_data::shapes::{Point, Shape};
use globecraft_data::small_bodies;

/// Where a shape stands and how it is lit.
pub struct Placed {
    /// Its middle, au from the Sun, which is its light.
    pub middle: DVec3,
    pub fixed_from_ecliptic: DMat3,
    pub tone: [f32; 3],
    /// How much of its brightness its night side keeps.
    pub night: f32,
}

/// The colours of the bodies whose shapes are known, as spacecraft saw them, dark ones not
/// quite as dark as they are.
pub fn tone(name: &str) -> Option<[u8; 3]> {
    Some(match name {
        "phobos" => [156, 144, 132],
        "deimos" => [178, 162, 142],
        "hyperion" => [198, 172, 146],
        "phoebe" => [146, 142, 136],
        // Saturn's small ones: the dust of the rings lies on those near them.
        "pan" | "daphnis" | "atlas" => [206, 194, 174],
        "prometheus" | "pandora" => [200, 194, 184],
        "janus" | "epimetheus" => [192, 189, 184],
        "telesto" | "calypso" | "helene" => [220, 219, 216],
        "433" => [204, 174, 136],
        "25143" => [190, 176, 156],
        "101955" => [128, 131, 136],
        "486958" => [190, 122, 88],
        "67P" | "9P" | "103P" => [132, 124, 116],
        "21" => [176, 170, 162],
        "16" => [184, 176, 166],
        "2867" => [206, 196, 180],
        "65803" | "dimorphos" => [178, 172, 164],
        _ => return None,
    })
}

/// How the bodies stand and turn whose shapes are known: the right ascension and the
/// declination of the pole, where the prime meridian was at J2000 and how far it turns a
/// day, degrees (IAU; Shepard 2021 for Psyche; for the last five the pole or the start is
/// about right or a guess, which looks the same).
pub fn spin(name: &str) -> Option<[f64; 4]> {
    Some(match name {
        "phoebe" => [356.90, 77.80, 178.58, 931.639],
        // It tumbles, and nobody can tell how it stands: about once in 13 days.
        "hyperion" => [40.6, 83.5, 0.0, 27.7],
        "433" => [11.35, 17.22, 326.07, 1_639.388_647],
        "25143" => [90.53, -66.30, 0.0, 712.143],
        "101955" => [85.65, -60.17, 140.688, 2_011.164_5],
        "67P" => [69.54, 64.11, 114.69, 696.543_885],
        "21" => [52.0, 12.0, 94.0, 1_057.751_5],
        "2867" => [91.0, -62.0, 321.76, 1_428.099_17],
        "9P" => [255.0, 64.5, 0.0, 212.06],
        "486958" => [317.5, -24.9, 0.0, 542.7],
        "16" => [36.34, 5.96, 0.0, 2_059.16],
        "65803" => [69.6, -72.7, 0.0, 3_823.0],
        "dimorphos" => [69.6, -72.7, 0.0, 759.97],
        "99942" => [88.6, -71.5, 0.0, 282.4],
        "52246" => [270.0, 66.56, 0.0, 34.4],
        "103P" => [270.0, 66.56, 0.0, 480.0],
        _ => return None,
    })
}

/// Which way the Sun is from the body of a shape at `unix`, on its own axes.
pub fn towards_sun(name: &str, unix: f64) -> Option<DVec3> {
    let frame = CelestialFrame::at_unix(unix).ok()?;
    let days = frame.days();
    let moon = (MOONS.iter()).find(|moon| moon.name.eq_ignore_ascii_case(name));
    let sun = if let Some(moon) = moon {
        let bodies = frame.sky_bodies();
        let planet = bodies.iter().find(|body| body.kind == moon.planet)?;
        frame.sun_km()? - planet.position_km - moon.position_km(days)
    } else {
        // Dimorphos goes with Didymos.
        let host = if name == "dimorphos" { "65803" } else { name };
        let body = small_bodies::bodies()
            .iter()
            .find(|body| body.designation == host)?;
        ecliptic_from_celestial().transpose() * -body.orbit.position_au(day_of_unix(unix))
    };
    let turned = match (spin(name), moon) {
        (Some([ascension, declination, start, a_day]), _) => {
            body::turned_by(ascension, declination, start + a_day * days)
        }
        (None, Some(moon)) => body::facing_its_planet(moon, days),
        (None, None) => DMat3::IDENTITY,
    };
    Some((turned * sun).normalize())
}

/// How light a point of a shape is, 0 to 1: `night` of its light stays on the dark side.
pub fn light(point: &Point, sun: Vec3, night: f32) -> f32 {
    // A dusty ground is darker towards its edge only little.
    let lit = point.normal.dot(sun).max(0.0).powf(0.65);
    (night + (1.0 - night) * lit) * point.light
}

/// The triangles of a shape that face an eye (in the shape's own measure), the farther
/// ones first.
pub fn facing(shape: &Shape, eye: Vec3) -> Vec<[u16; 3]> {
    let mut seen: Vec<(f32, [u16; 3])> = (shape.triangles.iter())
        .filter_map(|three| {
            let [a, b, c] = three.map(|corner| shape.points[usize::from(corner)].at);
            let middle = (a + b + c) / 3.0;
            let to_eye = eye - middle;
            let faces = (b - a).cross(c - a).dot(to_eye) > 0.0;
            faces.then(|| (to_eye.length_squared(), *three))
        })
        .collect();
    seen.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    seen.into_iter().map(|(_, three)| three).collect()
}

/// The triangles of a shape that face the eye, the farther ones first.
pub fn shape_corners(view: &SpaceView, shape: &Shape, placed: &Placed) -> Vec<Corner> {
    let ecliptic_from_fixed = placed.fixed_from_ecliptic.transpose();
    let unit = shape.reach_km / KM_PER_AU;
    let sun = (placed.fixed_from_ecliptic * -placed.middle.normalize()).as_vec3();
    // The eye in the shape's own measure.
    let eye = (placed.fixed_from_ecliptic * (view.eye - placed.middle) / unit).as_vec3();
    let corners: Vec<Option<Corner>> = (shape.points.iter())
        .map(|point| {
            let place = placed.middle + ecliptic_from_fixed * point.at.as_dvec3() * unit;
            let (at, _) = view.find(place)?;
            let light = light(point, sun, placed.night);
            let colour = placed
                .tone
                .map(|tone| (tone * light * 255.0).clamp(0.0, 255.0) as u8);
            Some(Corner {
                at,
                on_map: [0.0; 2],
                colour: [colour[0], colour[1], colour[2], 255],
            })
        })
        .collect();
    let seen = facing(shape, eye);
    let mut out = Vec::with_capacity(seen.len() * 3);
    for three in seen {
        if let [Some(a), Some(b), Some(c)] = three.map(|corner| corners[usize::from(corner)]) {
            out.extend([a, b, c]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use emath::{Pos2, Rect, Vec2};
    use globecraft_data::shapes::of;

    #[test]
    fn a_shape_is_seen_from_before_and_lit_by_the_sun() {
        let shape = of("phobos").unwrap();
        let placed = Placed {
            middle: DVec3::new(1.5, 0.0, 0.0),
            fixed_from_ecliptic: DMat3::IDENTITY,
            tone: [1.0; 3],
            night: 0.0,
        };
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 800.0));
        let brightness = |along: f64| {
            let view = SpaceView::new(placed.middle, 4e-7, along, 0.0, rect);
            let corners = shape_corners(&view, shape, &placed);
            assert!(corners.len() / 3 > shape.triangles.len() / 3);
            assert!(corners.len() / 3 < shape.triangles.len() * 2 / 3);
            let sum: u32 = corners
                .iter()
                .map(|corner| u32::from(corner.colour[0]))
                .sum();
            sum / corners.len() as u32
        };
        for name in globecraft_data::shapes::NAMES {
            let sun = towards_sun(name, 1.8e9).unwrap_or_else(|| panic!("{name}"));
            assert!((sun.length() - 1.0).abs() < 1e-9);
        }
        let (day, night) = (brightness(180.0), brightness(0.0));
        assert!(day > 100 && night < 20, "{day} {night}");
    }
}
