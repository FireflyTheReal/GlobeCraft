//! Aggregate file-byte accounting and age-based eviction, including legacy tiles.
use super::{Address, FORMATS, with_database};
use rusqlite::OptionalExtension;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
const EVICTION_HEADROOM_BYTES: u64 = 4 * 1024 * 1024;

/// Tiles removed from a cache file at a time when the cache is over its size.
const TRIM_BATCH_TILES: i64 = 64;

pub(super) struct Budget {
    files: HashMap<PathBuf, u64>,
}
struct Victim {
    path: PathBuf,
    coordinates: Option<(u32, u32, u32)>,
    overview: bool,
    age: i64,
}
impl Budget {
    pub(super) fn scan(root: &Path) -> Result<Self, crate::Error> {
        let mut pending: Vec<_> = super::super::Provider::all()
            .map(|p| root.join(p.dir()))
            .collect();
        let mut files = HashMap::new();
        while let Some(path) = pending.pop() {
            let metadata = match std::fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            if metadata.file_type().is_symlink() {
                continue;
            }
            if metadata.is_dir() {
                for entry in std::fs::read_dir(&path)? {
                    pending.push(entry?.path());
                }
            } else if metadata.is_file() {
                files.insert(path, metadata.len());
            }
        }
        Ok(Self { files })
    }
    pub(super) fn refresh(&mut self, path: &Path) -> Result<(), crate::Error> {
        match std::fs::symlink_metadata(path) {
            Ok(metadata) if !metadata.file_type().is_symlink() => {
                self.files.insert(path.to_path_buf(), metadata.len());
            }
            Ok(_) => {
                self.files.remove(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                self.files.remove(path);
            }
            Err(error) => return Err(error.into()),
        }
        Ok(())
    }
    fn bytes(&self) -> u64 {
        self.files.values().copied().sum()
    }
    pub(super) fn trim(
        &mut self,
        connection: &mut rusqlite::Connection,
        root: &Path,
        limit: u64,
    ) -> Result<(), crate::Error> {
        if self.bytes() <= limit {
            return Ok(());
        }
        let target = limit.saturating_sub((limit / 16).min(EVICTION_HEADROOM_BYTES));
        while self.bytes() > target {
            let mut victims = Vec::new();
            let mut empty = Vec::new();
            for path in self.files.keys() {
                if path.extension().is_some_and(|e| e == "tile") {
                    let Ok(address) = Address::parse(root, path) else {
                        continue;
                    };
                    let age = std::fs::metadata(path)?
                        .modified()?
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_nanos()
                        .min(i64::MAX as u128) as i64;
                    victims.push(Victim {
                        path: path.clone(),
                        coordinates: None,
                        overview: address.overview,
                        age,
                    });
                } else if let Some((_, format)) = FORMATS.iter().find(|(suffix, _)| {
                    path.file_name()
                        .is_some_and(|n| n == format!("tiles-{suffix}.mbtiles").as_str())
                }) {
                    let candidate = with_database(connection, root, path, false, format, |db| {
                        Ok(db.query_row("SELECT t.zoom_level,t.tile_column,t.tile_row,a.overview,a.last_used FROM tile_cache.tiles t JOIN tile_cache.earthcraft_access a USING(zoom_level,tile_column,tile_row) ORDER BY a.overview,a.last_used LIMIT 1",[],|row|Ok((row.get::<_,u32>(0)?,row.get::<_,u32>(1)?,row.get::<_,u32>(2)?,row.get::<_,bool>(3)?,row.get::<_,i64>(4)?))).optional()?)
                    })?;
                    if let Some((z, x, y, overview, age)) = candidate {
                        victims.push(Victim {
                            path: path.clone(),
                            coordinates: Some((z, x, y)),
                            overview,
                            age,
                        });
                    } else {
                        empty.push(path.clone());
                    }
                }
            }
            for path in empty {
                std::fs::remove_file(&path)?;
                self.refresh(&path)?;
            }
            if self.bytes() <= target {
                break;
            }
            let victim = victims
                .into_iter()
                .min_by_key(|v| (v.overview, v.age))
                .ok_or_else(|| {
                    crate::Error::msg("disk cache budget is occupied by unmanaged files")
                })?;
            if victim.coordinates.is_some() {
                let format = FORMATS
                    .iter()
                    .find(|(suffix, _)| {
                        victim
                            .path
                            .file_name()
                            .is_some_and(|name| name == format!("tiles-{suffix}.mbtiles").as_str())
                    })
                    .ok_or_else(|| crate::Error::msg("unknown MBTiles format"))?
                    .1;
                // The file's oldest tiles in one go: one a pass attached every file to
                // find it, and freeing a few MB took a hundred passes while every read
                // waited (audit 2026-12-01).
                with_database(connection, root, &victim.path, false, format, |db| {
                    db.execute("DELETE FROM tile_cache.tiles WHERE rowid IN (SELECT t.rowid FROM tile_cache.tiles t JOIN tile_cache.earthcraft_access a USING(zoom_level,tile_column,tile_row) ORDER BY a.overview,a.last_used LIMIT ?1)",[TRIM_BATCH_TILES])?;
                    // FULL auto-vacuum reclaims free pages at transaction commit.
                    Ok(())
                })?;
            } else {
                std::fs::remove_file(&victim.path)?;
            }
            self.refresh(&victim.path)?;
        }
        Ok(())
    }
}
