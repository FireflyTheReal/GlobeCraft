//! The Web Mercator tile pyramid every tiled source shares (borders, place names,
//! roads, buildings, trees, places of interest, transport, street photos, web maps):
//! a tile's key, its bounds, and lines cut to them. It lived under the borders, where
//! it began, while fifteen other modules used it (audit 2026-12-01).
use std::f64::consts::PI;

/// A tile of the Web Mercator pyramid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct TileKey {
    pub(crate) z: u8,
    pub(crate) x: u32,
    pub(crate) y: u32,
}

/// Latitude/longitude bounds of a tile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TileBounds {
    pub(crate) south: f64,
    pub(crate) north: f64,
    pub(crate) west: f64,
    pub(crate) east: f64,
}

impl TileKey {
    pub(crate) fn tiles_per_side(z: u8) -> u32 {
        1 << z
    }
    /// The tile at `z` holding a point.
    pub(crate) fn at(z: u8, lat: f64, lon: f64) -> Self {
        let n = f64::from(Self::tiles_per_side(z));
        let lat = lat.clamp(-MAX_MERCATOR_LAT, MAX_MERCATOR_LAT).to_radians();
        let x = ((lon + 180.0) / 360.0 * n).floor();
        let y = ((1.0 - lat.tan().asinh() / PI) / 2.0 * n).floor();
        let last = n - 1.0;
        Self {
            z,
            x: x.clamp(0.0, last) as u32,
            y: y.clamp(0.0, last) as u32,
        }
    }
    /// The point of the tile at fractional tile coordinates (0..1 across, 0..1 down).
    pub(crate) fn point(self, across: f64, down: f64) -> (f64, f64) {
        let n = f64::from(Self::tiles_per_side(self.z));
        let lon = (f64::from(self.x) + across) / n * 360.0 - 180.0;
        let lat = (PI * (1.0 - 2.0 * (f64::from(self.y) + down) / n))
            .sinh()
            .atan()
            .to_degrees();
        (lat, lon)
    }
    pub(crate) fn bounds(self) -> TileBounds {
        let (north, west) = self.point(0.0, 0.0);
        let (south, east) = self.point(1.0, 1.0);
        TileBounds {
            south,
            north,
            west,
            east,
        }
    }
    pub(crate) fn parent(self) -> Option<Self> {
        (self.z > 0).then(|| Self {
            z: self.z - 1,
            x: self.x / 2,
            y: self.y / 2,
        })
    }
    pub(crate) fn children(self) -> [Self; 4] {
        let (z, x, y) = (self.z + 1, self.x * 2, self.y * 2);
        [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| Self {
            z,
            x: x + dx,
            y: y + dy,
        })
    }
}

/// Web Mercator ends here.
pub(crate) const MAX_MERCATOR_LAT: f64 = 85.051_128_78;

/// The parts of a polyline inside the bounds (Liang–Barsky per segment). Tiles
/// carry a small buffer beyond their edge; cutting every tile at its exact edge
/// leaves no stretch drawn twice by two neighbours.
pub(crate) fn clip(line: &[(f64, f64)], b: TileBounds) -> Vec<Vec<(f64, f64)>> {
    let mut parts: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut current: Vec<(f64, f64)> = Vec::new();
    for pair in line.windows(2) {
        let (a, c) = (pair[0], pair[1]);
        let (dlat, dlon) = (c.0 - a.0, c.1 - a.1);
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
        let mut inside = true;
        for (p, q) in [
            (-dlon, a.1 - b.west),
            (dlon, b.east - a.1),
            (-dlat, a.0 - b.south),
            (dlat, b.north - a.0),
        ] {
            if p == 0.0 {
                if q < 0.0 {
                    inside = false;
                    break;
                }
            } else {
                let r = q / p;
                if p < 0.0 {
                    t0 = t0.max(r);
                } else {
                    t1 = t1.min(r);
                }
                if t0 > t1 {
                    inside = false;
                    break;
                }
            }
        }
        if !inside {
            if current.len() >= 2 {
                parts.push(std::mem::take(&mut current));
            }
            current.clear();
            continue;
        }
        let start = (a.0 + dlat * t0, a.1 + dlon * t0);
        let end = (a.0 + dlat * t1, a.1 + dlon * t1);
        if current.last() != Some(&start) {
            if current.len() >= 2 {
                parts.push(std::mem::take(&mut current));
            }
            current.clear();
            current.push(start);
        }
        current.push(end);
        if t1 < 1.0 {
            // Left the bounds inside this segment.
            parts.push(std::mem::take(&mut current));
        }
    }
    if current.len() >= 2 {
        parts.push(current);
    }
    parts.retain(|part| part.len() >= 2 && part.windows(2).any(|w| w[0] != w[1]));
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_keys_round_trip_and_nest() {
        let key = TileKey::at(11, 49.0, 8.4);
        let b = key.bounds();
        assert!(b.south <= 49.0 && 49.0 < b.north && b.west <= 8.4 && 8.4 < b.east);
        assert_eq!(key.children().map(|c| c.parent()), [Some(key); 4]);
        assert_eq!(TileKey::at(0, 10.0, 10.0), TileKey { z: 0, x: 0, y: 0 });
        let world = TileKey { z: 0, x: 0, y: 0 }.bounds();
        assert!((world.north - MAX_MERCATOR_LAT).abs() < 1e-6 && world.west == -180.0);
    }

    #[test]
    fn clipping_keeps_inside_parts_and_cuts_at_the_edge() {
        let b = TileBounds {
            south: 0.0,
            north: 1.0,
            west: 0.0,
            east: 1.0,
        };
        let parts = clip(
            &[(0.5, -1.0), (0.5, 0.5), (2.0, 0.5), (0.5, 0.8), (0.5, 0.9)],
            b,
        );
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0], vec![(0.5, 0.0), (0.5, 0.5), (1.0, 0.5)]);
        let (lat, lon) = parts[1][0];
        assert!((lat - 1.0).abs() < 1e-12 && (lon - 0.7).abs() < 1e-12);
        assert_eq!(parts[1][1..], [(0.5, 0.8), (0.5, 0.9)]);
        assert!(clip(&[(2.0, 2.0), (3.0, 3.0)], b).is_empty());
    }
}
