//! Detailed buildings from national 3D models (`globecraft_data::building_models`):
//! each stood on the ground under its middle, its flat parts lit as the blocks' walls
//! and roofs are, roofs photographed from the frame on an imagery basemap and walls
//! with windows, or both with the model's own photographs, into the same mesh as the
//! blocks.
use super::underfoot::Underfoot;
use super::*;
use globecraft_data::building_models::{ModelBuilding, ModelSnapshot, PLACED, Stands};

/// Buildings projected per parallel job.
const MODEL_BUILDINGS_PER_JOB: usize = 256;
/// A metre's step in degrees, for a building's east and north on the globe.
const AXIS_STEP_DEG: f64 = 1e-5;
/// The nearest a corner may be in front of the camera to be drawn as it is; a
/// triangle with one nearer is cut by `face` (Earth radii: two metres).
const NEAR_RADII: f64 = 2.0 / METRES_PER_RADIUS;
/// How much of the difference between a face in the sun and one turned from it a
/// photographed one shows: its picture has the light of its day already.
const FACADE_SHADE_SHARE: f32 = 0.5;
/// A model kept as a place stands on the ground, and shades it, up to this height over it
/// (metres).
const ON_THE_GROUND_M: f32 = 2.0;
/// The models' faces, in runs as the blocks' are.
#[allow(clippy::too_many_arguments)]
pub(in crate::live_layers) fn runs(
    input: &LiveInput,
    snapshot: &ModelSnapshot,
    ground: Option<&dyn Ground>,
    imagery: Option<(&TileCache, super::super::BuildingImagery)>,
    visibility: Option<&TerrainVisibility<'_>>,
    reach: Rect,
    opacity: f32,
    keep_world: bool,
) -> Vec<Faces> {
    let alpha = (opacity * 255.0) as u8;
    let runs: Vec<Faces> = snapshot
        .tiles
        .par_iter()
        .enumerate()
        .flat_map(|(index, tile)| {
            let facade = (tile.facade.is_some() && index < MAX_FACADES)
                .then_some(FACADE_PHOTO | index as u32);
            // The national models go as one rises; a model of one's own stays, however
            // large it is.
            let (alpha, per_job) = if tile.source == PLACED {
                (u8::MAX, 1)
            } else {
                (alpha, MODEL_BUILDINGS_PER_JOB)
            };
            tile.buildings
                .par_chunks(per_job)
                .filter(move |_| alpha > 0)
                .map(move |run| (facade, alpha, index >= snapshot.stand_ins, run))
        })
        .map(|(facade, alpha, stands_in, run)| {
            let (mut faces, mut scratch) = (Faces::keeping(keep_world), ModelScratch::default());
            for building in run {
                if stands_in && snapshot.replaces_model(building) {
                    continue;
                }
                model(
                    building,
                    facade,
                    input,
                    ground,
                    imagery,
                    visibility,
                    reach,
                    alpha,
                    &mut scratch,
                    &mut faces,
                );
            }
            faces
        })
        .collect();
    runs
}

/// A building's corners as placed and seen, kept from building to building.
#[derive(Default)]
struct ModelScratch {
    world: Vec<DVec3>,
    seen: Vec<Option<Corner>>,
    depth: Vec<f64>,
    /// Each building corner's point in the face being laid out, stamped with that
    /// face: one table for the building rather than one cleared per face (a
    /// swisstopo building has hundreds of corners and of faces).
    taken: Vec<(u32, u32)>,
    stamp: u32,
    corners: Vec<Corner>,
    places: Vec<([f32; 3], u32)>,
    /// The face's corners in the world, and the ground under each (`WorldCorner`).
    corners_world: Vec<(DVec3, DVec3)>,
    triangles: Vec<u32>,
    shadow: ShadowScratch,
}

