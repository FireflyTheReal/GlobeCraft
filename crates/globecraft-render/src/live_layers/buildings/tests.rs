use super::*;
use globecraft_core::camera::Cam;
use globecraft_data::buildings::{BuildingSnapshot, BuildingTile, Heights};
use std::sync::Arc;

/// `buildings` as one tile.
fn tiles(buildings: Vec<Building>) -> Option<Arc<BuildingSnapshot>> {
    Some(Arc::new(BuildingSnapshot {
        tiles: vec![Arc::new(BuildingTile {
            heights: Default::default(),
            buildings,
        })],
        zoom: 14,
        fades: Vec::new(),
    }))
}

/// A block 40 m square and 30 m tall at (lat, lon), its outline anticlockwise.
fn block_at(lat: f64, lon: f64) -> Building {
    let d = 0.0002;
    Building {
        rings: vec![vec![
            (lat - d, lon - d),
            (lat - d, lon + d),
            (lat + d, lon + d),
            (lat + d, lon - d),
        ]],
        walls: vec![vec![true; 4]],
        roof: vec![0, 1, 2, 0, 2, 3],
        base_m: 0.0,
        top_m: 30.0,
        roof_colour: None,
        wall_colour: None,
        shaped: None,
        open_roof: 2,
    }
}

fn view(tilt: f64, heading: f64) -> LiveInput {
    let mut input = super::super::tests::input(Default::default());
    let camera = Cam {
        lat: 48.0,
        lon: 11.0,
        heading,
        alt: 0.6,
        tilt,
        look_up: 0.0,
    };
    input.view.basis = camera.basis_for_model(1.0, Default::default());
    input.view.altitude_km = camera.alt;
    input.buildings = tiles(vec![block_at(48.0, 11.0), block_at(48.001, 11.0)]);
    input
}

/// How long the blocks of a dense city take to project: 40,000 blocks 60 m apart
/// (a 12 km square, as at 1 km over Manhattan), seen from 1 km at a 70° tilt.
/// Manual: run with `--ignored --nocapture` in release.
#[test]
#[ignore = "manual timing"]
fn dense_city_projection_time() {
    let mut input = view(70.0, 30.0);
    let camera = Cam {
        lat: 40.75,
        lon: -73.98,
        heading: 30.0,
        alt: 1.0,
        tilt: 70.0,
        look_up: 0.0,
    };
    input.view.basis = camera.basis_for_model(1.6, Default::default());
    input.view.altitude_km = camera.alt;
    let step = 0.000_55;
    let blocks = (0..200)
        .flat_map(|row| (0..200).map(move |column| (row, column)))
        .map(|(row, column)| {
            block_at(
                40.70 + f64::from(row) * step,
                -74.04 + f64::from(column) * step * 1.3,
            )
        })
        .collect::<Vec<_>>();
    // Their heights, so the march toward the sun finds them.
    let heights = Heights::of((40.82, -74.05), (40.69, -73.89), &blocks);
    input.buildings = Some(Arc::new(BuildingSnapshot {
        tiles: vec![Arc::new(BuildingTile {
            heights,
            buildings: blocks,
        })],
        zoom: 14,
        fades: Vec::new(),
    }));
    // An afternoon sun, so the blocks cast shadows.
    input.sun = Some(
        (globecraft_core::math::ll_to_v3(40.75, -73.98) + glam::DVec3::new(0.3, -0.5, -0.2))
            .normalize(),
    );
    // The first projection marches every block toward the sun; the next ones
    // keep its results.
    // The first projection with a sun also makes the atmosphere's tables; the
    // first with a new sun marches every block toward it, the next ones keep its
    // results.
    let _ = project(&input, None, None);
    input.sun = input
        .sun
        .map(|sun| (sun + glam::DVec3::splat(0.01)).normalize());
    let start = std::time::Instant::now();
    let _ = project(&input, None, None);
    println!("dense city: {:?} with a new sun", start.elapsed());
    let start = std::time::Instant::now();
    let runs = 10;
    let mut triangles = 0;
    for _ in 0..runs {
        triangles = project(&input, None, None).indices.len() / 3;
    }
    println!(
        "dense city: {:?} per projection, {triangles} triangles, {} threads",
        start.elapsed() / runs,
        rayon::current_num_threads()
    );
}

#[test]
fn the_hull_keeps_the_outside_corners_only() {
    let points = [
        (0.0, 0.0),
        (2.0, 0.0),
        (1.0, 1.0),
        (2.0, 2.0),
        (0.0, 2.0),
        (1.0, 0.0),
    ];
    let mut hull = convex_hull(&points);
    hull.sort_unstable();
    assert_eq!(hull, vec![0, 1, 3, 4]);
}

#[test]
fn a_hull_of_many_points_is_the_same_with_the_inner_ones_left_out() {
    // A spiral of 400 points inside a square's corners, then the spiral alone.
    let spiral = (0..400).map(|i| {
        let (turn, reach) = (f64::from(i) * 0.7, f64::from(i) / 400.0);
        (reach * turn.cos(), 0.6 * reach * turn.sin())
    });
    let square = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let framed: Vec<(f64, f64)> = square.into_iter().chain(spiral.clone()).collect();
    let mut hull = convex_hull(&framed);
    hull.sort_unstable();
    assert_eq!(hull, vec![0, 1, 2, 3]);
    let alone: Vec<(f64, f64)> = spiral.collect();
    let hull = convex_hull(&alone);
    // Every point lies on or left of every side.
    for (index, &from) in hull.iter().enumerate() {
        let (a, b) = (alone[from], alone[hull[(index + 1) % hull.len()]]);
        assert!(
            alone
                .iter()
                .all(|p| { (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0) >= -1e-12 })
        );
    }
    // All on one line, or all in one place: no side, nothing left out wrongly.
    let line: Vec<(f64, f64)> = (0..40).map(|i| (f64::from(i), 0.0)).collect();
    assert_eq!(convex_hull(&line).len(), 2);
}

