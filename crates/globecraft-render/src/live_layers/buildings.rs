//! Buildings as blocks (roadmap 8.6): walls and roofs on the ground (raised onto the
//! relief when it is drawn), coloured from the imagery under them, lit by the sun,
//! as one mesh of triangles drawn from far
//! to near so nearer blocks cover farther ones (there is no depth buffer: the
//! overlays are drawn over the globe's picture).
//!
//! Faces are ordered by their middles, walls cut into pieces of at most
//! `WALL_PIECE_M` and roofs drawn triangle by triangle, so a long wall no longer
//! covers a nearer block beside it.
//! Shaped roofs (`ShapedRoof`, D3) are drawn triangle by triangle, each lit by its
//! slope, and walls under them rise to the roof, cut where it creases.
//! shortcut: roofs triangulate into long slivers on big buildings, and a sliver's
//! middle can still sort wrongly; a depth buffer (the GPU path) is the real fix.

/// A wall's corner (`BuildingVertex::roof` at or above it): then the block's storeys
/// (`WALL_STOREYS_SHIFT`) and seed (`WALL_SEEDS`), and `roof_at` the corner's place on
/// the wall in metres, along its edge and up from the ground, stretched so the wall
/// holds whole window bays and storeys, for the windows the depth pass draws
/// (`buildings_depth.wgsl`).
pub const WALL_FACE: u32 = 0x8000_0000;
/// A corner (`BuildingVertex::roof`) that takes its colour alone: plain faces,
/// shadows, roofs without a photograph.
pub const NO_ROOF: u32 = u32::MAX;
/// A roof's corner drawn as the frame's photograph: `roof_at` is where the frame shows
/// the ground under it, as shares of its width and height (0 to 1 from its left and
/// top) times the ground's depth, and that depth (`Basis::view_share_homogeneous`).
/// Interpolated across the roof and divided, it is exact wherever the roof is, also
/// where its ground lies past the frame's edge or behind the camera: there the roof
/// shows its plain colour.
pub const FRAME_PHOTO: u32 = 0;
/// A corner of a face shown by its model's own photographs: this and the picture's
/// place in `BuildingMesh::facades`, `roof_at` the corner's place on the picture
/// (shares from its left and top), `tint` its light.
pub const FACADE_PHOTO: u32 = 0x4000_0000;
/// Pictures a mesh shows at most: as many as models' contents are shown.
pub const MAX_FACADES: usize = 160;
/// A LiDAR point's corner: drawn in `colour` in the view, and in the LiDAR view
/// (right of its split) from `roof_at`: the point's height (metres above the sea, as
/// the LiDAR view's ground is coloured) and its ASPRS class; `tint` its hillshade
/// (red: the surface's, green: the bare earth's; 0 dark to 255 lit).
pub const LIDAR_POINT: u32 = 1;
/// The seeds; the lowest bit stays clear so no wall is `NO_ROOF`.
const WALL_SEEDS: u32 = 0x00FF_FFFE;
/// Where the block's storey count sits (0: no limit): no windows above it, in a gable.
const WALL_STOREYS_SHIFT: u32 = 24;
const MAX_WALL_STOREYS: u32 = 0x7F;
/// The depth pass's window bay and storey (metres, `BAY_M` and `STOREY_M` there).
const WINDOW_BAY_M: f64 = 3.0;
const WINDOW_STOREY_M: f64 = 3.2;
/// Walls narrower than this (metres) have no windows: one would fill them.
const MIN_WINDOWED_EDGE_M: f64 = 2.0;
/// Blocks lower than this, or with walls shorter than this (metres), have no windows.
const MIN_WINDOWED_TOP_M: f32 = 5.0;
const MIN_WINDOWED_WALL_M: f32 = 2.5;
use super::{LiveInput, altitude_fade};
use crate::overlays::{Ground, TerrainVisibility};
use emath::{Pos2, Rect};
use glam::DVec3;
use globecraft_data::building_models::facade::Facade;
use globecraft_data::buildings::{Building, MAX_ALTITUDE_KM, WallBend};
use globecraft_data::tiles::TileCache;
use rayon::prelude::*;

mod faces;
mod light;
mod models;
mod painter;
pub use painter::{FramePixels, paint_buildings};
mod points;
mod shadow;
#[cfg(test)]
mod tests;
mod underfoot;

use faces::*;
pub(super) use faces::{FaceScratch, Paint, face};
use light::*;
pub(super) use light::{Light, anticlockwise, colour};
use shadow::*;

/// The Point clouds layer's colour of an ASPRS class (0–255), before its height's
/// light: for the legend.
pub fn lidar_class_colour(class: u8) -> [u8; 3] {
    points::class_colour(class).map(|c| c.round() as u8)
}
/// The classes the Point clouds layer colours apart, as the legend lists them: ground,
/// low, medium and high vegetation, buildings, water, bridges, other structures, the
/// rest (ASPRS codes; IGN's 64 for its lasting structures).
pub const LIDAR_LEGEND_CLASSES: [u8; 9] = [2, 3, 4, 5, 6, 9, 17, 64, 1];

/// The blocks to draw: screen points with their colours (RGBA, not premultiplied),
/// and triangles over them, farthest first.
#[derive(Debug, Default)]
pub struct BuildingMesh {
    pub vertices: Vec<BuildingVertex>,
    pub indices: Vec<u32>,
    /// The photographs its `FACADE_PHOTO` corners show, nearest content first.
    pub facades: Vec<Option<std::sync::Arc<Facade>>>,
    /// Each corner's place in the world, when the mesh was made to be seen again from
    /// elsewhere (`LivePreparer::keeping_world`, `reprojected`); empty otherwise.
    world: Vec<WorldCorner>,
    /// The corners as a GPU draws them, laid out with the mesh off the interface's
    /// thread (500,000 corners of a dense city took it milliseconds a frame).
    gpu: Vec<GpuCorner>,
}

/// A corner for a GPU: clip position (x and y, -1 to 1, y up), nearness, colour and
/// tint premultiplied, and its place for a photographed roof or a wall with windows
/// (`BuildingVertex::roof_at`, `roof`). Thirty-six bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuCorner {
    clip: [f32; 3],
    colour: [u8; 4],
    tint: [u8; 4],
    roof_at: [f32; 3],
    roof: u32,
}

