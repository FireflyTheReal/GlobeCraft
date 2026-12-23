//! The national models' files on disk, as downloaded (tilesets and compressed
//! contents): a city seen again loads from there, not from the national servers. One
//! SQLite file in the cache folder, kept under the map data's disk limit times
//! `LIMIT_PER_MAP_DATA` by dropping the files used longest ago (the border tiles'
//! store). A file is fresh for the quarter it was written in: after it, it is asked
//! for again, and kept if the server cannot be reached.
use crate::boundaries::osm_tiles::store::DiskStore;
use crate::tile_grid::TileKey;
use std::pin::Pin;
use std::sync::{Arc, LazyLock};

const FILE_NAME: &str = "building_models.sqlite";
/// What the rows hold: files as downloaded.
const FORMAT: u8 = 1;
/// The models may take this many times the limit of one map data set (default 64 MiB
/// each): a city's models are a few hundred tiles of 20–900 KB.
const LIMIT_PER_MAP_DATA: u64 = 4;
/// Every key's zoom: the store's keys are tiles; a file's are its address's hash.
const KEY_ZOOM: u8 = 0;

static STORE: LazyLock<DiskStore> = LazyLock::new(|| store_in(&crate::paths::cache_dir()));

/// The models' files kept in `folder`: this cache's, or an offline region's, which the
/// cache reads for what it lacks (`DiskStore::read`).
pub(crate) fn store_in(folder: &std::path::Path) -> DiskStore {
    DiskStore::at(folder.join(FILE_NAME), FORMAT)
}

/// The file's size (bytes), for the settings page.
pub(crate) fn usage() -> u64 {
    std::fs::metadata(crate::paths::cache_dir().join(FILE_NAME)).map_or(0, |meta| meta.len())
}

/// Whether a file is read from disk first (a content or a tileset under a root, named
/// once and for all), or from the server first (a root, which names the newest
/// release and changes in place).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Order {
    DiskFirst,
    ServerFirst,
}

type Reading = Pin<Box<dyn Future<Output = Result<Vec<u8>, crate::Error>> + Send>>;
/// Where a model's files are read from: this cache for the view (`cache`), a region's own
/// store for its download (`tiles::packs`).
pub(crate) type Files = Arc<dyn Fn(String, Order) -> Reading + Send + Sync>;

pub(super) fn cache() -> Files {
    Arc::new(|address, order| Box::pin(async move { cached(&address, order).await }))
}

/// Sees that `store` holds this quarter's file at `address` and returns it: its own, the
/// cache's, or `download`ed; a file of an earlier quarter if that fails.
pub(crate) async fn keep(
    store: &DiskStore,
    address: &str,
    order: Order,
    download: impl Future<Output = Result<Vec<u8>, crate::Error>>,
) -> Result<Vec<u8>, crate::Error> {
    let (key, version) = (key(address), format!("{address} {}", quarter(now_secs())));
    let own = store.read_own(key, version.clone()).await?;
    if order == Order::DiskFirst
        && let Some(own) = own.as_ref().filter(|own| own.current)
    {
        return Ok(own.bytes.clone());
    }
    let cached = match order {
        Order::DiskFirst => STORE.read_own(key, version.clone()).await.ok().flatten(),
        Order::ServerFirst => None,
    };
    let bytes = match cached.filter(|cached| cached.current) {
        Some(cached) => cached.bytes,
        None => match download.await {
            Ok(bytes) => bytes,
            Err(error) => return own.map(|own| own.bytes).ok_or(error),
        },
    };
    store.write(key, version, bytes.clone(), u64::MAX).await?;
    Ok(bytes)
}

/// The file at `address`: from disk or the server, as `order` says, and kept on disk.
pub(super) async fn cached(address: &str, order: Order) -> Result<Vec<u8>, crate::Error> {
    let limit = crate::vector_tiles::disk_limit().saturating_mul(LIMIT_PER_MAP_DATA);
    read_through(
        &STORE,
        address,
        order,
        limit,
        quarter(now_secs()),
        super::fetch(address),
    )
    .await
}