#[allow(clippy::too_many_arguments)]
fn model(
    building: &ModelBuilding,
    facade: Option<u32>,
    input: &LiveInput,
    ground: Option<&dyn Ground>,
    imagery: Option<(&TileCache, super::super::BuildingImagery)>,
    visibility: Option<&TerrainVisibility<'_>>,
    reach: Rect,
    alpha: u8,
    scratch: &mut ModelScratch,
    out: &mut Faces,
) {
    let basis = &input.view.basis;
    let rect = input.view.rect;
    let (lat, lon) = (building.lat, building.lon);
    let aloft = match building.stands {
        Stands::OnGround => false,
        Stands::Over(metres) => metres > ON_THE_GROUND_M,
        Stands::AtSea(_) => true,
    };
    if !aloft && visibility.is_some_and(|visibility| !visibility.visible(lat, lon)) {
        return;
    }
    let surface = basis.surface_position(lat, lon);
    let up = surface.normalize();
    let underfoot = Underfoot::of(building, ground);
    let floor = match (building.stands, ground) {
        (Stands::Over(metres), ground) => {
            let there = ground.map_or(0.0, |ground| ground.height(lat, lon));
            there + f64::from(metres) / METRES_PER_RADIUS
        }
        // As much higher as the ground is drawn.
        (Stands::AtSea(metres), _) => {
            let drawn = input.view.ground.map_or(1.0, |ground| ground.exaggeration);
            f64::from(metres * drawn) / METRES_PER_RADIUS
        }
        // On the level globe its lowest point is on the ground.
        (Stands::OnGround, None) => 0.0,
        (Stands::OnGround, Some(_)) => Some(underfoot.floor(building))
            .filter(|floor| floor.is_finite())
            .unwrap_or_else(|| underfoot.at(0.0, 0.0)),
    };
    let origin = surface + up * floor;
    let height = f64::from(building.height_m) / METRES_PER_RADIUS;
    let middle = origin + up * (0.5 * height);
    let radius =
        f64::from(building.radius_m).hypot(0.5 * f64::from(building.height_m)) / METRES_PER_RADIUS;
    // Wholly behind the camera, off the screen or too small: left out by its middle.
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
        if !seen || size < 0.5 * MIN_SIZE_POINTS {
            return;
        }
    }
    // East and north on the globe as it is drawn (whatever its model and axes).
    let step = |dlat: f64, dlon: f64| {
        let (a, b) = (
            basis.surface_position(lat - dlat, lon - dlon),
            basis.surface_position(lat + dlat, lon + dlon),
        );
        (b - a).normalize_or_zero()
    };
    let (east, north) = (step(0.0, AXIS_STEP_DEG), step(AXIS_STEP_DEG, 0.0));
    let scale = 1.0 / METRES_PER_RADIUS;
    scratch.world.clear();
    scratch.seen.clear();
    scratch.depth.clear();
    scratch.taken.clear();
    scratch.taken.resize(building.points.len(), (u32::MAX, 0));
    for &[e, n, u] in &building.points {
        let point =
            origin + (east * f64::from(e) + north * f64::from(n) + up * f64::from(u)) * scale;
        let depth = basis.view_depth(point);
        scratch.world.push(point);
        scratch.depth.push(depth);
        scratch.seen.push(
            (depth >= NEAR_RADII)
                .then(|| {
                    basis.project_precise(point, rect).map(|at| -> Corner {
                        (Pos2::new(at.x as f32, at.y as f32), (1.0 / depth) as f32)
                    })
                })
                .flatten(),
        );
    }
    let camera = basis.c;
    let light = Light::at(input.sun, up, floor + height);
    out.bias = model_bias(building);
    // Its shadow on the ground, under everything else of it, as the blocks'.
    if let Some(sun) = input.sun.filter(|_| !aloft) {
        scratch.shadow.corners.clear();
        scratch
            .shadow
            .corners
            .extend(building.points.iter().map(|&[e, n, u]| {
                (
                    origin + (east * f64::from(e) + north * f64::from(n)) * scale,
                    f64::from(u) * scale,
                )
            }));
        let behind = ((middle - camera).length() + radius).powi(2);
        shadow(
            out,
            basis,
            rect,
            behind,
            Shade { up, sun, alpha },
            &mut scratch.shadow,
        );
    }
    // The imagery's colour under it, for its roof where the frame has no photograph
    // of it, and a little of it on its walls (as the blocks).
    let photo = imagery.and_then(|(cache, imagery)| {
        let span_deg = 2.0 * f64::from(building.radius_m) / globecraft_core::METERS_PER_DEGREE
            * ROOF_SAMPLE_SHARE;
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
    let wall = match photo {
        Some(photo) => std::array::from_fn(|channel| {
            WALL[channel] + (photo[channel] - WALL[channel]) * IMAGERY_WALL_SHARE
        }),
        None => WALL,
    };
    let roof = photo.unwrap_or(ROOF);
    let roof_light = match photo {
        Some(_) => light.on_imagery(1.0),
        None => light.on(up, up, 1.0),
    };
    let flat = light.on(up, up, 1.0);
    let daylight = colour(WALL, light.on(up, up, 1.0), alpha);
    let windowed = building.height_m >= MIN_WINDOWED_TOP_M;
    let seed = {
        let mixed = ((lat * 1e6) as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ ((lon * 1e6) as i64 as u64);
        WALL_FACE | ((mixed >> 33) as u32 & WALL_SEEDS)
    };
    // The ground under a corner as the frame shows it, for a roof's photograph: the
    // relief under that corner, not the building's floor (they differ on a slope).
    let under = |i: usize| {
        let [e, n, _] = building.points[i].map(f64::from);
        origin + (east * e + north * n) * scale + up * (underfoot.at(e, n) - floor)
    };
    for face in &building.faces {
        let [nx, ny, nz] = face.normal.map(f64::from);
        let mut normal = (east * nx + north * ny + up * nz).normalize_or(up);
        let triangles =
            &building.triangles[face.triangles.start as usize..face.triangles.end as usize];
        // Which way it is seen, by its first triangle; each triangle is culled
        // on its own below (the face's parts can lie on both sides of the camera).
        let Some(&[first, ..]) = triangles.first() else {
            continue;
        };
        let outward = normal;
        let facing = |corner: u32| outward.dot(camera - scratch.world[corner as usize]) > 0.0;
        if face.two_sided && !facing(first) {
            // Seen from its other side: lit as that side.
            normal = -normal;
        }
        let steep = normal.dot(up) < WALL_LIKE_SLOPE_COS;
        // Its own photographs, taken by day: dimmed at dusk as the imagery is, and a
        // side turned from the sun darker than one facing it.
        let facade = facade.filter(|_| face.photographed);
        let (colour_of, paint_kind) = if let Some(facade) = facade {
            let (by_day, on_face) = (light.on_imagery(1.0), light.on(normal, up, 1.0));
            let lighting: [f32; 3] = std::array::from_fn(|channel| {
                let turned = on_face[channel] / flat[channel].max(MIN_LIGHT);
                by_day[channel] * (1.0 + (turned.min(1.0) - 1.0) * FACADE_SHADE_SHARE)
            });
            let plain = (face.colour).unwrap_or(if face.roof { roof } else { wall });
            (
                colour(plain, lighting, alpha),
                Some((facade, colour([1.0; 3], lighting, alpha))),
            )
        } else if let Some(own) = face.colour {
            (colour(own, light.on(normal, up, 1.0), alpha), None)
        } else if face.roof && !steep {
            let on_slope = light.on(normal, up, 1.0);
            let lighting: [f32; 3] = match photo {
                Some(_) => std::array::from_fn(|channel| {
                    roof_light[channel] * on_slope[channel] / flat[channel].max(MIN_LIGHT)
                }),
                None => on_slope,
            };
            let tint: [f32; 3] =
                std::array::from_fn(|channel| on_slope[channel] / flat[channel].max(MIN_LIGHT));
            (
                colour(roof, lighting, alpha),
                photo.map(|_| (FRAME_PHOTO, colour([1.0; 3], tint, alpha))),
            )
        } else {
            let lit = colour(wall, light.on(normal, up, 1.0), alpha);
            let windows = (windowed && !face.roof).then_some((seed, daylight));
            (lit, windows)
        };
        // The wall's way along, for its windows: level and across its normal.
        let along = {
            let level = DVec3::new(nx, ny, 0.0);
            DVec3::new(-level.y, level.x, 0.0).normalize_or(DVec3::X)
        };
        // Its triangles wholly in front go into one face; the others are cut.
        scratch.stamp = scratch.stamp.wrapping_add(1);
        let stamp = scratch.stamp;
        scratch.corners.clear();
        scratch.places.clear();
        scratch.corners_world.clear();
        scratch.triangles.clear();
        let mut middle = DVec3::ZERO;
        for (number, &[a, b, c]) in triangles.iter().enumerate() {
            if !face.two_sided && !(facing(a) || facing(b) || facing(c)) {
                continue;
            }
            let corners = [a, b, c].map(|i| i as usize);
            let on_photo = facade.and_then(|facade| {
                let places = building
                    .places
                    .get(face.triangles.start as usize + number)?;
                Some((facade, places))
            });
            let whole = corners.iter().all(|&i| scratch.seen[i].is_some());
            if let (Some((facade, places)), true) = (on_photo, whole) {
                // Corners shared by triangles lie apart on the photograph.
                for (&i, &[x, y]) in corners.iter().zip(places) {
                    scratch.triangles.push(scratch.corners.len() as u32);
                    scratch.corners.push(scratch.seen[i].expect("seen"));
                    scratch.places.push(([x, y, 0.0], facade));
                    if out.keep_world {
                        let world = scratch.world[i];
                        scratch.corners_world.push((world, world));
                    }
                    middle += scratch.world[i];
                }
            } else if whole {
                for &i in &corners {
                    if scratch.taken[i].0 != stamp {
                        scratch.taken[i] = (stamp, scratch.corners.len() as u32);
                        scratch.corners.push(scratch.seen[i].expect("seen"));
                        scratch.places.push(place(
                            paint_kind,
                            &building.points[i],
                            along,
                            basis,
                            under(i),
                        ));
                        if out.keep_world {
                            scratch.corners_world.push((scratch.world[i], under(i)));
                        }
                        middle += scratch.world[i];
                    }
                    scratch.triangles.push(scratch.taken[i].1);
                }
            } else if corners.iter().any(|&i| scratch.depth[i] > 0.0) {
                // Reaching behind the camera: cut where it passes it.
                let world = corners.map(|i| scratch.world[i]);
                let seen = corners.map(|i| scratch.seen[i]);
                let ground = corners.map(under);
                let on_wall = match on_photo {
                    Some((_, places)) => places.map(|place| place.map(f64::from)),
                    None => corners.map(|i| {
                        let [e, n, u] = building.points[i].map(f64::from);
                        [DVec3::new(e, n, 0.0).dot(along), u]
                    }),
                };
                let photo = paint_kind.map(|(kind, tint)| Photo {
                    at: if kind == FRAME_PHOTO {
                        PhotoAt::Ground(&ground)
                    } else {
                        PhotoAt::Wall(&on_wall)
                    },
                    roof: kind,
                    tint,
                });
                let middle = (world[0] + world[1] + world[2]) / 3.0;
                face_fn(
                    out,
                    basis,
                    rect,
                    (middle - camera).length_squared(),
                    &world,
                    &seen,
                    Paint {
                        colour: colour_of,
                        photo,
                    },
                );
            }
        }
        if scratch.triangles.is_empty() {
            continue;
        }
        let middle = middle / scratch.corners.len() as f64;
        let tint = paint_kind.map_or(colour_of, |(_, tint)| tint);
        let first_point = out.points.len() as u32;
        let first_triangle = out.triangles.len() as u32;
        let nearer = 1.0 + out.bias;
        out.points.extend(
            scratch
                .corners
                .iter()
                .map(|&(at, nearness)| (at, nearness * nearer)),
        );
        out.roof.extend(scratch.places.iter().copied());
        if out.keep_world {
            out.world.extend(
                scratch
                    .corners_world
                    .iter()
                    .map(|&(at, ground)| WorldCorner { at, ground, nearer }),
            );
        }
        out.triangles.extend(scratch.triangles.iter().copied());
        out.faces.push(Face {
            depth: (middle - camera).length_squared(),
            points: first_point..out.points.len() as u32,
            triangles: first_triangle..out.triangles.len() as u32,
            colour: colour_of,
            tint,
        });
    }
}

use super::face as face_fn;

/// A corner's `BuildingVertex::roof_at` and `roof`: where the frame shows the ground
/// under a photographed roof's corner, a wall's corner's place on it (metres along
/// and up), or nothing.
fn place(
    kind: Option<(u32, [u8; 4])>,
    point: &[f32; 3],
    along: DVec3,
    basis: &globecraft_core::camera::Basis,
    ground: DVec3,
) -> ([f32; 3], u32) {
    match kind {
        Some((FRAME_PHOTO, _)) => (
            basis.view_share_homogeneous(ground).as_vec3().to_array(),
            FRAME_PHOTO,
        ),
        Some((seed, _)) => {
            let [e, n, u] = point.map(f64::from);
            (
                [DVec3::new(e, n, 0.0).dot(along) as f32, u as f32, 0.0],
                seed,
            )
        }
        None => ([0.0; 3], NO_ROOF),
    }
}

/// A model building's share nearer in the depth test, as a block's
/// (`footprint_bias`), by its footprint's diagonal.
fn model_bias(building: &ModelBuilding) -> f32 {
    let diagonal_m = 2.0 * f64::from(building.radius_m);
    let halvings = (BIAS_LARGEST_M / diagonal_m.max(1e-3))
        .log2()
        .clamp(0.0, BIAS_CLASSES);
    (halvings.floor() * DEPTH_BIAS_STEP) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_core::camera::Cam;

    /// Streams Zurich's swisstopo buildings and projects them as the app would.
    #[test]
    #[ignore = "live: streams swisstopo's 3D Tiles"]
    fn live_zurich_projects() {
        let runtime = globecraft_data::runtime::ServiceRuntime::new().unwrap();
        let mut models = globecraft_data::building_models::BuildingModels::default();
        let camera = Cam {
            lat: 47.3712,
            lon: 8.5434,
            heading: 330.0,
            alt: 0.5,
            tilt: 62.0,
            look_up: 0.0,
        };
        let started = std::time::Instant::now();
        while started.elapsed() < std::time::Duration::from_secs(40) {
            models.update(
                &runtime,
                true,
                [true; globecraft_data::building_models::SOURCES.len()],
                camera.into(),
                || {},
            );
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let snapshot = models.snapshot().unwrap();
        let mut input =
            crate::live_layers::tests::input(globecraft_core::earth_model::EarthModel::default());
        input.view.basis =
            camera.basis_for_model(1.6, globecraft_core::earth_model::EarthModel::default());
        input.view.rect = Rect::from_min_size(Pos2::ZERO, emath::vec2(1600.0, 1000.0));
        input.view.altitude_km = camera.alt;
        input.models = Some(snapshot.clone());
        // Without a sun, then with their shadows: one run first, for a new mesh's buffers.
        let up = globecraft_core::math::ll_to_v3(camera.lat, camera.lon);
        let sun = Some((up + DVec3::new(0.6, -0.4, -0.3)).normalize());
        for sun in [None, sun] {
            input.sun = sun;
            let _ = super::super::project(&input, None, None);
            let started = std::time::Instant::now();
            for _ in 0..10 {
                let _ = super::super::project(&input, None, None);
            }
            println!(
                "sun {}: {:?} a projection",
                sun.is_some(),
                started.elapsed() / 10
            );
        }
        let started = std::time::Instant::now();
        let mesh = super::super::project(&input, None, None);
        let points: usize = snapshot
            .tiles
            .iter()
            .flat_map(|t| &t.buildings)
            .map(|b| b.points.len())
            .sum();
        println!(
            "{} tiles, {points} points: {} vertices, {} triangles in {:?}",
            snapshot.tiles.len(),
            mesh.vertices.len(),
            mesh.indices.len() / 3,
            started.elapsed()
        );
    }
}