impl BuildingMesh {
    /// The mesh as seen by `basis` in a view `rect` wide, from its corners' places in
    /// the world: for the frames drawn while the view moves, when projecting the
    /// blocks again would take too long (a city took the phone a third of a second).
    /// Its faces are those seen when it was made: one turned away then stays out, one
    /// beyond its margin is not there, and a triangle reaching behind the camera is
    /// left out. Empty unless it kept its places (`LivePreparer::keeping_world`).
    pub fn reprojected(&self, basis: &globecraft_core::camera::Basis, rect: Rect) -> Self {
        if self.world.len() != self.vertices.len() {
            return Self::default();
        }
        let mut vertices: Vec<BuildingVertex> = self
            .vertices
            .par_iter()
            .zip(&self.world)
            .map(|(vertex, world)| {
                let depth = basis.view_depth(world.at);
                let at = (depth > REPROJECT_NEAR_RADII)
                    .then(|| basis.project_precise(world.at, rect))
                    .flatten();
                let mut vertex = *vertex;
                match at {
                    Some(at) => {
                        vertex.at = Pos2::new(at.x as f32, at.y as f32);
                        vertex.nearness = (1.0 / depth) as f32 * world.nearer;
                        if vertex.roof == FRAME_PHOTO {
                            vertex.roof_at = basis
                                .view_share_homogeneous(world.ground)
                                .as_vec3()
                                .to_array();
                        }
                    }
                    None => vertex.at = Pos2::new(f32::NAN, f32::NAN),
                }
                vertex
            })
            .collect();
        let indices: Vec<u32> = self
            .indices
            .par_chunks_exact(3)
            .filter(|triangle| {
                triangle.iter().all(|&i| {
                    let at = vertices[i as usize].at;
                    at.x.is_finite() && at.y.is_finite()
                })
            })
            // One sequential piece per triangle: `flatten` made each a parallel
            // iterator of its own, collected apart (Julien's phone: 10,000 triangles
            // seen again in 15 to 46 ms, painted in 1 to 2).
            .flat_map_iter(|triangle| triangle.iter().copied())
            .collect();
        let nearest = vertices
            .par_iter()
            .filter(|vertex| vertex.at.x.is_finite())
            .map(|vertex| vertex.nearness)
            .reduce(|| f32::MIN_POSITIVE, f32::max);
        vertices
            .par_iter_mut()
            .for_each(|vertex| vertex.nearness /= nearest);
        Self {
            vertices,
            indices,
            facades: self.facades.clone(),
            world: Vec::new(),
            gpu: Vec::new(),
        }
    }

    /// The corners' bytes for a vertex buffer (`GpuCorner`: three `f32`, four colour
    /// bytes, four tint bytes, three `f32` of the place, the kind as a `u32`).
    pub fn gpu_vertex_bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.gpu)
    }
    /// The triangles' bytes for an index buffer of `u32`.
    pub fn index_bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.indices)
    }
}

/// A colour's channels multiplied by its opacity, rounded.
fn premultiplied([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    let times = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
    [times(r), times(g), times(b), a]
}

/// A corner of a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuildingVertex {
    pub at: Pos2,
    /// 0–1, greater nearer the camera, straight between a face's corners on
    /// screen (the inverse of the depth along the view): what a depth buffer
    /// compares, so a renderer with one need not trust the order of the faces.
    pub nearness: f32,
    pub colour: [u8; 4],
    /// A roof's corner on an imagery basemap: `FRAME_PHOTO`, where the frame shows the
    /// ground under it (see there); a renderer that samples the frame draws the roof as
    /// it, times `tint`, and as `colour` where its ground is not in the frame. A wall's
    /// corner is `WALL_FACE` with its block's storeys and seed, at its place on the
    /// wall (metres along, metres up, 0), for windows. A face with its model's own
    /// photograph: `FACADE_PHOTO`. Others: `NO_ROOF`.
    pub roof: u32,
    pub roof_at: [f32; 3],
    /// The light on a photographed roof, with the block's opacity; on a wall, the
    /// default wall as the open ground is lit (its windows light up when that grows
    /// dark).
    pub tint: [u8; 4],
}

/// A projected corner: where it is on screen and the inverse of its depth.
type Corner = (Pos2, f32);

/// A corner's place in the world (radii, Earth-centred), the ground a photographed
/// roof's corner shows there, and how much nearer its block counts
/// (`Faces::bias`): what `BuildingMesh::reprojected` projects again. Not a number
/// where a corner has none (a LiDAR point's square is drawn round its point).
#[derive(Clone, Copy, Debug)]
pub(super) struct WorldCorner {
    at: DVec3,
    ground: DVec3,
    nearer: f32,
}

impl WorldCorner {
    const NONE: Self = Self {
        at: DVec3::NAN,
        ground: DVec3::NAN,
        nearer: 1.0,
    };
}

/// A corner nearer the camera than this is left out of a reprojected mesh (radii).
const REPROJECT_NEAR_RADII: f64 = 2.0 / METRES_PER_RADIUS;
/// A mesh made to be seen again from elsewhere takes the blocks this share of the
/// view's size beyond its sides and its foot too, so a drag or a zoom out shows some
/// of them; not beyond its top, which in a tilted view reaches toward the horizon
/// (all round, Delft's blocks doubled: 80,000 triangles to 160,000).
const KEEP_WORLD_MARGIN_SHARE: f32 = 0.15;

