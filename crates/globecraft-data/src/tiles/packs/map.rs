//! The map over an offline region's imagery: borders and names, roads, railways and
//! airports, and places of interest, from GlobeCraft's own archives (OpenStreetMap
//! data, ODbL: copies are allowed); where asked for, the buildings and trees too, from
//! Overture Maps' archives (ODbL as well). Kept as the layers' own disk caches keep them, one
//! file per set, and read by those caches for any tile they lack (`DiskStore::read`).
use super::{ATTEMPTS, Pack, RETRY_AFTER, Region, count};
use crate::boundaries::osm_tiles::store::{DiskStore, Stored};
use crate::tile_grid::TileKey;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The most map tiles a region takes; a wider one stops at a coarser level.
const MAX_TILES: usize = 20_000;
/// The whole world's borders and names are kept to this level.
const WORLD_BORDERS_ZOOM: u8 = 4;
/// A region of more level-14 tiles than this is kept without its buildings: a city's
/// take up to a megabyte each.
pub(super) const MAX_BUILDING_TILES: usize = 1_600;
const EQUATOR_KM: f64 = 40_075.0;
/// Tiles read together: neighbours in the archive share a request.
const BATCH_TILES: usize = 64;
/// Batches at once.
const PARALLEL: usize = 2;

/// One of the sets kept.
struct Set {
    name: &'static str,
    /// Further archives of the same set (`map_data::banded_template`).
    bands: &'static [&'static str],
    /// Overture's theme, for a set that is not in GlobeCraft's archives: kept only with
    /// a region's buildings.
    overture: Option<&'static str>,
    zooms: std::ops::RangeInclusive<u8>,
    /// What a tile takes, about (bytes): measured round Bonn, 2026-12-22.
    tile_bytes: u64,
}

const BORDERS: usize = 0;
const SETS: [Set; 7] = [
    Set {
        name: "borders",
        bands: &[],
        overture: None,
        zooms: 0..=12,
        tile_bytes: 3_000,
    },
    Set {
        name: "places",
        bands: &[],
        overture: None,
        zooms: 13..=14,
        tile_bytes: 600,
    },
    Set {
        name: "roads",
        bands: &["roads13", "roads14"],
        overture: None,
        zooms: 4..=14,
        tile_bytes: 15_000,
    },
    Set {
        name: "transport",
        bands: &[],
        overture: None,
        zooms: 5..=14,
        tile_bytes: 1_000,
    },
    Set {
        name: "poi",
        bands: &[],
        overture: None,
        zooms: 4..=14,
        tile_bytes: 18_000,
    },
    Set {
        name: "buildings",
        bands: &[],
        overture: Some("buildings"),
        zooms: 14..=14,
        tile_bytes: 250_000,
    },
    Set {
        name: "trees",
        bands: &[],
        overture: Some("base"),
        zooms: 13..=13,
        tile_bytes: 600_000,
    },
];

/// A tile of one of the `SETS`.
type SetTile = (usize, TileKey);

/// The map tiles of `region`, coarse levels first: every level of every set, as fine as
/// `MAX_TILES` allows; and its buildings, if it is to have them and is small enough.
pub(super) fn plan(region: &Region) -> Vec<SetTile> {
    let mut tiles = plan_map(region);
    let level = |z: u8| -> Vec<TileKey> {
        let (columns, rows) = region.tiles(z);
        rows.flat_map(|y| {
            let columns = columns.iter().cloned().flatten();
            columns.map(move |x| TileKey { z, x, y })
        })
        .collect()
    };
    if region.buildings && region.tile_count(14) <= MAX_BUILDING_TILES {
        for (index, set) in SETS.iter().enumerate() {
            if set.overture.is_some() {
                let keys = set.zooms.clone().flat_map(level);
                tiles.extend(keys.map(|key| (index, key)));
            }
        }
        tiles.sort_by_key(|(_, key)| key.z);
    }
    tiles
}

/// Whether `plan` made tiles of buildings.
pub(super) fn has_buildings(tiles: &[SetTile]) -> bool {
    tiles.iter().any(|&(set, _)| SETS[set].overture.is_some())
}