#[test]
fn a_block_casts_its_shadow_away_from_the_sun() {
    // Straight down at noon with the sun 45° high in the south: the shadow lies
    // north of the block (up the screen), as long as the block is tall (30 m).
    let mut input = view(0.0, 0.0);
    input.buildings = tiles(vec![block_at(48.0, 11.0)]);
    let up = globecraft_core::math::ll_to_v3(48.0, 11.0);
    let (la, lo) = (48f64.to_radians(), 11f64.to_radians());
    let north = DVec3::new(-la.sin() * lo.cos(), -la.sin() * lo.sin(), la.cos());
    input.sun = Some((up - north).normalize());
    let lit = project(&input, None, None);
    let dark: Vec<&BuildingVertex> = lit
        .vertices
        .iter()
        .filter(|vertex| vertex.colour[..3] == [0, 0, 0] && vertex.colour[3] > 0)
        .collect();
    assert!(dark.len() >= 3, "{lit:?}");
    let roof_top = lit
        .vertices
        .iter()
        .filter(|vertex| vertex.colour[..3] != [0, 0, 0])
        .map(|vertex| vertex.at.y)
        .fold(f32::INFINITY, f32::min);
    let shadow_top = dark
        .iter()
        .map(|vertex| vertex.at.y)
        .fold(f32::INFINITY, f32::min);
    assert!(shadow_top < roof_top, "{shadow_top} {roof_top}");
    // Drawn before the block.
    assert_eq!(lit.vertices[lit.indices[0] as usize].colour[..3], [0, 0, 0]);
    // At night, none.
    input.sun = Some(-up);
    let night = project(&input, None, None);
    assert!(
        night
            .vertices
            .iter()
            .all(|vertex| vertex.colour[..3] != [0, 0, 0])
    );
}

#[test]
fn a_new_tile_fades_in_and_a_replaced_one_out() {
    use globecraft_data::vector_tiles::TileFade;
    let mut input = view(0.0, 0.0);
    let start = input.now;
    let blocks = input.buildings.as_ref().unwrap().tiles.clone();
    let fading = |fade: TileFade| {
        Some(Arc::new(BuildingSnapshot {
            tiles: blocks.clone(),
            zoom: 14,
            fades: vec![fade],
        }))
    };
    let alpha = |input: &LiveInput| {
        let mesh = project(input, None, None);
        mesh.vertices.iter().map(|v| v.colour[3]).max().unwrap_or(0)
    };
    let full = alpha(&input);
    assert!(full > 200, "{full}");
    let shown = TileFade {
        shown: Some(start),
        retired: None,
    };
    input.buildings = fading(shown);
    assert_eq!(alpha(&input), 0, "just shown");
    assert!(input.buildings_fading());
    let mut later = input.clone();
    later.now = start + std::time::Duration::from_millis(225);
    let half = alpha(&later);
    assert!(0 < half && half < full, "{half}");
    // Its moment matters while it fades, so the blocks are projected again.
    assert!(!input.same_request(&later));
    later.now = start + std::time::Duration::from_secs(1);
    assert_eq!(alpha(&later), full);
    let retired = TileFade {
        shown: None,
        retired: Some(start),
    };
    later.buildings = fading(retired);
    assert_eq!(alpha(&later), 0, "gone");
}

#[test]
fn the_gpu_corners_are_the_mesh_in_clip_space() {
    let input = view(60.0, 0.0);
    let mesh = project(&input, None, None);
    assert_eq!(mesh.gpu.len(), mesh.vertices.len());
    assert_eq!(mesh.gpu_vertex_bytes().len(), 36 * mesh.vertices.len());
    assert_eq!(mesh.index_bytes().len(), 4 * mesh.indices.len());
    let rect = input.view.rect;
    for (corner, vertex) in mesh.gpu.iter().zip(&mesh.vertices) {
        let x = rect.min.x + (corner.clip[0] + 1.0) / 2.0 * rect.width();
        let y = rect.min.y + (1.0 - corner.clip[1]) / 2.0 * rect.height();
        assert!((x - vertex.at.x).abs() < 1e-3 && (y - vertex.at.y).abs() < 1e-3);
        assert_eq!(corner.clip[2], vertex.nearness);
        // Without imagery nothing is photographed: plain faces, and walls with
        // their place on the wall for windows (the blocks stand 0 to 30 m).
        assert!(corner.roof == NO_ROOF || corner.roof >= WALL_FACE);
        if corner.roof != NO_ROOF {
            assert!(corner.roof_at[1] <= 30.0, "{:?}", corner.roof_at);
        }
    }
    let walls: Vec<&GpuCorner> = mesh.gpu.iter().filter(|c| c.roof != NO_ROOF).collect();
    assert!(!walls.is_empty());
    // Their feet on the ground, their tops at the roof: 30 m stretched to nine whole
    // storeys of 3.2 m, which the walls carry, so no row of windows is cut.
    assert!(walls.iter().any(|c| c.roof_at[1] == 0.0));
    assert!(walls.iter().any(|c| (c.roof_at[1] - 28.8).abs() < 1e-4));
    assert!(
        walls
            .iter()
            .all(|c| (c.roof >> WALL_STOREYS_SHIFT) & MAX_WALL_STOREYS == 9)
    );
    // Along each wall, whole bays of 3 m.
    let along = walls.iter().map(|c| c.roof_at[0]).fold(0.0, f32::max);
    let bays = f64::from(along) / WINDOW_BAY_M;
    assert!((bays - bays.round()).abs() < 1e-4, "{along} m");
    assert_eq!(premultiplied([200, 100, 50, 128]), [100, 50, 25, 128]);
    assert_eq!(premultiplied([200, 100, 50, 255]), [200, 100, 50, 255]);
}

