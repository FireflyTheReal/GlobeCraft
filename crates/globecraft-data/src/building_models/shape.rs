//! A content's triangles as buildings: each in metres round the middle of its
//! footprint, from its lowest point, with its faces (flat parts) grouped by the way
//! they face. Standing a building on the app's own ground at its middle makes the
//! sources' height systems (ellipsoid, geoid, or none for basemap.de) not matter.
use super::gltf::Triangles;
use super::{ModelBuilding, ModelFace};
use glam::{DVec3, Vec3};
use globecraft_core::ecef;
use std::collections::HashMap;

/// A face turned up more than this (its normal's upward share) is a roof.
const ROOF_UP_SHARE: f32 = 0.3;
/// A face turned down more than this is a floor: never seen from above, left out.
const FLOOR_DOWN_SHARE: f32 = -0.7;
/// A level face within this of the building's lowest point is its ground plate,
/// left out whichever way it is wound (metres).
const GROUND_PLATE_M: f32 = 0.3;
/// Triangles smaller than this are left out (square metres).
const MIN_AREA_M2: f32 = 1e-4;
/// Faces whose normals round to the same steps of this are drawn as one.
const NORMAL_STEPS: f32 = 16.0;

/// The buildings of a content's triangles.
pub fn buildings(triangles: &Triangles) -> Vec<ModelBuilding> {
    let groups = group(triangles);
    groups
        .into_iter()
        .filter_map(|members| building(triangles, &members))
        .collect()
}

/// The triangles of each building: by feature, or where features are unknown by
/// shared corners.
fn group(triangles: &Triangles) -> Vec<Vec<u32>> {
    let mut by_feature: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut loose = Vec::new();
    for (index, triangle) in triangles.triangles.iter().enumerate() {
        match triangles.building[triangle[0] as usize] {
            u32::MAX => loose.push(index as u32),
            feature => by_feature.entry(feature).or_default().push(index as u32),
        }
    }
    let mut groups: Vec<Vec<u32>> = by_feature.into_values().collect();
    if !loose.is_empty() {
        // Triangles sharing a corner, joined (union-find over corners).
        let mut parent: HashMap<u32, u32> = HashMap::new();
        fn find(parent: &mut HashMap<u32, u32>, mut x: u32) -> u32 {
            while let Some(&p) = parent.get(&x).filter(|&&p| p != x) {
                let grand = parent.get(&p).copied().unwrap_or(p);
                parent.insert(x, grand);
                x = p;
            }
            x
        }
        for &index in &loose {
            let [a, b, c] = triangles.triangles[index as usize];
            for corner in [a, b, c] {
                parent.entry(corner).or_insert(corner);
            }
            let root = find(&mut parent, a);
            for corner in [b, c] {
                let other = find(&mut parent, corner);
                parent.insert(other, root);
            }
        }
        let mut by_root: HashMap<u32, Vec<u32>> = HashMap::new();
        for &index in &loose {
            let root = find(&mut parent, triangles.triangles[index as usize][0]);
            by_root.entry(root).or_default().push(index);
        }
        groups.extend(by_root.into_values());
    }
    groups
}

/// Corners closer than this are one (metres).
const MERGE_STEP_M: f32 = 0.001;

/// `points` with those at the same place merged, and each old point's new index.
fn merged(points: Vec<[f32; 3]>) -> (Vec<[f32; 3]>, Vec<u32>) {
    let mut at: HashMap<[i32; 3], u32> = HashMap::with_capacity(points.len());
    let mut kept = Vec::with_capacity(points.len());
    let remap = points
        .iter()
        .map(|point| {
            let key = point.map(|v| (v / MERGE_STEP_M).round() as i32);
            *at.entry(key).or_insert_with(|| {
                kept.push(*point);
                kept.len() as u32 - 1
            })
        })
        .collect();
    (kept, remap)
}

