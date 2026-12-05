//! Where live webcams show on screen: each camera's place on the ground and, where
//! its service publishes them, the way it looks and how wide. Drawing is the app's.
use crate::overlays::{Ground, TerrainVisibility};
use emath::{Pos2, Rect, Vec2};
use globecraft_core::camera::Basis;
use globecraft_data::webcams::Webcam;

const METRES_PER_RADIUS: f64 = globecraft_core::EARTH_RADIUS_M;
/// How far ahead of a camera its directions are measured (metres). The difference is
/// taken in double precision, so it holds from a street up to thousands of km.
const DIRECTION_STEP_M: f64 = 50.0;
/// Markers this close to the edge are still drawn (points): their circle shows.
const EDGE_POINTS: f32 = 12.0;
/// Before the ground is looked up, cameras whose surface point falls farther off
/// screen than this share of the view's size are left out.
const SURFACE_MARGIN_SHARE: f32 = 0.5;
/// A view at least this wide is drawn as a ring rather than a cone.
const CONE_MAX_DEG: f32 = 180.0;

/// One camera on screen.
#[derive(Clone, Debug)]
pub struct WebcamMarker {
    pub at: Pos2,
    /// The middle of its view, as a unit direction on screen, when published.
    pub heading: Option<Vec2>,
    /// The two edges of its view as unit directions on screen, when its width is
    /// published and narrower than [`CONE_MAX_DEG`].
    pub cone: Option<[Vec2; 2]>,
    /// Its place in the snapshot the markers were placed from.
    pub index: usize,
}

/// The cameras of `cameras` that show on screen, on the ground (`ground`, else the
/// surface) and not behind it (`visibility`). Every one in view: [`groups`] keeps
/// what is drawn in hand from far out.
pub fn markers(
    basis: &Basis,
    rect: Rect,
    ground: Option<&dyn Ground>,
    visibility: Option<&TerrainVisibility<'_>>,
    cameras: &[Webcam],
) -> Vec<WebcamMarker> {
    let reach = rect.expand(EDGE_POINTS);
    let surface_reach = rect.expand2(rect.size() * SURFACE_MARGIN_SHARE);
    let mut markers = Vec::new();
    for (index, camera) in cameras.iter().enumerate() {
        let surface = basis.surface_position(camera.lat, camera.lon);
        let Some(seen) = basis.project_precise(surface, rect) else {
            continue;
        };
        if !surface_reach.contains(Pos2::new(seen.x as f32, seen.y as f32)) {
            continue;
        }
        let height = ground.map_or(0.0, |ground| ground.height(camera.lat, camera.lon));
        let foot = surface + surface.normalize() * height;
        let Some(at) = basis.project_precise(foot, rect) else {
            continue;
        };
        let at_point = Pos2::new(at.x as f32, at.y as f32);
        if !reach.contains(at_point)
            || visibility.is_some_and(|visibility| !visibility.visible_point(foot))
        {
            continue;
        }
        // The way `degrees` from north points on screen from the camera.
        let toward = |degrees: f32| {
            let radians = f64::from(degrees).to_radians();
            let step = (DIRECTION_STEP_M / METRES_PER_RADIUS).to_degrees();
            let lat = camera.lat + step * radians.cos();
            let lon = camera.lon + step * radians.sin() / camera.lat.to_radians().cos().max(1e-6);
            let surface = basis.surface_position(lat, lon);
            let ahead = basis.project_precise(surface + surface.normalize() * height, rect)?;
            let moved = Vec2::new((ahead.x - at.x) as f32, (ahead.y - at.y) as f32);
            (moved.length() > f32::EPSILON).then(|| moved.normalized())
        };
        let heading = camera.heading_deg.and_then(toward);
        let cone = camera
            .heading_deg
            .zip(camera.fov_deg)
            .filter(|&(_, fov)| fov < CONE_MAX_DEG)
            .and_then(|(heading, fov)| {
                Some([toward(heading - fov / 2.0)?, toward(heading + fov / 2.0)?])
            });
        markers.push(WebcamMarker {
            at: at_point,
            heading,
            cone,
            index,
        });
    }
    markers
}

/// Markers close together on screen, as one: from far out a country's cameras would
/// cover it. Markers are gathered into square cells `cell` points wide; a cell's
/// group stands where its markers' middle is.
#[derive(Clone, Debug, PartialEq)]
pub struct WebcamGroup {
    pub at: Pos2,
    /// Its markers, as places in the marker list.
    pub members: Vec<usize>,
}

/// The markers of `markers` grouped by `cell`-point squares of the screen, in the
/// order of their cells (the same view gives the same groups).
pub fn groups(markers: &[WebcamMarker], cell: f32) -> Vec<WebcamGroup> {
    let cell = cell.max(1.0);
    let mut cells: std::collections::BTreeMap<(i32, i32), Vec<usize>> =
        std::collections::BTreeMap::new();
    for (index, marker) in markers.iter().enumerate() {
        let key = (
            (marker.at.x / cell).floor() as i32,
            (marker.at.y / cell).floor() as i32,
        );
        cells.entry(key).or_default().push(index);
    }
    cells
        .into_values()
        .map(|members| {
            let sum = members
                .iter()
                .fold(Vec2::ZERO, |sum, &index| sum + markers[index].at.to_vec2());
            WebcamGroup {
                at: (sum / members.len() as f32).to_pos2(),
                members,
            }
        })
        .collect()
}