#[test]
fn straight_down_the_block_below_shows_only_its_roof() {
    let mesh = project(&view(0.0, 0.0), None, None);
    // Two roofs (two triangles each), and the south wall of the block north of the
    // view's centre (seen in perspective; 22 m long, so two pieces of two
    // triangles); the block below shows no wall.
    assert_eq!(mesh.indices.len(), 3 * (2 * 2 + 2 * 2), "{mesh:?}");
}

/// `block_at` under a gable 10 m high, its ridge east–west.
fn gabled_at(lat: f64, lon: f64) -> Building {
    let mut block = block_at(lat, lon);
    let d = 0.0002_f32;
    block.shaped = Some(Box::new(globecraft_data::buildings::ShapedRoof {
        tops_m: vec![20.0; 4],
        // The east and west walls rise to the ridge at their middles.
        bends: [1, 3]
            .map(|edge| WallBend {
                edge,
                share: 0.5,
                height_m: 30.0,
            })
            .to_vec(),
        // From the first corner (south-west): the south slope, then the north.
        points: vec![
            [0.0, 0.0, 20.0],
            [0.0, 2.0 * d, 20.0],
            [d, 2.0 * d, 30.0],
            [d, 0.0, 30.0],
            [2.0 * d, 2.0 * d, 20.0],
            [2.0 * d, 0.0, 20.0],
        ],
        triangles: vec![0, 1, 2, 0, 2, 3, 3, 2, 4, 3, 4, 5],
    }));
    block.open_roof = 4;
    block
}

/// How far up the screen the shadow of `building` reaches, looking straight down with
/// the sun 45° high in the south.
fn shadow_north(building: Building) -> f32 {
    let mut input = view(0.0, 0.0);
    input.buildings = tiles(vec![building]);
    let up = globecraft_core::math::ll_to_v3(48.0, 11.0);
    let (la, lo) = (48f64.to_radians(), 11f64.to_radians());
    let north = DVec3::new(-la.sin() * lo.cos(), -la.sin() * lo.sin(), la.cos());
    input.sun = Some((up - north).normalize());
    project(&input, None, None)
        .vertices
        .iter()
        .filter(|vertex| vertex.colour[..3] == [0, 0, 0] && vertex.colour[3] > 0)
        .map(|vertex| vertex.at.y)
        .fold(f32::INFINITY, f32::min)
}

#[test]
fn a_gable_casts_a_gables_shadow() {
    // The same height at the ridge (30 m): the flat block's shadow reaches as far
    // from its north wall, the gable's from its ridge, 22 m nearer the sun.
    let block = shadow_north(block_at(48.0, 11.0));
    let gable = shadow_north(gabled_at(48.0, 11.0));
    let eaves = shadow_north(Building {
        top_m: 20.0,
        ..block_at(48.0, 11.0)
    });
    assert!(gable > block + 1.0, "{gable} {block}");
    // Its eaves (20 m) throw the farther shadow here, as a block of 20 m does.
    assert!((gable - eaves).abs() < 0.5, "{gable} {eaves}");
}

#[test]
fn a_gabled_roof_shows_both_slopes_lit_apart_and_its_gable_ends() {
    let mut input = view(0.0, 0.0);
    input.buildings = tiles(vec![gabled_at(48.0, 11.0), block_at(48.001, 11.0)]);
    let mesh = project(&input, None, None);
    // Two slopes (two triangles each) for the flat roof's two triangles; the
    // block north still shows its roof and its south wall.
    assert_eq!(mesh.indices.len(), 3 * (2 * 2 + 2 + 2 * 2), "{mesh:?}");
    // Lit from the north-west without the sun: the northern slope is the lighter.
    let colours: std::collections::BTreeSet<[u8; 4]> =
        mesh.vertices.iter().map(|vertex| vertex.colour).collect();
    assert!(colours.len() >= 3, "{colours:?}");
    // From the east and low, the gable end shows as a wall up to the ridge: its
    // highest corner is above the eaves' corners on screen.
    let mut input = view(80.0, 270.0);
    input.buildings = tiles(vec![gabled_at(48.0, 11.0)]);
    let flat = project(
        &{
            let mut flat = view(80.0, 270.0);
            flat.buildings = tiles(vec![block_at(48.0, 11.0)]);
            flat
        },
        None,
        None,
    );
    let gabled = project(&input, None, None);
    let highest = |mesh: &BuildingMesh| {
        mesh.vertices
            .iter()
            .map(|vertex| vertex.at.y)
            .fold(f32::INFINITY, f32::min)
    };
    // A gable 10 m under the flat block's 30 m top at the eaves still reaches it.
    assert!((highest(&gabled) - highest(&flat)).abs() < 1.0);
    assert!(gabled.indices.len() > flat.indices.len());
}

