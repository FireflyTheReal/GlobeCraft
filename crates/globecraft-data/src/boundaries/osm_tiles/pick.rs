//! Which tiles the view needs: a zoom level for the altitude, and the tiles of that
//! level around the view, nearest first.
use crate::tile_grid::{MAX_MERCATOR_LAT, TileKey};
use globecraft_core::{EARTH_RADIUS_KM, KM_PER_DEGREE};

/// The deepest level fetched. At zoom 12 OpenMapTiles' boundary layer already holds
/// every `admin_level` up to 10; deeper tiles add only buildings and roads (hundreds of
/// kilobytes the border layer throws away), so closer views draw zoom 12's lines.
pub(super) const MAX_ZOOM: u8 = 12;
/// The equator's length, for the size of a tile there.
const EARTH_CIRCUMFERENCE_KM: f64 = 40_075.0;
/// Ground width shown per kilometre of camera altitude, for the default field of view
/// (as in `municipal::topology`).
const VIEW_WIDTH_PER_ALTITUDE: f64 = 1.5;
/// Tiles across the view. A tile's 4,096 units still give a line point every pixel or
/// two at two tiles across a 3,000-pixel window, and each OpenMapTiles tile carries
/// every layer (roads, buildings: often 100–500 KB), so one level coarser than
/// imagery-like detail (four across) takes a quarter of the downloads (user,
/// 2026-10-25: zooming in loaded slower than before).
const TILES_ACROSS_VIEW: f64 = 2.0;
/// The finer choice, four tiles across, that decides where municipal lines start: they
/// exist only from `MUNICIPAL_MIN_ZOOM`, and the coarser choice would reach that level
/// only at half the altitude.
const DETAIL_TILES_ACROSS_VIEW: f64 = 4.0;
/// Ground radius around the view centre whose tiles are wanted, per km of altitude:
/// a tilted camera sees farther than straight down.
const RADIUS_PER_ALTITUDE: f64 = 1.0;
/// [`RADIUS_PER_ALTITUDE`] for the field of view in use: a wider one sees more ground.
fn radius_per_altitude() -> f64 {
    RADIUS_PER_ALTITUDE
        * (globecraft_core::fov::half_tan() / globecraft_core::VERTICAL_FOV_HALF_TAN).max(1.0)
}
/// Rays steeper than this from straight down reach far toward the horizon; the
/// tilted area stops there (the horizon limit applies as well). About 86°: a degree
/// past the steepest tilt (`MAX_TILT_DEG`, 85°), or the point looked at would lie
/// beyond the area (1.45, 83°, until the tilt went past it on 2026-11-17).
const TILTED_REACH_MAX_RAD: f64 = 1.5;
/// The widest window [`seen_disc`] covers the bottom corners of (width over height).
const WIDEST_ASPECT: f64 = 2.2;
/// [`seen_disc`] reaches this much farther than the screen's edges, so tiles at the
/// edge do not fade in and out with every small move.
const DISC_MARGIN: f64 = 0.1;
/// More tiles than this go one level up instead.
const MAX_TILES: usize = 96;
/// OpenMapTiles draws its zoom 0–4 borders from Natural Earth, whose state lines at
/// those scales cover only some countries (Germany, but not Romania or Bulgaria: 60 km
/// against 8,400 km at zoom 5, measured 2026-10-27). While state lines show, tiles are
/// at least this level.
pub(super) const STATE_MIN_ZOOM: u8 = 5;
/// The most tiles taken to stay at `STATE_MIN_ZOOM` (a view from 3,400 km needs about
/// 130); a still wider view goes coarser after all.
const MAX_STATE_TILES: usize = 160;