fn plan_map(region: &Region) -> Vec<SetTile> {
    let mut tiles: Vec<SetTile> = Vec::new();
    for z in 0..=14 {
        // Further out than the region is wide, the tiles round it too: no square of roads
        // alone in the dark.
        let tile_km = EQUATOR_KM * region.lat.to_radians().cos() / f64::from(1u32 << z);
        let around = Region {
            radius_km: region.radius_km.max(tile_km),
            across_km: region.across_km.map(|km| km.max(tile_km)),
            ..*region
        };
        let mut level = Vec::new();
        for (index, _) in SETS
            .iter()
            .enumerate()
            .filter(|(_, set)| set.overture.is_none() && set.zooms.contains(&z))
        {
            let everywhere = 0..=(1u32 << z) - 1;
            let (columns, rows) = if index == BORDERS && z <= WORLD_BORDERS_ZOOM {
                (vec![everywhere.clone()], everywhere)
            } else {
                around.tiles(z)
            };
            let count = count(&columns, &rows);
            if tiles.len() + level.len() + count > MAX_TILES {
                return tiles;
            }
            for y in rows {
                for x in columns.iter().cloned().flatten() {
                    level.push((index, TileKey { z, x, y }));
                }
            }
        }
        tiles.append(&mut level);
    }
    tiles
}

pub(super) fn estimated_bytes(tiles: &[SetTile]) -> u64 {
    tiles.iter().map(|&(set, _)| SETS[set].tile_bytes).sum()
}

/// What the kept tiles are: a region of another format is downloaded again.
pub(super) const FORMAT: u32 =
    DiskStore::BORDERS_FORMAT as u32 * 256 + DiskStore::VECTOR_FORMAT as u32;

/// A region's map, one file per set in `folder`.
pub(super) struct MapTiles {
    stores: [DiskStore; SETS.len()],
    /// The national building models' files (`super::models`).
    pub(super) models: DiskStore,
}

impl MapTiles {
    pub(super) fn new(folder: &Path) -> Self {
        Self {
            models: crate::building_models::disk::store_in(folder),
            stores: std::array::from_fn(|index| match index {
                BORDERS => DiskStore::borders_in(folder),
                _ => DiskStore::vector_set_in(folder, SETS[index].name),
            }),
        }
    }

    /// The store that stands behind the disk cache `file`, if the region has one.
    fn behind(&self, file: &std::ffi::OsStr) -> Option<&DiskStore> {
        let mut stores = self.stores.iter().chain([&self.models]);
        stores.find(|store| store.file_name() == Some(file) && store.exists())
    }

    pub(super) async fn read(
        &self,
        file: &std::ffi::OsStr,
        key: TileKey,
        version: &str,
    ) -> Option<Stored> {
        let store = self.behind(file)?;
        store.read_own(key, version.to_owned()).await.ok()?
    }

    pub(super) async fn template(&self, file: &std::ffi::OsStr) -> Option<String> {
        self.behind(file)?.template_own().await.ok()?
    }

    pub(super) fn bytes(&self) -> u64 {
        let stores = self.stores.iter().chain([&self.models]);
        stores.map(DiskStore::usage).sum()
    }
}

/// Downloads the map tiles `pack` lacks; how many could not be had.
pub(super) async fn download(pack: Arc<Pack>, wake: Arc<dyn Fn() + Send + Sync>) -> usize {
    let missed = Arc::new(AtomicUsize::new(0));
    let mut batches: Vec<(usize, Vec<TileKey>)> = Vec::new();
    let tiles = plan(&pack.region);
    for level in tiles.chunk_by(|a, b| a.0 == b.0 && a.1.z == b.1.z) {
        let mut keys: Vec<TileKey> = level.iter().map(|(_, key)| *key).collect();
        keys.sort_by_key(|key| crate::pmtiles::tile_id(key.z, key.x, key.y));
        let set = level[0].0;
        batches.extend(keys.chunks(BATCH_TILES).map(|keys| (set, keys.to_vec())));
    }
    let (batches, next) = (Arc::new(batches), Arc::new(AtomicUsize::new(0)));
    let mut workers = tokio::task::JoinSet::new();
    for _ in 0..PARALLEL {
        let (pack, wake, missed) = (pack.clone(), wake.clone(), missed.clone());
        let (batches, next) = (batches.clone(), next.clone());
        workers.spawn(async move {
            while let Some((set, keys)) = batches.get(next.fetch_add(1, Ordering::Relaxed)) {
                if pack.stopped() {
                    return;
                }
                if let Err(error) = keep(&pack, *set, keys).await {
                    if missed.fetch_add(keys.len(), Ordering::AcqRel) == 0 {
                        crate::log_line!(
                            "Offline region: {} tiles failed: {error}",
                            SETS[*set].name
                        );
                    }
                } else {
                    pack.done.fetch_add(keys.len(), Ordering::AcqRel);
                }
                wake();
            }
        });
    }
    while workers.join_next().await.is_some() {}
    missed.load(Ordering::Acquire)
}