/// A spire's slopes (85°) take the walls' plain colour, neither the frame's photograph
/// nor windows (Julien 2026-12-02: windows on the Bremer Dom's spires); an ordinary
/// gable's (42°) stay roofs.
#[test]
fn a_slope_steep_as_a_wall_takes_the_walls_colour_without_windows() {
    let mesh = |ridge_m: f32| {
        let mut block = gabled_at(48.0, 11.0);
        if let Some(shaped) = block.shaped.as_mut() {
            for point in &mut shaped.points {
                if point[2] > 20.0 {
                    point[2] = ridge_m;
                }
            }
            for bend in &mut shaped.bends {
                bend.height_m = ridge_m;
            }
        }
        let mut input = view(60.0, 0.0);
        input.buildings = tiles(vec![block]);
        project(&input, None, None)
    };
    // Window corners without a storey limit: only a slope's carried those.
    let slope_windows = |mesh: &BuildingMesh| {
        mesh.gpu
            .iter()
            .filter(|corner| {
                corner.roof != NO_ROOF
                    && corner.roof >= WALL_FACE
                    && (corner.roof >> WALL_STOREYS_SHIFT) & MAX_WALL_STOREYS == 0
            })
            .count()
    };
    let windowed = |mesh: &BuildingMesh| {
        mesh.gpu
            .iter()
            .filter(|corner| corner.roof != NO_ROOF && corner.roof >= WALL_FACE)
            .count()
    };
    let (gable, spire) = (mesh(40.0), mesh(300.0));
    assert_eq!(slope_windows(&spire), 0);
    // The walls under the eaves keep theirs, as under the gable.
    assert!(windowed(&spire) > 0);
    assert_eq!(windowed(&spire), windowed(&gable));
}

#[test]
fn a_photographed_roof_takes_the_frame_where_its_ground_is_shown() {
    let input = view(0.0, 0.0);
    let (basis, rect) = (&input.view.basis, input.view.rect);
    let ground: Vec<DVec3> = [(47.9998, 10.9998), (47.9998, 11.0002), (48.0002, 11.0002)]
        .iter()
        .map(|&(lat, lon)| basis.surface_position(lat, lon))
        .collect();
    let up = basis.surface_position(48.0, 11.0).normalize();
    let roof: Vec<DVec3> = ground
        .iter()
        .map(|&point| point + up * (30.0 / METRES_PER_RADIUS))
        .collect();
    let seen: Vec<Option<Corner>> = roof
        .iter()
        .map(|&point| {
            basis
                .project_precise(point, rect)
                .map(|at| (Pos2::new(at.x as f32, at.y as f32), 1.0))
        })
        .collect();
    let mut out = Faces::default();
    let tint = [200, 200, 200, 255];
    let paint = Paint {
        colour: [10, 20, 30, 255],
        photo: Some(Photo {
            at: PhotoAt::Ground(&ground),
            roof: FRAME_PHOTO,
            tint,
        }),
    };
    face(&mut out, basis, rect, 1.0, &roof, &seen, paint);
    // Each corner takes the frame's pixel where its ground is drawn, not where
    // the roof above it is.
    for (&(place, roof), &point) in out.roof.iter().zip(&ground) {
        assert_eq!(roof, FRAME_PHOTO);
        let at = basis.project_precise(point, rect).unwrap();
        let expected = [
            (at.x - f64::from(rect.min.x)) / f64::from(rect.width()),
            (at.y - f64::from(rect.min.y)) / f64::from(rect.height()),
        ];
        for axis in 0..2 {
            let share = f64::from(place[axis]) / f64::from(place[2]);
            assert!(
                (share - expected[axis]).abs() < 1e-4,
                "{place:?} {expected:?}"
            );
        }
    }
    assert_eq!(out.faces[0].tint, tint);
    // Walls and shadows keep their colour alone.
    let mut out = Faces::default();
    face(
        &mut out,
        basis,
        rect,
        1.0,
        &roof,
        &seen,
        [1, 2, 3, 255].into(),
    );
    assert!(out.roof.iter().all(|&(_, roof)| roof == NO_ROOF));
}

#[test]
fn trees_stand_among_the_blocks_and_far_ones_are_left_out() {
    use globecraft_data::trees::{Tree, TreeSnapshot, TreeTile};
    let tree = |lat: f64, needles: bool| Tree {
        lat,
        lon: 11.0005,
        height_m: 12.0,
        crown_m: 7.0,
        needles,
    };
    let planted = |trees: Vec<Tree>| {
        Some(Arc::new(TreeSnapshot {
            tiles: vec![Arc::new(TreeTile { trees })],
            zoom: 13,
            fades: Vec::new(),
        }))
    };
    let mut input = view(60.0, 0.0);
    input.buildings = None;
    input.trees = planted(vec![tree(48.0, false), tree(48.0005, true)]);
    let mesh = project(&input, None, None);
    let green = |mesh: &BuildingMesh| {
        mesh.vertices
            .iter()
            .filter(|vertex| {
                vertex.colour[1] > vertex.colour[0] && vertex.colour[1] > vertex.colour[2]
            })
            .count()
    };
    // Crowns (green) and trunks; no blocks.
    assert!(green(&mesh) > 0);
    assert!(
        mesh.vertices
            .iter()
            .any(|vertex| vertex.colour[0] > vertex.colour[1])
    );
    assert!(mesh.vertices.iter().all(|vertex| vertex.roof == NO_ROOF));
    // With the blocks, the trees are in the same mesh.
    let mut both = view(60.0, 0.0);
    both.trees = input.trees.clone();
    assert!(project(&both, None, None).vertices.len() > mesh.vertices.len());
    // A tree 5 km away is too far to draw.
    input.trees = planted(vec![tree(48.045, false)]);
    assert!(project(&input, None, None).vertices.is_empty());
}