/// The zoom level and the tiles around the view, nearest first.
pub(super) fn wanted(
    lat: f64,
    lon: f64,
    altitude_km: f64,
    tilt_deg: f64,
    states_visible: bool,
) -> (u8, Vec<TileKey>) {
    let altitude_km = altitude_km.max(0.05);
    let lat = lat.clamp(-MAX_MERCATOR_LAT, MAX_MERCATOR_LAT);
    // Mercator tiles shrink with cos(latitude) on the ground.
    let ground_scale = lat.to_radians().cos().max(0.05);
    let level = |tiles_across: f64| {
        let tile_km_wanted = altitude_km * VIEW_WIDTH_PER_ALTITUDE / tiles_across;
        let ideal = (EARTH_CIRCUMFERENCE_KM * ground_scale / tile_km_wanted).log2();
        ideal.round().clamp(0.0, f64::from(MAX_ZOOM)) as u8
    };
    let mut zoom = level(TILES_ACROSS_VIEW);
    if level(DETAIL_TILES_ACROSS_VIEW) >= super::MUNICIPAL_MIN_ZOOM {
        zoom = zoom.max(super::MUNICIPAL_MIN_ZOOM);
    }
    let floor = if states_visible { STATE_MIN_ZOOM } else { 0 };
    zoom = zoom.max(floor);
    let radius_deg = view_radius_deg(altitude_km, tilt_deg);
    loop {
        let tiles = around(zoom, lat, lon, radius_deg);
        let limit = if zoom <= floor {
            MAX_STATE_TILES
        } else {
            MAX_TILES
        };
        if tiles.len() <= limit || zoom == 0 {
            return (zoom, tiles);
        }
        zoom -= 1;
    }
}

/// The ideal zoom for `tiles_across` tiles across the view at `altitude_km` and
/// `lat` (fractional; callers round and clamp).
pub(crate) fn ideal_zoom(lat: f64, altitude_km: f64, tiles_across: f64) -> f64 {
    let lat = lat.clamp(-MAX_MERCATOR_LAT, MAX_MERCATOR_LAT);
    let ground_scale = lat.to_radians().cos().max(0.05);
    let tile_km_wanted = altitude_km.max(0.05) * VIEW_WIDTH_PER_ALTITUDE / tiles_across;
    (EARTH_CIRCUMFERENCE_KM * ground_scale / tile_km_wanted).log2()
}

/// The ground radius (degrees) around the view centre the view can see: about the
/// altitude straight down, farther toward the top edge of a tilted view, never
/// beyond the horizon.
pub(crate) fn view_radius_deg(altitude_km: f64, tilt_deg: f64) -> f64 {
    let altitude_km = altitude_km.max(0.05);
    // Never beyond the horizon.
    let horizon_deg = (EARTH_RADIUS_KM / (EARTH_RADIUS_KM + altitude_km))
        .acos()
        .to_degrees();
    // A tilted view reaches out toward its top edge, up to the horizon: the area grows
    // and, past `MAX_TILES`, the level coarsens.
    let reach_km = if tilt_deg > 0.0 {
        // From straight ahead to the view's top edge: half the vertical field of view.
        let half_view = globecraft_core::fov::half_tan().atan();
        let top_edge = (tilt_deg.to_radians() + half_view).min(TILTED_REACH_MAX_RAD);
        altitude_km * tilt_deg.to_radians().cos() * top_edge.tan()
    } else {
        0.0
    };
    ((altitude_km * radius_per_altitude()).max(reach_km) / KM_PER_DEGREE).min(horizon_deg)
}

