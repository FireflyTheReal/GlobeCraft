//! Relief past Web Mercator's limit (85.05°), where no elevation tile reaches: the
//! polar caps' heights from the global height map (NOAA ETOPO 2022, a 5′ grid,
//! `globecraft_data::tiles::global_heights`), resampled once per cap into a square
//! of the azimuthal equidistant projection around the pole, and marched as the tiles
//! are: down the blocks' maxima while the ray is above them, then cell by cell to the
//! ground. Without the height map (not downloaded yet) the relief eases down to the
//! surface past the limit as before (`polar_fade`).
//!
//! Before (2026-12-13) Antarctica's relief stopped at about 85° S (Julien, 12 Dec):
//! the land to the pole was the globe's smooth surface.
use super::*;
use std::sync::OnceLock;

/// Texels per side of a cap's square: about 2.2 km each, a quarter of the height
/// map's cells (9.3 km north to south), so the bilinear resampling keeps them.
const CAP_TEXELS: usize = 512;
/// Half the square's side, as an angle from the pole: a little past the cap's edge
/// (4.95° from the pole), so the cells along that edge have heights all round.
const CAP_HALF_EXTENT_RAD: f64 = 5.0 * PI / 180.0;
/// The march across a block of the maxima reads the ray's way across the square
/// at the block's start; over this many texels it measures again (the ray's track
/// bends in the projection).
const MAX_STEP_TEXELS: f64 = 32.0;

/// Both caps' heights, ready to march.
pub(crate) struct Caps {
    north: Elevation,
    south: Elevation,
}

/// The caps made from the height map once it is on disk (the map never changes in
/// a session): `None` until then.
static CAPS: OnceLock<Caps> = OnceLock::new();
/// Those of the other worlds, by their index.
static OTHER_WORLDS: [OnceLock<Caps>; 32] = [const { OnceLock::new() }; 32];

/// Puts made-up caps in place of the height map's for the whole process (the
/// `terrain_views` probe's polar views; never in tests that run with others).
#[cfg(test)]
pub(crate) fn install(caps: Caps) {
    let _ = CAPS.set(caps);
}

pub(crate) fn shared() -> Option<&'static Caps> {
    let world = globecraft_core::body::shown();
    if world != globecraft_core::body::Body::Earth {
        let caps = &OTHER_WORLDS[usize::from(world.index()) % OTHER_WORLDS.len()];
        if let Some(caps) = caps.get() {
            return Some(caps);
        }
        let grid = globecraft_data::tiles::global_heights::grid()?;
        return Some(caps.get_or_init(|| Caps::from_fn(|lat, lon| grid.height_m(lat, lon))));
    }
    if let Some(caps) = CAPS.get() {
        return Some(caps);
    }
    let grid = globecraft_data::tiles::global_heights::grid()?;
    Some(CAPS.get_or_init(|| Caps::from_fn(|lat, lon| grid.height_m(lat, lon))))
}

/// Whether a batch has asked for the caps yet (`Local::polar_heights`): asked once
/// per batch, at its first ray past the limit.
#[derive(Clone, Copy, Default)]
pub(crate) enum PolarHeights {
    #[default]
    Unasked,
    Known(Option<&'static Caps>),
}

impl PolarHeights {
    pub(crate) fn get(&mut self) -> Option<&'static Caps> {
        match *self {
            Self::Known(caps) => caps,
            Self::Unasked => {
                let caps = shared();
                *self = Self::Known(caps);
                caps
            }
        }
    }
}

impl Caps {
    /// Caps with the heights `height(latitude°, longitude°)` gives (metres).
    pub(crate) fn from_fn(height: impl Fn(f64, f64) -> f32) -> Self {
        let cap = |sign: f64| {
            let half = CAP_TEXELS as f64 / 2.0;
            let heights = (0..CAP_TEXELS * CAP_TEXELS)
                .map(|i| {
                    let px = ((i % CAP_TEXELS) as f64 + 0.5) / half - 1.0;
                    let py = ((i / CAP_TEXELS) as f64 + 0.5) / half - 1.0;
                    let (px, py) = (px * CAP_HALF_EXTENT_RAD, py * CAP_HALF_EXTENT_RAD);
                    let from_pole = px.hypot(py);
                    let lat = sign * (90.0 - from_pole.to_degrees());
                    height(lat, py.atan2(px).to_degrees())
                })
                .collect();
            Elevation::from_heights(CAP_TEXELS, heights)
        };
        Self {
            north: cap(1.0),
            south: cap(-1.0),
        }
    }
    fn cap(&self, north: bool) -> &Elevation {
        if north { &self.north } else { &self.south }
    }
}

