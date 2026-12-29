//! What a relief view sees of the elevation map: the tiles its rays may read, so they are
//! on the device before the first walk, and the pieces of the held ones the mesh draws
//! (`relief_mesh`).
use super::*;
use crate::terrain;
use glam::DVec3;
use globecraft_core::EARTH_RADIUS_M;
use globecraft_data::tiles::{Provider, make_key};
use std::f64::consts::PI;

/// Tiles to this zoom are too large for the bounds below: always looked into.
const ALWAYS_SEEN_ZOOM: u32 = 2;
/// The walk's `LEVEL_EDGE`: near a level's edge it may read the level on either side.
const LEVEL_EDGE: f64 = 0.02;
/// The bounding spheres' slack for the ellipsoid and the map's curved edges.
const BOUND_SLACK: f64 = 1.03;

/// Room for heights between a level and the ones it blends with or stands in for: this share
/// of a tile's range, and metres.
const ROOM_SHARE: f64 = 0.2;
const ROOM_M: f64 = 60.0;

/// Between a geodetic and a geocentric latitude, and more.
const POLE_ROOM_RAD: f64 = 0.005;

/// A view's bounds, to tell which squares of the map its rays may meet.
pub(super) struct ViewBounds {
    camera: DVec3,
    /// The surface's semi-axes squared.
    axes_squared: DVec3,
    /// The inward normals of the four planes round the view.
    sides: [DVec3; 4],
    /// No ground lies farther (world units).
    horizon: f64,
    pixel_angle: f64,
    finest: i32,
    to_world: f64,
    /// The lowest and highest the ground may lie, metres.
    ground_m: (f64, f64),
}

/// What of a square of the map a view may see: the elevation levels its rays read there,
/// coarsest and finest, and its least distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Seen {
    pub(super) coarsest: i32,
    pub(super) finest: i32,
    pub(super) nearest: f64,
}

/// The latitude's sine and cosine at `v` down the map (0 to 1).
fn latitude(v: f64) -> (f64, f64) {
    let y = PI * (1.0 - 2.0 * v);
    (y.tanh(), 1.0 / y.cosh())
}

impl ViewBounds {
    /// `None` without relief.
    pub(super) fn of(request: &RenderRequest) -> Option<Self> {
        let relief = request.cfg.terrain?;
        let camera = request.basis.c;
        let axes = request.basis.model.geometry().axes();
        let rotation = request.basis.rotation_from_view();
        let (up, forward) = super::screen_axes(&request.basis);
        let half_tan = request.basis.half_tan();
        let corner = |x: f64, y: f64| {
            rotation.x_axis * (x * request.basis.aspect_ratio() * half_tan) + up * (y * half_tan)
                - forward
        };
        // Round the view, so each plane's normal points inward.
        let corners = [
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ];
        let middle = corner(0.0, 0.0);
        let sides = std::array::from_fn(|i| {
            let normal = corners[i].cross(corners[(i + 1) % 4]).normalize();
            normal * normal.dot(middle).signum()
        });
        let to_world = relief.exaggeration() / EARTH_RADIUS_M;
        let least = axes.min_element();
        let over = |radius: f64| (radius * radius - least * least).max(0.0).sqrt();
        let top = axes.max_element() + relief.ceiling_m() * to_world;
        Some(Self {
            camera,
            axes_squared: axes * axes,
            sides,
            horizon: over(camera.length()) + over(top),
            pixel_angle: crate::pixel_angle(request.height, half_tan, &request.cfg),
            finest: relief.finest(),
            to_world,
            ground_m: (relief.floor_m(), relief.ceiling_m()),
        })
    }

    /// The surface point at a place of the map.
    fn surface(&self, (sin_lon, cos_lon): (f64, f64), (sin_lat, cos_lat): (f64, f64)) -> DVec3 {
        let normal = DVec3::new(cos_lat * cos_lon, cos_lat * sin_lon, sin_lat);
        let scaled = normal * self.axes_squared;
        scaled / normal.dot(scaled).sqrt()
    }

