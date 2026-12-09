//! The Point clouds layer's LiDAR points (`globecraft_data::point_clouds`), projected
//! into the buildings' mesh: small squares coloured by what each point hit (ground,
//! low to high vegetation, buildings, water) and brighter higher, sized by their
//! distance so near ones close into a surface. In the mesh they meet the buildings
//! in the depth test, and points behind the relief are left out as the blocks are.
//! Each corner also carries its point's height share in the cloud, its class and its
//! share among the ground points (`LIDAR_POINT`), from which the LiDAR view colours it.
use super::*;
use globecraft_data::point_clouds::{Cloud, CloudPoint};

/// A point's square on screen (points), between these.
const MIN_POINT_SIZE_POINTS: f32 = 1.5;
const MAX_POINT_SIZE_POINTS: f32 = 6.0;
/// Squares this many times the points' spacing wide close the gaps between them.
const SPACING_COVER: f64 = 1.4;
/// Lowest to highest point: drawn this dark to this bright.
const LOW_LIGHT: f32 = 0.7;
const HIGH_LIGHT: f32 = 1.15;
/// Points to a face: what the faces' order (for a renderer without a depth buffer)
/// and their count go by.
const POINTS_PER_FACE: usize = 64;
/// Points projected per parallel job.
const POINTS_PER_JOB: usize = 8_192;
/// The LiDAR view's colours run from this percentile of the points' heights to its
/// complement: a few outliers (birds, wires, noise) do not flatten the rest.
const STUDY_PERCENTILE: f32 = 0.01;
/// The square's corners, as two triangles.
const SQUARE: [u32; 6] = [0, 1, 2, 0, 2, 3];

/// The colour of an ASPRS class, as IGN classifies its LiDAR HD (0–255).
fn class_colour(class: u8) -> [f32; 3] {
    match class {
        2 => [196.0, 164.0, 120.0],     // ground
        3 => [176.0, 214.0, 112.0],     // low vegetation
        4 => [96.0, 172.0, 72.0],       // medium vegetation
        5 => [40.0, 118.0, 52.0],       // high vegetation
        6 => [230.0, 96.0, 72.0],       // buildings
        9 | 66 => [72.0, 142.0, 222.0], // water, and IGN's points filling it
        17 => [164.0, 164.0, 176.0],    // bridges
        64 => [184.0, 124.0, 204.0],    // IGN: other lasting structures
        _ => [204.0, 204.0, 204.0],     // unclassified and the rest
    }
}

/// A point's colour: its class's, darker low and brighter high in the cloud.
fn point_colour(point: &CloudPoint, (low, high): (f32, f32)) -> [u8; 4] {
    let share = ((point.height_m - low) / (high - low).max(1.0)).clamp(0.0, 1.0);
    let light = LOW_LIGHT + (HIGH_LIGHT - LOW_LIGHT) * share;
    let [r, g, b] = class_colour(point.class).map(|c| (c * light).clamp(0.0, 255.0) as u8);
    [r, g, b, u8::MAX]
}