/// The disc of ground a view sees: its centre and radius (degrees). Straight down
/// that is [`view_radius_deg`] around the view's centre. A tilted view sees far
/// ahead and little behind, so its disc lies ahead: a disc around the centre spent
/// most of its tiles behind the camera, and the cap on tiles left the far ground
/// empty (reported 2026-11-16). It is the smallest disc that holds the ground at the
/// top of the screen and at both bottom corners: one between the top and the bottom
/// edge left the bottom corners out, and their tiles faded away as the view tilted
/// (user, 2026-11-17).
/// The far corners of a wide, steeply tilted view lie outside it: see
/// [`far_corners_disc`].
pub(crate) fn seen_disc(view: crate::ViewQuery) -> ((f64, f64), f64) {
    let centre = (view.latitude, view.longitude);
    let whole = view_radius_deg(view.altitude_km, view.tilt_deg);
    if view.tilt_deg <= 0.0 {
        return (centre, whole);
    }
    let altitude_km = view.altitude_km.max(0.05);
    let tilt = view.tilt_deg.to_radians();
    let tan_v = globecraft_core::fov::half_tan();
    let half_view = tan_v.atan();
    // Along the ground from under the camera, whose height is `altitude · cos tilt`.
    let height_km = altitude_km * tilt.cos();
    let looked_at = height_km * tilt.tan();
    let far = height_km * (tilt + half_view).min(TILTED_REACH_MAX_RAD).tan();
    // The bottom corners: as far ahead as the bottom edge, and out to the side.
    let near = height_km * (tilt - half_view).tan();
    let side = height_km * WIDEST_ASPECT * tan_v / (tilt.cos() + tan_v * tilt.sin());
    // The disc's centre on the line ahead, as far from the top point as from the
    // corners.
    let middle = (far * far - near * near - side * side) / (2.0 * (far - near));
    let radius_km = ((far - middle) * (1.0 + DISC_MARGIN)).max(altitude_km * radius_per_altitude());
    let horizon_deg = (EARTH_RADIUS_KM / (EARTH_RADIUS_KM + altitude_km))
        .acos()
        .to_degrees();
    let radius = (radius_km / KM_PER_DEGREE).min(horizon_deg.max(whole));
    let ahead_km = (middle - looked_at).clamp(-radius * KM_PER_DEGREE, whole * KM_PER_DEGREE);
    (
        globecraft_core::math::destination(centre.0, centre.1, view.heading_deg, ahead_km),
        radius,
    )
}

/// A view tilted at least this far (degrees) has top corners outside [`seen_disc`].
const FAR_CORNERS_MIN_TILT_DEG: f64 = 45.0;

/// The ground toward the top corners of a wide tilted view (roadmap B6): a disc around
/// the middle of the screen's top edge, out to the corners (they lie out to the side
/// by up to some 18 times the camera's height at 85°). Covering them with
/// [`seen_disc`] would double its size and coarsen the tiles near the camera; layers
/// fill it with tiles a level coarser instead. `None` for a view little tilted.
pub(crate) fn far_corners_disc(view: crate::ViewQuery) -> Option<((f64, f64), f64)> {
    if view.tilt_deg < FAR_CORNERS_MIN_TILT_DEG {
        return None;
    }
    let altitude_km = view.altitude_km.max(0.05);
    let tilt = view.tilt_deg.to_radians();
    let tan_v = globecraft_core::fov::half_tan();
    let height_km = altitude_km * tilt.cos();
    let top = (tilt + tan_v.atan()).min(TILTED_REACH_MAX_RAD);
    let far = height_km * top.tan();
    // A ray to a top corner leans out to the side by the window's width over its depth.
    let side = height_km * WIDEST_ASPECT * tan_v * (top - tilt).cos() / top.cos();
    let horizon_deg = (EARTH_RADIUS_KM / (EARTH_RADIUS_KM + altitude_km))
        .acos()
        .to_degrees();
    let radius = (side * (1.0 + DISC_MARGIN) / KM_PER_DEGREE).min(horizon_deg);
    let ahead_km = far - height_km * tilt.tan();
    Some((
        globecraft_core::math::destination(
            view.latitude,
            view.longitude,
            view.heading_deg,
            ahead_km,
        ),
        radius,
    ))
}

/// The highest camera altitude at `lat` whose tiles hold municipal lines (the
/// inverse of the detail choice in [`wanted`], which rounds the ideal zoom).
pub(super) fn max_altitude_km_for_municipal(lat: f64) -> f64 {
    let z = super::MUNICIPAL_MIN_ZOOM;
    let lat = lat.clamp(-MAX_MERCATOR_LAT, MAX_MERCATOR_LAT);
    let ground_scale = lat.to_radians().cos().max(0.05);
    EARTH_CIRCUMFERENCE_KM * ground_scale * DETAIL_TILES_ACROSS_VIEW
        / (VIEW_WIDTH_PER_ALTITUDE * (f64::from(z) - 0.5).exp2())
}

