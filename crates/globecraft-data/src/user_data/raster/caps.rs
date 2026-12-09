//! The polar caps of a daily GIBS layer (sea ice, smoke, ozone): Web Mercator ends at
//! 85.05°, so past it the same layer is read from GIBS's geographic grid (EPSG:4326),
//! whose tiles reach the poles. One coarse level (36° tiles, ~8 km a pixel north to
//! south), asked for only while the view reaches a cap: ten tiles a cap.
use crate::tile_grid::TileKey;

/// The geographic grid's level the caps are read at: 36° tiles of 512 pixels.
pub(super) const CAP_LEVEL: u8 = 3;
/// GIBS's geographic tiles at level 0 are 288° wide (0.5625° a pixel, 512 pixels).
const LEVEL0_TILE_DEG: f64 = 288.0;
/// Tiles across and down at [`CAP_LEVEL`].
const CAP_COLUMNS: u32 = 10;
const CAP_ROWS: u32 = 5;

/// A daily GIBS Web Mercator template's twin in the geographic grid: the same layer,
/// day and image format, in the tile matrix set of the same resolution
/// (`GoogleMapsCompatible_Level6` is 2 km, 7 is 1 km, 8 is 500 m, 9 is 250 m).
pub(super) fn geographic_template(template: &str) -> Option<String> {
    let (start, rest) = template.split_once("/wmts/epsg3857/best/")?;
    let (layer_and_day, rest) = rest.split_once("/GoogleMapsCompatible_Level")?;
    let (level, tail) = rest.split_once('/')?;
    let matrix = match level {
        "5" | "6" => "2km",
        "7" => "1km",
        "8" => "500m",
        "9" => "250m",
        _ => return None,
    };
    Some(format!(
        "{start}/wmts/epsg4326/best/{layer_and_day}/{matrix}/{tail}"
    ))
}

/// The cap tiles the view needs: the top row when it reaches past 85° north, the
/// bottom row past 85° south.
pub(super) fn wanted(lat: f64, radius_deg: f64, max_lat: f64) -> Vec<TileKey> {
    let mut rows = Vec::new();
    if lat + radius_deg > max_lat {
        rows.push(0);
    }
    if lat - radius_deg < -max_lat {
        rows.push(CAP_ROWS - 1);
    }
    rows.into_iter()
        .flat_map(|y| (0..CAP_COLUMNS).map(move |x| TileKey { z: CAP_LEVEL, x, y }))
        .collect()
}

/// Where `(lat, lon)` falls in the geographic grid at [`CAP_LEVEL`]: the tile and the
/// point's place in it (0 to 1 across and down).
pub(super) fn locate(lat: f64, lon: f64) -> (TileKey, f64, f64) {
    let tile_deg = LEVEL0_TILE_DEG / f64::from(1u32 << CAP_LEVEL);
    let fx = (lon + 180.0).rem_euclid(360.0) / tile_deg;
    let fy = (90.0 - lat.clamp(-90.0, 90.0)) / tile_deg;
    let x = (fx as u32).min(CAP_COLUMNS - 1);
    let y = (fy as u32).min(CAP_ROWS - 1);
    (
        TileKey { z: CAP_LEVEL, x, y },
        (fx - f64::from(x)).clamp(0.0, 1.0),
        (fy - f64::from(y)).clamp(0.0, 1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_daily_gibs_layer_has_a_geographic_twin() {
        let sea_ice = "https://gibs.earthdata.nasa.gov/wmts/epsg3857/best/GHRSST_L4_MUR_Sea_Ice_Concentration/default/{date}/GoogleMapsCompatible_Level7/{z}/{y}/{x}.png";
        assert_eq!(
            geographic_template(sea_ice).as_deref(),
            Some(
                "https://gibs.earthdata.nasa.gov/wmts/epsg4326/best/GHRSST_L4_MUR_Sea_Ice_Concentration/default/{date}/1km/{z}/{y}/{x}.png"
            )
        );
        assert!(geographic_template("https://tile.openstreetmap.org/{z}/{x}/{y}.png").is_none());
    }

    #[test]
    fn the_caps_are_the_top_and_bottom_rows() {
        assert!(wanted(60.0, 10.0, 85.05).is_empty());
        let north = wanted(80.0, 10.0, 85.05);
        assert_eq!(north.len(), 10);
        assert!(north.iter().all(|key| key.y == 0));
        assert_eq!(wanted(0.0, 180.0, 85.05).len(), 20);
        let (key, u, v) = locate(89.0, -180.0);
        assert_eq!((key.x, key.y), (0, 0));
        assert!(u.abs() < 1e-9 && (v - 1.0 / 36.0).abs() < 1e-9);
        let (key, _, v) = locate(-89.0, 179.9);
        assert_eq!((key.x, key.y), (9, 4));
        assert!((v - 35.0 / 36.0).abs() < 1e-9);
    }
}