#[test]
fn a_tilted_view_shows_near_walls_and_draws_far_blocks_first() {
    // Looking north from the south: each block shows its south wall and roof,
    // perhaps an east or west wall edge-on; never the north wall.
    let mesh = project(&view(60.0, 0.0), None, None);
    let triangles = mesh.indices.len() / 3;
    assert!((8..=16).contains(&triangles), "{triangles} triangles");
    // The farther block (north, higher on screen) is drawn first.
    let first = mesh.vertices[mesh.indices[0] as usize].at;
    let last = mesh.vertices[*mesh.indices.last().unwrap() as usize].at;
    assert!(first.y < last.y, "{first:?} {last:?}");
    // And for a depth buffer: nearer corners have the greater nearness, up to one.
    let nearness = |index: u32| mesh.vertices[index as usize].nearness;
    assert!(nearness(mesh.indices[0]) < nearness(*mesh.indices.last().unwrap()));
    let nearest = mesh.vertices.iter().map(|v| v.nearness).fold(0.0, f32::max);
    assert_eq!(nearest, 1.0);
}

#[test]
fn a_long_wall_behind_a_small_block_is_drawn_before_it() {
    // Looking north: a 600 m slab ahead, and a small red block in front of its
    // east end. Ordered as one face, the slab's wall (its middle straight ahead)
    // was nearer than the small block and was drawn over it.
    let mut input = view(60.0, 0.0);
    let mut slab = block_at(48.002, 11.0);
    slab.rings = vec![vec![
        (48.0019, 10.996),
        (48.0019, 11.004),
        (48.0021, 11.004),
        (48.0021, 10.996),
    ]];
    let mut small = block_at(48.0017, 11.0033);
    small.top_m = 6.0;
    small.wall_colour = Some([255, 0, 0]);
    small.roof_colour = Some([255, 0, 0]);
    input.buildings = tiles(vec![slab, small]);
    let mesh = project(&input, None, None);
    let red = |index: u32| {
        let [r, g, ..] = mesh.vertices[index as usize].colour;
        r > g + 20
    };
    let triangles: Vec<&[u32]> = mesh.indices.chunks_exact(3).collect();
    let first_red = triangles
        .iter()
        .position(|t| red(t[0]))
        .expect("small block drawn");
    let red_box = triangles
        .iter()
        .filter(|t| red(t[0]))
        .flat_map(|t| t.iter().map(|&index| mesh.vertices[index as usize].at))
        .fold(Rect::NOTHING, |rect, at| {
            rect.union(Rect::from_min_max(at, at))
        });
    for triangle in &triangles[first_red..] {
        let points = triangle
            .iter()
            .map(|&index| mesh.vertices[index as usize].at);
        let bounds = points.fold(Rect::NOTHING, |rect, at| {
            rect.union(Rect::from_min_max(at, at))
        });
        assert!(
            red(triangle[0]) || !bounds.intersects(red_box.shrink(1.0)),
            "slab drawn over the small block in front of it: {bounds:?} {:?} over {red_box:?}",
            mesh.vertices[triangle[0] as usize].colour
        );
    }
}

#[test]
fn blocks_are_lit_again_whenever_the_sun_steps() {
    let mut preparer = super::super::LivePreparer::default();
    let mut input = view(60.0, 0.0);
    input.sun = Some(DVec3::Z);
    let first = preparer.prepare(input.clone());
    // Another layer's step keeps the blocks.
    input.unix_secs += 5.0;
    let kept = preparer.prepare(input.clone());
    assert!(Arc::ptr_eq(&first.buildings, &kept.buildings));
    // However small the sun's step (once compared with the request before,
    // small steps added up without ever lighting the blocks again).
    input.sun = Some(DVec3::new(0.0, 0.001, 1.0).normalize());
    let lit = preparer.prepare(input);
    assert!(!Arc::ptr_eq(&first.buildings, &lit.buildings));
}

#[test]
fn a_wall_reaching_behind_the_camera_is_cut_not_dropped() {
    // At street level, looking north along a long wall that starts behind the
    // camera: its near end does not project, and the wall was left out.
    let mut input = view(80.0, 0.0);
    input.view.altitude_km = 0.03;
    input.view.basis = Cam {
        lat: 48.0,
        lon: 11.0,
        heading: 0.0,
        alt: 0.03,
        tilt: 80.0,
        look_up: 0.0,
    }
    .basis(1.5);
    // The camera stands 29.5 m south of the point it looks at; the block's
    // west wall, two metres east of the view line, runs from 10 m behind the
    // camera to 8 m ahead of it.
    let mut slab = block_at(48.0, 11.0);
    slab.rings = vec![vec![
        (47.99964, 11.00003),
        (47.99964, 11.00013),
        (47.999807, 11.00013),
        (47.999807, 11.00003),
    ]];
    input.buildings = tiles(vec![slab]);
    let cut = project(&input, None, None);
    assert!(
        !cut.indices.is_empty(),
        "the wall beside the camera is drawn"
    );
    assert!(cut.vertices.iter().all(|vertex| vertex.at.is_finite()));
    assert!(cut.vertices.iter().all(|vertex| vertex.nearness > 0.0));
}

