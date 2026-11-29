//! Where street-level photos (D4) show on screen: each photo's place on the ground,
//! the way its camera looked, and how faded its tile is. Drawing is the app's.
use crate::overlays::Ground;
use emath::{Pos2, Rect, Vec2};
use globecraft_core::camera::Basis;
use globecraft_data::street_photos::{Photo, PhotoSnapshot};
use std::time::Instant;

const METRES_PER_RADIUS: f64 = globecraft_core::EARTH_RADIUS_M;
/// The most markers drawn: the nearest to the view's centre on screen are kept.
pub const MAX_MARKERS: usize = 1_500;
/// How far ahead of a photo its heading is measured (metres): short, so a tilted view
/// does not bend it.
const HEADING_STEP_M: f64 = 2.0;
/// Markers this close to the edge are still drawn (points): their circle shows.
const EDGE_POINTS: f32 = 12.0;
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
}

/// The photos of `snapshots` that show on screen, on the ground (`ground`, else the
/// surface), at most [`MAX_MARKERS`], nearest to the screen's centre first.
pub fn markers(
    basis: &Basis,
    rect: Rect,
    ground: Option<&dyn Ground>,
    snapshots: &[std::sync::Arc<PhotoSnapshot>],
    now: Instant,
) -> Vec<PhotoMarker> {
    let reach = rect.expand(EDGE_POINTS);
    let surface_reach = rect.expand2(rect.size() * SURFACE_MARGIN_SHARE);
    let mut markers = Vec::new();
    for snapshot in snapshots {
        for (index, tile) in snapshot.tiles.iter().enumerate() {
            let opacity = snapshot.fade(index).opacity(now);
            if opacity <= 0.0 {
                continue;
            }
            for photo in &tile.photos {
                let surface = basis.surface_position(photo.lat, photo.lon);
                let Some(seen) = basis.project_precise(surface, rect) else {
                    continue;
                };
                if !surface_reach.contains(Pos2::new(seen.x as f32, seen.y as f32)) {
                    continue;
                }
                // One height for the photo and the point just ahead of it.
                let height = ground.map_or(0.0, |ground| ground.height(photo.lat, photo.lon));
                let place = |lat: f64, lon: f64| {
                    let surface = basis.surface_position(lat, lon);
                    surface + surface.normalize() * height
                };
                let foot = surface + surface.normalize() * height;
                let Some(at) = basis.project_precise(foot, rect) else {
                    continue;
                };
                let at = Pos2::new(at.x as f32, at.y as f32);
                if !reach.contains(at) {
                    continue;
                }
                let heading = photo.heading_deg.and_then(|degrees| {
                    let radians = f64::from(degrees).to_radians();
                    let step = HEADING_STEP_M / METRES_PER_RADIUS;
                    let ahead = place(
                        photo.lat + step.to_degrees() * radians.cos(),
                        photo.lon
                            + step.to_degrees() * radians.sin()
                                / photo.lat.to_radians().cos().max(1e-6),
                    );
                    let ahead = basis.project_precise(ahead, rect)?;
                    let toward = Vec2::new(ahead.x as f32 - at.x, ahead.y as f32 - at.y);
                    (toward.length() > f32::EPSILON).then(|| toward.normalized())
                });
                markers.push(PhotoMarker {
                    at,
                    heading,
                    opacity,
                    photo: photo.clone(),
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

/// The marker under `pointer`, within `radius` points, the nearest one.
pub fn marker_at(markers: &[PhotoMarker], pointer: Pos2, radius: f32) -> Option<&PhotoMarker> {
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
    use globecraft_data::street_photos::{PhotoSource, PhotoTile};
    use std::sync::Arc;

    fn photo(lat: f64, lon: f64, heading_deg: Option<f32>) -> Photo {
        Photo {
            source: PhotoSource::Panoramax,
            id: "a".into(),
            lat,
            lon,
            heading_deg,
            panorama: false,
            taken_ms: None,
        }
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
            })],
            zoom: 15,
            fades: Vec::new(),
        });
        let shown = markers(&basis, rect, None, &[snapshot], Instant::now());
        assert_eq!(shown.len(), 2);
        assert!(shown[0].at.distance(rect.center()) < 1.0);
        // North is up: the second photo is above the first, and the first looks east.
        assert!(shown[1].at.y < shown[0].at.y);
        let east = shown[0].heading.unwrap();
        assert!(east.x > 0.99, "{east:?}");
        assert!(shown[1].heading.is_none());
        let picked = marker_at(&shown, shown[1].at + Vec2::new(3.0, 0.0), 8.0).unwrap();
        assert_eq!(picked.at, shown[1].at);
        assert!(marker_at(&shown, Pos2::new(5.0, 5.0), 8.0).is_none());
    }
}