/// One texel's width, in world units (Earth radii).
fn texel_world() -> f64 {
    2.0 * CAP_HALF_EXTENT_RAD / CAP_TEXELS as f64
}

/// Texel coordinates of `point` in its cap's square: the angle from the pole along
/// the meridian, scaled.
fn texel(point: DVec3, q: DVec3) -> (f64, f64) {
    let n = point * q;
    let across = n.x.hypot(n.y);
    let from_pole = across.atan2(n.z.abs());
    let scale = if across > 0.0 {
        from_pole / across
    } else {
        0.0
    };
    let half = CAP_TEXELS as f64 / 2.0;
    (
        (n.x * scale / CAP_HALF_EXTENT_RAD + 1.0) * half,
        (n.y * scale / CAP_HALF_EXTENT_RAD + 1.0) * half,
    )
}

/// How far past the limit the geodetic normal at `point` lies: positive inside a
/// cap. Tiles are found by the normal's latitude (`mercator_uv`), so the cap begins
/// where they end.
fn past(point: DVec3, q: DVec3, sine: f64) -> f64 {
    let n = point * q;
    (1.0 - sine * sine) * n.z * n.z - sine * sine * (n.x * n.x + n.y * n.y)
}

fn limit_sine() -> f64 {
    WEB_MERCATOR_MAX_LATITUDE_DEG.to_radians().sin()
}

/// Whether `point` is past Web Mercator's limit, in a polar cap.
pub(super) fn past_limit(point: DVec3, q: DVec3) -> bool {
    past(point, q, limit_sine()) > 0.0
}

/// Where along `origin + direction·t`, after `from` (inside a cap), the ray leaves
/// it: the cap's edge is a cone of the normals, a quadric in the ray's points.
fn exit(origin: DVec3, direction: DVec3, q: DVec3, from: f64) -> f64 {
    let s2 = limit_sine().powi(2);
    let (a, b) = (origin * q, direction * q);
    let alpha = (1.0 - s2) * b.z * b.z - s2 * (b.x * b.x + b.y * b.y);
    let beta = (1.0 - s2) * a.z * b.z - s2 * (a.x * b.x + a.y * b.y);
    let gamma = past(origin, q, limit_sine());
    let roots = if alpha.abs() < 1e-18 {
        if beta == 0.0 {
            return f64::INFINITY;
        }
        [-gamma / (2.0 * beta), f64::NEG_INFINITY]
    } else {
        let disc = beta * beta - alpha * gamma;
        if disc < 0.0 {
            return f64::INFINITY;
        }
        let root = disc.sqrt();
        [(-beta - root) / alpha, (-beta + root) / alpha]
    };
    roots
        .into_iter()
        .filter(|&r| r > from)
        .fold(f64::INFINITY, f64::min)
}

/// What the march across a cap found.
pub(super) enum CapWalk {
    /// The ground (or, toward the sun, that it is hidden).
    Met(March),
    /// The ray left the cap here, above the ground: the tiles' march goes on.
    Left(f64),
    /// The ray ended (at its end, under the floor, or out of steps).
    Ended,
}

