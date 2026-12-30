//! Where street-level photos (D4) show on screen: each photo's place on the ground,
//! the way its camera looked, and how faded its tile is. Drawing is the app's.
use crate::live_layers::HouseView;
use crate::overlays::{Ground, TerrainVisibility};
use emath::{Pos2, Rect, Vec2};
use globecraft_core::camera::Basis;
use globecraft_data::street_photos::coverage::{CoverageLine, Network};
use globecraft_data::street_photos::filter::PhotoFilter;
use globecraft_data::street_photos::{Photo, PhotoSnapshot};
use rayon::prelude::*;
use std::time::Instant;

const METRES_PER_RADIUS: f64 = globecraft_core::EARTH_RADIUS_M;
/// The most markers drawn: the nearest to the view's centre on screen are kept.
pub const MAX_MARKERS: usize = 1_500;
/// How far ahead of a photo its heading is measured (metres): short, so a tilted view
/// does not bend it.
const HEADING_STEP_M: f64 = 2.0;
/// Markers this close to the edge are still drawn (points): their circle shows.
const EDGE_POINTS: f32 = 12.0;
/// One marker is drawn in each square of the screen this wide (points): seen from the
/// side, a street's photos otherwise pile up and take the markers of all the others.
const CELL_POINTS: f32 = 5.0;
/// Lines are cut by the blocks this near the camera (metres), looked at every so many
/// metres and at most so often between two of their points.
const HIDDEN_WITHIN_M: f64 = 800.0;
const HIDDEN_STEP_M: f64 = 20.0;
const MAX_HIDDEN_STEPS: f64 = 64.0;
/// The least a line goes on by on screen from one point to the next (points).
const LINE_STEP_POINTS: f32 = 3.0;
/// Lines cut in one go by a thread.
const LINES_PER_TASK: usize = 32;
/// Before the ground is looked up, photos whose surface point falls farther off
/// screen than this share of the view's size are left out (relief moves a point on
/// screen, but not by half the view).
const SURFACE_MARGIN_SHARE: f32 = 0.5;

/// One photo on screen.
#[derive(Clone, Debug)]
pub struct PhotoMarker {
    pub at: Pos2,
    /// The way its camera looked, as a unit direction on screen, when known.
    pub heading: Option<Vec2>,
    pub opacity: f32,
    pub photo: Photo,
    /// Its road is drawn as one with photos: it needs no mark, and is there to be picked.
    pub on_road: bool,
}

/// What the photos are placed in and hidden by.
pub struct Scene<'a> {
    pub basis: &'a Basis,
    pub rect: Rect,
    /// The relief they stand on, else the surface.
    pub ground: Option<&'a dyn Ground>,
    pub visibility: Option<&'a TerrainVisibility<'a>>,
    pub houses: Option<&'a HouseView<'a>>,
    /// The roads drawn as having photos.
    pub network: Option<&'a Network>,
    /// Which photos are wanted.
    pub filter: PhotoFilter,
}

impl Scene<'_> {
    fn on_screen(&self, place: glam::DVec3) -> Option<Pos2> {
        let at = self.basis.project_precise(place, self.rect)?;
        Some(Pos2::new(at.x as f32, at.y as f32))
    }
}