    /// What the view may see of the map's square (`zoom`, `x`, `y`) whose ground lies
    /// between `low_m` and `high_m`; `None` where no ray can meet it.
    pub(super) fn seen(
        &self,
        zoom: u32,
        (x, y): (u32, u32),
        (low_m, high_m): (f64, f64),
    ) -> Option<Seen> {
        let everything = Seen {
            coarsest: 0,
            finest: self.finest,
            nearest: 0.0,
        };
        if zoom <= ALWAYS_SEEN_ZOOM {
            return Some(everything);
        }
        let side = 1.0 / f64::from(1u32 << zoom);
        let lon = 2.0 * PI * ((f64::from(x) + 0.5) * side - 0.5);
        let (sin_lat, cos_lat) = latitude((f64::from(y) + 0.5) * side);
        let on_surface = self.surface(lon.sin_cos(), (sin_lat, cos_lat));
        let up = on_surface.normalize();
        let middle_m = (low_m + high_m) / 2.0;
        let middle = on_surface + up * (middle_m * self.to_world) - self.camera;
        let widest_cosine = (cos_lat + PI * side).min(1.0);
        let radius = PI * side * widest_cosine * std::f64::consts::SQRT_2 * BOUND_SLACK
            + (high_m - low_m) / 2.0 * self.to_world;
        if self.sides.iter().any(|side| side.dot(middle) < -radius) {
            return None;
        }
        let distance = middle.length();
        let nearest = (distance - radius).max(0.0);
        if nearest > self.horizon {
            return None;
        }
        let zoom_at = |distance: f64, cosine: f64| {
            let metres = (distance * EARTH_RADIUS_M * self.pixel_angle).max(0.01);
            let round = 2.0 * PI * EARTH_RADIUS_M * cosine.max(terrain::MIN_LATITUDE_COSINE);
            (round / (terrain::DEM_TILE_TEXELS * terrain::DEM_PIXELS_PER_TEXEL * metres)).log2()
        };
        let level = |zoom: f64| (zoom.floor() as i32).clamp(0, self.finest);
        let least_cosine = (cos_lat - PI * side).max(0.0);
        // Where a level takes over it blends out of the next coarser one. Past the horizon no ray
        // reads any: a large tile's far end asked for coarse levels nobody saw.
        let coarse = zoom_at((distance + radius).min(self.horizon), least_cosine);
        Some(Seen {
            coarsest: level(coarse - terrain::HEIGHT_BLEND_LEVELS - LEVEL_EDGE),
            finest: level(zoom_at(nearest, widest_cosine) + LEVEL_EDGE),
            nearest,
        })
    }

    /// The elevation tiles the view's rays may read, the nearest first. `range_m`: the lowest
    /// and highest height in a tile where that is known, which also bounds the finer ones
    /// under it (with some room): the narrower, the fewer tiles.
    pub(super) fn tiles(&self, range_m: impl Fn(TileKey) -> Option<(f64, f64)>) -> Vec<TileKey> {
        let release = globecraft_data::tiles::worlds::elevation_release();
        let mut tiles = Vec::new();
        let mut left = vec![(0u32, 0u32, 0u32, self.ground_m)];
        while let Some((zoom, x, y, over)) = left.pop() {
            let key = make_key(Provider::TerrainDem, zoom as u8, x, y, release);
            let ground_m = range_m(key).map_or(over, |range| self.with_room(range));
            let Some(seen) = self.seen(zoom, (x, y), ground_m) else {
                continue;
            };
            // The next coarser level too: slopes blend with it over a whole level (`hit_slope`).
            if (seen.coarsest - 1..=seen.finest).contains(&(zoom as i32)) && zoom > ALWAYS_SEEN_ZOOM
            {
                tiles.push((seen.nearest, zoom, key));
            }
            if (zoom as i32) < seen.finest {
                left.extend((0..4).map(|i| (zoom + 1, 2 * x + i % 2, 2 * y + i / 2, ground_m)));
            }
        }
        // As near as each other (round the camera): the coarser first.
        tiles.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        tiles.into_iter().map(|(_, _, key)| key).collect()
    }

    /// Nine points of the map's square from the camera (its corners, sides' middles and
    /// middle, row by row): a patch through them follows the globe's bend.
    pub(super) fn patch(&self, zoom: u32, (x, y): (u32, u32)) -> [DVec3; 9] {
        let side = 1.0 / f64::from(1u32 << zoom);
        let at = |c: u32, i: usize| (f64::from(c) + i as f64 / 2.0) * side;
        let lons: [_; 3] = std::array::from_fn(|i| (2.0 * PI * (at(x, i) - 0.5)).sin_cos());
        let lats: [_; 3] = std::array::from_fn(|i| latitude(at(y, i)));
        std::array::from_fn(|i| self.surface(lons[i % 3], lats[i / 3]) - self.camera)
    }

    /// A tile's heights with room for the finer levels' (their summits stand higher).
    pub(super) fn with_room(&self, (low, high): (f64, f64)) -> (f64, f64) {
        let room = ROOM_M + (high - low) * ROOM_SHARE;
        (
            (low - room).max(self.ground_m.0),
            (high + room).min(self.ground_m.1),
        )
    }

    /// Whether the view may reach over the map's end near a pole, where there are no tiles.
    pub(super) fn past_the_map(&self) -> bool {
        let limit = crate::tuning::WEB_MERCATOR_MAX_LATITUDE_DEG.to_radians();
        let latitude = (self.camera.z / self.camera.length()).asin().abs();
        latitude + self.horizon.atan() + POLE_ROOM_RAD > limit
    }
}