#[test]
fn sunlit_walls_are_brighter_than_shaded_ones() {
    let up = DVec3::Z;
    let light = Light::at(Some(DVec3::new(0.0, 0.6, 0.8)), up, 0.0);
    assert!(light.on(DVec3::Y, up, 1.0)[0] > light.on(DVec3::NEG_Y, up, 1.0)[0]);
    // At night the blocks are dim whatever they face.
    let night = Light::at(Some(DVec3::new(0.0, 0.0, -1.0)), up, 0.0);
    assert!(night.on(DVec3::Y, up, 1.0).iter().all(|&c| c < 0.2));
    // A low sun: the wall facing it glows warm, the one turned away goes blue.
    let low = Light::at(Some(DVec3::new(0.0, 0.996, 0.087)), up, 0.0);
    let [r, _, b] = low.on(DVec3::Y, up, 1.0);
    assert!(r > b, "lit {r} {b}");
    let [r, _, b] = low.on(DVec3::NEG_Y, up, 1.0);
    assert!(b > r, "shaded {r} {b}");
}

#[test]
fn mapped_colours_are_toned_down_and_never_black() {
    let red = toned(WALL, [255, 0, 0]);
    assert!(red[0] > red[1] && red[1] > 0.3, "{red:?}");
    let black = toned(WALL, [0, 0, 0]);
    let luminance = 0.2126 * black[0] + 0.7152 * black[1] + 0.0722 * black[2];
    assert!(luminance >= MIN_LUMINANCE - 1e-6, "{black:?}");
}

#[test]
fn blocks_too_high_above_are_not_drawn() {
    let mut input = view(0.0, 0.0);
    input.view.altitude_km = MAX_ALTITUDE_KM + 1.0;
    assert!(project(&input, None, None).indices.is_empty());
}

/// A wall's windows light up at dusk, not in a shadow by day: walls carry the open
/// ground's light as their tint, which the depth pass takes for night
/// (`buildings_depth.wgsl` `DUSK_LIGHT`, 0.06 to 0.28; Julien, 2026-12-02).
#[test]
fn windows_light_up_at_night_not_in_shade() {
    let mut input = view(60.0, 0.0);
    let up = globecraft_core::math::ll_to_v3(48.0, 11.0);
    // How the depth pass weighs a corner's light: premultiplied bytes over alpha.
    let dusk = |rgba: [u8; 4]| {
        let alpha = f32::from(rgba[3]).max(1.0);
        (0.3 * f32::from(rgba[0]) + 0.5 * f32::from(rgba[1]) + 0.2 * f32::from(rgba[2])) / alpha
    };
    let walls = |input: &LiveInput| -> Vec<GpuCorner> {
        let mesh = project(input, None, None);
        mesh.gpu
            .iter()
            .copied()
            .filter(|c| c.roof != NO_ROOF && c.roof >= WALL_FACE)
            .collect()
    };
    // Late-afternoon sun from the south-west, 15° high: some walls face away from it.
    let (la, lo) = (48f64.to_radians(), 11f64.to_radians());
    let north = DVec3::new(-la.sin() * lo.cos(), -la.sin() * lo.sin(), la.cos());
    let east = DVec3::Z.cross(up).normalize();
    let towards = (-north - east).normalize();
    input.sun =
        Some((up * 15f64.to_radians().sin() + towards * 15f64.to_radians().cos()).normalize());
    let day = walls(&input);
    assert!(!day.is_empty());
    assert!(
        day.iter().all(|c| c.tint == day[0].tint),
        "one daylight for the block"
    );
    // How lit the lamps are (`dark` in the shader).
    let lamps = |rgba: [u8; 4]| {
        let x = ((dusk(rgba) - 0.06) / (0.28 - 0.06)).clamp(0.0, 1.0);
        1.0 - x * x * (3.0 - 2.0 * x)
    };
    assert_eq!(lamps(day[0].tint), 0.0, "{}", dusk(day[0].tint));
    // A dark wall in another block's shadow, lit by the sky alone, was dark enough
    // to light its lamps by its own light; by the open ground's it keeps them off.
    let light = Light::at(input.sun, up, 0.0);
    let shaded = colour(toned(WALL, [40, 40, 40]), light.on(-towards, up, 0.0), 255);
    assert!(lamps(shaded) > 0.5, "{}", dusk(shaded));
    assert_eq!(lamps(colour(WALL, light.on(up, up, 1.0), 255)), 0.0);
    input.sun = Some(-up);
    let night = walls(&input);
    assert!(
        night.iter().all(|c| lamps(c.tint) > 0.9),
        "{}",
        dusk(night[0].tint)
    );
}

/// Of two overlapping parts with roofs at one height, the smaller counts nearer in
/// the depth test (a cornice strip over its roof flickered, 2026-12-02), and by far
/// less than a centimetre at street distance.
#[test]
fn a_smaller_part_wins_where_roofs_meet_at_one_height() {
    let square = |side_deg: f64| {
        vec![
            (48.0, 11.0),
            (48.0, 11.0 + side_deg),
            (48.0 + side_deg, 11.0 + side_deg),
            (48.0 + side_deg, 11.0),
        ]
    };
    // About 5 m and 80 m across.
    let (strip, roof) = (
        super::footprint_bias(&square(0.00004), 48.0),
        super::footprint_bias(&square(0.0007), 48.0),
    );
    assert!(strip > roof);
    assert!(f64::from(strip) * 40.0 < 0.01);
}

