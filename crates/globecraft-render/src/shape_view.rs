//! Bodies that are no balls (`globecraft_data::shapes`) as the solar system view draws them.
use crate::space_view::{Corner, KM_PER_AU, SpaceView};
use glam::{DMat3, DVec3};
use globecraft_data::shapes::Shape;

/// Where a shape stands and how it is lit.
pub struct Placed {
    /// Its middle, au from the Sun, which is its light.
    pub middle: DVec3,
    pub fixed_from_ecliptic: DMat3,
    pub tone: [f32; 3],
    /// How much of its brightness its night side keeps.
    pub night: f32,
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
            // A dusty ground is darker towards its edge only little.
            let lit = point.normal.dot(sun).max(0.0).powf(0.65);
            let light = (placed.night + (1.0 - placed.night) * lit) * point.light;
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
    let mut out = Vec::with_capacity(seen.len() * 3);
    for (_, three) in seen {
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
        let (day, night) = (brightness(180.0), brightness(0.0));
        assert!(day > 100 && night < 20, "{day} {night}");
    }
}
