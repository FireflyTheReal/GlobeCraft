//! Country outlines a regional source's heights are trusted inside (`outline` in
//! `sources.json`): IGN's RGE ALTI answers over all of its box, but outside France
//! with a coarse fill (blocks some 50 m across, every other column repeated) that
//! replaced the finer heights Mapterhorn has there: in Baden-Württemberg the relief
//! showed its detail, then turned into a grid of steps once IGN's tiles came (Julien,
//! 13 Dec 2026). Texels outside the outline count as having no height, so the fill
//! never lays over the base and the source fades out at the border.
//!
//! The outlines are Natural Earth's 1:10m countries (public domain), outer rings
//! simplified to 0.002° (about 200 m).
use std::collections::HashMap;
use std::sync::LazyLock;

/// An outline's rings, each a list of longitude and latitude pairs.
type Rings = Vec<Vec<(f64, f64)>>;

/// Every outline by name.
static OUTLINES: LazyLock<HashMap<&'static str, Rings>> =
    LazyLock::new(|| HashMap::from([("france", rings(include_str!("outlines/france.json")))]));

/// An outline file's rings (`{"rings": [[lon, lat, lon, lat, …], …]}`).
fn rings(json: &str) -> Rings {
    let parsed: serde_json::Value = serde_json::from_str(json).expect("outline JSON");
    parsed["rings"]
        .as_array()
        .expect("outline rings")
        .iter()
        .map(|ring| {
            let flat: Vec<f64> = ring
                .as_array()
                .expect("outline ring")
                .iter()
                .filter_map(serde_json::Value::as_f64)
                .collect();
            flat.chunks_exact(2).map(|p| (p[0], p[1])).collect()
        })
        .collect()
}

/// Whether an outline of this name exists (the sources' test).
#[cfg(test)]
pub(super) fn known(name: &str) -> bool {
    OUTLINES.contains_key(name)
}

/// Whether outline `name` holds some of tile `z/x/y`, looked at on a grid of points
/// across it. An unknown name holds everything.
pub(super) fn reaches(name: &str, tile: (u8, u32, u32)) -> bool {
    const SIDE: usize = 32;
    let mut heights = [0.0f32; SIDE * SIDE];
    keep_inside(name, tile, SIDE, &mut heights);
    heights.iter().any(|height| height.is_finite())
}

/// Sets the texels of tile `z/x/y` (`side` × `side`, rows from the north) outside
/// outline `name` to no height. Unknown names change nothing.
pub(super) fn keep_inside(name: &str, (z, x, y): (u8, u32, u32), side: usize, heights: &mut [f32]) {
    let Some(rings) = OUTLINES.get(name) else {
        return;
    };
    let n = f64::from(1u32 << z);
    // The texel centres' longitudes (a column's) and latitudes (a row's).
    let lon = |col: usize| (f64::from(x) + (col as f64 + 0.5) / side as f64) / n * 360.0 - 180.0;
    let lat = |row: usize| {
        let v = (f64::from(y) + (row as f64 + 0.5) / side as f64) / n;
        (std::f64::consts::PI * (1.0 - 2.0 * v))
            .sinh()
            .atan()
            .to_degrees()
    };
    let (west, east) = (lon(0), lon(side - 1));
    let (north, south) = (lat(0), lat(side - 1));
    // The edges that reach the tile's rows; the others cannot cross them.
    let edges: Vec<((f64, f64), (f64, f64))> = rings
        .iter()
        .flat_map(|ring| {
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .map(|(a, b)| (*a, *b))
        })
        .filter(|((_, y1), (_, y2))| y1.max(*y2) >= south && y1.min(*y2) <= north)
        .collect();
    let mut crossings = Vec::new();
    for row in 0..side {
        let at = lat(row);
        // Where the row's latitude crosses the outline (even-odd: inside between pairs).
        crossings.clear();
        for &((x1, y1), (x2, y2)) in &edges {
            if (y1 > at) != (y2 > at) {
                crossings.push(x1 + (at - y1) * (x2 - x1) / (y2 - y1));
            }
        }
        crossings.sort_by(f64::total_cmp);
        let line = &mut heights[row * side..(row + 1) * side];
        if crossings.iter().all(|&c| c < west) || crossings.iter().all(|&c| c > east) {
            // No crossing inside the row's span: all in or all out, by how many lie west.
            let inside = crossings.iter().filter(|&&c| c < west).count() % 2 == 1;
            if !inside {
                line.fill(f32::NAN);
            }
            continue;
        }
        for (col, height) in line.iter_mut().enumerate() {
            let at = lon(col);
            let west_of = crossings.partition_point(|&c| c < at);
            if west_of % 2 == 0 {
                *height = f32::NAN;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The zoom-`z` tile holding a point, and the texel there.
    fn texel_of(lat: f64, lon: f64, z: u8, side: usize) -> ((u8, u32, u32), usize) {
        let n = f64::from(1u32 << z);
        let fx = (lon + 180.0) / 360.0 * n;
        let fy = (1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * n;
        let (x, y) = (fx.floor() as u32, fy.floor() as u32);
        let col = ((fx - f64::from(x)) * side as f64) as usize;
        let row = ((fy - f64::from(y)) * side as f64) as usize;
        ((z, x, y), row * side + col)
    }

    #[test]
    fn heights_are_kept_in_france_and_dropped_beyond_its_border() {
        let side = 64;
        for (lat, lon, kept) in [
            // Paris, Strasbourg and Corsica; Offenburg (the recording), Basel's
            // Swiss side and Saarbrücken.
            (48.86, 2.35, true),
            (48.58, 7.75, true),
            (42.0, 9.1, true),
            (48.47, 7.94, false),
            (47.56, 7.60, false),
            (49.23, 7.0, false),
        ] {
            let (tile, texel) = texel_of(lat, lon, 14, side);
            let mut heights = vec![100.0f32; side * side];
            keep_inside("france", tile, side, &mut heights);
            assert_eq!(!heights[texel].is_nan(), kept, "{lat}, {lon}");
        }
        assert!(known("france") && !known("atlantis"));
    }

    #[test]
    fn a_source_is_asked_only_where_its_outline_reaches() {
        let tile = |lat: f64, lon: f64| {
            let n = f64::from(1u32 << 13);
            let y = (1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * n;
            (13, ((lon + 180.0) / 360.0 * n) as u32, y as u32)
        };
        for (lat, lon, inside) in [
            (48.86, 2.35, true),
            (48.58, 7.75, true),
            (46.63, 7.98, false),
            (48.29, 7.82, false),
        ] {
            assert_eq!(reaches("france", tile(lat, lon)), inside, "{lat}, {lon}");
        }
        assert!(reaches("nowhere", (0, 0, 0)));
    }

    #[test]
    fn a_tile_across_the_rhine_keeps_the_french_bank_only() {
        // Strasbourg's zoom-12 tile with the Rhine: the west kept, the east dropped.
        let side = 128;
        let ((z, x, y), _) = texel_of(48.57, 7.80, 12, side);
        let mut heights = vec![140.0f32; side * side];
        keep_inside("france", (z, x, y), side, &mut heights);
        let kept = heights.iter().filter(|h| !h.is_nan()).count();
        assert!(kept > 0 && kept < side * side, "{kept}");
    }
}