/// A box 20 m square and 10 m tall from a national model at (lat, lon): its roof and
/// four walls, wound outward, no floor.
pub(super) fn model_box(lat: f64, lon: f64) -> globecraft_data::building_models::ModelBuilding {
    use globecraft_data::building_models::{ModelBuilding, ModelFace};
    let points = vec![
        [-10.0, -10.0, 0.0],
        [10.0, -10.0, 0.0],
        [10.0, 10.0, 0.0],
        [-10.0, 10.0, 0.0],
        [-10.0, -10.0, 10.0],
        [10.0, -10.0, 10.0],
        [10.0, 10.0, 10.0],
        [-10.0, 10.0, 10.0],
    ];
    // Roof, then the south, east, north and west walls.
    let triangles = vec![
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    let face = |normal: [f32; 3], first: u32| ModelFace {
        normal,
        roof: normal[2] > 0.5,
        two_sided: false,
        photographed: false,
        colour: None,
        triangles: first..first + 2,
    };
    ModelBuilding {
        lat,
        lon,
        points,
        triangles,
        places: Vec::new(),
        faces: vec![
            face([0.0, 0.0, 1.0], 0),
            face([0.0, -1.0, 0.0], 2),
            face([1.0, 0.0, 0.0], 4),
            face([0.0, 1.0, 0.0], 6),
            face([-1.0, 0.0, 0.0], 8),
        ],
        height_m: 10.0,
        radius_m: 14.2,
        ..Default::default()
    }
}

/// A model kept as a place is drawn in its own colour, as high as it was put, from any
/// height the camera has.
#[test]
fn a_placed_model_keeps_its_colour_and_its_height() {
    use globecraft_data::building_models::{ModelSnapshot, ModelTile, PLACED, Stands};
    let tile = |stands| {
        let mut building = model_box(48.0, 11.0);
        building.stands = stands;
        for face in &mut building.faces {
            face.colour = Some([1.0, 0.0, 0.0]);
        }
        Arc::new(ModelTile::new(vec![building], PLACED))
    };
    let shown = |stands, altitude_km: f64| {
        let mut input = view(60.0, 0.0);
        input.view.altitude_km = altitude_km;
        input.buildings = None;
        let snapshot = ModelSnapshot::default().with_placed(&[tile(stands)]);
        assert_eq!(snapshot.sources().count(), 0);
        input.models = Some(Arc::new(snapshot));
        project(&input, None, None)
    };
    let standing = shown(Stands::Over(0.0), 1.0);
    assert!(!standing.vertices.is_empty());
    for vertex in &standing.vertices {
        let [r, g, b, a] = vertex.colour;
        assert!(
            r > 60 && g < 20 && b < 20 && a == 255,
            "{:?}",
            vertex.colour
        );
    }
    let top = |mesh: &BuildingMesh| {
        (mesh.vertices.iter())
            .map(|vertex| vertex.at.y)
            .fold(f32::MAX, f32::min)
    };
    let raised = shown(Stands::Over(30.0), 1.0);
    assert!(top(&raised) < top(&standing) - 1.0);
    // The national models are gone at this height, one's own is not.
    assert!(!shown(Stands::AtSea(30.0), 400.0).vertices.is_empty());
}

#[test]
fn a_model_building_shows_the_faces_turned_to_the_camera_in_place_of_the_block() {
    use globecraft_data::building_models::{ModelSnapshot, ModelTile};
    let models = Some(Arc::new(ModelSnapshot::new(vec![Arc::new(
        ModelTile::new(vec![model_box(48.0, 11.0)], 0),
    )])));
    // Straight down: the roof alone (two triangles); the blocks' tiles left out.
    let mut input = view(0.0, 0.0);
    input.buildings = None;
    input.models = models.clone();
    assert_eq!(project(&input, None, None).indices.len() / 3, 2);
    // Tilted, looking north from the south: the roof and the south wall.
    let mut tilted = view(60.0, 0.0);
    tilted.buildings = None;
    tilted.models = models.clone();
    assert_eq!(project(&tilted, None, None).indices.len() / 3, 4);
    // With the blocks: the one where the model stands is left out, the other drawn.
    let mut both = view(60.0, 0.0);
    let blocks_alone = project(&both, None, None).indices.len();
    both.models = models;
    let with_model = project(&both, None, None).indices.len();
    let one_block = {
        let mut one = view(60.0, 0.0);
        one.buildings = tiles(vec![block_at(48.001, 11.0)]);
        project(&one, None, None).indices.len()
    };
    assert_eq!(
        with_model,
        one_block + 4 * 3,
        "{blocks_alone} {with_model} {one_block}"
    );
}

#[test]
fn a_photographed_wall_carries_its_places_on_the_picture() {
    use globecraft_data::building_models::{ModelSnapshot, ModelTile, facade::Facade};
    // The south wall (triangles 2 and 3) on the picture's lower left quarter.
    let mut building = model_box(48.0, 11.0);
    let quarter = [
        [[0.0, 1.0], [0.5, 1.0], [0.5, 0.5]],
        [[0.0, 1.0], [0.5, 0.5], [0.0, 0.5]],
    ];
    building.places = vec![[[0.0; 2]; 3]; building.triangles.len()];
    building.places[2..4].copy_from_slice(&quarter);
    building.faces[1].photographed = true;
    let mut tile = ModelTile::new(vec![building], 0);
    tile.facade = Some(Arc::new(Facade::of(image::RgbImage::new(64, 64))));
    let mut input = view(60.0, 0.0);
    input.buildings = None;
    input.models = Some(Arc::new(ModelSnapshot::new(vec![Arc::new(tile)])));
    let mesh = project(&input, None, None);
    assert!(mesh.facades[0].is_some());
    let photographed: Vec<[f32; 3]> = mesh
        .vertices
        .iter()
        .filter(|vertex| vertex.roof == FACADE_PHOTO)
        .map(|vertex| vertex.roof_at)
        .collect();
    let expected: Vec<[f32; 3]> = quarter
        .iter()
        .flatten()
        .map(|p| [p[0], p[1], 0.0])
        .collect();
    assert_eq!(photographed, expected);
    // The roof beside it keeps its own colour.
    assert!(mesh.vertices.iter().any(|vertex| vertex.roof == NO_ROOF));
}

#[test]
fn each_triangle_of_a_model_face_is_culled_on_its_own() {
    use globecraft_data::building_models::{ModelBuilding, ModelFace, ModelSnapshot, ModelTile};
    // Two south-facing walls drawn as one face, 50 m either side of the camera's
    // line of sight (it looks east): it sees the front of the northern one only.
    let wall = |north: f32| {
        [
            [-100.0, north, 0.0],
            [100.0, north, 0.0],
            [100.0, north, 20.0],
            [-100.0, north, 20.0],
        ]
    };
    let mut points = wall(-50.0).to_vec();
    points.extend(wall(50.0));
    let building = ModelBuilding {
        lat: 48.0,
        lon: 11.0,
        points,
        // Wound to face south (towards -north).
        triangles: vec![[0, 1, 2], [0, 2, 3], [4, 5, 6], [4, 6, 7]],
        places: Vec::new(),
        faces: vec![ModelFace {
            normal: [0.0, -1.0, 0.0],
            roof: false,
            two_sided: false,
            photographed: false,
            colour: None,
            triangles: 0..4,
        }],
        height_m: 20.0,
        radius_m: 112.0,
        ..Default::default()
    };
    let mut input = view(60.0, 90.0);
    input.buildings = None;
    input.models = Some(Arc::new(ModelSnapshot::new(vec![Arc::new(
        ModelTile::new(vec![building], 0),
    )])));
    assert_eq!(project(&input, None, None).indices.len() / 3, 2);
}

#[test]
fn lidar_points_are_squares_in_the_mesh_with_their_own_colours() {
    use globecraft_data::point_clouds::{Cloud, CloudPoint};
    let point = |lat: f64, class: u8| CloudPoint {
        lat,
        lon: 11.0,
        height_m: if class == 5 { 20.0 } else { 0.0 },
        class,
        relief: [class * 10, class * 20],
    };
    // Ground and a tree in front of the camera (it looks north from the south of
    // 48°), and one point far behind it.
    let cloud = Cloud {
        points: vec![point(48.0, 2), point(48.0005, 5), point(47.9, 2)],
        lat: 48.0,
        lon: 11.0,
        radius_m: 100.0,
    };
    let mut input = view(60.0, 0.0);
    input.buildings = None;
    input.point_cloud = Some(Arc::new(cloud));
    let mesh = project(&input, None, None);
    assert_eq!(mesh.indices.len() / 3, 4, "two squares");
    let colours: std::collections::HashSet<[u8; 4]> =
        mesh.vertices.iter().map(|v| v.colour).collect();
    assert_eq!(colours.len(), 2, "ground and tree each their own colour");
    // For the LiDAR view: each corner's height and its class.
    let study: std::collections::HashSet<[u32; 3]> = mesh
        .vertices
        .iter()
        .map(|v| {
            assert_eq!(v.roof, LIDAR_POINT);
            // Its hillshade, of the surface and the bare earth, in its tint.
            let class = v.roof_at[1] as u8;
            assert_eq!(v.tint, [class * 10, class * 20, 0, 255]);
            v.roof_at.map(|x| x.to_bits())
        })
        .collect();
    let expected = [[0.0, 2.0, 0.0], [20.0, 5.0, 0.0]].map(|c: [f32; 3]| c.map(f32::to_bits));
    assert_eq!(study, expected.into_iter().collect());
}

/// The blocks' box on screen: left, top, right, bottom.
fn screen_box(mesh: &BuildingMesh) -> [f32; 4] {
    mesh.indices
        .iter()
        .map(|&i| mesh.vertices[i as usize].at)
        .fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, at| {
            [
                b[0].min(at.x),
                b[1].min(at.y),
                b[2].max(at.x),
                b[3].max(at.y),
            ]
        })
}

