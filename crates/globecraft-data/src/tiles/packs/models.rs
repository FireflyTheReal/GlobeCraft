//! An offline region's detailed 3D buildings: the national models' files there
//! (`building_models::region`), as the models' own disk cache keeps them, which reads
//! them from here for any it lacks. Every source allows copies with credit: 3D BAG,
//! basemap.de and PLATEAU are CC BY 4.0, swisstopo's and Estonia's own open licences
//! (checked 2026-12-23).
use super::map::MAX_BUILDING_TILES;
use super::{ATTEMPTS, Pack, RETRY_AFTER, Region};
use crate::building_models::disk::{Files, Order, keep};
use crate::building_models::region;
use crate::http::Fetched;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

/// The most a region's models take: the files nearest its middle, up to so many bytes
/// and so many requests (central Tokyo has 20 MB a km², Zurich 50 files; swisstopo asks
/// to be told before "a high number" of requests).
pub const MAX_BYTES: u64 = 2_000_000_000;
const MAX_FILES: usize = 6_000;
/// Downloads at once: half of what a view takes.
const PARALLEL: usize = 3;
/// A server that asks to wait is waited for this long at most.
const LONGEST_WAIT: Duration = Duration::from_secs(120);

/// Whether `region` is to have models: small enough for buildings, in a country that
/// has some.
pub(super) fn wanted(region: &Region) -> bool {
    region.world == globecraft_core::body::Body::Earth
        && region.buildings
        && region.models
        && region.tile_count(14) <= MAX_BUILDING_TILES
        && region::any(region.place())
}

/// Downloads the models `pack` lacks; how many files could not be had.
pub(super) async fn download(pack: Arc<Pack>, wake: Arc<dyn Fn() + Send + Sync>) -> usize {
    if !wanted(&pack.region) {
        return 0;
    }
    let refused = Arc::new(AtomicBool::new(false));
    let files = files(pack.clone(), refused.clone());
    let (mut contents, failed) = region::contents(pack.region.place(), &files).await;
    if pack.stopped() {
        return failed;
    }
    contents.truncate(MAX_FILES);
    pack.models.store(contents.len(), Ordering::Release);
    let missed = Arc::new(AtomicUsize::new(failed));
    let (contents, next) = (Arc::new(contents), Arc::new(AtomicUsize::new(0)));
    let (kept, bytes) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicU64::new(0)));
    let mut workers = tokio::task::JoinSet::new();
    for _ in 0..PARALLEL {
        let (pack, wake, missed, files) =
            (pack.clone(), wake.clone(), missed.clone(), files.clone());
        let (contents, next, kept) = (contents.clone(), next.clone(), kept.clone());
        let (bytes, refused) = (bytes.clone(), refused.clone());
        workers.spawn(async move {
            while !pack.stopped()
                && !refused.load(Ordering::Acquire)
                && bytes.load(Ordering::Acquire) < MAX_BYTES
                && let Some(content) = contents.get(next.fetch_add(1, Ordering::Relaxed))
            {
                match files(content.address.clone(), Order::DiskFirst).await {
                    Ok(file) => {
                        bytes.fetch_add(file.len() as u64, Ordering::AcqRel);
                        kept.fetch_add(1, Ordering::AcqRel);
                        pack.done.fetch_add(1, Ordering::AcqRel);
                    }
                    Err(error) => {
                        if missed.fetch_add(1, Ordering::AcqRel) == 0 {
                            crate::log_line!("Offline region: {}: {error}", content.address);
                        }
                    }
                }
                wake();
            }
        });
    }
    while workers.join_next().await.is_some() {}
    if bytes.load(Ordering::Acquire) >= MAX_BYTES {
        // As much as a region takes: whole as it is.
        pack.models
            .store(kept.load(Ordering::Acquire), Ordering::Release);
    }
    missed.load(Ordering::Acquire)
}

/// The region's own files: those it has, else downloaded into it.
fn files(pack: Arc<Pack>, refused: Arc<AtomicBool>) -> Files {
    Arc::new(move |address, order| {
        let (pack, refused) = (pack.clone(), refused.clone());
        Box::pin(async move {
            let download = fetch(&pack, &address, &refused);
            keep(&pack.map.models, &address, order, download).await
        })
    })
}