/// Walls in the default colour: light stone. Roofs: a little darker.
const WALL: [f32; 3] = [0.86, 0.83, 0.78];
const ROOF: [f32; 3] = [0.74, 0.72, 0.70];
/// Colours mapped in OpenStreetMap are taken this far from the default: mapped
/// colours are often pure ("red", "#000"), and at full strength a city looked like a
/// box of toys (screenshots, 2026-11-16).
const MAPPED_COLOUR_SHARE: f32 = 0.45;
/// No block is darker than this (luminance, 0–1), whatever its mapped colour.
const MIN_LUMINANCE: f32 = 0.35;
/// Walls without a mapped colour take this share of the imagery's colour under the
/// block: facades are not seen from above, but a block the colour of its street
/// looked more like the place than a white one.
const IMAGERY_WALL_SHARE: f32 = 0.35;
/// The share of a block's width (east–west) its roof colour is averaged over, so
/// the street around it stays out.
const ROOF_SAMPLE_SHARE: f64 = 0.6;
/// No roof taken from imagery is darker than this (luminance, 0–1): roofs in
/// shadow in the photo, or dark slate, came out black (screenshots, 2026-11-16).
const MIN_IMAGERY_LUMINANCE: f32 = 0.2;
/// The coarsest imagery a roof takes its colour from.
const COARSEST_IMAGERY_ZOOM: u8 = globecraft_data::tiles::FINE_IMAGERY_ZOOM;
/// Light from the sky alone, and from the sun on a face turned to it.
const AMBIENT: f32 = 0.55;
const DIRECT: f32 = 0.45;
/// Without the sun (Sunlight off) blocks are lit from the north-west and above, as
/// relief shading is by convention.
const UNLIT_LIGHT: [f64; 3] = [-0.5, 0.5, 0.7]; // east, north, up
/// Blocks smaller than this on screen (points) are left out: far away in a tilted
/// view, thousands of them would cost more than they show.
const MIN_SIZE_POINTS: f32 = 1.5;
/// The view's edges plus this (points): a block whose screen box misses it is
/// left out.
const VIEW_MARGIN_POINTS: f32 = 32.0;
/// The most faces drawn, the nearest; dense cities seen from 4 km tilted reach
/// several hundred thousand.
const MAX_FACES: usize = 300_000;
const METRES_PER_RADIUS: f64 = globecraft_core::EARTH_RADIUS_M;
/// Blocks projected per parallel job: enough to outweigh a job's cost.
const BLOCKS_PER_JOB: usize = 2_048;

/// One wall or one roof: where its points are in `points`, its triangles in
/// `triangles` (indices into `points`), its colour and its distance squared.
struct Face {
    depth: f64,
    points: std::ops::Range<u32>,
    triangles: std::ops::Range<u32>,
    colour: [u8; 4],
    /// A photographed roof's light (`BuildingVertex::tint`).
    tint: [u8; 4],
}

/// The blocks of `input` on screen; with `imagery`, roofs and walls take the colours
/// of its loaded tiles of `input.imagery`.
/// `project_keeping` without the places; every test's view is also made keeping
/// them, and seen again from where it was made must be as it was.
#[cfg(test)]
pub(super) fn project(
    input: &LiveInput,
    ground: Option<&dyn Ground>,
    imagery: Option<&TileCache>,
) -> BuildingMesh {
    let kept = project_keeping(input, ground, imagery, true);
    assert_eq!(kept.world.len(), kept.vertices.len());
    let again = kept.reprojected(&input.view.basis, input.view.rect);
    for &i in &again.indices {
        let (a, b) = (&again.vertices[i as usize], &kept.vertices[i as usize]);
        assert!((a.at - b.at).length() < 0.05, "{:?} {:?}", a.at, b.at);
        if a.roof == FRAME_PHOTO {
            let (x, y) = (a.roof_at, b.roof_at);
            assert!((0..3).all(|k| (x[k] - y[k]).abs() <= 1e-4 * y[k].abs().max(1.0)));
        }
    }
    project_keeping(input, ground, imagery, false)
}