/// Marches `ray` from `from` (in a cap, `start` where the whole march began) until it
/// meets the cap's ground, leaves the cap or reaches `end`.
#[allow(clippy::too_many_arguments)]
pub(super) fn walk(
    caps: &Caps,
    ray: &rays::RaySample,
    from: f64,
    end: f64,
    start: f64,
    origin: DVec3,
    geometry: SurfaceGeometry,
    terrain: TerrainCfg,
    mut margin: Option<&mut SunMargin>,
) -> CapWalk {
    let direction = ray.direction;
    let q = geometry.inverse_axes_squared();
    let to_world = terrain.exaggeration / EARTH_RADIUS_M;
    let floor_m = terrain.floor_m as f32;
    let floor = terrain.floor_m * to_world;
    let elevation = caps.cap((origin + direction * from).z > 0.0);
    let leave = exit(origin, direction, q, from);
    let stop = end.min(leave);
    let probe = texel_world() / 4.0;
    let last = (CAP_TEXELS - 1) as f64;
    let ground_m = |point: DVec3| {
        let (x, y) = texel(point, q);
        elevation.height_m(x, y).max(floor_m)
    };
    let mut t = from;
    let mut above: Option<(f64, f64)> = None;
    let mut start_level = usize::MAX;
    for _ in 0..MAX_MARCH_STEPS {
        #[cfg(test)]
        COUNTS.with(|c| c.set((c.get().0 + 1, c.get().1)));
        if t >= stop {
            return if leave < end {
                CapWalk::Left(t)
            } else {
                CapWalk::Ended
            };
        }
        let point = origin + direction * t;
        let height = height_above(point, q);
        if height <= floor.min(0.0) {
            return CapWalk::Ended;
        }
        let (x, y) = texel(point, q);
        let (x, y) = (x.clamp(0.0, last), y.clamp(0.0, last));
        // The ray's way across the square and up or down, measured a little ahead.
        let ahead = origin + direction * (t + probe);
        let (x2, y2) = texel(ahead, q);
        let (vx, vy) = ((x2 - x) / probe, (y2 - y) / probe);
        let climb = (height_above(ahead, q) - height) / probe;
        let speed = vx.hypot(vy).max(1e-12);
        let nudge = (BLOCK_EXIT_TEXELS / speed).min(MAX_NUDGE);
        let (ix, iy) = (x as usize, y as usize);
        let mut clear = None;
        for level in (0..=elevation.top_level().min(start_level)).rev() {
            let (bx, by) = (ix >> level, iy >> level);
            let top = f64::from(elevation.block_max_m(level, bx, by).max(floor_m)) * to_world;
            if height > top {
                clear = Some((level, bx, by, top));
                break;
            }
        }
        if let Some((level, bx, by, top)) = clear {
            let block = (1usize << level) as f64;
            let mut step = block_exit(x - bx as f64 * block, y - by as f64 * block, block, vx, vy)
                .min(MAX_STEP_TEXELS / speed);
            if climb < 0.0 {
                step = step.min((height - top) / -climb);
            }
            above = Some((t, height - top));
            t += step + nudge;
            start_level = level + 1;
            continue;
        }
        let ground = f64::from(ground_m(point)) * to_world;
        if height <= ground {
            if margin.is_some() {
                return CapWalk::Met(March::Hit(*ray, Slope::FLAT));
            }
            let clearance = |t: f64| {
                let point = origin + direction * t;
                height_above(point, q) - f64::from(ground_m(point)) * to_world
            };
            let t = refine(above, t, height - ground, clearance);
            let point = origin + direction * t;
            let normal = geometry.normal(point).normalize();
            return CapWalk::Met(March::Hit(
                rays::RaySample {
                    distance: t,
                    point,
                    normal,
                    incidence: (-direction.dot(normal)).max(0.0),
                    ..*ray
                },
                cap_slope(elevation, point, q, to_world),
            ));
        }
        above = Some((t, height - ground));
        if let Some(margin) = margin.as_deref_mut() {
            margin.observe(
                height - ground,
                t - start,
                texel_world(),
                terrain.exaggeration,
            );
        }
        // To the edge of the heights' bilinear cell, or down to the ground's height.
        let (cx, cy) = (x - 0.5, y - 0.5);
        let mut step = block_exit(cx - cx.floor(), cy - cy.floor(), 1.0, vx, vy);
        if climb < 0.0 {
            step = step.min((height - ground) / -climb);
        }
        t += step + nudge;
        start_level = 1;
    }
    CapWalk::Ended
}