/// `cached`, with the store, limit, quarter and download given (a future does nothing
/// until awaited, so a file read from disk is not downloaded).
async fn read_through(
    store: &DiskStore,
    address: &str,
    order: Order,
    limit: u64,
    quarter: String,
    download: impl std::future::Future<Output = Result<Vec<u8>, crate::Error>>,
) -> Result<Vec<u8>, crate::Error> {
    let (key, version) = (key(address), format!("{address} {quarter}"));
    // The disk can fail (full, locked): the server is asked then, as without it.
    let kept = store.read(key, version.clone()).await.ok().flatten();
    if order == Order::DiskFirst
        && let Some(kept) = kept.as_ref().filter(|kept| kept.current)
    {
        return Ok(kept.bytes.clone());
    }
    match download.await {
        Ok(bytes) => {
            if let Err(error) = store.write(key, version, bytes.clone(), limit).await {
                crate::log_line!("Building models: keeping {address} on disk: {error}");
            }
            Ok(bytes)
        }
        // Out of date, or a hash shared with another address, beats nothing while
        // offline; a shared hash is caught by the decoder or the tileset reader.
        Err(error) => kept.map(|kept| kept.bytes).ok_or(error),
    }
}

/// An address's key: its 64-bit FNV-1a hash. The address itself is in the row's
/// version, so two addresses with one hash read each other as stale, not as fresh.
fn key(address: &str) -> TileKey {
    let hash = address
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    TileKey {
        z: KEY_ZOOM,
        x: (hash >> 32) as u32,
        y: hash as u32,
    }
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// The quarter of the year at `unix_secs` ("2026Q4"): files written in an earlier one
/// are asked for again (basemap.de renews its tiles quarterly, under the same names).
fn quarter(unix_secs: i64) -> String {
    let date = chrono::DateTime::from_timestamp(unix_secs, 0).unwrap_or_default();
    use chrono::Datelike as _;
    format!("{}Q{}", date.year(), date.month0() / 3 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_store(name: &str) -> (DiskStore, std::path::PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("globecraft-models-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (DiskStore::at(dir.join(FILE_NAME), FORMAT), dir)
    }

    #[tokio::test]
    async fn files_are_kept_fresh_for_their_quarter_and_used_offline_after() {
        let (store, dir) = temp_store("quarters");
        let downloads = AtomicUsize::new(0);
        // Counted when awaited only: a file read from disk is not downloaded.
        let online = || async {
            downloads.fetch_add(1, Ordering::Relaxed);
            Ok::<_, crate::Error>(b"model".to_vec())
        };
        let offline = || async { Err::<Vec<u8>, _>(crate::Error::msg("offline")) };
        let a = "https://x/a.glb";
        let read = |order, quarter: &str| {
            read_through(&store, a, order, u64::MAX, quarter.into(), online())
        };
        // Downloaded once, then read from disk in the same quarter.
        assert_eq!(read(Order::DiskFirst, "2026Q4").await.unwrap(), b"model");
        assert_eq!(read(Order::DiskFirst, "2026Q4").await.unwrap(), b"model");
        assert_eq!(downloads.load(Ordering::Relaxed), 1);
        // A root is asked of the server first.
        read(Order::ServerFirst, "2026Q4").await.unwrap();
        assert_eq!(downloads.load(Ordering::Relaxed), 2);
        // The next quarter: asked for again; offline, the kept file stands in.
        read(Order::DiskFirst, "2027Q1").await.unwrap();
        assert_eq!(downloads.load(Ordering::Relaxed), 3);
        let kept = read_through(
            &store,
            a,
            Order::DiskFirst,
            u64::MAX,
            "2027Q2".into(),
            offline(),
        );
        assert_eq!(kept.await.unwrap(), b"model");
        let b = "https://x/b.glb";
        let missing = read_through(
            &store,
            b,
            Order::DiskFirst,
            u64::MAX,
            "2027Q2".into(),
            offline(),
        );
        assert!(missing.await.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn quarters_and_keys() {
        // 2026-12-09 and 2027-01-01.
        assert_eq!(quarter(1_796_817_600), "2026Q4");
        assert_eq!(quarter(1_798_761_600), "2027Q1");
        assert_ne!(key("https://x/a.glb"), key("https://x/b.glb"));
    }
}
