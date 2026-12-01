//! Blocks' shadows on the ground, cast from their outline's convex hull.
use super::*;

/// Below this sun height (sine of its elevation, about 3°) blocks cast no shadow:
/// the light is too dim and the shadows would stretch across the city.
pub(in crate::live_layers) const SHADOW_MIN_SUN_SINE: f64 = 0.05;
/// A shadow reaches at most this many times the block's height (the sun at 11°).
pub(in crate::live_layers) const SHADOW_MAX_LENGTH_RATIO: f64 = 5.0;
/// How dark a shadow is drawn on the ground (opacity of black, at full daylight).
pub(in crate::live_layers) const SHADOW_OPACITY: f32 = 0.35;

/// Adds the shadow a block of footprint `ground` (its outer ring, on the ground) and
/// `height` (Earth radii) casts with the sun toward `sun`: the hull of the footprint
/// and the footprint moved away from the sun by the shadow's length. Each block's
/// shadow falls on the ground only, not on other blocks; `depth` draws it before the
/// block's own faces.
#[allow(clippy::too_many_arguments)]
pub(in crate::live_layers) fn shadow(
    out: &mut Faces,
    basis: &globecraft_core::camera::Basis,
    rect: Rect,
    depth: f64,
    shade: Shade,
    buffers: &mut ShadowScratch,
) {
    let Shade {
        up,
        height,
        sun,
        alpha,
    } = shade;
    let rise = sun.dot(up);
    if rise < SHADOW_MIN_SUN_SINE || height <= 0.0 {
        return;
    }
    let level = sun - up * rise;
    let length = (height * level.length() / rise).min(height * SHADOW_MAX_LENGTH_RATIO);
    let away = -level.normalize_or_zero() * length;
    // Fades in as the sun rises from its lowest.
    let strength = ((rise - SHADOW_MIN_SUN_SINE) / SHADOW_MIN_SUN_SINE).clamp(0.0, 1.0) as f32;
    let shade = (SHADOW_OPACITY * strength * f32::from(alpha)) as u8;
    if shade == 0 {
        return;
    }
    let ShadowScratch {
        ground,
        points,
        flat,
        order,
        hull,
        seen,
    } = buffers;
    points.clear();
    points.extend(ground.iter().copied());
    points.extend(ground.iter().map(|&point| point + away));
    // In the ground's plane, about the footprint's first corner.
    let east = DVec3::Z.cross(up).normalize_or(DVec3::X);
    let north = up.cross(east);
    flat.clear();
    flat.extend(points.iter().map(|&point| {
        (
            (point - points[0]).dot(east),
            (point - points[0]).dot(north),
        )
    }));
    convex_hull_into(flat, order, hull);
    // Each corner projected once; `face` cuts a triangle reaching behind the camera.
    seen.clear();
    seen.extend(hull.iter().map(|&index| {
        let point = points[index];
        let at = basis.project_precise(point, rect)?;
        Some((
            Pos2::new(at.x as f32, at.y as f32),
            (1.0 / basis.view_depth(point)) as f32,
        ))
    }));
    for index in 1..hull.len().saturating_sub(1) {
        let world = [
            points[hull[0]],
            points[hull[index]],
            points[hull[index + 1]],
        ];
        let seen = [seen[0], seen[index], seen[index + 1]];
        face(
            out,
            basis,
            rect,
            depth,
            &world,
            &seen,
            [0, 0, 0, shade].into(),
        );
    }
}

/// What a block's shadow is cast from: its ground's up, its height (Earth radii), the
/// sun and the block's opacity.
#[derive(Clone, Copy)]
pub(in crate::live_layers) struct Shade {
    pub(in crate::live_layers) up: DVec3,
    pub(in crate::live_layers) height: f64,
    pub(in crate::live_layers) sun: DVec3,
    pub(in crate::live_layers) alpha: u8,
}

/// The corners of the convex hull of `points`, anticlockwise (Andrew's monotone
/// chain): indices into `points`.
#[cfg(test)]
pub(in crate::live_layers) fn convex_hull(points: &[(f64, f64)]) -> Vec<usize> {
    let (mut order, mut hull) = (Vec::new(), Vec::new());
    convex_hull_into(points, &mut order, &mut hull);
    hull
}

/// `convex_hull` into `hull`, with `order` for room: both reused.
pub(in crate::live_layers) fn convex_hull_into(
    points: &[(f64, f64)],
    order: &mut Vec<usize>,
    hull: &mut Vec<usize>,
) {
    order.clear();
    order.extend(0..points.len());
    order.sort_by(|&a, &b| {
        points[a]
            .0
            .total_cmp(&points[b].0)
            .then(points[a].1.total_cmp(&points[b].1))
    });
    let cross = |o: usize, a: usize, b: usize| {
        (points[a].0 - points[o].0) * (points[b].1 - points[o].1)
            - (points[a].1 - points[o].1) * (points[b].0 - points[o].0)
    };
    hull.clear();
    for pass in [false, true] {
        let start = hull.len();
        let sequence: Box<dyn Iterator<Item = &usize>> = if pass {
            Box::new(order.iter().rev())
        } else {
            Box::new(order.iter())
        };
        for &point in sequence {
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], point) <= 0.0
            {
                hull.pop();
            }
            hull.push(point);
        }
        hull.pop();
    }
}