/// `project`; with `keep_world`, the corners' places in the world kept too, and the
/// blocks a little past the view's edges taken (`BuildingMesh::reprojected`).
pub(super) fn project_keeping(
    input: &LiveInput,
    ground: Option<&dyn Ground>,
    imagery: Option<&TileCache>,
    keep_world: bool,
) -> BuildingMesh {
    let imagery = imagery.zip(input.imagery);
    let view = &input.view;
    let opacity = altitude_fade(MAX_ALTITUDE_KM, view.altitude_km);
    let tree_opacity = altitude_fade(globecraft_data::trees::MAX_ALTITUDE_KM, view.altitude_km);
    let snapshot = input.buildings.as_deref().filter(|_| opacity > 0.0);
    let trees = input.trees.as_deref().filter(|_| tree_opacity > 0.0);
    let models = (input.models.as_deref()).filter(|models| {
        let placed = |tile: &std::sync::Arc<globecraft_data::building_models::ModelTile>| {
            tile.source == globecraft_data::building_models::PLACED
        };
        opacity > 0.0 || models.tiles.first().is_some_and(placed)
    });
    let cloud = input.point_cloud.as_deref();
    if snapshot.is_none() && trees.is_none() && models.is_none() && cloud.is_none() {
        return BuildingMesh::default();
    }
    let visibility = TerrainVisibility::new(&view.basis, ground)
        .map(|visibility| visibility.with_depth(input.depth.as_deref(), view.rect));
    let reach = if keep_world {
        let margin = view.rect.size() * KEEP_WORLD_MARGIN_SHARE;
        Rect::from_min_max(
            view.rect.min - emath::vec2(margin.x, 0.0),
            view.rect.max + margin,
        )
        .expand(VIEW_MARGIN_POINTS)
    } else {
        view.rect.expand(VIEW_MARGIN_POINTS)
    };
    // Which part of each wall and roof the sun reaches past the other blocks (C3b).
    let no_tiles = Vec::new();
    let building_tiles = snapshot.map_or(&no_tiles, |snapshot| &snapshot.tiles);
    let march = input
        .sun
        .map(|sun| super::sun_march::SunMarch::new(building_tiles, sun));
    // Blocks are projected on every core, a run of them per job, then joined. A tile
    // just shown fades in, one replaced fades out (`TileFade`), instead of popping.
    let mut runs: Vec<Faces> = building_tiles
        .par_iter()
        .enumerate()
        .filter_map(|(index, tile)| {
            let fade = opacity * snapshot?.fade(index).opacity(input.now);
            (fade > 0.0).then_some((tile, fade))
        })
        .flat_map(|(tile, fade)| {
            tile.buildings
                .par_chunks(BLOCKS_PER_JOB)
                .map(move |run| (run, fade))
        })
        .map(|(run, fade)| {
            let (mut faces, mut scratch) = (Faces::keeping(keep_world), Scratch::default());
            for building in run {
                block(
                    building,
                    input,
                    ground,
                    imagery,
                    visibility.as_ref(),
                    march.as_ref(),
                    reach,
                    (fade * 255.0) as u8,
                    &mut scratch,
                    &mut faces,
                );
            }
            faces
        })
        .collect();
    // The national models' buildings, where Overture's blocks are left out.
    if let Some(models) = models {
        runs.extend(models::runs(
            input,
            models,
            ground,
            imagery,
            visibility.as_ref(),
            reach,
            opacity,
            keep_world,
        ));
    }
    // The LiDAR points, among the blocks in the depth test.
    if let Some(cloud) = cloud {
        runs.extend(points::runs(input, cloud, visibility.as_ref(), reach));
    }
    // Trees among the blocks, ordered with them.
    if let Some(trees) = trees {
        runs.extend(super::trees::runs(
            input,
            trees,
            ground,
            visibility.as_ref(),
            reach,
            tree_opacity,
            keep_world,
        ));
    }
    // Every face with the run it is in; the nearest faces, then far to near. The runs
    // keep their points and triangles where they are, and the mesh is laid out on
    // every core too: done on one, these steps took longer than the projection
    // (17 ms of 38 for 40,000 blocks, 2026-11-18).
    let mut faces: Vec<(u32, &Face)> = runs
        .iter()
        .enumerate()
        .flat_map(|(run, faces)| faces.faces.iter().map(move |face| (run as u32, face)))
        .collect();
    if faces.len() > MAX_FACES {
        faces.select_nth_unstable_by(MAX_FACES, |a, b| a.1.depth.total_cmp(&b.1.depth));
        faces.truncate(MAX_FACES);
    }
    faces.par_sort_unstable_by(|a, b| b.1.depth.total_cmp(&a.1.depth));
    // Where each face's corners start in the mesh.
    let mut firsts = Vec::with_capacity(faces.len());
    let mut corners = 0u32;
    for (_, face) in &faces {
        firsts.push(corners);
        corners += face.points.len() as u32;
    }
    let vertices: Vec<BuildingVertex> = faces
        .par_iter()
        .flat_map_iter(|&(run, face)| {
            let range = face.points.start as usize..face.points.end as usize;
            let run = &runs[run as usize];
            let colours = run.colours.get(range.clone());
            run.points[range.clone()]
                .iter()
                .zip(&run.roof[range])
                .enumerate()
                .map(
                    move |(i, (&(at, nearness), &(roof_at, roof)))| BuildingVertex {
                        at,
                        nearness,
                        colour: colours.map_or(face.colour, |colours| colours[i].0),
                        roof,
                        roof_at,
                        tint: colours.map_or(face.tint, |colours| colours[i].1),
                    },
                )
        })
        .collect();
    let indices: Vec<u32> = faces
        .par_iter()
        .zip(&firsts)
        .flat_map_iter(|(&(run, face), &first)| {
            // A face's triangles count its own corners from zero.
            runs[run as usize].triangles[face.triangles.start as usize..face.triangles.end as usize]
                .iter()
                .map(move |&index| first + index)
        })
        .collect();
    // Each corner's place in the world, in the vertices' order (none for a run that
    // keeps none: the LiDAR points).
    debug_assert!(
        runs.iter()
            .all(|run| run.world.is_empty() || run.world.len() == run.points.len())
    );
    let world = if keep_world {
        faces
            .par_iter()
            .flat_map_iter(|&(run, face)| {
                let run = &runs[run as usize];
                (face.points.start..face.points.end).map(|i| {
                    run.world
                        .get(i as usize)
                        .copied()
                        .unwrap_or(WorldCorner::NONE)
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let facades = models.map_or(Vec::new(), |models| {
        let tiles = models.tiles.iter().take(MAX_FACADES);
        tiles.map(|tile| tile.facade.clone()).collect()
    });
    let mut mesh = BuildingMesh {
        vertices,
        indices,
        facades,
        world,
        gpu: Vec::new(),
    };
    let nearest = mesh
        .vertices
        .par_iter()
        .map(|vertex| vertex.nearness)
        .reduce(|| f32::MIN_POSITIVE, f32::max);
    mesh.vertices
        .par_iter_mut()
        .for_each(|vertex| vertex.nearness /= nearest);
    let (min, span) = (view.rect.min, view.rect.size());
    mesh.gpu = mesh
        .vertices
        .par_iter()
        .map(|vertex| GpuCorner {
            clip: [
                (vertex.at.x - min.x) / span.x * 2.0 - 1.0,
                1.0 - (vertex.at.y - min.y) / span.y * 2.0,
                vertex.nearness,
            ],
            colour: premultiplied(vertex.colour),
            tint: premultiplied(vertex.tint),
            roof_at: vertex.roof_at,
            roof: vertex.roof,
        })
        .collect();
    mesh
}

/// Faces with their points and triangles.
#[derive(Default)]
pub(super) struct Faces {
    faces: Vec<Face>,
    points: Vec<Corner>,
    /// Each point's `BuildingVertex::roof_at` and `roof`.
    roof: Vec<([f32; 3], u32)>,
    triangles: Vec<u32>,
    /// Each point's own colour and tint, where its face has none (the LiDAR points':
    /// the tint holds their hillshade, `LIDAR_POINT`); empty for the blocks.
    colours: Vec<([u8; 4], [u8; 4])>,
    /// The buffers `face` works in.
    kept: FaceScratch,
    /// The block's share nearer its faces count (`footprint_bias`).
    bias: f32,
    /// Each point's place in the world, when kept (`keep_world`).
    world: Vec<WorldCorner>,
    keep_world: bool,
}

impl Faces {
    /// A run that keeps its points' places in the world when `keep_world`.
    pub(super) fn keeping(keep_world: bool) -> Self {
        Self {
            keep_world,
            ..Self::default()
        }
    }
}

/// Per-block buffers, kept between blocks.
#[derive(Default)]
struct Scratch {
    base: Vec<DVec3>,
    top: Vec<DVec3>,
    base_on_screen: Vec<Option<Corner>>,
    top_on_screen: Vec<Option<Corner>>,
    /// A shaped roof's points and where they are on screen.
    roof: Vec<DVec3>,
    roof_on_screen: Vec<Option<Corner>>,
    /// The ground under each point of the rings, then of a shaped roof: where a
    /// photographed roof's corner takes its picture from.
    ground: Vec<DVec3>,
    roof_ground: Vec<DVec3>,
    shadow: ShadowScratch,
}

/// A block's shadow's buffers, kept from block to block like `Scratch`'s.
#[derive(Default)]
struct ShadowScratch {
    /// The building's corners on the ground, and how high each stands (Earth radii).
    corners: Vec<(DVec3, f64)>,
    points: Vec<DVec3>,
    flat: Vec<(f64, f64)>,
    order: Vec<usize>,
    hull: Vec<usize>,
    seen: Vec<Option<Corner>>,
}

/// How much nearer than it is a block's faces count in the depth test, a share of
/// their distance: one `DEPTH_BIAS_STEP` for each halving of its footprint's
/// diagonal below `BIAS_LARGEST_M`. Parts of a building overlap with roofs at the
/// same height (a cornice strip over the roof it edges); depths equal but for
/// rounding flickered between them pixel by pixel as the view moved (Julien's
/// recording over Bremen, 2026-12-02). The smaller part now always wins; faces
/// truly apart by more than a hundredth of a percent of their distance keep their
/// order (half a centimetre at 40 m).
fn footprint_bias(outline: &[(f64, f64)], lat: f64) -> f32 {
    let (mut south, mut north, mut west, mut east) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for &(lat, lon) in outline {
        (south, north) = (south.min(lat), north.max(lat));
        (west, east) = (west.min(lon), east.max(lon));
    }
    let across = (north - south).to_radians();
    let along = (east - west).to_radians() * lat.to_radians().cos();
    let diagonal_m = across.hypot(along) * METRES_PER_RADIUS;
    let halvings = (BIAS_LARGEST_M / diagonal_m.max(1e-3))
        .log2()
        .clamp(0.0, BIAS_CLASSES);
    (halvings.floor() * DEPTH_BIAS_STEP) as f32
}

/// See `footprint_bias`.
const DEPTH_BIAS_STEP: f64 = 1e-5;
const BIAS_LARGEST_M: f64 = 4096.0;
const BIAS_CLASSES: f64 = 12.0;

/// The radius of a sphere round a block's middle that holds it (Earth radii): half its
/// footprint's diagonal and half its height.
fn block_radius(outline: &[(f64, f64)], lat: f64, building: &Building) -> f64 {
    let (mut south, mut north, mut west, mut east) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for &(lat, lon) in outline {
        (south, north) = (south.min(lat), north.max(lat));
        (west, east) = (west.min(lon), east.max(lon));
    }
    let across = (north - south).to_radians();
    let along = (east - west).to_radians() * lat.to_radians().cos();
    let height = f64::from(building.top_m - building.base_m) / METRES_PER_RADIUS;
    0.5 * (across * across + along * along + height * height).sqrt()
}

#[allow(clippy::too_many_arguments)]
fn block(
    building: &Building,
    input: &LiveInput,
    ground: Option<&dyn Ground>,
    imagery: Option<(&TileCache, super::BuildingImagery)>,
    visibility: Option<&TerrainVisibility<'_>>,
    march: Option<&super::sun_march::SunMarch<'_>>,
    reach: Rect,
    alpha: u8,
    scratch: &mut Scratch,
    out: &mut Faces,
) {
    let basis = &input.view.basis;
    let rect = input.view.rect;
    let Some(outline) = building.rings.first().filter(|ring| ring.len() >= 3) else {
        return;
    };
    let count = outline.len() as f64;
    let (lat, lon) = outline.iter().fold((0.0, 0.0), |(lat, lon), &(a, b)| {
        (lat + a / count, lon + b / count)
    });
    if visibility.is_some_and(|visibility| !visibility.visible(lat, lon)) {
        return;
    }
    // A national model has this building: it is drawn from there.
    if input
        .models
        .as_deref()
        .is_some_and(|models| models.replaces((lat, lon), outline))
    {
        return;
    }
    // One ground height and one "up" for the block: its floor is level.
    let up = basis.surface_position(lat, lon).normalize();
    let floor = ground.map_or(0.0, |ground| ground.height(lat, lon));
    let (base_lift, top_lift) = (
        floor + f64::from(building.base_m) / METRES_PER_RADIUS,
        floor + f64::from(building.top_m) / METRES_PER_RADIUS,
    );
    // Before its corners are projected: a block wholly behind the camera, off the
    // screen or too small to see is left out by its middle and size alone. Most
    // blocks of a city seen from 1 km are, and each corner costs a projection
    // (user, 2026-11-17: 1 km over New York "a bit laggy").
    let middle = basis.surface_position(lat, lon) + up * (0.5 * (base_lift + top_lift));
    let radius = block_radius(outline, lat, building);
    out.bias = footprint_bias(outline, lat);
    let depth = basis.view_depth(middle);
    if depth < -radius {
        return;
    }
    if depth > radius {
        let points_per_radian = f64::from(rect.height()) * 0.5 / basis.half_tan();
        let size = (2.0 * radius / depth * points_per_radian) as f32;
        let seen = basis.project_precise(middle, rect).is_some_and(|at| {
            reach
                .expand(size)
                .contains(Pos2::new(at.x as f32, at.y as f32))
        });
        // Half the drawn minimum: the middle's size is a lower bound only roughly.
        if !seen || size < 0.5 * MIN_SIZE_POINTS {
            return;
        }
    }
    scratch.base.clear();
    scratch.ground.clear();
    scratch.top.clear();
    scratch.base_on_screen.clear();
    scratch.top_on_screen.clear();
    let mut box_min = Pos2::new(f32::INFINITY, f32::INFINITY);
    let mut box_max = Pos2::new(f32::NEG_INFINITY, f32::NEG_INFINITY);
    let on_screen = |point: DVec3| {
        basis.project_precise(point, rect).map(|at| -> Corner {
            (
                Pos2::new(at.x as f32, at.y as f32),
                (1.0 / basis.view_depth(point)) as f32,
            )
        })
    };
    let shaped = building.shaped.as_deref();
    // Sheds, garages and thin canopies get no windows.
    let windowed = building.top_m >= MIN_WINDOWED_TOP_M
        && building.top_m - building.base_m >= MIN_WINDOWED_WALL_M;
    // Whole storeys up to the eaves (the lowest top of the walls): heights on the walls
    // are stretched to them, so no row of windows is cut by the roof.
    let eaves_m = shaped.map_or(building.top_m, |roof| {
        roof.tops_m.iter().copied().fold(building.top_m, f32::min)
    });
    let storeys = (f64::from(eaves_m) / WINDOW_STOREY_M).round().max(1.0);
    let storey_stretch = storeys * WINDOW_STOREY_M / f64::from(eaves_m).max(MIN_WALL_M);
    let storeys = storeys as u32;
    // The block's walls: `WALL_FACE`, its storeys and a seed that varies its lit windows.
    let wall_seed =
        building
            .rings
            .first()
            .and_then(|ring| ring.first())
            .map_or(WALL_FACE, |&(lat, lon)| {
                let mixed = ((lat * 1e6) as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    ^ ((lon * 1e6) as i64 as u64);
                let limit = if storeys <= MAX_WALL_STOREYS {
                    storeys
                } else {
                    0
                };
                WALL_FACE | (limit << WALL_STOREYS_SHIFT) | ((mixed >> 33) as u32 & WALL_SEEDS)
            });
    for (index, &(lat, lon)) in building.rings.iter().flatten().enumerate() {
        let surface = basis.surface_position(lat, lon);
        // Under a shaped roof each wall's top is the roof's height there.
        let top_lift = shaped.map_or(top_lift, |roof| {
            floor + f64::from(roof.tops_m[index]) / METRES_PER_RADIUS
        });
        let (base, top) = (surface + up * base_lift, surface + up * top_lift);
        scratch.ground.push(surface + up * floor);
        let (base_at, top_at) = (on_screen(base), on_screen(top));
        for (at, _) in [base_at, top_at].into_iter().flatten() {
            box_min = box_min.min(at);
            box_max = box_max.max(at);
        }
        scratch.base.push(base);
        scratch.top.push(top);
        scratch.base_on_screen.push(base_at);
        scratch.top_on_screen.push(top_at);
    }
    let size = box_max - box_min;
    if !reach.intersects(Rect::from_min_max(box_min, box_max))
        || size.x.max(size.y) < MIN_SIZE_POINTS
    {
        return;
    }
    let camera = basis.c;
    let light = Light::at(input.sun, up, top_lift);
    // Where the sun reaches the block, only where its light comes in at all.
    let distance_m = (middle - camera).length() * METRES_PER_RADIUS;
    let far = distance_m > super::sun_march::ONE_MARCH_BEYOND_M;
    let sunlit = march
        .filter(|_| light.has_sun())
        .map(|march| march.block(building, (lat, lon), up, far));
    let (west, east) = outline.iter().fold(
        (f64::INFINITY, f64::NEG_INFINITY),
        |(west, east), &(_, lon)| (west.min(lon), east.max(lon)),
    );
    let photo = imagery.and_then(|(cache, imagery)| {
        let span_deg = (east - west) * ROOF_SAMPLE_SHARE;
        cache
            .loaded_colour(
                imagery.provider,
                imagery.release,
                (lat, lon),
                span_deg,
                COARSEST_IMAGERY_ZOOM,
            )
            .map(|colour| lifted([colour.x, colour.y, colour.z], MIN_IMAGERY_LUMINANCE))
    });
    let wall = match (building.wall_colour, photo) {
        (Some(mapped), _) => toned(WALL, mapped),
        (None, Some(photo)) => std::array::from_fn(|channel| {
            WALL[channel] + (photo[channel] - WALL[channel]) * IMAGERY_WALL_SHARE
        }),
        (None, None) => WALL,
    };
    // The roof is in the sun when no block toward it rises above its line.
    let roof_seen = match &sunlit {
        Some(sunlit) if !sunlit.roof => 0.0,
        _ => 1.0,
    };
    // A photographed roof shows the frame, lit as the ground is: only the shade of
    // other blocks is its own.
    let shaded: [f32; 3] = {
        let (shade, sun) = (light.on_imagery(roof_seen), light.on_imagery(1.0));
        std::array::from_fn(|channel| shade[channel] / sun[channel].max(MIN_LIGHT))
    };
    // The imagery is already lit by the sun of its day; only dusk dims it.
    // A roof under a taller block (`Building::open_roof`) is not what the imagery
    // shows there (the taller block's roof): the imagery's colour of its roof,
    // without the picture. Its pale mapped colour stood out as a patch among
    // photographed roofs (Julien, 2026-11-30).
    let open_roof = building.open_roof as usize;
    let (roof, roof_light) = match photo {
        Some(photo) => (photo, light.on_imagery(roof_seen)),
        None => (
            building
                .roof_colour
                .map_or(ROOF, |mapped| toned(ROOF, mapped)),
            light.on(up, up, roof_seen),
        ),
    };
    // A wall's windows light up as the day goes, not in a shadow nor on a dark wall:
    // their tint is the default wall as the open ground around the block is lit
    // (Julien, 2026-12-02).
    let daylight = colour(WALL, light.on(up, up, 1.0), alpha);
    // Its shadow on the ground, under everything else of the block (C3).
    if let Some(sun) = input.sun {
        let mut buffers = std::mem::take(&mut scratch.shadow);
        let height = |metres: f32| f64::from(metres) / METRES_PER_RADIUS;
        let on_ground = |lat: f64, lon: f64| basis.surface_position(lat, lon) + up * floor;
        buffers.corners.clear();
        // A shaped roof's eaves and ridge each at their own height.
        buffers
            .corners
            .extend(outline.iter().enumerate().map(|(index, &(lat, lon))| {
                let top = shaped.map_or(building.top_m, |roof| roof.tops_m[index]);
                (on_ground(lat, lon), height(top))
            }));
        if let (Some(roof), Some(&(first_lat, first_lon))) = (shaped, outline.first()) {
            buffers
                .corners
                .extend(roof.points.iter().map(|&[dlat, dlon, top]| {
                    let (lat, lon) = (first_lat + f64::from(dlat), first_lon + f64::from(dlon));
                    (on_ground(lat, lon), height(top))
                }));
        }
        let behind = ((middle - camera).length() + radius).powi(2);
        let shade = Shade { up, sun, alpha };
        shadow(out, basis, rect, behind, shade, &mut buffers);
        scratch.shadow = buffers;
    }
    // Walls: each faces the right-hand side of its edge (outlines run anticlockwise,
    // courtyards clockwise, seen from above), and only those facing the camera show.
    // Their pieces are counted through `sunlit.walls` in the march's order; under a
    // shaped roof a piece is cut again where the roof above it creases.
    let mut first = 0;
    let mut piece_index = 0;
    let (base_m, top_m) = (f64::from(building.base_m), f64::from(building.top_m));
    let all_bends = shaped.map_or(&[][..], |roof| &roof.bends[..]);
    let mut bend_from = 0;
    for (ring, walls) in building.rings.iter().zip(&building.walls) {
        let n = ring.len();
        let turn = super::sun_march::wall_turn(ring, first == 0);
        for (index, &is_wall) in walls.iter().enumerate() {
            let (a, b) = (first + index, first + (index + 1) % n);
            if !is_wall {
                continue;
            }
            let pieces = super::sun_march::wall_pieces(ring[index], ring[(index + 1) % n]);
            let lit_from = piece_index;
            piece_index += pieces;
            // This edge's bends: the bends run edge by edge.
            while all_bends
                .get(bend_from)
                .is_some_and(|bend| (bend.edge as usize) < a)
            {
                bend_from += 1;
            }
            let bend_to = bend_from
                + all_bends[bend_from..]
                    .iter()
                    .take_while(|bend| bend.edge as usize == a)
                    .count();
            let bends = &all_bends[bend_from..bend_to];
            bend_from = bend_to;
            let normal = (scratch.base[b] - scratch.base[a])
                .cross(up)
                .normalize_or_zero()
                * turn;
            let middle =
                (scratch.base[a] + scratch.base[b] + scratch.top[a] + scratch.top[b]) / 4.0;
            if normal.dot(camera - middle) <= 0.0 {
                continue;
            }
            let edge_m = (scratch.base[b] - scratch.base[a]).length() * METRES_PER_RADIUS;
            // Whole bays along the wall: its length on the wall is stretched to them.
            let bays_m = (edge_m / WINDOW_BAY_M).round().max(1.0) * WINDOW_BAY_M;
            let edge_windowed = windowed && edge_m >= MIN_WINDOWED_EDGE_M;
            let lit = colour(wall, light.on(normal, up, 1.0), alpha);
            let dark = colour(wall, light.on(normal, up, 0.0), alpha);
            let tops_m = shaped.map_or((top_m, top_m), |roof| {
                (f64::from(roof.tops_m[a]), f64::from(roof.tops_m[b]))
            });
            // A point along the edge at its base and its top, on screen too.
            let end = |share: f64| {
                if share == 0.0 || share == 1.0 {
                    let (at, top_m) = if share == 0.0 {
                        (a, tops_m.0)
                    } else {
                        (b, tops_m.1)
                    };
                    return WallEnd {
                        base: scratch.base[at],
                        top: scratch.top[at],
                        base_seen: scratch.base_on_screen[at],
                        top_seen: scratch.top_on_screen[at],
                        top_m,
                        along_m: share * bays_m,
                    };
                }
                let base = scratch.base[a].lerp(scratch.base[b], share);
                let height_m = wall_top_m(share, tops_m, bends);
                let top = base + up * ((height_m - base_m) / METRES_PER_RADIUS);
                WallEnd {
                    base,
                    top,
                    base_seen: on_screen(base),
                    top_seen: on_screen(top),
                    top_m: height_m,
                    along_m: share * bays_m,
                }
            };
            let mut start = end(0.0);
            let mut next_bend = 0;
            for piece in 1..=pieces {
                // The height up from which the sun reaches the piece.
                let lit_m = sunlit
                    .as_ref()
                    .map(|sunlit| sunlit.walls[lit_from + piece - 1]);
                let piece_end = piece as f64 / pieces as f64;
                loop {
                    let share = match bends.get(next_bend) {
                        Some(bend) if f64::from(bend.share) < piece_end => {
                            next_bend += 1;
                            f64::from(bend.share)
                        }
                        _ => piece_end,
                    };
                    let stop = end(share);
                    // The share of each end's height in the shade, below `lit_m`.
                    let shaded = |end: &WallEnd| {
                        // A wall of no height (a roof down to the base) is all shade.
                        lit_m.map_or(0.0, |lit_m| {
                            ((lit_m - base_m) / (end.top_m - base_m).max(MIN_WALL_M))
                                .clamp(0.0, 1.0)
                        })
                    };
                    let shade = [shaded(&start), shaded(&stop)];
                    let mut quad = |from: [f64; 2], to: [f64; 2], colour: [u8; 4]| {
                        let world = [
                            start.base.lerp(start.top, from[0]),
                            stop.base.lerp(stop.top, from[1]),
                            stop.base.lerp(stop.top, to[1]),
                            start.base.lerp(start.top, to[0]),
                        ];
                        let seen = if from == [0.0; 2] && to == [1.0; 2] {
                            [
                                start.base_seen,
                                stop.base_seen,
                                stop.top_seen,
                                start.top_seen,
                            ]
                        } else {
                            world.map(on_screen)
                        };
                        let middle = world.iter().sum::<DVec3>() / 4.0;
                        // Each corner's place on the wall, for its windows.
                        let height = |end: &WallEnd, share: f64| {
                            (base_m + share * (end.top_m - base_m)) * storey_stretch
                        };
                        let on_wall = [
                            [start.along_m, height(&start, from[0])],
                            [stop.along_m, height(&stop, from[1])],
                            [stop.along_m, height(&stop, to[1])],
                            [start.along_m, height(&start, to[0])],
                        ];
                        face(
                            out,
                            basis,
                            rect,
                            (middle - camera).length_squared(),
                            &world,
                            &seen,
                            Paint {
                                colour,
                                photo: edge_windowed.then_some(Photo {
                                    at: PhotoAt::Wall(&on_wall),
                                    roof: wall_seed,
                                    tint: daylight,
                                }),
                            },
                        );
                    };
                    // In the shade below that height, in the sun above it.
                    if shade.iter().any(|&share| share > 0.0) {
                        quad([0.0; 2], shade, dark);
                    }
                    if shade.iter().any(|&share| share < 1.0) {
                        quad(shade, [1.0; 2], lit);
                    }
                    start = stop;
                    if share == piece_end {
                        break;
                    }
                }
            }
        }
        first += n;
    }
    match shaped {
        Some(shaped) => {
            let flat = light.on(up, up, roof_seen);
            let (first_lat, first_lon) = outline[0];
            scratch.roof.clear();
            scratch
                .roof
                .extend(shaped.points.iter().map(|&[lat, lon, height_m]| {
                    basis.surface_position(first_lat + f64::from(lat), first_lon + f64::from(lon))
                        + up * (floor + f64::from(height_m) / METRES_PER_RADIUS)
                }));
            scratch.roof_on_screen.clear();
            scratch
                .roof_on_screen
                .extend(scratch.roof.iter().map(|&point| on_screen(point)));
            scratch.roof_ground.clear();
            if photo.is_some() {
                scratch
                    .roof_ground
                    .extend(shaped.points.iter().map(|&[lat, lon, _]| {
                        basis.surface_position(
                            first_lat + f64::from(lat),
                            first_lon + f64::from(lon),
                        ) + up * floor
                    }));
            }
            for (index, triangle) in shaped.triangles.chunks_exact(3).enumerate() {
                let at = |corner: usize| triangle[corner] as usize;
                let world = [0, 1, 2].map(|corner| scratch.roof[at(corner)]);
                let normal = (world[1] - world[0])
                    .cross(world[2] - world[0])
                    .normalize_or(up);
                let normal = if normal.dot(up) < 0.0 {
                    -normal
                } else {
                    normal
                };
                // Only slopes turned to the camera show.
                if normal.dot(camera - world[0]) <= 0.0 {
                    continue;
                }
                let on_slope = light.on(normal, up, roof_seen);
                // A slope this steep is a wall to the eye: the photograph straight down
                // has almost nothing of it and smeared over it; it takes the walls'
                // colour instead (Julien, 2026-11-30), without windows: it is still a
                // roof (a spire's windows on the Bremer Dom, Julien 2026-12-02).
                if normal.dot(up) < WALL_LIKE_SLOPE_COS {
                    let lit = colour(wall, light.on(normal, up, roof_seen), alpha);
                    face(
                        out,
                        basis,
                        rect,
                        ((world[0] + world[1] + world[2]) / 3.0 - camera).length_squared(),
                        &world,
                        &[0, 1, 2].map(|corner| scratch.roof_on_screen[at(corner)]),
                        lit.into(),
                    );
                    continue;
                }
                // Imagery is lit already: a slope takes only its light against a flat
                // roof's.
                let lighting: [f32; 3] = match photo {
                    Some(_) => std::array::from_fn(|channel| {
                        roof_light[channel] * on_slope[channel] / flat[channel].max(MIN_LIGHT)
                    }),
                    None => on_slope,
                };
                let ground = photo.map(|_| [0, 1, 2].map(|corner| scratch.roof_ground[at(corner)]));
                let tint: [f32; 3] = std::array::from_fn(|channel| {
                    shaded[channel] * on_slope[channel] / flat[channel].max(MIN_LIGHT)
                });
                let open = index < open_roof;
                face(
                    out,
                    basis,
                    rect,
                    ((world[0] + world[1] + world[2]) / 3.0 - camera).length_squared(),
                    &world,
                    &[0, 1, 2].map(|corner| scratch.roof_on_screen[at(corner)]),
                    Paint {
                        colour: colour(roof, lighting, alpha),
                        photo: ground.as_ref().filter(|_| open).map(|ground| Photo {
                            at: PhotoAt::Ground(ground),
                            roof: FRAME_PHOTO,
                            tint: colour([1.0; 3], tint, alpha),
                        }),
                    },
                );
            }
        }
        // A flat roof, when the camera is above it.
        None => {
            let roof_middle = scratch.top.iter().sum::<DVec3>() / scratch.top.len() as f64;
            if (camera - roof_middle).dot(up) > 0.0 {
                let shade = colour(roof, roof_light, alpha);
                let tint = colour([1.0; 3], shaded, alpha);
                for (index, triangle) in building.roof.chunks_exact(3).enumerate() {
                    let at = |corner: usize| triangle[corner] as usize;
                    let world = [scratch.top[at(0)], scratch.top[at(1)], scratch.top[at(2)]];
                    let open = index < open_roof;
                    let ground = photo.map(|_| [0, 1, 2].map(|corner| scratch.ground[at(corner)]));
                    face(
                        out,
                        basis,
                        rect,
                        ((world[0] + world[1] + world[2]) / 3.0 - camera).length_squared(),
                        &world,
                        &[0, 1, 2].map(|corner| scratch.top_on_screen[at(corner)]),
                        Paint {
                            colour: shade,
                            photo: ground.as_ref().filter(|_| open).map(|ground| Photo {
                                at: PhotoAt::Ground(ground),
                                roof: FRAME_PHOTO,
                                tint,
                            }),
                        },
                    );
                }
            }
        }
    }
}

/// Roof slopes steeper than 70° from level (cosine of the angle between their normal
/// and up) take the walls' colour (no photograph, no windows).
const WALL_LIKE_SLOPE_COS: f64 = 0.342;

/// A wall's height is taken as at least this (metres) when splitting it into shade
/// and sun.
const MIN_WALL_M: f64 = 1e-3;
/// Light below this (on a flat roof) is not divided by: a slope's light against it.
const MIN_LIGHT: f32 = 1e-3;

/// A point along a wall: at its base and its top, both on screen, and the top's
/// height above the ground (metres).
struct WallEnd {
    base: DVec3,
    top: DVec3,
    base_seen: Option<Corner>,
    top_seen: Option<Corner>,
    top_m: f64,
    /// How far along the wall's edge (metres).
    along_m: f64,
}

/// A wall's top at `share` along its edge: straight between its ends' `tops_m` and
/// the roof's `bends` over it (in order along the edge).
fn wall_top_m(share: f64, tops_m: (f64, f64), bends: &[WallBend]) -> f64 {
    let mut before = (0.0, tops_m.0);
    for bend in bends
        .iter()
        .map(|bend| (f64::from(bend.share), f64::from(bend.height_m)))
    {
        if bend.0 >= share {
            return before.1 + (bend.1 - before.1) * (share - before.0) / (bend.0 - before.0);
        }
        before = bend;
    }
    before.1 + (tops_m.1 - before.1) * (share - before.0) / (1.0 - before.0)
}
