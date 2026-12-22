//! Offline regions (roadmap 8.9, mobile plan Phase 3) and the Wi-Fi-only overview
//! (Phase 1). A region is the open imagery (Sentinel-2: Esri's may not be downloaded,
//! see `globecraft_data::tiles::packs`) and elevation tiles around the view, a few
//! levels finer than it shows, fetched through the tile cache's bounded warmup: they
//! land in the disk cache like any tile and stay there while it has room. Both wait
//! while the network is metered.

use globecraft_data::tiles::{Provider, TileCache, TileKey, TileWarmup, make_key};
use std::f64::consts::PI;

/// Tiles a region asks for at most, over both sources (about 120 MB of imagery).
const MAX_REGION_TILES: usize = 6_000;
/// Levels below the view's own that a region takes.
const FINER_LEVELS: u8 = 3;
/// Levels above it, so zooming out stays sharp.
const COARSER_LEVELS: u8 = 2;
/// The Earth's circumference, km.
const EARTH_CIRCUMFERENCE_KM: f64 = 40_075.0;
/// Web Mercator's latitude limit.
const MERCATOR_MAX_LAT_DEG: f64 = 85.051_128;

/// A box of the globe, degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub south: f64,
    pub west: f64,
    pub north: f64,
    pub east: f64,
}

pub(crate) struct Download {
    warmup: TileWarmup,
    total: usize,
}

#[derive(Default)]
pub(crate) struct Offline {
    region: Option<Download>,
    /// The startup overview (z0–4 satellite), pumped only on an unmetered network.
    overview: Option<TileWarmup>,
    overview_done: bool,
}

impl Offline {
    /// Starts fetching `region` around a view `view_km` across; returns its tile count.
    pub(crate) fn start(&mut self, region: Region, view_km: f64) -> usize {
        let keys = region_keys(region, view_km);
        let total = keys.len();
        self.region = Some(Download {
            warmup: TileWarmup::of_keys(keys),
            total,
        });
        total
    }

    pub(crate) fn cancel(&mut self) {
        if let Some(mut download) = self.region.take() {
            download.warmup.cancel();
        }
    }

    /// Requests more tiles while the network allows; true while anything is left.
    pub(crate) fn pump(&mut self, cache: &TileCache, metered: bool) -> bool {
        if metered {
            return self.region.is_some();
        }
        if !self.overview_done {
            let overview = self
                .overview
                .get_or_insert_with(TileWarmup::startup_satellite);
            self.overview_done = !overview.pump(cache);
        }
        let Some(download) = &mut self.region else {
            return false;
        };
        if !download.warmup.pump(cache) && cache.inflight() == 0 {
            self.region = None;
            return false;
        }
        true
    }

    /// `{"total":…,"left":…,"metered":…}` while a region downloads, else None.
    pub(crate) fn status(&self, metered: bool) -> Option<String> {
        let download = self.region.as_ref()?;
        Some(
            serde_json::json!({
                "total": download.total,
                "left": download.warmup.remaining(),
                "metered": metered,
            })
            .to_string(),
        )
    }
}

fn tile_x(lon: f64, z: u8) -> u32 {
    let n = f64::from(1u32 << z);
    (((lon + 180.0) / 360.0 * n).floor()).clamp(0.0, n - 1.0) as u32
}

fn tile_y(lat: f64, z: u8) -> u32 {
    let n = f64::from(1u32 << z);
    let lat = lat
        .clamp(-MERCATOR_MAX_LAT_DEG, MERCATOR_MAX_LAT_DEG)
        .to_radians();
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / PI) / 2.0 * n;
    y.floor().clamp(0.0, n - 1.0) as u32
}

/// The level whose tiles are about a quarter of the view across.
fn view_zoom(view_km: f64) -> u8 {
    let tiles_across = 4.0;
    let z = (EARTH_CIRCUMFERENCE_KM * tiles_across / view_km.max(0.1)).log2();
    z.clamp(0.0, 18.0) as u8
}

/// The tiles of both sources over `region`, coarse first, levels added while they fit.
pub(crate) fn region_keys(region: Region, view_km: f64) -> Vec<TileKey> {
    let middle = view_zoom(view_km);
    let mut keys = Vec::new();
    for z in middle.saturating_sub(COARSER_LEVELS)..=middle + FINER_LEVELS {
        let mut level = Vec::new();
        for provider in [Provider::Sentinel2, Provider::TerrainDem] {
            if z > provider.max_zoom() {
                continue;
            }
            let (x0, x1) = (tile_x(region.west, z), tile_x(region.east, z));
            let (y0, y1) = (tile_y(region.north, z), tile_y(region.south, z));
            // A box over the antimeridian wraps.
            let xs: Vec<u32> = if x0 <= x1 {
                (x0..=x1).collect()
            } else {
                (x0..1u32 << z).chain(0..=x1).collect()
            };
            for &x in &xs {
                for y in y0..=y1 {
                    level.push(make_key(provider, z, x, y, 0));
                }
            }
        }
        if keys.len() + level.len() > MAX_REGION_TILES {
            break;
        }
        keys.extend(level);
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_takes_levels_round_the_view_within_the_cap() {
        let munich = Region {
            south: 48.0,
            west: 11.4,
            north: 48.3,
            east: 11.8,
        };
        let keys = region_keys(munich, 30.0);
        assert!(!keys.is_empty() && keys.len() <= MAX_REGION_TILES);
        // A whole continent stops early but still holds its coarse levels.
        let europe = Region {
            south: 35.0,
            west: -10.0,
            north: 70.0,
            east: 40.0,
        };
        let wide = region_keys(europe, 4_000.0);
        assert!(!wide.is_empty() && wide.len() <= MAX_REGION_TILES);
    }

    #[test]
    fn tiles_wrap_over_the_antimeridian() {
        let fiji = Region {
            south: -18.5,
            west: 177.0,
            north: -16.0,
            east: -179.0,
        };
        let keys = region_keys(fiji, 300.0);
        assert!(!keys.is_empty());
        assert_eq!(tile_x(180.0, 3), 7);
        assert_eq!(tile_x(-180.0, 3), 0);
        assert_eq!(tile_y(0.0, 1), 1);
    }
}
