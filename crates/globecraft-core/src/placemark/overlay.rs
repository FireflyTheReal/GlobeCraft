//! Pictures laid on the ground (E5, KML `GroundOverlay`): four corners and where the
//! picture is. The picture is stretched between the corners in latitude and
//! longitude, as Google Earth does.

/// A picture on the ground.
#[derive(Clone, Debug, PartialEq)]
pub struct GroundOverlay {
    pub name: String,
    pub desc: String,
    /// Where the picture is: a file's path, a web address (`http(s)://`), or inside
    /// a KMZ the archive's path, `#` and the entry's name.
    pub href: String,
    /// The corners (latitude, longitude in degrees) in `gx:LatLonQuad`'s order: lower
    /// left, lower right, upper right, upper left of the picture.
    pub corners: [(f64, f64); 4],
    /// How much of the picture shows (0 … 1).
    pub opacity: f32,
}

/// How an overlay's `href` inside a KMZ is told (any letter case): the archive's
/// extension, then `#` and the entry's name.
pub const KMZ_ENTRY_MARK: &str = ".kmz#";

/// Below this a quadratic's leading term counts as none (degrees squared).
const FLAT_QUAD_DEG2: f64 = 1e-12;
/// A picture's centre is kept this far from the poles when moved (degrees).
const MAX_CENTRE_LAT_DEG: f64 = 89.0;
/// How far past the picture's edge a point still counts as on it (of its side).
const EDGE_SLACK: f64 = 1e-9;

impl GroundOverlay {
    /// The corners of `LatLonBox` (degrees): its north, south, east and west edges,
    /// turned `rotation` degrees counter-clockwise about its centre.
    pub fn box_corners(
        north: f64,
        south: f64,
        east: f64,
        west: f64,
        rotation: f64,
    ) -> [(f64, f64); 4] {
        // A box over the antimeridian has its east edge west of its west edge.
        let east = if east < west { east + 360.0 } else { east };
        let (lat0, lon0) = ((north + south) / 2.0, (east + west) / 2.0);
        let (sin, cos) = rotation.to_radians().sin_cos();
        [(south, west), (south, east), (north, east), (north, west)].map(|(lat, lon)| {
            let (x, y) = (lon - lon0, lat - lat0);
            let lon = lon0 + x * cos - y * sin;
            (
                lat0 + x * sin + y * cos,
                (lon + 180.0).rem_euclid(360.0) - 180.0,
            )
        })
    }

    /// The corners with their longitudes on the side of the first corner's (an overlay
    /// over the antimeridian stays one piece).
    fn unwrapped(&self) -> [(f64, f64); 4] {
        let lon0 = self.corners[0].1;
        self.corners
            .map(|(lat, lon)| (lat, lon0 + (lon - lon0 + 180.0).rem_euclid(360.0) - 180.0))
    }

    /// The south, north, west and east bounds of the corners (the west and east as
    /// unwrapped from the first corner's longitude).
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        self.unwrapped().iter().fold(
            (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
            |(s, n, w, e), &(lat, lon)| (s.min(lat), n.max(lat), w.min(lon), e.max(lon)),
        )
    }

    /// The middle of the corners (latitude, longitude in degrees).
    pub fn centre(&self) -> (f64, f64) {
        let corners = self.unwrapped();
        let lat = corners.iter().map(|c| c.0).sum::<f64>() / 4.0;
        let lon = corners.iter().map(|c| c.1).sum::<f64>() / 4.0;
        (lat, (lon + 180.0).rem_euclid(360.0) - 180.0)
    }

    /// `(lat, lon)` east and north of the centre (kilometres, flat about the centre).
    pub fn offset_km(&self, lat: f64, lon: f64) -> (f64, f64) {
        let (lat0, lon0) = self.centre();
        let east = (lon - lon0 + 180.0).rem_euclid(360.0) - 180.0;
        (
            east * crate::KM_PER_DEGREE * lat0.to_radians().cos(),
            (lat - lat0) * crate::KM_PER_DEGREE,
        )
    }