/// The group under `pointer`, within `radius` points, the nearest one.
pub fn group_at(groups: &[WebcamGroup], pointer: Pos2, radius: f32) -> Option<&WebcamGroup> {
    groups
        .iter()
        .filter(|group| group.at.distance(pointer) <= radius)
        .min_by(|a, b| {
            a.at.distance_sq(pointer)
                .total_cmp(&b.at.distance_sq(pointer))
        })
}

/// The marker under `pointer`, within `radius` points, the nearest one.
pub fn marker_at(markers: &[WebcamMarker], pointer: Pos2, radius: f32) -> Option<&WebcamMarker> {
    markers
        .iter()
        .filter(|marker| marker.at.distance(pointer) <= radius)
        .min_by(|a, b| {
            a.at.distance_sq(pointer)
                .total_cmp(&b.at.distance_sq(pointer))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_core::camera::Cam;
    use globecraft_data::webcams::WebcamSource;

    fn camera(lat: f64, lon: f64, heading_deg: Option<f32>, fov_deg: Option<f32>) -> Webcam {
        Webcam {
            source: WebcamSource::FotoWebcam,
            id: format!("{lat}-{lon}").into(),
            name: "Test".into(),
            lat,
            lon,
            heading_deg,
            fov_deg,
            views: vec!["https://www.foto-webcam.eu/webcam/x/current/1200.jpg".into()].into(),
            page: None,
        }
    }

    #[test]
    fn cameras_show_where_they_stand_looking_their_way() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let view = Cam {
            lat: 47.0,
            lon: 11.0,
            heading: 0.0,
            alt: 50.0,
            tilt: 0.0,
            look_up: 0.0,
        };
        // The view's aspect, so a degree across is a degree up.
        let basis = view.basis_for_model(800.0 / 600.0, Default::default());
        let cameras = [
            camera(47.0, 11.0, Some(90.0), Some(60.0)),
            camera(47.05, 11.0, Some(0.0), Some(360.0)),
            camera(47.0, 11.05, None, None),
            // Behind the globe.
            camera(-47.0, -169.0, Some(0.0), None),
        ];
        let shown = markers(&basis, rect, None, None, &cameras);
        assert_eq!(shown.len(), 3);
        let first = shown.iter().find(|marker| marker.index == 0).unwrap();
        assert!(first.at.distance(rect.center()) < 1.0);
        // It looks east, its view's edges 30° either side.
        let east = first.heading.unwrap();
        assert!(east.x > 0.99, "{east:?}");
        let [left, right] = first.cone.unwrap();
        assert!(
            (left.dot(east) - 30f32.to_radians().cos()).abs() < 0.02,
            "{left:?} {right:?} {east:?}"
        );
        assert!(left.y < 0.0 && right.y > 0.0, "{left:?} {right:?}");
        // A panorama has a heading but no cone; a camera without one neither.
        let panorama = shown.iter().find(|marker| marker.index == 1).unwrap();
        assert!(panorama.heading.is_some() && panorama.cone.is_none());
        assert!(panorama.at.y < first.at.y, "north is up");
        let plain = shown.iter().find(|marker| marker.index == 2).unwrap();
        assert!(plain.heading.is_none() && plain.cone.is_none());
        let picked = marker_at(&shown, plain.at + Vec2::new(3.0, 0.0), 8.0).unwrap();
        assert_eq!(picked.index, 2);
        assert!(marker_at(&shown, Pos2::new(5.0, 5.0), 8.0).is_none());
        // Apart on screen they are groups of one; in a cell wider than the view, one
        // group in their middle.
        let apart = groups(&shown, 4.0);
        assert_eq!(apart.len(), 3);
        assert!(apart.iter().all(|group| group.members.len() == 1));
        let one = groups(&shown, 2_000.0);
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].members.len(), 3);
        let middle = shown.iter().fold(Vec2::ZERO, |sum, m| sum + m.at.to_vec2()) / 3.0;
        assert!(one[0].at.distance(middle.to_pos2()) < 0.01);
        assert!(group_at(&one, one[0].at + Vec2::new(2.0, 0.0), 8.0).is_some());
    }

    #[test]
    fn the_whole_globe_shows_its_near_side() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let view = Cam {
            lat: 47.0,
            lon: 11.0,
            heading: 0.0,
            alt: 20_000.0,
            tilt: 0.0,
            look_up: 0.0,
        };
        let basis = view.basis_for_model(800.0 / 600.0, Default::default());
        let cameras = [
            camera(47.0, 11.0, None, None),
            camera(64.0, 26.0, None, None),
            camera(40.0, -3.0, None, None),
            // The far side.
            camera(-41.0, 174.0, None, None),
        ];
        let shown = markers(&basis, rect, None, None, &cameras);
        assert_eq!(shown.len(), 3);
    }

    #[test]
    fn directions_hold_from_far_out() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let view = Cam {
            lat: 47.0,
            lon: 11.0,
            heading: 0.0,
            alt: 2_500.0,
            tilt: 0.0,
            look_up: 0.0,
        };
        // The view's aspect, so a degree across is a degree up.
        let basis = view.basis_for_model(800.0 / 600.0, Default::default());
        let shown = markers(
            &basis,
            rect,
            None,
            None,
            &[camera(47.0, 11.0, Some(180.0), None)],
        );
        let south = shown[0].heading.unwrap();
        assert!(south.y > 0.99, "{south:?}");
    }
}
