//! The Point clouds layer: IGN's airborne LiDAR points round what the camera looks
//! at, close up over France, as small squares coloured by what each point hit
//! (ground, low to high vegetation, buildings, water) and lit by height. Their size
//! follows their distance, so near ones close into a surface.
use super::App;
use eframe::egui::{self, Color32, Mesh, Rect, Vec2};
use globecraft_core::{EARTH_RADIUS_KM, camera::Basis, earth_model::EarthModel, layers::MapLayer};
use globecraft_data::point_clouds::{Cloud, CloudPoint};

/// A point's square on screen, in points, between these.
const MIN_POINT_SIZE: f32 = 1.5;
const MAX_POINT_SIZE: f32 = 6.0;
/// Squares this many times the points' spacing wide close the gaps between them.
const SPACING_COVER: f64 = 1.4;
/// Lowest to highest point: drawn this dark to this bright.
const LOW_LIGHT: f32 = 0.7;
const HIGH_LIGHT: f32 = 1.15;
const METRES_PER_KM: f64 = 1000.0;
/// The relief's exaggeration changed by this much: the points are placed again.
const EXAGGERATION_STEP: f32 = 0.01;

/// The colour of an ASPRS class, as IGN classifies its LiDAR HD.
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
fn colour(point: &CloudPoint, (low, high): (f32, f32)) -> Color32 {
    let share = ((point.height_m - low) / (high - low).max(1.0)).clamp(0.0, 1.0);
    let light = LOW_LIGHT + (HIGH_LIGHT - LOW_LIGHT) * share;
    let [r, g, b] = class_colour(point.class).map(|c| (c * light).clamp(0.0, 255.0) as u8);
    Color32::from_rgb(r, g, b)
}

/// The points placed on the globe, kept while the cloud, the relief and the Earth's
/// model stay as they were.
#[derive(Default)]
pub(super) struct PointCloudShapes {
    placed_for: Option<(u64, i32, EarthModel)>,
    points: Vec<(glam::DVec3, Color32)>,
    /// The points' mean spacing on the ground (metres).
    spacing_m: f64,
}

impl PointCloudShapes {
    /// Places `cloud`'s points: at their height times `exaggeration` over the
    /// relief, or with no relief at their height over the cloud's lowest.
    fn place(&mut self, cloud: &Cloud, basis: &Basis, relief: Option<f32>) {
        let (low, high) = cloud.points.iter().fold((f32::MAX, f32::MIN), |(a, b), p| {
            (a.min(p.height_m), b.max(p.height_m))
        });
        let (base_m, scale) = match relief {
            Some(exaggeration) => (0.0, f64::from(exaggeration)),
            None => (f64::from(low), 1.0),
        };
        self.points = cloud
            .points
            .iter()
            .map(|point| {
                let km = (f64::from(point.height_m) - base_m) * scale / METRES_PER_KM;
                (
                    basis.raised_position(point.lat, point.lon, km),
                    colour(point, (low, high)),
                )
            })
            .collect();
        let area = std::f64::consts::PI * cloud.radius_m * cloud.radius_m;
        self.spacing_m = (area / cloud.points.len().max(1) as f64).sqrt();
    }
}

impl App {
    /// The point cloud round what the camera looks at.
    pub(super) fn paint_point_clouds(
        &mut self,
        painter: &egui::Painter,
        basis: &Basis,
        rect: Rect,
    ) {
        if !self.layer(MapLayer::PointClouds) || !self.explorer.on_earth() || self.flat_earth.open {
            return;
        }
        let Some(cloud) = self.live.point_clouds.cloud() else {
            return;
        };
        let relief = self.terrain_active().then(|| self.relief_exaggeration());
        let key = (
            self.live.point_clouds.generation(),
            relief.map_or(-1, |e| (e / EXAGGERATION_STEP).round() as i32),
            basis.model,
        );
        let shapes = &mut self.live.point_cloud_shapes;
        if shapes.placed_for != Some(key) {
            shapes.place(&cloud, basis, relief);
            shapes.placed_for = Some(key);
        }
        // Screen points per metre at one metre away.
        let focal = f64::from(rect.height()) / 2.0 / globecraft_core::VERTICAL_FOV_HALF_TAN;
        let cover_m = shapes.spacing_m * SPACING_COVER;
        let mut mesh = Mesh::default();
        for (position, colour) in &shapes.points {
            let Some(at) = basis.project(*position, rect) else {
                continue;
            };
            if !rect.contains(at) {
                continue;
            }
            let distance_m = (*position - basis.c).length() * EARTH_RADIUS_KM * METRES_PER_KM;
            let size = ((cover_m * focal / distance_m.max(1.0)) as f32)
                .clamp(MIN_POINT_SIZE, MAX_POINT_SIZE);
            mesh.add_colored_rect(Rect::from_center_size(at, Vec2::splat(size)), *colour);
        }
        painter.add(egui::Shape::mesh(mesh));
    }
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
        };
        let range = (100.0, 200.0);
        let (low, high) = (
            colour(&point(2, 100.0), range),
            colour(&point(2, 200.0), range),
        );
        assert!(high.r() > low.r(), "higher is brighter");
        let tree = colour(&point(5, 150.0), range);
        assert!(
            tree.g() > tree.r() && tree.g() > tree.b(),
            "trees are green"
        );
        let roof = colour(&point(6, 150.0), range);
        assert!(roof.r() > roof.g(), "buildings are red");
    }
}
