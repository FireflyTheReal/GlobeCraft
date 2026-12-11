//! Trees as low 3D shapes among the blocks (D3, Julien 2026-11-29: OSM2World-style
//! details), drawn with the blocks so the depth pass orders them together: a trunk,
//! and a rounded crown (two rings under a point) or, for a conifer, a cone. Each
//! tree's size and shade vary a little by a hash of its place, so a row is not a row
//! of copies. Lit as the blocks' walls are, without the sun march.
use super::LiveInput;
use super::buildings::{Faces, Light, colour, face};
use crate::overlays::{Ground, TerrainVisibility};
use emath::{Pos2, Rect};
use glam::DVec3;
use globecraft_core::VERTICAL_FOV_HALF_TAN;
use globecraft_data::trees::{Tree, TreeSnapshot};
use rayon::prelude::*;

const METRES_PER_RADIUS: f64 = globecraft_core::EARTH_RADIUS_M;
/// Trees farther than this are left out (metres): a 12 m tree is a few pixels there.
const MAX_DISTANCE_M: f64 = 3_000.0;
/// A tree smaller than this on screen is left out (points).
const MIN_SIZE_POINTS: f64 = 2.0;
/// Trees projected per job.
const TREES_PER_JOB: usize = 1_024;
/// Sides of a crown's rings and a cone.
const SIDES: usize = 7;
/// Size varies by up to this share either way, shade by `SHADE_SPREAD`.
const SIZE_SPREAD: f64 = 0.2;
const SHADE_SPREAD: f32 = 0.12;
/// Colours (linear 0–1 before light).
const LEAVES: [f32; 3] = [0.30, 0.42, 0.20];
const NEEDLES: [f32; 3] = [0.18, 0.32, 0.20];
const BARK: [f32; 3] = [0.36, 0.28, 0.21];
/// Where a rounded crown's rings are (shares of the height) and how wide (shares of
/// the crown's width); its point is at the top.
const CROWN_LOW: (f64, f64) = (0.38, 0.75);
const CROWN_MIDDLE: (f64, f64) = (0.65, 1.0);
/// Where a cone's foot is (share of the height).
const CONE_FOOT: f64 = 0.18;
/// The trunk's width against the tree's height, at least `MIN_TRUNK_M`.
const TRUNK_SHARE: f64 = 0.035;
const MIN_TRUNK_M: f64 = 0.25;

/// The trees of `snapshot` as faces, a run per job, faded with their tiles.
pub(super) fn runs(
    input: &LiveInput,
    snapshot: &TreeSnapshot,
    ground: Option<&dyn Ground>,
    visibility: Option<&TerrainVisibility<'_>>,
    reach: Rect,
    opacity: f32,
    keep_world: bool,
) -> Vec<Faces> {
    snapshot
        .tiles
        .par_iter()
        .enumerate()
        .filter_map(|(index, tile)| {
            let fade = opacity * snapshot.fade(index).opacity(input.now);
            (fade > 0.0).then_some((tile, fade))
        })
        .flat_map(|(tile, fade)| {
            tile.trees
                .par_chunks(TREES_PER_JOB)
                .map(move |run| (run, fade))
        })
        .map(|(run, fade)| {
            let mut faces = Faces::keeping(keep_world);
            for tree in run {
                draw(
                    tree,
                    input,
                    ground,
                    visibility,
                    reach,
                    (fade * 255.0) as u8,
                    &mut faces,
                );
            }
            faces
        })
        .collect()
}