/// The photos of `snapshots` that show on screen, on the ground and not behind it or a
/// block, at most [`MAX_MARKERS`], nearest to the screen's centre first; one for each
/// `CELL_POINTS` of the screen, and `picked` always.
pub fn markers(
    scene: &Scene<'_>,
    snapshots: &[std::sync::Arc<PhotoSnapshot>],
    picked: Option<&Photo>,
    now: Instant,
) -> Vec<PhotoMarker> {
    let &Scene {
        basis,
        rect,
        ground,
        ..
    } = scene;
    let reach = rect.expand(EDGE_POINTS);
    let surface_reach = rect.expand2(rect.size() * SURFACE_MARGIN_SHARE);
    let mut markers = Vec::new();
    // A photo in two tiles (Panoramax's finest under its level 15) is drawn once.
    let mut placed = std::collections::HashSet::new();
    let mut cells = std::collections::HashSet::new();
    for snapshot in snapshots {
        for (index, tile) in snapshot.tiles.iter().enumerate() {
            let opacity = snapshot.fade(index).opacity(now);
            if opacity <= 0.0 {
                continue;
            }
            for photo in &tile.photos {
                let is_picked = picked
                    .is_some_and(|picked| picked.source == photo.source && picked.id == photo.id);
                if !(is_picked || scene.filter.takes(photo))
                    || !placed.insert((photo.source, photo.id.clone()))
                {
                    continue;
                }
                let surface = basis.surface_position(photo.lat, photo.lon);
                if !(scene.on_screen(surface)).is_some_and(|seen| surface_reach.contains(seen)) {
                    continue;
                }
                // One height for the photo and the point just ahead of it.
                let height = ground.map_or(0.0, |ground| ground.height(photo.lat, photo.lon));
                let place = |lat: f64, lon: f64| {
                    let surface = basis.surface_position(lat, lon);
                    surface + surface.normalize() * height
                };
                let foot = surface + surface.normalize() * height;
                let Some(at) = scene.on_screen(foot).filter(|at| reach.contains(*at)) else {
                    continue;
                };
                let cell = (
                    (at.x / CELL_POINTS).floor() as i32,
                    (at.y / CELL_POINTS).floor() as i32,
                );
                if (cells.contains(&cell) && !is_picked)
                    || (scene.visibility).is_some_and(|visibility| !visibility.visible_point(foot))
                    || (scene.houses).is_some_and(|houses| houses.hides(photo.lat, photo.lon, foot))
                {
                    continue;
                }
                cells.insert(cell);
                let heading = photo.heading_deg.and_then(|degrees| {
                    let radians = f64::from(degrees).to_radians();
                    let step = HEADING_STEP_M / METRES_PER_RADIUS;
                    let ahead = place(
                        photo.lat + step.to_degrees() * radians.cos(),
                        photo.lon
                            + step.to_degrees() * radians.sin()
                                / photo.lat.to_radians().cos().max(1e-6),
                    );
                    let toward = scene.on_screen(ahead)? - at;
                    (toward.length() > f32::EPSILON).then(|| toward.normalized())
                });
                markers.push(PhotoMarker {
                    at,
                    heading,
                    opacity,
                    photo: photo.clone(),
                    on_road: (scene.network)
                        .is_some_and(|network| network.beside(photo.lat, photo.lon)),
                });
            }
        }
    }
    let centre = rect.center();
    if markers.len() > MAX_MARKERS {
        markers.select_nth_unstable_by(MAX_MARKERS, |a, b| {
            a.at.distance_sq(centre)
                .total_cmp(&b.at.distance_sq(centre))
        });
        markers.truncate(MAX_MARKERS);
    }
    markers
}

/// A piece of a road with photos on screen.
#[derive(Clone, Debug)]
pub struct RoadPiece {
    pub points: Vec<Pos2>,
    /// It has 360° photos.
    pub panorama: bool,
    /// How near it is: 1 for the nearest ones, down to 0 far away in a view along the
    /// ground, where whole towns would lie in one blue band.
    pub near: f32,
}

/// Roads this many times as far as the nearest of the view are drawn thinner.
const NEAR_SHARE: f64 = 2.0;

/// The roads there are photos of, on the ground, those with 360° photos on top. Near the
/// camera they stop where a block hides them.
pub fn roads(scene: &Scene<'_>, lines: &[CoverageLine]) -> Vec<RoadPiece> {
    let reach = (scene.rect).expand2(scene.rect.size() * SURFACE_MARGIN_SHARE);
    let away = |line: &CoverageLine| {
        line.points.first().map_or(f64::INFINITY, |&(lat, lon)| {
            (scene.basis.surface_position(lat, lon)).distance(scene.basis.c)
        })
    };
    let cut = || {
        let nearest = (lines.par_iter())
            .with_min_len(LINES_PER_TASK)
            .map(away)
            .reduce(|| f64::INFINITY, f64::min);
        let mut shown: Vec<RoadPiece> = (lines.par_iter())
            .with_min_len(LINES_PER_TASK)
            .flat_map_iter(|part| {
                let mut line = Line {
                    scene,
                    reach,
                    piece: Vec::new(),
                    shown: Vec::new(),
                };
                line.along(&part.points);
                let near = (NEAR_SHARE * nearest / away(part)).min(1.0) as f32;
                line.shown.into_iter().map(move |points| RoadPiece {
                    points,
                    panorama: part.panorama,
                    near,
                })
            })
            .collect();
        shown.sort_by_key(|road| road.panorama);
        shown
    };
    crate::on_interface_pool(cut)
}

/// The point of `roads` nearest to `pointer`, within `radius` points.
pub fn road_at(roads: &[RoadPiece], pointer: Pos2, radius: f32) -> Option<Pos2> {
    (roads.iter())
        .filter_map(|road| nearest_on(&road.points, pointer))
        .filter(|at| at.distance(pointer) <= radius)
        .min_by(|a, b| a.distance_sq(pointer).total_cmp(&b.distance_sq(pointer)))
}