#[test]
fn a_mesh_kept_with_its_places_is_seen_again_from_a_moved_camera() {
    let still = view(50.0, 30.0);
    let kept = project_keeping(&still, None, None, true);
    assert!(!kept.indices.is_empty());
    // From where it was made: as it was.
    let again = kept.reprojected(&still.view.basis, still.view.rect);
    assert_eq!(again.indices, kept.indices);
    for (a, b) in again.vertices.iter().zip(&kept.vertices) {
        assert!((a.at - b.at).length() < 0.01, "{:?} {:?}", a.at, b.at);
        assert!((a.nearness - b.nearness).abs() < 1e-4);
    }
    // From a camera moved 30 m north and turned a little: where projecting the
    // blocks from there puts them.
    let mut moved = view(50.0, 34.0);
    let camera = Cam {
        lat: 48.000_27,
        lon: 11.0,
        heading: 34.0,
        alt: 0.6,
        tilt: 50.0,
        look_up: 0.0,
    };
    moved.view.basis = camera.basis_for_model(1.0, Default::default());
    let fresh = project(&moved, None, None);
    let seen = kept.reprojected(&moved.view.basis, moved.view.rect);
    let (a, b) = (screen_box(&seen), screen_box(&fresh));
    for side in 0..4 {
        assert!((a[side] - b[side]).abs() < 0.5, "{a:?} {b:?}");
    }
    // A mesh made without its places has nothing to show from elsewhere.
    let plain = project(&still, None, None);
    assert!(
        plain
            .reprojected(&moved.view.basis, moved.view.rect)
            .indices
            .is_empty()
    );
}