/// The cloud's points, in runs as the blocks' faces are. With the relief shown they
/// stand at their height times its exaggeration (as the relief does); without it, at
/// their height over the cloud's lowest point.
pub(in crate::live_layers) fn runs(
    input: &LiveInput,
    cloud: &Cloud,
    visibility: Option<&TerrainVisibility<'_>>,
    reach: Rect,
) -> Vec<Faces> {
    let view = &input.view;
    let (basis, rect) = (&view.basis, view.rect);
    let (low, high) = cloud.points.iter().fold((f32::MAX, f32::MIN), |(a, b), p| {
        (a.min(p.height_m), b.max(p.height_m))
    });
    let (study_low, study_high) = percentiles(cloud.points.iter());
    let (ground_low, ground_high) =
        percentiles(cloud.points.iter().filter(|p| p.class == GROUND_CLASS));
    let (base_m, scale) = match view.ground {
        Some(ground) => (0.0, f64::from(ground.exaggeration)),
        None => (f64::from(low), 1.0),
    };
    let area = std::f64::consts::PI * cloud.radius_m * cloud.radius_m;
    let cover_m = (area / cloud.points.len().max(1) as f64).sqrt() * SPACING_COVER;
    let points_per_radian = f64::from(rect.height()) * 0.5 / VERTICAL_FOV_HALF_TAN;
    cloud
        .points
        .par_chunks(POINTS_PER_JOB)
        .map(|job| {
            let mut out = Faces::default();
            for group in job.chunks(POINTS_PER_FACE) {
                let first_point = out.points.len() as u32;
                let first_triangle = out.triangles.len() as u32;
                let mut depth_sum = 0.0;
                for point in group {
                    if visibility.is_some_and(|v| !v.visible(point.lat, point.lon)) {
                        continue;
                    }
                    let km = (f64::from(point.height_m) - base_m) * scale / 1000.0;
                    let world = basis.raised_position(point.lat, point.lon, km);
                    let depth = basis.view_depth(world);
                    if depth <= 0.0 {
                        continue;
                    }
                    let Some(at) = basis.project_precise(world, rect) else {
                        continue;
                    };
                    let at = Pos2::new(at.x as f32, at.y as f32);
                    if !reach.contains(at) {
                        continue;
                    }
                    let distance_m = depth * METRES_PER_RADIUS;
                    let size = ((cover_m * points_per_radian / distance_m.max(1.0)) as f32)
                        .clamp(MIN_POINT_SIZE_POINTS, MAX_POINT_SIZE_POINTS);
                    let half = size / 2.0;
                    let nearness = (1.0 / depth) as f32;
                    let corner = out.points.len() as u32 - first_point;
                    let share = |(low, high): (f32, f32)| {
                        ((point.height_m - low) / (high - low).max(1.0)).clamp(0.0, 1.0)
                    };
                    let study = [
                        share((study_low, study_high)),
                        f32::from(point.class),
                        share((ground_low, ground_high)),
                    ];
                    for (dx, dy) in [(-half, -half), (half, -half), (half, half), (-half, half)] {
                        out.points.push((at + emath::vec2(dx, dy), nearness));
                        out.roof.push((study, LIDAR_POINT));
                    }
                    let colour = point_colour(point, (low, high));
                    let [surface, ground] = point.relief;
                    out.colours
                        .extend([(colour, [surface, ground, 0, u8::MAX]); 4]);
                    out.triangles.extend(SQUARE.map(|i| corner + i));
                    depth_sum += (world - basis.c).length_squared();
                }
                let count = (out.points.len() as u32 - first_point) / 4;
                if count == 0 {
                    continue;
                }
                out.faces.push(Face {
                    depth: depth_sum / f64::from(count),
                    points: first_point..out.points.len() as u32,
                    triangles: first_triangle..out.triangles.len() as u32,
                    colour: [0; 4],
                    tint: [0; 4],
                });
            }
            out
        })
        .collect()
}

/// ASPRS class 2: ground.
const GROUND_CLASS: u8 = 2;

/// The points' heights at `STUDY_PERCENTILE` and its complement (metres).
fn percentiles<'a>(points: impl Iterator<Item = &'a CloudPoint>) -> (f32, f32) {
    let mut heights: Vec<f32> = points.map(|p| p.height_m).collect();
    if heights.is_empty() {
        return (0.0, 1.0);
    }
    let last = heights.len() - 1;
    let at = |share: f32| (last as f32 * share).round() as usize;
    let (low, high) = (at(STUDY_PERCENTILE), at(1.0 - STUDY_PERCENTILE));
    let low_m = *heights.select_nth_unstable_by(low, f32::total_cmp).1;
    let high_m = *heights.select_nth_unstable_by(high, f32::total_cmp).1;
    (low_m, high_m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_have_their_colours_lit_by_height() {
        let point = |class, height_m| CloudPoint {
            lat: 0.0,
            lon: 0.0,
            height_m,
            class,
            relief: [0; 2],
        };
        let range = (100.0, 200.0);
        let (low, high) = (
            point_colour(&point(2, 100.0), range),
            point_colour(&point(2, 200.0), range),
        );
        assert!(high[0] > low[0], "higher is brighter");
        let tree = point_colour(&point(5, 150.0), range);
        assert!(tree[1] > tree[0] && tree[1] > tree[2], "trees are green");
        let roof = point_colour(&point(6, 150.0), range);
        assert!(roof[0] > roof[1], "buildings are red");
    }
}