/// The tiles of `zoom` within `radius_deg` of the view centre, nearest first.
pub(crate) fn around(zoom: u8, lat: f64, lon: f64, radius_deg: f64) -> Vec<TileKey> {
    let n = TileKey::tiles_per_side(zoom) as i64;
    let lon_radius = radius_deg / lat.to_radians().cos().max(0.05);
    let north = (lat + radius_deg).min(MAX_MERCATOR_LAT);
    let south = (lat - radius_deg).max(-MAX_MERCATOR_LAT);
    let top = TileKey::at(zoom, north, lon).y as i64;
    let bottom = TileKey::at(zoom, south, lon).y as i64;
    let (west_x, east_x) = if lon_radius >= 180.0 {
        (0, n - 1)
    } else {
        let column = |lon: f64| ((lon + 180.0) / 360.0 * n as f64).floor() as i64;
        (column(lon - lon_radius), column(lon + lon_radius))
    };
    let centre = TileKey::at(zoom, lat, lon);
    let (cx, cy) = (centre.x as i64, centre.y as i64);
    let mut tiles: Vec<(i64, TileKey)> = Vec::new();
    for y in top..=bottom {
        for x in west_x..=east_x.min(west_x + n - 1) {
            let wrapped = x.rem_euclid(n);
            let dx = (x - cx).abs().min(n - (x - cx).abs());
            tiles.push((
                dx * dx + (y - cy).pow(2),
                TileKey {
                    z: zoom,
                    x: wrapped as u32,
                    y: y as u32,
                },
            ));
        }
    }
    tiles.sort_by_key(|&(distance, key)| (distance, key));
    tiles.dedup_by_key(|(_, key)| *key);
    tiles.into_iter().map(|(_, key)| key).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tilted_view_loads_ahead_of_where_it_looks() {
        let mut view = crate::ViewQuery {
            latitude: 48.0,
            longitude: 11.0,
            altitude_km: 2.0,
            tilt_deg: 0.0,
            heading_deg: 0.0,
        };
        let (centre, straight_down) = seen_disc(view);
        assert_eq!(centre, (48.0, 11.0));
        assert_eq!(straight_down, view_radius_deg(2.0, 0.0));
        // Looking north at 65°: the disc is north of the view's centre, reaches the
        // ground at the top of the screen and little behind the camera, with far
        // fewer tiles than the disc around the centre.
        view.tilt_deg = 65.0;
        let ((latitude, longitude), radius) = seen_disc(view);
        assert!(latitude > 48.0 && (longitude - 11.0).abs() < 1e-9);
        let around_centre = view_radius_deg(2.0, 65.0);
        assert!(radius < 0.6 * around_centre, "{radius} {around_centre}");
        assert!(latitude + radius > 48.0 + 0.9 * around_centre * 0.8);
        assert!(latitude - radius < 48.0, "the looked-at point stays inside");
        assert!(
            TILTED_REACH_MAX_RAD > globecraft_core::camera::MAX_TILT_DEG.to_radians(),
            "the steepest view's looked-at point is inside its area"
        );
        // The bottom corners of a wide window are inside too (2 km away at 65°, the
        // camera is 0.85 km up; the bottom edge 0.77 km ahead of the point below it,
        // the corners about 0.96 km to each side).
        let below =
            globecraft_core::math::destination(48.0, 11.0, 180.0, 2.0 * 65f64.to_radians().sin());
        let corner = globecraft_core::math::destination(below.0, below.1, 0.0, 0.77);
        let corner = globecraft_core::math::destination(corner.0, corner.1, 90.0, 0.96);
        let off_deg =
            globecraft_core::math::haversine_km(corner, (latitude, longitude)) / KM_PER_DEGREE;
        assert!(
            off_deg < radius,
            "bottom corner {off_deg}° from the centre, radius {radius}°"
        );
        // Looking east it lies east.
        view.heading_deg = 90.0;
        let ((latitude, longitude), _) = seen_disc(view);
        assert!(longitude > 11.0 && (latitude - 48.0).abs() < 1e-3);
    }

    #[test]
    fn state_lines_keep_tiles_at_zoom_five_or_finer() {
        // Without state lines a view from 3,000 km uses coarser tiles.
        assert!(wanted(51.0, 12.0, 3_000.0, 0.0, false).0 < STATE_MIN_ZOOM);
        for altitude in [1_700.0, 3_000.0, 3_400.0] {
            let (zoom, tiles) = wanted(51.0, 12.0, altitude, 0.0, true);
            assert_eq!(zoom, STATE_MIN_ZOOM, "{altitude} km");
            assert!(
                tiles.len() <= MAX_STATE_TILES,
                "{altitude} km: {}",
                tiles.len()
            );
        }
        // Closer, the usual levels.
        assert!(wanted(51.0, 12.0, 400.0, 0.0, true).0 > STATE_MIN_ZOOM);
    }

    #[test]
    fn zoom_follows_altitude_and_the_tile_count_stays_bounded() {
        let zoom_at = |alt| wanted(49.0, 8.4, alt, 0.0, false).0;
        assert!((1..=2).contains(&zoom_at(20_000.0)));
        assert!((5..=7).contains(&zoom_at(400.0)), "{}", zoom_at(400.0));
        assert!((10..=11).contains(&zoom_at(40.0)), "{}", zoom_at(40.0));
        assert_eq!(zoom_at(0.5), MAX_ZOOM);
        for alt in [0.5, 5.0, 40.0, 400.0, 4_000.0, 40_000.0] {
            let (zoom, tiles) = wanted(49.0, 8.4, alt, 0.0, false);
            assert!(
                !tiles.is_empty() && tiles.len() <= MAX_TILES,
                "{alt} km: {}",
                tiles.len()
            );
            assert_eq!(tiles[0], TileKey::at(zoom, 49.0, 8.4), "nearest first");
        }
    }

    #[test]
    fn municipal_lines_start_where_the_detail_level_reaches_them() {
        for lat in [0.0, 47.5, 64.0] {
            let top = max_altitude_km_for_municipal(lat);
            assert!(wanted(lat, 8.0, top * 0.99, 0.0, false).0 >= super::super::MUNICIPAL_MIN_ZOOM);
            assert!(wanted(lat, 8.0, top * 1.01, 0.0, false).0 < super::super::MUNICIPAL_MIN_ZOOM);
        }
    }

    #[test]
    fn border_tiles_are_a_level_coarser_than_detail_above_the_municipal_range() {
        // 400 km: four across would be zoom 7 or so; two across is one level up and
        // a quarter of the tiles.
        let (zoom, tiles) = wanted(49.0, 8.4, 400.0, 0.0, false);
        assert!((5..=7).contains(&zoom), "{zoom}");
        assert!(tiles.len() <= 16, "{}", tiles.len());
    }

    #[test]
    fn a_tilted_view_wants_a_wider_area() {
        let (flat_zoom, flat) = wanted(46.5, 8.0, 50.0, 0.0, false);
        let (tilted_zoom, tilted) = wanted(46.5, 8.0, 50.0, 60.0, false);
        assert!(tilted_zoom < flat_zoom || tilted.len() > flat.len());
        assert!(tilted.len() <= MAX_TILES);
    }

    #[test]
    fn tiles_wrap_across_the_date_line() {
        let (zoom, tiles) = wanted(-17.0, 179.9, 300.0, 0.0, false);
        let n = TileKey::tiles_per_side(zoom);
        assert!(tiles.iter().any(|t| t.x == 0) && tiles.iter().any(|t| t.x == n - 1));
    }
}