async fn fetch(pack: &Pack, address: &str, refused: &AtomicBool) -> Result<Vec<u8>, crate::Error> {
    let mut attempt = 0;
    loop {
        pack.network().await?;
        attempt += 1;
        let wait = match crate::building_models::fetch_or_wait(address).await {
            Ok(Fetched::Body(bytes)) => {
                pack.bytes.fetch_add(bytes.len() as u64, Ordering::AcqRel);
                return Ok(bytes);
            }
            Ok(Fetched::RetryAfter(wait)) if attempt < 2 * ATTEMPTS => wait.min(LONGEST_WAIT),
            Ok(Fetched::RetryAfter(_)) => {
                return Err(crate::Error::msg("the server keeps asking to wait"));
            }
            Err(error) => {
                let status = match &error {
                    crate::Error::Http(error) => error.status(),
                    _ => None,
                };
                // "Stop": the region keeps what it has.
                if status == Some(reqwest::StatusCode::FORBIDDEN) {
                    refused.store(true, Ordering::Release);
                }
                if status.is_some_and(|status| status.is_client_error()) || attempt >= ATTEMPTS {
                    return Err(error);
                }
                RETRY_AFTER * attempt
            }
        };
        tokio::time::sleep(wait).await;
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::building_models::disk::{Order, keep};

    const DELFT: Region = Region {
        lat: 52.0116,
        lon: 4.3571,
        radius_km: 1.0,
        across_km: None,
        buildings: true,
        models: true,
        world: globecraft_core::body::Body::Earth,
    };

    #[test]
    fn models_are_wanted_where_a_country_has_them_and_the_region_is_small() {
        let codes = |region: Region| -> Vec<&str> {
            region
                .building_models()
                .iter()
                .map(|source| source.code)
                .collect()
        };
        assert_eq!(codes(DELFT), ["models_3dbag"]);
        for without in [
            Region {
                models: false,
                ..DELFT
            },
            Region {
                buildings: false,
                ..DELFT
            },
            Region {
                radius_km: 100.0,
                ..DELFT
            },
            Region { lat: 0.0, ..DELFT },
        ] {
            assert!(codes(without).is_empty(), "{without:?}");
        }
        // A region written before the models has none.
        let old = r#"{"lat":52.0,"lon":4.3,"radius_km":1.0,"buildings":true}"#;
        assert!(!serde_json::from_str::<Region>(old).unwrap().models);
    }

    /// Small regions keep the models of each country, read back without a server.
    #[test]
    #[ignore = "network: downloads small offline regions"]
    fn live_regions_keep_the_models() {
        let root = std::env::temp_dir().join(format!("globecraft-models-{}", std::process::id()));
        let packs = Packs::open(root.clone());
        let runtime = crate::runtime::ServiceRuntime::new().unwrap();
        for (name, lat, lon) in [
            ("Delft", 52.0116, 4.3571),
            ("Erfurt", 50.9727, 11.0386),
            ("Zurich", 47.3769, 8.5417),
            ("Minato", 35.6586, 139.7454),
            ("Tallinn", 59.4372, 24.7454),
        ] {
            let started = std::time::Instant::now();
            let region = Region { lat, lon, ..DELFT };
            let id = packs.save(&runtime, name, region, || {}).unwrap();
            while packs.downloading() {
                std::thread::sleep(Duration::from_millis(200));
            }
            let info = packs.list().into_iter().find(|p| p.id == id).unwrap();
            let pack = packs.find(id).unwrap();
            println!(
                "{name}: {info:?}, {} model files, {} MB of models in {:?}",
                pack.models.load(Ordering::Acquire),
                pack.map.models.usage() / 1_000_000,
                started.elapsed()
            );
            assert_eq!(info.state, PackState::Complete, "{name}");
            assert_eq!(info.done, info.tiles, "{name}");
            // Every file is there: nothing is asked of a server.
            let files: crate::building_models::disk::Files = Arc::new(move |address, _| {
                let pack = pack.clone();
                Box::pin(async move {
                    let none = async { Err(crate::Error::msg("asked of a server")) };
                    keep(&pack.map.models, &address, Order::DiskFirst, none).await
                })
            });
            runtime.handle().block_on(async {
                let (contents, failed) =
                    crate::building_models::region::contents(region.place(), &files).await;
                assert!(failed == 0 && !contents.is_empty(), "{name}");
                for content in contents {
                    files(content.address, Order::DiskFirst).await.unwrap();
                }
            });
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
