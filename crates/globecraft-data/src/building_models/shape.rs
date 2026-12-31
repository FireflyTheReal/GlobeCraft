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

/// The triangles of each building: by feature, each feature's split into the parts
/// that stand apart. A feature is not always one building: swisstopo batches many
/// buildings into each of its ids (in Davos one id held 35 separate pieces, some
/// 500 m apart, stood on the ground as one: 10 Dec), and where features are unknown
/// a content's triangles are all one.
fn group(triangles: &Triangles) -> Vec<Vec<u32>> {
    let mut by_feature: HashMap<u32, Vec<u32>> = HashMap::new();
    for (index, triangle) in triangles.triangles.iter().enumerate() {
        by_feature
            .entry(triangles.building[triangle[0] as usize])
            .or_default()
            .push(index as u32);
    }
    let Some(&first) = triangles.points.first() else {
        return Vec::new();
    };
    let ground = Level::at(first);
    by_feature
        .into_values()
        .flat_map(|members| parts(triangles, &members, &ground))
        .map(|members| unhung(triangles, members, &ground))
        .collect()
}

/// A building at least this tall may hang on a spike (metres; see `unhung`).
const SPIKE_MIN_HEIGHT_M: f64 = 30.0;
/// Its points in this lowest share of its height are what it stands on.
const SPIKE_LOW_SHARE: f64 = 0.25;
/// Those standing on a box of at most this share of the building's box on the
/// ground (a water tower's shaft under its tank: about 4 %),
const SPIKE_FOOT_SHARE: f64 = 0.025;
/// with triangles reaching out from them farther than this many times their box's
/// width, are a spike: a column or a tower's shaft rises straight above its foot,
/// and its triangles stay within it.
const SPIKE_REACH: f64 = 1.1;
/// A spike is cut at most this many times, and never from more than this share of
/// the building's triangles.
const SPIKE_ROUNDS: usize = 3;
const SPIKE_MAX_CUT_SHARE: f64 = 0.5;

/// `members` without a spike: triangles from a few corners far down to a building
/// far above them. basemap.de has a building by Erfurt's main station 137 m tall
/// whose 107 of 128 corners lie 130 to 137 m up over 155 by 34 m, and 10 on a spot
/// 4.5 by 17 m on the ground, joined to it by triangles leaning out: drawn, a tower
/// upside down (Julien's screenshot, 11 Dec). Without them it stands on the ground.
fn unhung(triangles: &Triangles, members: Vec<u32>, ground: &Level) -> Vec<u32> {
    let up = ground.east.cross(ground.north);
    let place = |corner: u32| {
        let point = triangles.points[corner as usize];
        DVec3::new(
            point.dot(ground.east),
            point.dot(ground.north),
            point.dot(up),
        )
    };
    let span = |points: &mut dyn Iterator<Item = DVec3>| {
        points.fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, p| {
            [b[0].min(p.x), b[1].max(p.x), b[2].min(p.y), b[3].max(p.y)]
        })
    };
    let mut kept = members.clone();
    for _ in 0..SPIKE_ROUNDS {
        let corners = || {
            kept.iter()
                .flat_map(|&index| triangles.triangles[index as usize])
                .map(place)
        };
        let (low, high) = corners().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
            (lo.min(p.z), hi.max(p.z))
        });
        if high - low < SPIKE_MIN_HEIGHT_M {
            break;
        }
        let foot_top = low + (high - low) * SPIKE_LOW_SHARE;
        let all = span(&mut corners());
        let foot = span(&mut corners().filter(|p| p.z < foot_top));
        let area = |b: [f64; 4]| (b[1] - b[0]).max(1.0) * (b[3] - b[2]).max(1.0);
        if area(foot) > area(all) * SPIKE_FOOT_SHARE {
            break;
        }
        let foot_width = (foot[1] - foot[0]).hypot(foot[3] - foot[2]).max(1.0);
        // How far the triangles standing on the foot reach out from it.
        let reach = kept
            .iter()
            .map(|&index| triangles.triangles[index as usize].map(place))
            .filter(|corners| corners.iter().any(|p| p.z < foot_top))
            .flat_map(|corners| {
                corners
                    .into_iter()
                    .filter(|p| p.z < foot_top)
                    .flat_map(move |a| {
                        corners
                            .into_iter()
                            .map(move |b| (b - a).truncate().length())
                    })
            })
            .fold(0.0, f64::max);
        if reach < foot_width * SPIKE_REACH {
            break;
        }
        kept.retain(|&index| {
            triangles.triangles[index as usize]
                .iter()
                .all(|&corner| place(corner).z >= foot_top)
        });
    }
    if kept.len() == members.len()
        || ((members.len() - kept.len()) as f64) > members.len() as f64 * SPIKE_MAX_CUT_SHARE
    {
        return members;
    }
    kept
}