fn building(triangles: &Triangles, members: &[u32]) -> Option<ModelBuilding> {
    // Its corners, renumbered, with their places on the ground.
    let mut local: HashMap<u32, u32> = HashMap::new();
    let mut corners = Vec::new();
    for &index in members {
        for corner in triangles.triangles[index as usize] {
            local.entry(corner).or_insert_with(|| {
                corners.push(corner);
                corners.len() as u32 - 1
            });
        }
    }
    let geodetic: Vec<(f64, f64, f64)> = corners
        .iter()
        .map(|&corner| ecef::to_geodetic(triangles.points[corner as usize]))
        .collect();
    let (mut south, mut north, mut west, mut east, mut low) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
    );
    for &(lat, lon, h) in &geodetic {
        (south, north) = (south.min(lat), north.max(lat));
        (west, east) = (west.min(lon), east.max(lon));
        low = low.min(h);
    }
    if !low.is_finite() {
        return None;
    }
    let (lat, lon) = ((south + north) / 2.0, (west + east) / 2.0);
    let origin = ecef::from_geodetic(lat, lon, low);
    let (sin_lat, cos_lat) = lat.to_radians().sin_cos();
    let (sin_lon, cos_lon) = lon.to_radians().sin_cos();
    let east_axis = DVec3::new(-sin_lon, cos_lon, 0.0);
    let north_axis = DVec3::new(-sin_lat * cos_lon, -sin_lat * sin_lon, cos_lat);
    let points: Vec<[f32; 3]> = corners
        .iter()
        .zip(&geodetic)
        .map(|(&corner, &(_, _, h))| {
            let offset = triangles.points[corner as usize] - origin;
            [
                offset.dot(east_axis) as f32,
                offset.dot(north_axis) as f32,
                (h - low) as f32,
            ]
        })
        .collect();
    // Corners at the same place are one (Draco's meshes repeat each triangle's own):
    // three times fewer for the renderer to place and project.
    let (points, remap) = merged(points);
    // Each triangle's face: how it is turned, and whether a roof.
    let mut faces: HashMap<(i32, i32, i32, bool), Vec<[u32; 3]>> = HashMap::new();
    for &index in members {
        let [a, b, c] =
            triangles.triangles[index as usize].map(|corner| remap[local[&corner] as usize]);
        if a == b || b == c || a == c {
            continue;
        }
        let [pa, pb, pc] = [a, b, c].map(|i| Vec3::from(points[i as usize]));
        let cross = (pb - pa).cross(pc - pa);
        let area = cross.length() * 0.5;
        if area < MIN_AREA_M2 {
            continue;
        }
        let two_sided = triangles.two_sided[index as usize];
        let mut normal = cross / (2.0 * area);
        let level_low =
            normal.z.abs() > 1.0 - ROOF_UP_SHARE && pa.z.max(pb.z).max(pc.z) < GROUND_PLATE_M;
        if level_low || (!two_sided && normal.z < FLOOR_DOWN_SHARE) {
            continue;
        }
        // Wound either way: the roof faces up; a wall is lit from the side it is seen.
        if two_sided && normal.z < 0.0 {
            normal = -normal;
        }
        let step = |v: f32| (v * NORMAL_STEPS).round() as i32;
        faces
            .entry((step(normal.x), step(normal.y), step(normal.z), two_sided))
            .or_default()
            .push([a, b, c]);
    }
    if faces.is_empty() {
        return None;
    }
    let mut out_triangles = Vec::new();
    let mut out_faces = Vec::new();
    for ((x, y, z, two_sided), list) in faces {
        let first = out_triangles.len() as u32;
        // The face's normal: the mean of its triangles' (they round alike).
        let mut sum = Vec3::ZERO;
        for &[a, b, c] in &list {
            let [pa, pb, pc] = [a, b, c].map(|i| Vec3::from(points[i as usize]));
            sum += (pb - pa).cross(pc - pa);
        }
        let mut normal =
            sum.normalize_or(Vec3::new(x as f32, y as f32, z as f32).normalize_or(Vec3::Z));
        if two_sided && normal.z < 0.0 {
            normal = -normal;
        }
        out_triangles.extend(list);
        out_faces.push(ModelFace {
            normal: normal.to_array(),
            roof: normal.z.abs() > ROOF_UP_SHARE,
            two_sided,
            triangles: first..out_triangles.len() as u32,
        });
    }
    let height_m = points.iter().map(|p| p[2]).fold(0.0, f32::max);
    let radius_m = points.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f32::max);
    Some(ModelBuilding {
        lat,
        lon,
        points,
        triangles: out_triangles,
        faces: out_faces,
        height_m,
        radius_m,
    })
}