/// The point of a line nearest to `at`.
pub fn nearest_on(line: &[Pos2], at: Pos2) -> Option<Pos2> {
    (line.windows(2))
        .map(|ends| {
            let (from, way) = (ends[0], ends[1] - ends[0]);
            let share = (at - from).dot(way) / way.length_sq().max(f32::EPSILON);
            from + way * share.clamp(0.0, 1.0)
        })
        .min_by(|a, b| a.distance_sq(at).total_cmp(&b.distance_sq(at)))
}

/// A line being cut into the pieces that show.
struct Line<'a> {
    scene: &'a Scene<'a>,
    reach: Rect,
    piece: Vec<Pos2>,
    shown: Vec<Vec<Pos2>>,
}

impl Line<'_> {
    fn along(&mut self, path: &[(f64, f64)]) {
        let mut before: Option<((f64, f64), Option<Pos2>, bool)> = None;
        let last = path.len().saturating_sub(1);
        for (index, &(lat, lon)) in path.iter().enumerate() {
            let surface = self.scene.basis.surface_position(lat, lon);
            let seen = self.scene.on_screen(surface);
            // Points too close on screen to tell apart are left out before the relief
            // and the blocks are looked at.
            if let (Some((_, Some(from), _)), Some(to)) = (before, seen)
                && index < last
                && from.distance(to) < LINE_STEP_POINTS
            {
                continue;
            }
            let near = self.scene.houses.is_some()
                && surface.distance(self.scene.basis.c) * METRES_PER_RADIUS < HIDDEN_WITHIN_M
                && seen.is_some_and(|at| self.reach.contains(at));
            // Between two points near the camera also every few metres.
            if let Some(((from_lat, from_lon), _, true)) = before.filter(|_| near) {
                let (north, east) = (lat - from_lat, lon - from_lon);
                let metres =
                    north.hypot(east * lat.to_radians().cos()) * globecraft_core::METERS_PER_DEGREE;
                let steps = (metres / HIDDEN_STEP_M).ceil().min(MAX_HIDDEN_STEPS);
                for step in 1..steps as usize {
                    let share = step as f64 / steps;
                    self.point((from_lat + north * share, from_lon + east * share), near);
                }
            }
            self.point((lat, lon), near);
            before = Some(((lat, lon), seen, near));
        }
        self.end();
    }

    fn point(&mut self, (lat, lon): (f64, f64), near: bool) {
        let foot = crate::overlays::ground_position(self.scene.basis, self.scene.ground, lat, lon);
        let at = (self.scene.on_screen(foot)).filter(|at| {
            self.reach.contains(*at)
                && !(near && (self.scene.houses).is_some_and(|houses| houses.hides(lat, lon, foot)))
        });
        match at {
            Some(at) => self.piece.push(at),
            None => self.end(),
        }
    }

    fn end(&mut self) {
        let piece = std::mem::take(&mut self.piece);
        if piece.len() >= 2 {
            self.shown.push(piece);
        }
    }
}