/// Corners this near are one when parts are joined (metres): Draco and the nodes'
/// own transforms leave a shared corner's copies a few millimetres apart.
const JOIN_STEP_M: f64 = 0.01;
/// Parts whose boxes on the ground come this near are one building: a roof stored
/// apart from its walls lies over them (metres).
const PART_GAP_M: f64 = 0.5;

/// East and north at a content's place, for its parts' boxes on the ground.
struct Level {
    east: DVec3,
    north: DVec3,
}

impl Level {
    fn at(point: DVec3) -> Self {
        let (lat, lon, _) = ecef::to_geodetic(point);
        let (sin_lat, cos_lat) = lat.to_radians().sin_cos();
        let (sin_lon, cos_lon) = lon.to_radians().sin_cos();
        Self {
            east: DVec3::new(-sin_lon, cos_lon, 0.0),
            north: DVec3::new(-sin_lat * cos_lon, -sin_lat * sin_lon, cos_lat),
        }
    }
}

/// Union-find over `0..n`.
struct Joined(Vec<usize>);

impl Joined {
    fn new(n: usize) -> Self {
        Self((0..n).collect())
    }
    fn root(&mut self, mut x: usize) -> usize {
        while self.0[x] != x {
            self.0[x] = self.0[self.0[x]];
            x = self.0[x];
        }
        x
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if a != b {
            self.0[b] = a;
        }
    }
}

/// `members`' triangles in the parts that touch (share a corner) or overlap on the
/// ground.
fn parts(triangles: &Triangles, members: &[u32], ground: &Level) -> Vec<Vec<u32>> {
    // Triangles sharing a corner are one piece.
    let mut pieces = Joined::new(members.len());
    let mut holder: HashMap<[i64; 3], usize> = HashMap::with_capacity(members.len() * 2);
    for (local, &index) in members.iter().enumerate() {
        for corner in triangles.triangles[index as usize] {
            let at = triangles.points[corner as usize] / JOIN_STEP_M;
            let key = [at.x, at.y, at.z].map(|v| v.round() as i64);
            match holder.entry(key) {
                std::collections::hash_map::Entry::Occupied(other) => {
                    pieces.join(*other.get(), local);
                }
                std::collections::hash_map::Entry::Vacant(slot) => {
                    slot.insert(local);
                }
            }
        }
    }
    // Each piece's box on the ground: west, east, south, north (metres).
    let mut piece_of: HashMap<usize, usize> = HashMap::new();
    let mut boxes: Vec<[f64; 4]> = Vec::new();
    let mut piece_members: Vec<Vec<u32>> = Vec::new();
    for (local, &index) in members.iter().enumerate() {
        let root = pieces.root(local);
        let piece = *piece_of.entry(root).or_insert_with(|| {
            boxes.push([f64::MAX, f64::MIN, f64::MAX, f64::MIN]);
            piece_members.push(Vec::new());
            boxes.len() - 1
        });
        piece_members[piece].push(index);
        for corner in triangles.triangles[index as usize] {
            let point = triangles.points[corner as usize];
            let (e, n) = (point.dot(ground.east), point.dot(ground.north));
            let b = &mut boxes[piece];
            *b = [b[0].min(e), b[1].max(e), b[2].min(n), b[3].max(n)];
        }
    }
    if boxes.len() == 1 {
        return piece_members;
    }
    // Pieces whose boxes meet are one building: swept west to east.
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|&a, &b| boxes[a][0].total_cmp(&boxes[b][0]));
    let mut buildings = Joined::new(boxes.len());
    let mut open: Vec<usize> = Vec::new();
    for &piece in &order {
        let [west, _, south, north] = boxes[piece];
        open.retain(|&other| boxes[other][1] + PART_GAP_M >= west);
        for &other in &open {
            let [_, _, other_south, other_north] = boxes[other];
            if other_south <= north + PART_GAP_M && south <= other_north + PART_GAP_M {
                buildings.join(other, piece);
            }
        }
        open.push(piece);
    }
    let mut by_building: HashMap<usize, Vec<u32>> = HashMap::new();
    for (piece, members) in piece_members.into_iter().enumerate() {
        by_building
            .entry(buildings.root(piece))
            .or_default()
            .extend(members);
    }
    by_building.into_values().collect()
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