/// Sees that `pack` holds `keys` of a set.
async fn keep(pack: &Pack, set: usize, keys: &[TileKey]) -> Result<(), crate::Error> {
    let store = &pack.map.stores[set];
    let mut lacking = Vec::new();
    for &key in keys {
        if store.read_own(key, String::new()).await?.is_none() {
            lacking.push(key);
        }
    }
    let mut attempt = 0;
    while !lacking.is_empty() {
        pack.network().await?;
        attempt += 1;
        match fetch(set, &lacking).await {
            Ok((template, tiles)) => {
                store.set_template(template.clone()).await?;
                for (key, bytes) in tiles {
                    store.write(key, template.clone(), bytes, u64::MAX).await?;
                }
                return Ok(());
            }
            Err(error) if attempt >= ATTEMPTS => return Err(error),
            Err(_) => tokio::time::sleep(RETRY_AFTER * attempt).await,
        }
    }
    Ok(())
}

/// Tiles of a set as its disk cache keeps them, and the archives they came from.
async fn fetch(
    set: usize,
    keys: &[TileKey],
) -> Result<(String, Vec<(TileKey, Vec<u8>)>), crate::Error> {
    let Set {
        name,
        bands,
        overture,
        ..
    } = SETS[set];
    // The borders' archives are two sets of layers, which bands would join.
    let template = if let Some(theme) = overture {
        crate::buildings::overture(theme).await?
    } else if set == BORDERS {
        crate::map_data::template(name).await?
    } else {
        crate::map_data::banded_template(name, bands).await?
    };
    let archives = template
        .strip_prefix(crate::map_data::PMTILES_PREFIX)
        .unwrap_or(&template);
    let wanted: Vec<(u8, u32, u32)> = keys.iter().map(|key| (key.z, key.x, key.y)).collect();
    let parts = crate::map_data::tile_parts_many(&wanted, archives).await?;
    let keys = keys.to_vec();
    let tiles = crate::cpu::run(crate::cpu::Service::Features, move || {
        keys.into_iter()
            .zip(parts)
            .map(|(key, parts)| {
                let mut tile = Vec::new();
                for part in parts {
                    tile.extend(crate::map_data::gunzip_if_needed(part)?);
                }
                let bytes = if set == BORDERS {
                    crate::boundaries::osm_tiles::compact::Filtered::from_mvt(&tile)
                        .ok_or_else(|| crate::Error::msg("malformed border tile"))?
                        .encode()
                } else {
                    crate::vector_tiles::gzip(&tile)?
                };
                Ok((key, bytes))
            })
            .collect()
    })
    .await?;
    Ok((template, tiles))
}

#[cfg(test)]
impl MapTiles {
    /// Reads every tile back as the layers' caches do, and prints each set's sizes.
    pub(super) async fn print_sizes(&self, region: &Region) {
        let (mut sums, mut counts) = ([0; SETS.len()], [0; SETS.len()]);
        for (set, key) in plan(region) {
            let cache = match set {
                BORDERS => DiskStore::borders_in(Path::new("cache")),
                _ => DiskStore::vector_set_in(Path::new("cache"), SETS[set].name),
            };
            let file = cache.file_name().unwrap();
            let tile = self.read(file, key, "").await.expect("a tile is missing");
            sums[set] += tile.bytes.len();
            counts[set] += 1;
            assert!(self.template(file).await.unwrap().starts_with("pmtiles:"));
        }
        for (index, set) in SETS.iter().enumerate() {
            println!(
                "{} {} × {} bytes",
                set.name,
                counts[index],
                sums[index] / counts[index]
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_has_whole_levels_of_every_set() {
        let bonn = Region {
            lat: 50.73,
            lon: 7.1,
            radius_km: 10.0,
            across_km: None,
            buildings: true,
            models: false,
            world: globecraft_core::body::Body::Earth,
        };
        let tiles = plan(&bonn);
        assert!(has_buildings(&tiles));
        let without = plan(&Region {
            buildings: false,
            ..bonn
        });
        assert!(!has_buildings(&without) && without.len() < tiles.len());
        assert!(tiles.is_sorted_by_key(|(_, key)| key.z));
        for (index, set) in SETS.iter().enumerate() {
            for z in 0..=14 {
                let has = tiles.iter().any(|(of, key)| *of == index && key.z == z);
                assert_eq!(has, set.zooms.contains(&z), "{} {z}", set.name);
            }
        }
        let world = tiles
            .iter()
            .filter(|(set, key)| *set == BORDERS && key.z == 4);
        assert_eq!(world.count(), 256);
        // A wide one stops at a level that all sets still have.
        let wide = plan(&Region {
            radius_km: 1_000.0,
            ..bonn
        });
        assert!(!has_buildings(&wide));
        let finest = wide.last().unwrap().1.z;
        assert!(wide.len() <= MAX_TILES && (7..=11).contains(&finest));
        assert!((0..SETS.len()).all(|index| {
            !SETS[index].zooms.contains(&finest)
                || wide
                    .iter()
                    .any(|&(set, key)| set == index && key.z == finest)
        }));
    }
}