/// The cap's slope at `point`, east and north.
fn cap_slope(elevation: &Elevation, point: DVec3, q: DVec3, to_world: f64) -> Slope {
    let (x, y) = texel(point, q);
    let (dx, dy) = elevation.slopes_m(x, y);
    let run_m = texel_world() * EARTH_RADIUS_M;
    // Rise over run along the square's axes (`slopes_m`'s second is toward lower rows).
    let (gx, gy) = (
        f64::from(dx) / (2.0 * run_m),
        -f64::from(dy) / (2.0 * run_m),
    );
    let across = point.x.hypot(point.y);
    let (cos, sin) = if across > 0.0 {
        (point.x / across, point.y / across)
    } else {
        (1.0, 0.0)
    };
    // Away from the pole is south in the north and north in the south.
    let outward = gx * cos + gy * sin;
    let east = -gx * sin + gy * cos;
    let north = if point.z > 0.0 { -outward } else { outward };
    let exaggeration = to_world * EARTH_RADIUS_M;
    Slope {
        east: (east * exaggeration).clamp(-MAX_SLOPE, MAX_SLOPE),
        north: (north * exaggeration).clamp(-MAX_SLOPE, MAX_SLOPE),
    }
}

/// The height (metres, before exaggeration) the caps give at a latitude and
/// longitude, for the tests.
#[cfg(test)]
pub(crate) fn height_at(caps: &Caps, lat: f64, lon: f64) -> f32 {
    let (lat_r, lon_r) = (lat.to_radians(), lon.to_radians());
    let point = DVec3::new(
        lat_r.cos() * lon_r.cos(),
        lat_r.cos() * lon_r.sin(),
        lat_r.sin(),
    );
    let (x, y) = texel(point, DVec3::ONE);
    caps.cap(lat > 0.0).height_m(x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plateau 3,000 m high south of 86° S with a 1,000 m hill at the pole's 0°
    /// side, and the Arctic Ocean 4,000 m deep.
    fn caps() -> Caps {
        Caps::from_fn(|lat, lon| {
            if lat > 0.0 {
                -4_000.0
            } else if lat < -86.0 {
                let hill = if (lat + 88.0).abs() < 0.5 && lon.abs() < 10.0 {
                    1_000.0
                } else {
                    0.0
                };
                3_000.0 + hill
            } else {
                500.0
            }
        })
    }

    #[test]
    fn the_square_holds_the_heights_where_they_lie() {
        let caps = caps();
        assert!((height_at(&caps, -89.5, 123.0) - 3_000.0).abs() < 1.0);
        assert!((height_at(&caps, -88.0, 2.0) - 4_000.0).abs() < 1.0);
        assert!((height_at(&caps, -88.0, 180.0) - 3_000.0).abs() < 1.0);
        assert!((height_at(&caps, -85.2, 40.0) - 500.0).abs() < 1.0);
        assert!((height_at(&caps, 87.0, -60.0) + 4_000.0).abs() < 1.0);
    }

    #[test]
    fn the_cap_begins_where_the_tiles_end_and_rays_leave_it_there() {
        let q = DVec3::ONE;
        let at = |lat: f64| {
            let lat = lat.to_radians();
            DVec3::new(lat.cos(), 0.0, lat.sin())
        };
        assert!(past_limit(at(-85.1), q) && past_limit(at(89.0), q));
        assert!(!past_limit(at(-85.0), q) && !past_limit(at(0.0), q));
        // A ray along the surface from 87° S toward the equator leaves at the limit.
        let origin = at(-87.0);
        let direction = (at(-80.0) - origin).normalize();
        let t = exit(origin, direction, q, 0.0);
        let latitude = (origin + direction * t).normalize().z.asin().to_degrees();
        assert!(
            (latitude + WEB_MERCATOR_MAX_LATITUDE_DEG).abs() < 1e-6,
            "{latitude}"
        );
        // Straight down the axis it leaves the cap only at the Earth's centre.
        assert!((exit(DVec3::Z * 1.1, -DVec3::Z, q, 0.0) - 1.1).abs() < 1e-6);
    }

    /// A ray from 0.002 Earth radii above `up` straight down to the surface.
    fn straight_down(up: DVec3) -> rays::RaySample {
        rays::RaySample {
            direction: -up,
            camera_dot: -1.002,
            discriminant: 1.0,
            distance: 0.002,
            point: up,
            normal: up,
            incidence: 1.0,
        }
    }

    #[test]
    fn a_ray_meets_the_plateau_at_its_height_and_slopes_face_the_right_way() {
        let caps = caps();
        let geometry = SurfaceGeometry::Sphere {
            radius_km: globecraft_core::EARTH_RADIUS_KM,
        };
        let terrain = TerrainCfg::new(1.0, 1.0);
        let down = |lat: f64, lon: f64| {
            let (lat, lon) = (lat.to_radians(), lon.to_radians());
            let up = DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
            let origin = up * 1.002;
            let ray = straight_down(up);
            walk(
                &caps, &ray, 0.0, 0.002, 0.0, origin, geometry, terrain, None,
            )
        };
        // Straight down at 89° S: the ground stands 3,000 m up.
        let CapWalk::Met(March::Hit(hit, slope)) = down(-89.0, 45.0) else {
            panic!("no ground at 89° S");
        };
        let height_m = (hit.point.length() - 1.0) * EARTH_RADIUS_M;
        assert!((height_m - 3_000.0).abs() < 2.0, "{height_m}");
        assert!(slope.east.abs() < 1e-6 && slope.north.abs() < 1e-6);
        // On the hill's southern flank (toward the pole) the ground rises northward;
        // on its eastern flank it falls eastward.
        let CapWalk::Met(March::Hit(_, south)) = down(-88.48, 0.0) else {
            panic!("no ground on the hill");
        };
        assert!(south.north > 0.0, "{south:?}");
        let CapWalk::Met(March::Hit(_, flank)) = down(-88.0, 9.95) else {
            panic!("no ground on the hill");
        };
        assert!(flank.east < 0.0, "{flank:?}");
        // The Arctic Ocean is at sea level without the Seafloor, at its depth with it.
        assert!(matches!(down(88.0, 0.0), CapWalk::Ended));
        let deep = TerrainCfg::new(1.0, 1.0).with_seafloor();
        let lat = 88f64.to_radians();
        let up = DVec3::new(lat.cos(), 0.0, lat.sin());
        let ray = straight_down(up);
        let CapWalk::Met(March::Hit(hit, _)) = walk(
            &caps,
            &ray,
            0.0,
            0.01,
            0.0,
            up * 1.002,
            geometry,
            deep,
            None,
        ) else {
            panic!("no sea floor");
        };
        let depth_m = (hit.point.length() - 1.0) * EARTH_RADIUS_M;
        assert!((depth_m + 4_000.0).abs() < 2.0, "{depth_m}");
    }

    #[test]
    fn the_hill_hides_a_low_sun_behind_it() {
        let caps = caps();
        let geometry = SurfaceGeometry::Sphere {
            radius_km: globecraft_core::EARTH_RADIUS_KM,
        };
        let terrain = TerrainCfg::new(1.0, 1.0);
        let at = |lat: f64, lon: f64, height_m: f64| {
            let (lat, lon) = (lat.to_radians(), lon.to_radians());
            DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin())
                * (1.0 + height_m / EARTH_RADIUS_M)
        };
        // From the plateau 20 m up at 89° S, 0°, toward the sun just over the hill's
        // top (88° S, 4,000 m) or high over it.
        let origin = at(-89.0, 0.0, 3_020.0);
        let sun_seen = |toward: DVec3| {
            let direction = (toward - origin).normalize();
            let ray = rays::RaySample {
                direction,
                ..straight_down(origin.normalize())
            };
            let mut margin = SunMargin::new(20.0 / EARTH_RADIUS_M);
            let walked = walk(
                &caps,
                &ray,
                0.0,
                0.05,
                0.0,
                origin,
                geometry,
                terrain,
                Some(&mut margin),
            );
            !matches!(walked, CapWalk::Met(_)) && margin.light() > 0.5
        };
        assert!(!sun_seen(at(-87.9, 0.0, 3_900.0)));
        assert!(sun_seen(at(-87.9, 0.0, 30_000.0)));
    }
}