/// A triangle's corners, and their places on the content's photographs.
type Placed = ([u32; 3], [[f32; 2]; 3]);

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
    let mut faces: HashMap<(i32, i32, i32, bool, bool), Vec<Placed>> = HashMap::new();
    let mut any_photo = false;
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
        let photographed = triangles.photographed.get(index as usize) == Some(&true);
        any_photo |= photographed;
        let places = if photographed {
            triangles.triangles[index as usize].map(|corner| triangles.places[corner as usize])
        } else {
            [[0.0; 2]; 3]
        };
        faces
            .entry((
                step(normal.x),
                step(normal.y),
                step(normal.z),
                two_sided,
                photographed,
            ))
            .or_default()
            .push(([a, b, c], places));
    }
    if faces.is_empty() {
        return None;
    }
    let mut out_triangles = Vec::new();
    let mut out_places = Vec::new();
    let mut out_faces = Vec::new();
    for ((x, y, z, two_sided, photographed), list) in faces {
        let first = out_triangles.len() as u32;
        // The face's normal: the mean of its triangles' (they round alike).
        let mut sum = Vec3::ZERO;
        for &([a, b, c], _) in &list {
            let [pa, pb, pc] = [a, b, c].map(|i| Vec3::from(points[i as usize]));
            // Turned as it was to be grouped: a two-sided triangle wound the other
            // way would cancel its neighbours and leave the face's normal pointing
            // anywhere (swisstopo's walls came out as roofs, the photo streaked
            // down them: Davos, 10 Dec).
            let cross = (pb - pa).cross(pc - pa);
            sum += if two_sided && cross.z < 0.0 {
                -cross
            } else {
                cross
            };
        }
        let mut normal =
            sum.normalize_or(Vec3::new(x as f32, y as f32, z as f32).normalize_or(Vec3::Z));
        if two_sided && normal.z < 0.0 {
            normal = -normal;
        }
        if any_photo {
            out_places.extend(list.iter().map(|(_, places)| *places));
        }
        out_triangles.extend(list.into_iter().map(|(triangle, _)| triangle));
        out_faces.push(ModelFace {
            normal: normal.to_array(),
            roof: normal.z.abs() > ROOF_UP_SHARE,
            two_sided,
            photographed,
            colour: None,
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
        places: out_places,
        faces: out_faces,
        height_m,
        radius_m,
        stands: super::Stands::OnGround,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A content in Davos built by hand: boxes (walls only) and roofs, each
    /// triangle with its own corners as Draco gives them, all under feature `id`.
    struct Content {
        triangles: Triangles,
        origin: DVec3,
        level: Level,
    }

    impl Content {
        fn new() -> Self {
            let origin = ecef::from_geodetic(46.8, 9.83, 1_500.0);
            Self {
                triangles: Triangles::default(),
                origin,
                level: Level::at(origin),
            }
        }
        fn at(&self, e: f64, n: f64, u: f64) -> DVec3 {
            self.origin + self.level.east * e + self.level.north * n + self.origin.normalize() * u
        }
        fn triangle(&mut self, corners: [DVec3; 3], id: u32) {
            let first = self.triangles.points.len() as u32;
            for corner in corners {
                // A few millimetres off, as copies of one corner come.
                self.triangles.points.push(corner + DVec3::splat(0.002));
                self.triangles.building.push(id);
            }
            self.triangles.triangles.push([first, first + 1, first + 2]);
            self.triangles.two_sided.push(false);
        }
        /// Four walls round a square `side` metres wide at (e, n), `height` tall.
        fn walls(&mut self, (e, n): (f64, f64), side: f64, height: f64, id: u32) {
            let h = side / 2.0;
            let ring = [(-h, -h), (h, -h), (h, h), (-h, h)];
            for i in 0..4 {
                let (a, b) = (ring[i], ring[(i + 1) % 4]);
                let [a0, b0, b1, a1] = [
                    self.at(e + a.0, n + a.1, 0.0),
                    self.at(e + b.0, n + b.1, 0.0),
                    self.at(e + b.0, n + b.1, height),
                    self.at(e + a.0, n + a.1, height),
                ];
                self.triangle([a0, b0, b1], id);
                self.triangle([a0, b1, a1], id);
            }
        }
        /// A flat roof over the same square, its corners not the walls' own.
        fn roof(&mut self, (e, n): (f64, f64), side: f64, height: f64, id: u32) {
            let h = side / 2.0 - 0.05;
            let corners = [(-h, -h), (h, -h), (h, h), (-h, h)]
                .map(|(de, dn)| self.at(e + de, n + dn, height + 0.3));
            self.triangle([corners[0], corners[1], corners[2]], id);
            self.triangle([corners[0], corners[2], corners[3]], id);
        }
    }

    #[test]
    fn buildings_that_share_a_feature_but_stand_apart_are_told_apart() {
        let mut content = Content::new();
        // One of swisstopo's ids: three houses, the farthest 400 m off.
        for at in [(0.0, 0.0), (40.0, 0.0), (400.0, 150.0)] {
            content.walls(at, 12.0, 9.0, 7);
            content.roof(at, 12.0, 9.0, 7);
        }
        let found = buildings(&content.triangles);
        assert_eq!(found.len(), 3);
        for building in &found {
            // Each stays whole, its roof with its walls: 9 m tall, 8.5 m round.
            assert!(
                (building.height_m - 9.3).abs() < 0.05,
                "{}",
                building.height_m
            );
            assert!(building.radius_m < 9.0, "{}", building.radius_m);
            assert!(building.faces.iter().any(|f| f.roof));
        }
    }

    #[test]
    fn a_two_sided_wall_wound_both_ways_keeps_its_way() {
        // One wall leaning a little south, its two triangles wound against each
        // other, as a two-sided face may be: still a wall (its upper side north), not a roof
        // (the two halves' normals cancelled to a leftover pointing anywhere).
        let mut content = Content::new();
        let [a, b, c, d] = [
            content.at(-5.0, 0.0, 0.0),
            content.at(5.0, 0.0, 0.0),
            content.at(5.0, -0.5, 8.0),
            content.at(-5.0, -0.5, 8.0),
        ];
        content.triangle([a, b, c], 1);
        content.triangle([a, d, c], 1);
        content.triangles.two_sided = vec![true; 2];
        let found = buildings(&content.triangles);
        let faces: Vec<_> = found.iter().flat_map(|b| &b.faces).collect();
        assert!(!faces.is_empty());
        for face in faces {
            assert!(!face.roof, "{:?}", face.normal);
            assert!(
                face.normal[2].abs() < 0.1 && face.normal[1] > 0.99,
                "{:?}",
                face.normal
            );
        }
    }

    #[test]
    fn a_building_hung_on_a_spike_stands_on_the_ground() {
        // A block 150 by 30 m and 7 m tall, 130 m up, on triangles leaning out from
        // a spot on the ground (basemap.de by Erfurt's main station).
        let mut content = Content::new();
        let spot = [
            content.at(-22.0, -6.0, 0.0),
            content.at(-20.0, -6.0, 0.0),
            content.at(-22.0, 10.0, 0.0),
        ];
        for e in [-60.0, -30.0, 0.0, 30.0, 60.0] {
            content.walls((e, 0.0), 30.0, 7.0, 1);
        }
        let lift = content.origin.normalize() * 130.0;
        for point in &mut content.triangles.points {
            *point += lift;
        }
        let first = content.triangles.triangles.len();
        for (e, n) in [(-15.0, -15.0), (15.0, -15.0), (15.0, 15.0), (-15.0, 15.0)] {
            let top = content.at(e, n, 137.0);
            let top2 = content.at(e * 0.5, n, 130.0);
            content.triangle([spot[0], spot[1], top], 1);
            content.triangle([spot[2], top2, top], 1);
        }
        assert!(content.triangles.triangles.len() > first);
        let found = buildings(&content.triangles);
        assert_eq!(found.len(), 1);
        assert!(found[0].height_m < 10.0, "{}", found[0].height_m);
    }

    #[test]
    fn a_tower_on_a_shaft_keeps_its_shaft() {
        // A water tower: a shaft 6 m wide and 30 m tall under a tank 30 m wide (its
        // foot 4 % of its box, but its walls rise straight).
        let mut content = Content::new();
        content.walls((0.0, 0.0), 6.0, 30.0, 1);
        content.walls((0.0, 0.0), 30.0, 10.0, 1);
        // And a slenderer one: 1.5 % (its share alone would cut it).
        content.walls((300.0, 0.0), 4.0, 30.0, 2);
        content.walls((300.0, 0.0), 32.0, 10.0, 2);
        let lift = content.origin.normalize() * 30.0;
        // Each tower's second eight triangles are its tank's walls.
        let triangles = content.triangles.triangles.clone();
        for corner in triangles[8..16].iter().chain(&triangles[24..32]).flatten() {
            content.triangles.points[*corner as usize] += lift;
        }
        let found = buildings(&content.triangles);
        assert_eq!(found.len(), 2);
        for tower in &found {
            assert!(tower.height_m > 39.0, "{}", tower.height_m);
        }
    }

    #[test]
    fn a_building_s_parts_under_different_features_are_left_apart() {
        // Two terraced houses wall to wall with their own ids stay two.
        let mut content = Content::new();
        content.walls((0.0, 0.0), 10.0, 8.0, 1);
        content.walls((10.0, 0.0), 10.0, 8.0, 2);
        assert_eq!(buildings(&content.triangles).len(), 2);
    }
}