    /// The picture moved to have its centre at `centre`, made `scale` times as large
    /// and turned `rotate_deg` counter-clockwise, keeping its shape on the ground.
    pub fn transformed(&self, centre: (f64, f64), scale: f64, rotate_deg: f64) -> Self {
        let (sin, cos) = rotate_deg.to_radians().sin_cos();
        let (lat0, lon0) = centre;
        let lat0 = lat0.clamp(-MAX_CENTRE_LAT_DEG, MAX_CENTRE_LAT_DEG);
        let km_per_lon = crate::KM_PER_DEGREE * lat0.to_radians().cos();
        let corners = self.corners.map(|(lat, lon)| {
            let (x, y) = self.offset_km(lat, lon);
            let (x, y) = ((x * cos - y * sin) * scale, (x * sin + y * cos) * scale);
            let lat = (lat0 + y / crate::KM_PER_DEGREE).clamp(-90.0, 90.0);
            (
                lat,
                (lon0 + x / km_per_lon + 180.0).rem_euclid(360.0) - 180.0,
            )
        });
        Self {
            corners,
            ..self.clone()
        }
    }

    /// Where `(lat, lon)` falls on the picture: `(u, v)` from its left and top edges
    /// (0 … 1), or `None` off it. The inverse of the bilinear stretch between the
    /// corners.
    pub fn picture_at(&self, lat: f64, lon: f64) -> Option<(f64, f64)> {
        let [a, b, c, d] = self.unwrapped().map(|(lat, lon)| (lon, lat));
        let lon = a.0 + (lon - a.0 + 180.0).rem_euclid(360.0) - 180.0;
        let cross = |p: (f64, f64), q: (f64, f64)| p.0 * q.1 - p.1 * q.0;
        let e = (b.0 - a.0, b.1 - a.1);
        let f = (d.0 - a.0, d.1 - a.1);
        let g = (a.0 - b.0 + c.0 - d.0, a.1 - b.1 + c.1 - d.1);
        let h = (lon - a.0, lat - a.1);
        let (k2, k1, k0) = (cross(g, f), cross(e, f) + cross(h, g), cross(h, e));
        let s_for = |t: f64| {
            let (x, y) = (e.0 + g.0 * t, e.1 + g.1 * t);
            if x.abs() > y.abs() {
                (h.0 - f.0 * t) / x
            } else {
                (h.1 - f.1 * t) / y
            }
        };
        let inside = |v: f64| (-EDGE_SLACK..=1.0 + EDGE_SLACK).contains(&v);
        let candidates = if k2.abs() < FLAT_QUAD_DEG2 {
            [-k0 / k1, f64::NAN]
        } else {
            let w = k1 * k1 - 4.0 * k0 * k2;
            if w < 0.0 {
                return None;
            }
            let w = w.sqrt();
            [(-k1 - w) / (2.0 * k2), (-k1 + w) / (2.0 * k2)]
        };
        candidates.into_iter().find_map(|t| {
            let s = s_for(t);
            (inside(t) && inside(s)).then(|| (s.clamp(0.0, 1.0), 1.0 - t.clamp(0.0, 1.0)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlay(corners: [(f64, f64); 4]) -> GroundOverlay {
        GroundOverlay {
            name: String::new(),
            desc: String::new(),
            href: String::new(),
            corners,
            opacity: 1.0,
        }
    }

    /// Where the bilinear stretch puts the picture's `(u, v)`.
    fn forward(o: &GroundOverlay, u: f64, v: f64) -> (f64, f64) {
        let [a, b, c, d] = o.unwrapped();
        let (s, t) = (u, 1.0 - v);
        let mix = |i: fn(&(f64, f64)) -> f64| {
            (1.0 - s) * (1.0 - t) * i(&a)
                + s * (1.0 - t) * i(&b)
                + s * t * i(&c)
                + (1.0 - s) * t * i(&d)
        };
        (mix(|p| p.0), mix(|p| p.1))
    }

    #[test]
    fn a_point_of_the_picture_is_found_where_the_corners_stretch_it() {
        let quads = [
            GroundOverlay::box_corners(48.0, 47.0, 9.0, 7.0, 0.0),
            GroundOverlay::box_corners(48.0, 47.0, 9.0, 7.0, 30.0),
            [(10.0, 20.0), (10.5, 23.0), (12.0, 22.0), (11.8, 19.5)],
            // Over the antimeridian.
            GroundOverlay::box_corners(-40.0, -45.0, -178.0, 176.0, 10.0),
        ];
        for corners in quads {
            let o = overlay(corners);
            for (u, v) in [(0.0, 0.0), (0.25, 0.75), (0.5, 0.5), (0.9, 0.1), (1.0, 1.0)] {
                let (lat, lon) = forward(&o, u, v);
                let (found_u, found_v) = o.picture_at(lat, lon).expect("on the picture");
                assert!(
                    (found_u - u).abs() < 1e-6 && (found_v - v).abs() < 1e-6,
                    "{corners:?} {u} {v}"
                );
            }
            let (lat, lon) = forward(&o, 1.2, 0.5);
            assert_eq!(o.picture_at(lat, lon), None);
        }
    }

    #[test]
    fn a_picture_moves_scales_and_turns_keeping_its_shape() {
        let o = overlay(GroundOverlay::box_corners(48.0, 47.0, 9.0, 7.0, 0.0));
        let (lat, lon) = o.centre();
        assert!((lat - 47.5).abs() < 1e-9 && (lon - 8.0).abs() < 1e-9);
        let side = |o: &GroundOverlay, i: usize, j: usize| {
            let (a, b) = (o.corners[i], o.corners[j]);
            let (ax, ay) = o.offset_km(a.0, a.1);
            let (bx, by) = o.offset_km(b.0, b.1);
            (ax - bx).hypot(ay - by)
        };
        let (wide, tall) = (side(&o, 0, 1), side(&o, 1, 2));
        let moved = o.transformed((60.0, -170.0), 2.0, 90.0);
        let (lat, lon) = moved.centre();
        assert!(
            (lat - 60.0).abs() < 1e-6 && (lon + 170.0).abs() < 1e-6,
            "{lat} {lon}"
        );
        assert!((side(&moved, 0, 1) - 2.0 * wide).abs() < 0.05 * wide);
        assert!((side(&moved, 1, 2) - 2.0 * tall).abs() < 0.05 * tall);
        // Turned a quarter: the lower edge now runs north.
        let (x0, y0) = moved.offset_km(moved.corners[0].0, moved.corners[0].1);
        let (x1, y1) = moved.offset_km(moved.corners[1].0, moved.corners[1].1);
        assert!((x1 - x0).abs() < 1.0 && y1 > y0, "{x0} {y0} {x1} {y1}");
        // Over the antimeridian it stays one piece.
        let over = o.transformed((0.0, 179.9), 1.0, 0.0);
        assert!(
            over.bounds().3 - over.bounds().2 < 3.0,
            "{:?}",
            over.bounds()
        );
    }

    #[test]
    fn a_turned_box_keeps_its_centre_and_turns_counter_clockwise() {
        let [ll, lr, ur, ul] = GroundOverlay::box_corners(1.0, -1.0, 1.0, -1.0, 90.0);
        let near =
            |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).abs() < 1e-9 && (p.1 - q.1).abs() < 1e-9;
        // The lower left corner (south west) goes to the south east.
        assert!(
            near(ll, (-1.0, 1.0)) && near(lr, (1.0, 1.0)),
            "{ll:?} {lr:?}"
        );
        assert!(
            near(ur, (1.0, -1.0)) && near(ul, (-1.0, -1.0)),
            "{ur:?} {ul:?}"
        );
    }
}