/// The marker under `pointer`, within `radius` points, the nearest one.
pub fn marker_at<'a>(
    markers: impl IntoIterator<Item = &'a PhotoMarker>,
    pointer: Pos2,
    radius: f32,
) -> Option<&'a PhotoMarker> {
    markers
        .into_iter()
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
    use globecraft_data::street_photos::{PhotoSource, PhotoTile};
    use std::sync::Arc;

    fn photo(lat: f64, lon: f64, heading_deg: Option<f32>) -> Photo {
        Photo {
            source: PhotoSource::Panoramax,
            id: format!("{lat}-{lon}").into(),
            lat,
            lon,
            heading_deg,
            panorama: false,
            taken_ms: None,
        }
    }

    fn scene<'a>(
        basis: &'a Basis,
        ground: Option<&'a dyn Ground>,
        visibility: Option<&'a TerrainVisibility<'a>>,
    ) -> Scene<'a> {
        Scene {
            basis,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)),
            ground,
            visibility,
            houses: None,
            network: None,
            filter: PhotoFilter::default(),
        }
    }

    #[test]
    fn photos_on_one_spot_of_the_screen_get_one_marker_and_the_picked_one_its_own() {
        let camera = Cam {
            lat: 48.0,
            lon: 11.0,
            heading: 0.0,
            alt: 0.5,
            tilt: 0.0,
            look_up: 0.0,
        };
        let basis = camera.basis_for_model(1.0, Default::default());
        // Two metres of ground, less than two points of this screen.
        let photos: Vec<_> = (0..20)
            .map(|n| photo(48.0 + f64::from(n) * 1e-6, 11.0, None))
            .collect();
        let last = photos[19].clone();
        let tiles = vec![Arc::new(PhotoTile {
            photos,
            paths: Vec::new(),
        })];
        let snapshot = [Arc::new(PhotoSnapshot {
            tiles,
            zoom: 15,
            fades: Vec::new(),
        })];
        let scene = scene(&basis, None, None);
        let plain = markers(&scene, &snapshot, None, Instant::now());
        assert!(plain.len() <= 2, "{}", plain.len());
        let picked = markers(&scene, &snapshot, Some(&last), Instant::now());
        assert!(picked.iter().any(|marker| marker.photo == last));
    }

    #[test]
    fn photos_show_where_they_were_taken_looking_their_way() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let camera = Cam {
            lat: 48.0,
            lon: 11.0,
            heading: 0.0,
            alt: 0.5,
            tilt: 0.0,
            look_up: 0.0,
        };
        let basis = camera.basis_for_model(1.0, Default::default());
        let snapshot = Arc::new(PhotoSnapshot {
            tiles: vec![Arc::new(PhotoTile {
                photos: vec![
                    photo(48.0, 11.0, Some(90.0)),
                    photo(48.001, 11.0, None),
                    // Behind the globe.
                    photo(-48.0, -169.0, None),
                ],
                paths: Vec::new(),
            })],
            zoom: 15,
            fades: Vec::new(),
        });
        let shown = markers(
            &scene(&basis, None, None),
            std::slice::from_ref(&snapshot),
            None,
            Instant::now(),
        );
        assert_eq!(shown.len(), 2);
        assert!(shown[0].at.distance(rect.center()) < 1.0);
        // North is up: the second photo is above the first, and the first looks east.
        assert!(shown[1].at.y < shown[0].at.y);
        let east = shown[0].heading.unwrap();
        assert!(east.x > 0.99, "{east:?}");
        assert!(shown[1].heading.is_none());
        // A ridge between the camera and the second photo hides it in a tilted view.
        struct Ridge;
        impl Ground for Ridge {
            fn height(&self, lat: f64, _lon: f64) -> f64 {
                if (48.0004..48.0006).contains(&lat) {
                    0.2 / globecraft_core::EARTH_RADIUS_KM
                } else {
                    0.0
                }
            }
        }
        let tilted = Cam {
            lat: 47.997,
            tilt: 80.0,
            alt: 0.05,
            ..camera
        }
        .basis_for_model(1.0, Default::default());
        let snapshots = [snapshot.clone()];
        // Close together on screen there: the picked one is drawn all the same.
        let second = photo(48.001, 11.0, None);
        let open = markers(
            &scene(&tilted, Some(&Ridge), None),
            &snapshots,
            Some(&second),
            Instant::now(),
        );
        let visibility = TerrainVisibility::new(&tilted, Some(&Ridge)).unwrap();
        let hidden = markers(
            &scene(&tilted, Some(&Ridge), Some(&visibility)),
            &snapshots,
            Some(&second),
            Instant::now(),
        );
        assert_eq!((open.len(), hidden.len()), (2, 1));
        assert_eq!(hidden[0].photo.lat, 48.0);
        // A photo in two tiles is drawn once.
        let dense = Arc::new(PhotoSnapshot {
            tiles: vec![Arc::new(PhotoTile {
                photos: vec![photo(48.0, 11.0, Some(90.0))],
                paths: Vec::new(),
            })],
            zoom: 17,
            fades: Vec::new(),
        });
        let both = [snapshot.clone(), dense.clone()];
        assert_eq!(
            markers(&scene(&basis, None, None), &both, None, Instant::now()).len(),
            2
        );
        let line = |points: &[(f64, f64)], panorama| CoverageLine {
            points: points.to_vec(),
            panorama,
            newest_ms: None,
            newest_round_ms: None,
        };
        let drawn = [line(&[(47.999, 11.0), (48.0, 11.0), (48.0, 12.0)], true)];
        let shown = roads(&scene(&basis, None, None), &drawn);
        assert_eq!(shown.len(), 1);
        // The point a degree away is off screen: the line ends at the centre.
        let points = &shown[0].points;
        assert_eq!(points.len(), 2);
        assert!(points[1].distance(rect.center()) < 1.0);
        assert!(shown[0].panorama && shown[0].near == 1.0);
        let half_way = points[0].lerp(points[1], 0.5);
        let found = road_at(&shown, half_way + Vec2::new(4.0, 0.0), 5.0).unwrap();
        assert!(found.distance(half_way) < 0.5);
        assert!(road_at(&shown, half_way + Vec2::new(9.0, 0.0), 5.0).is_none());
    }
}