/// A number from 0 to 1 by the tree's place.
fn hash(tree: &Tree, salt: u64) -> f64 {
    let mut value = ((tree.lat * 1e7) as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ ((tree.lon * 1e7) as i64 as u64)
        ^ salt.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    value ^= value >> 31;
    value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value ^= value >> 29;
    (value >> 11) as f64 / (1u64 << 53) as f64
}

fn draw(
    tree: &Tree,
    input: &LiveInput,
    ground: Option<&dyn Ground>,
    visibility: Option<&TerrainVisibility<'_>>,
    reach: Rect,
    alpha: u8,
    out: &mut Faces,
) {
    let basis = &input.view.basis;
    let rect = input.view.rect;
    let camera = basis.c;
    let surface = basis.surface_position(tree.lat, tree.lon);
    let up = surface.normalize();
    let floor = ground.map_or(0.0, |ground| ground.height(tree.lat, tree.lon));
    let foot = surface + up * floor;
    let scale = 1.0 + SIZE_SPREAD * (2.0 * hash(tree, 1) - 1.0);
    let height = f64::from(tree.height_m) * scale / METRES_PER_RADIUS;
    let middle = foot + up * (0.5 * height);
    let distance = (middle - camera).length();
    if distance * METRES_PER_RADIUS > MAX_DISTANCE_M {
        return;
    }
    let depth = basis.view_depth(middle);
    if depth <= 0.5 * height {
        return;
    }
    let points_per_radian = f64::from(rect.height()) * 0.5 / VERTICAL_FOV_HALF_TAN;
    let size = height / depth * points_per_radian;
    if size < MIN_SIZE_POINTS {
        return;
    }
    let Some(at) = basis.project_precise(middle, rect) else {
        return;
    };
    if !reach
        .expand(size as f32)
        .contains(Pos2::new(at.x as f32, at.y as f32))
    {
        return;
    }
    if visibility.is_some_and(|visibility| !visibility.visible(tree.lat, tree.lon)) {
        return;
    }
    // A frame at its foot: east, north, up; turned by the hash so trees differ.
    let east = DVec3::Z.cross(up).normalize_or(DVec3::X);
    let north = up.cross(east);
    let turn = std::f64::consts::TAU * hash(tree, 2);
    let width = f64::from(tree.crown_m) * scale / METRES_PER_RADIUS;
    let ring = |rise: f64, radius: f64| -> [DVec3; SIDES] {
        std::array::from_fn(|side| {
            let angle = turn + std::f64::consts::TAU * side as f64 / SIDES as f64;
            foot + up * rise + (east * angle.cos() + north * angle.sin()) * radius
        })
    };
    let light = Light::at(input.sun, up, floor + height);
    let shade = 1.0 + SHADE_SPREAD * (2.0 * hash(tree, 3) as f32 - 1.0);
    let paint = |base: [f32; 3], normal: DVec3| {
        let lit = light.on(normal, up, 1.0);
        colour(base.map(|channel| channel * shade), lit, alpha)
    };
    let on_screen = |point: DVec3| {
        basis.project_precise(point, rect).map(|at| {
            (
                Pos2::new(at.x as f32, at.y as f32),
                (1.0 / basis.view_depth(point)) as f32,
            )
        })
    };
    // A face turned to the camera, lit by its normal (outward from `inside`).
    let mut facet = |corners: &[DVec3], inside: DVec3, base: [f32; 3]| {
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize_or_zero();
        let middle = corners.iter().sum::<DVec3>() / corners.len() as f64;
        let normal = if normal.dot(middle - inside) < 0.0 {
            -normal
        } else {
            normal
        };
        if normal.dot(camera - middle) <= 0.0 {
            return;
        }
        let seen: Vec<_> = corners.iter().map(|&point| on_screen(point)).collect();
        face(
            out,
            basis,
            rect,
            (middle - camera).length_squared(),
            corners,
            &seen,
            paint(base, normal).into(),
        );
    };
    let axis = |rise: f64| foot + up * rise;
    // The trunk: a square post up into the crown.
    let trunk = (TRUNK_SHARE * height).max(MIN_TRUNK_M / METRES_PER_RADIUS);
    let trunk_top = if tree.needles { CONE_FOOT } else { CROWN_LOW.0 } * height;
    if trunk * points_per_radian / depth >= 0.5 {
        let post = |rise: f64| -> [DVec3; 4] {
            std::array::from_fn(|side| {
                let angle = turn + std::f64::consts::FRAC_PI_2 * side as f64;
                axis(rise) + (east * angle.cos() + north * angle.sin()) * (0.5 * trunk)
            })
        };
        let (low, high) = (post(0.0), post(trunk_top));
        for side in 0..4 {
            let next = (side + 1) % 4;
            facet(
                &[low[side], low[next], high[next], high[side]],
                axis(0.5 * trunk_top),
                BARK,
            );
        }
    }
    let top = axis(height);
    if tree.needles {
        let foot_ring = ring(CONE_FOOT * height, 0.5 * width);
        let inside = axis(0.5 * (1.0 + CONE_FOOT) * height);
        for side in 0..SIDES {
            let next = (side + 1) % SIDES;
            facet(&[foot_ring[side], foot_ring[next], top], inside, NEEDLES);
        }
        facet(&foot_ring, inside, NEEDLES);
    } else {
        let low = ring(CROWN_LOW.0 * height, CROWN_LOW.1 * 0.5 * width);
        let wide = ring(CROWN_MIDDLE.0 * height, CROWN_MIDDLE.1 * 0.5 * width);
        let inside = axis(CROWN_MIDDLE.0 * height);
        for side in 0..SIDES {
            let next = (side + 1) % SIDES;
            facet(
                &[low[side], low[next], wide[next], wide[side]],
                inside,
                LEAVES,
            );
            facet(&[wide[side], wide[next], top], inside, LEAVES);
        }
        facet(&low, inside, LEAVES);
    }
}
