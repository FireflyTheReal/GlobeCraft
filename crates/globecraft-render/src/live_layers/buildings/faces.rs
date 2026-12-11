//! A block face cut, coloured and photographed into the mesh.
use super::*;

/// Adds the flat, convex face with corners `world` (seen on screen at `seen`, where
/// they project). A face reaching behind the camera is cut at `NEAR_RADII` in
/// front of it: left out whole, the walls and roofs beside the camera went
/// missing at street level and the blocks behind showed through (user's
/// recording, 2026-11-16).
pub(in crate::live_layers) fn face(
    out: &mut Faces,
    basis: &globecraft_core::camera::Basis,
    rect: Rect,
    depth: f64,
    world: &[DVec3],
    seen: &[Option<Corner>],
    paint: Paint<'_>,
) {
    let Paint { colour, photo } = paint;
    /// Two metres in front of the camera.
    const NEAR_RADII: f64 = 2.0 / METRES_PER_RADIUS;
    // The run's own buffers, emptied for each face: three allocations a face were up to
    // a million a projection (audit 2026-12-01).
    let mut kept = std::mem::take(&mut out.kept);
    let FaceScratch {
        corners,
        on_wall,
        ground,
        places,
    } = &mut kept;
    corners.clear();
    places.clear();
    // Each corner kept: its place on its wall, or the ground under it on a roof.
    on_wall.clear();
    ground.clear();
    let mut keep = |index: usize, next: usize, share: f64| match photo.map(|photo| photo.at) {
        Some(PhotoAt::Wall(at)) => {
            let (a, b) = (at[index], at[next]);
            on_wall.push([a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share]);
        }
        Some(PhotoAt::Ground(at)) => ground.push(at[index].lerp(at[next], share)),
        None => {}
    };
    if seen.iter().all(Option::is_some) {
        corners.extend(seen.iter().flatten());
        places.extend_from_slice(world);
        for index in 0..world.len() {
            keep(index, index, 0.0);
        }
    } else {
        let project = |point: DVec3| -> Option<Corner> {
            let at = basis.project_precise(point, rect)?;
            Some((
                Pos2::new(at.x as f32, at.y as f32),
                (1.0 / basis.view_depth(point)) as f32,
            ))
        };
        for (index, &from) in world.iter().enumerate() {
            let next = (index + 1) % world.len();
            let to = world[next];
            let (ahead_from, ahead_to) = (
                basis.view_depth(from) - NEAR_RADII,
                basis.view_depth(to) - NEAR_RADII,
            );
            if ahead_from >= 0.0
                && let Some(corner) = project(from)
            {
                corners.push(corner);
                places.push(from);
                keep(index, index, 0.0);
            }
            if (ahead_from >= 0.0) != (ahead_to >= 0.0) {
                let share = ahead_from / (ahead_from - ahead_to);
                let cut = from.lerp(to, share);
                if let Some(corner) = project(cut) {
                    corners.push(corner);
                    places.push(cut);
                    keep(index, next, share);
                }
            }
        }
    }
    if corners.len() >= 3 {
        // Where the frame shows each roof corner's ground (shares times depth), or its
        // place on its wall (metres).
        let (tint, roof) = match photo {
            Some(photo) => (photo.tint, photo.roof),
            None => (colour, NO_ROOF),
        };
        match photo.map(|photo| photo.at) {
            Some(PhotoAt::Wall(_)) => out.roof.extend(
                on_wall
                    .iter()
                    .map(|&[along, up]| ([along as f32, up as f32, 0.0], roof)),
            ),
            Some(PhotoAt::Ground(_)) => out.roof.extend(ground.iter().map(|&point| {
                (
                    basis.view_share_homogeneous(point).as_vec3().to_array(),
                    roof,
                )
            })),
            None => out
                .roof
                .extend(std::iter::repeat_n(([0.0; 3], NO_ROOF), corners.len())),
        }
        push(out, depth, corners, colour, tint);
        if out.keep_world {
            let nearer = 1.0 + out.bias;
            out.world
                .extend(places.iter().enumerate().map(|(i, &at)| WorldCorner {
                    at,
                    ground: ground.get(i).copied().unwrap_or(DVec3::NAN),
                    nearer,
                }));
        }
    }
    out.kept = kept;
}

/// A face's corners as it is cut and projected, kept by its run from face to face.
#[derive(Default)]
pub(in crate::live_layers) struct FaceScratch {
    corners: Vec<Corner>,
    on_wall: Vec<[f64; 2]>,
    ground: Vec<DVec3>,
    /// Each corner's place in the world (`WorldCorner`).
    places: Vec<DVec3>,
}

/// A face's colour, and for a roof drawn as the frame's photograph or a wall with
/// windows, its corners' places.
#[derive(Clone, Copy)]
pub(in crate::live_layers) struct Paint<'a> {
    pub(in crate::live_layers) colour: [u8; 4],
    pub(in crate::live_layers) photo: Option<Photo<'a>>,
}

impl From<[u8; 4]> for Paint<'_> {
    fn from(colour: [u8; 4]) -> Self {
        Self {
            colour,
            photo: None,
        }
    }
}

/// A roof face drawn as the frame's photograph: the ground under each of its corners
/// (`face`'s `world`, in order), `FRAME_PHOTO`, and its light. A wall's: its corners'
/// places on the wall in metres (along its edge, up from the ground), `WALL_FACE`
/// with its seed, and its colour.
#[derive(Clone, Copy)]
pub(in crate::live_layers) struct Photo<'a> {
    pub(in crate::live_layers) at: PhotoAt<'a>,
    pub(in crate::live_layers) roof: u32,
    pub(in crate::live_layers) tint: [u8; 4],
}

/// Where a photographed face's corners are: on their wall, or above their ground.
#[derive(Clone, Copy)]
pub(in crate::live_layers) enum PhotoAt<'a> {
    Wall(&'a [[f64; 2]]),
    Ground(&'a [DVec3]),
}

/// Adds a convex face, as a fan of triangles from its first corner; its points'
/// roof places are already in `out.roof`.
pub(in crate::live_layers) fn push(
    out: &mut Faces,
    depth: f64,
    corners: &[Corner],
    colour: [u8; 4],
    tint: [u8; 4],
) {
    let (point, triangle) = (out.points.len() as u32, out.triangles.len() as u32);
    let nearer = 1.0 + out.bias;
    out.points.extend(
        corners
            .iter()
            .map(|&(at, nearness)| (at, nearness * nearer)),
    );
    out.triangles
        .extend((1..corners.len() as u32 - 1).flat_map(|corner| [0, corner, corner + 1]));
    out.faces.push(Face {
        depth,
        points: point..point + corners.len() as u32,
        triangles: triangle..out.triangles.len() as u32,
        colour,
        tint,
    });
}
