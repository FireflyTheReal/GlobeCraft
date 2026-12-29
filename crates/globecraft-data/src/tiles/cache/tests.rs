use super::super::make_key;
use super::*;
use crate::tiles::Provider;
#[test]
fn tile_key_roundtrip() {
    for (p, z, x, y, rel) in [
        (Provider::Wayback, 17u8, 98_765u32, 123_456u32, 4321u16),
        (Provider::Satellite, 0, 0, 0, 0),
        (Provider::Streets, 19, 524_287, 524_287, 0),
        (Provider::Topo, 5, 17, 9, 0),
    ] {
        let k = make_key(p, z, x, y, rel);
        assert_eq!(unkey(k), (p, z, x, y, rel));
    }
    assert_ne!(
        make_key(Provider::Wayback, 10, 1, 1, 1),
        make_key(Provider::Wayback, 10, 1, 1, 2)
    );
}

#[test]
fn explicit_cache_directories_keep_instances_isolated() {
    let runtime = crate::runtime::ServiceRuntime::new().unwrap();
    let root = std::env::temp_dir().join("globecraft-explicit-roots");
    let first = TileCache::with_cache_dir(|| {}, runtime.handle(), root.join("first"));
    let second = TileCache::with_cache_dir(|| {}, runtime.handle(), root.join("second"));
    let key = make_key(Provider::Satellite, 0, 0, 0, 0);
    assert_eq!(
        first.disk.path(key).unwrap(),
        root.join("first/esri_sat/0/0/0.tile")
    );
    assert_eq!(
        second.disk.path(key).unwrap(),
        root.join("second/esri_sat/0/0/0.tile")
    );
}

fn test_cache(budget: usize) -> (Arc<TileCache>, tokio::sync::mpsc::Receiver<TileKey>) {
    let (tx, rx) = tokio::sync::mpsc::channel(MAX_INFLIGHT);
    (Arc::new(TileCache::with_budget(tx, budget)), rx)
}
fn tiny_tile(value: u8) -> Tile {
    Tile {
        w: 1,
        h: 1,
        px: vec![value, value, value, 255],
        elevation: None,
        arrived: None,
        means: Vec::new(),
    }
}

/// What the GPU draws from handles leaves the memory last: read through `ready_tiles` alone
/// it counted as unused, and a tile on the screen went before those just passed.
#[test]
fn tiles_on_the_screen_are_kept_fresh() {
    for fresh in [false, true] {
        let (cache, _rx) = test_cache(16);
        let key = |x| super::super::make_key(Provider::Satellite, 8, x, 1, 0);
        for x in 0..4 {
            cache.complete(key(x), Ok(tiny_tile(1)));
        }
        cache.ready.run_pending_tasks();
        // Tiles 0 and 1 are drawn, picture after picture, while others arrive.
        for x in 4..8 {
            assert!(!cache.ready_tiles(Provider::Satellite, 0).is_empty());
            if fresh {
                cache.keep_fresh([key(0), key(1)]);
            }
            cache.complete(key(x), Ok(tiny_tile(1)));
            cache.ready.run_pending_tasks();
        }
        let held = |x| matches!(cache.lookup(key(x)), Lookup::Ready(_));
        assert_eq!((held(0), held(1)), (fresh, fresh));
        assert!(held(7));
    }
}

#[test]
fn cache_evicts_least_recently_used_with_a_byte_weighted_target() {
    let (cache, _rx) = test_cache(8);
    cache.complete(1, Ok(tiny_tile(1)));
    cache.complete(2, Ok(tiny_tile(2)));
    cache.ready.run_pending_tasks();
    assert!(matches!(cache.lookup(1), Lookup::Ready(_)));
    cache.ready.run_pending_tasks();
    cache.complete(3, Ok(tiny_tile(3)));
    cache.ready.run_pending_tasks();
    assert!(matches!(cache.lookup(2), Lookup::Absent));
    assert!(matches!(cache.lookup(1), Lookup::Ready(_)));
    assert_eq!(cache.resident_bytes(), 8);
    cache.complete(1, Ok(tiny_tile(4)));
    cache.ready.run_pending_tasks();
    assert_eq!(cache.resident_bytes(), 8);
    let Lookup::Ready(tile) = cache.lookup(1) else {
        panic!("replacement must be cached")
    };
    assert_eq!(tile.px[0], 4);
}

#[test]
fn unavailable_tiles_are_never_requested_again() {
    let (cache, _rx) = test_cache(4);
    assert!(cache.request(1));
    cache.complete(1, Err(TileFailure::Unavailable));
    assert!(matches!(cache.lookup(1), Lookup::Unavailable));
    assert_eq!(cache.inflight(), 0);
    assert!(!cache.request(1));
    // Other requests finishing must not forget it.
    cache.complete(2, Err(TileFailure::Error));
    assert!(matches!(cache.lookup(1), Lookup::Unavailable));
}

#[test]
fn only_the_exact_esri_placeholder_counts_as_missing() {
    assert!(!is_placeholder(&[0; 2_521]));
    assert!(!is_placeholder(&[]));
    assert!(!is_placeholder(&[0xff, 0xd8, 0xff]));
}

#[test]
fn failed_requests_and_oversized_tiles_keep_their_retry_delay_without_pixel_weight() {
    let (cache, _rx) = test_cache(4);
    cache.complete(1, Err(TileFailure::Error));
    cache.complete(
        2,
        Ok(Tile {
            w: 2,
            h: 1,
            px: vec![0; 8],
            elevation: None,
            arrived: None,
            means: Vec::new(),
        }),
    );
    cache.ready.run_pending_tasks();
    assert_eq!(cache.resident_bytes(), 0);
    assert!(matches!(cache.lookup(1), Lookup::Pending));
    assert!(matches!(cache.lookup(2), Lookup::Pending));
    assert!(!cache.request(1));
    assert!(!cache.request(2));
    cache.requests.lock().unwrap().insert(
        1,
        RequestState::Failed(Instant::now() - FAILED_TILE_RETRY_DELAY),
    );
    assert!(matches!(cache.lookup(1), Lookup::Absent));
    assert!(cache.request(1));
    assert_eq!(cache.inflight(), 1);
    cache.complete(1, Err(TileFailure::Error));
    assert_eq!(cache.inflight(), 0);
    assert_eq!(cache.generation(), 3);
}

#[test]
fn concurrent_requests_for_one_tile_enqueue_once() {
    let (cache, mut rx) = test_cache(8);
    let barrier = std::sync::Barrier::new(8);
    let admitted = std::thread::scope(|scope| {
        let jobs: Vec<_> = (0..8)
            .map(|_| {
                let (cache, barrier) = (&cache, &barrier);
                scope.spawn(move || {
                    barrier.wait();
                    cache.request(1)
                })
            })
            .collect();
        jobs.into_iter()
            .map(|job| job.join().unwrap())
            .filter(|admitted| *admitted)
            .count()
    });
    assert_eq!(admitted, 1);
    assert_eq!(cache.inflight(), 1);
    assert_eq!(rx.try_recv().unwrap(), 1);
    assert!(rx.try_recv().is_err());
}

#[test]
fn request_limit_completion_and_closed_queue_account_for_inflight_work() {
    let (cache, mut rx) = test_cache(8);
    for key in 0..MAX_INFLIGHT as u64 {
        assert!(cache.request(key));
    }
    assert!(!cache.request(MAX_INFLIGHT as u64));
    assert!(!cache.request(0));
    assert_eq!(cache.inflight(), MAX_INFLIGHT);
    assert_eq!(
        (0..MAX_INFLIGHT).map(|_| rx.try_recv().unwrap()).count(),
        MAX_INFLIGHT
    );
    cache.complete(0, Ok(tiny_tile(1)));
    assert_eq!(cache.inflight(), MAX_INFLIGHT - 1);
    assert_eq!(cache.generation(), 1);
    assert!(!cache.request(0));
    assert!(cache.request(MAX_INFLIGHT as u64));
    assert_eq!(cache.inflight(), MAX_INFLIGHT);

    let (closed, rx) = test_cache(8);
    drop(rx);
    assert!(!closed.request(1));
    assert_eq!(closed.inflight(), 0);
    assert!(matches!(closed.lookup(1), Lookup::Pending));
}

#[test]
fn cached_hits_do_not_wait_for_request_coordination() {
    let (cache, _rx) = test_cache(8);
    cache.complete(1, Ok(tiny_tile(1)));
    let guard = cache.requests.lock().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = cache.clone();
    let job = std::thread::spawn(move || {
        tx.send(matches!(reader.lookup(1), Lookup::Ready(_)))
            .unwrap();
    });
    let result = rx.recv_timeout(Duration::from_secs(5));
    drop(guard);
    job.join().unwrap();
    assert!(result.expect("cached hit should bypass request mutex"));
}

#[test]
fn overview_warmup_yields_to_visible_work_and_visits_the_world_once() {
    use crate::tiles::TileWarmup;
    let (cache, mut rx) = test_cache(4096);
    let mut warmup = TileWarmup::startup_satellite();
    let foreground = make_key(Provider::Satellite, 10, 100, 100, 0);
    let other = make_key(Provider::Satellite, 10, 100, 101, 0);
    assert!(cache.request(foreground));
    assert!(cache.request(other));
    assert_eq!(rx.try_recv().unwrap(), foreground);
    assert_eq!(rx.try_recv().unwrap(), other);
    assert!(warmup.pump(&cache));
    assert!(rx.try_recv().is_err(), "visible work keeps priority");
    cache.complete(foreground, Ok(tiny_tile(1)));
    cache.complete(other, Ok(tiny_tile(1)));

    let mut keys = std::collections::HashSet::new();
    loop {
        let remaining = warmup.pump(&cache);
        assert!(cache.inflight() <= 2, "warmup must leave workers available");
        while let Ok(key) = rx.try_recv() {
            let (provider, z, x, y, rel) = unkey(key);
            assert_eq!(provider, Provider::Satellite);
            assert_eq!(rel, 0);
            assert!(z <= 4 && x < 1 << z && y < 1 << z);
            assert!(keys.insert(key), "warmup must not enqueue duplicates");
            cache.complete(key, Ok(tiny_tile(1)));
        }
        if !remaining {
            break;
        }
    }
    assert_eq!(keys.len(), 341);
    assert!(!warmup.pump(&cache));
    assert_eq!(cache.inflight(), 0);
}

#[test]
fn overview_skips_cached_loading_and_failed_tiles_without_blocking_foreground() {
    use crate::tiles::TileWarmup;
    let (cache, mut rx) = test_cache(4096);
    let cached = make_key(Provider::Satellite, 0, 0, 0, 0);
    let failed = make_key(Provider::Satellite, 1, 0, 0, 0);
    let loading = make_key(Provider::Satellite, 1, 0, 1, 0);
    cache.complete(cached, Ok(tiny_tile(1)));
    cache.complete(failed, Err(TileFailure::Error));
    assert!(cache.request(loading));
    assert_eq!(rx.try_recv().unwrap(), loading);
    let mut warmup = TileWarmup::startup_satellite();
    assert!(warmup.pump(&cache));
    let first = rx.try_recv().unwrap();
    assert_ne!(first, cached);
    assert_ne!(first, failed);
    assert_ne!(first, loading);
    assert!(rx.try_recv().is_err());
    assert!(cache.request(make_key(Provider::Satellite, 12, 1, 1, 0)));
}

#[test]
fn cancelling_overview_warmup_prevents_a_speculative_disk_refill() {
    let (cache, mut rx) = test_cache(4096);
    let mut warmup = crate::tiles::TileWarmup::startup_satellite();
    warmup.cancel();
    assert!(!warmup.pump(&cache));
    assert!(rx.try_recv().is_err());
    assert_eq!(cache.inflight(), 0);
}

#[tokio::test]
async fn clearing_preserves_memory_and_the_original_epoch_of_queued_requests() {
    let (tx, _rx) = tokio::sync::mpsc::channel(MAX_INFLIGHT);
    let mut cache = TileCache::with_budget(tx, 4096);
    cache.disk = DiskCache::new(std::env::temp_dir().join(format!(
        "globecraft-queued-clear-test-{}",
        std::process::id(),
    )));
    cache.complete(2, Ok(tiny_tile(42)));
    assert!(cache.request(1));
    cache.clear_disk_cache().await.unwrap();
    assert_eq!(cache.disk.epoch(), 1);
    assert!(matches!(cache.lookup(2), Lookup::Ready(_)));
    let requests = cache.requests.lock().unwrap();
    assert!(matches!(
        requests.get(&1),
        Some(RequestState::Loading(0, _))
    ));
}

#[test]
fn new_view_retires_queued_work_and_stops_downloads_it_left_keeping_the_overview() {
    let (cache, _tickets) = test_cache(4096);
    let left = make_key(Provider::Satellite, 10, 1, 1, 0);
    let stale = make_key(Provider::Satellite, 10, 2, 1, 0);
    let overview = make_key(Provider::Satellite, 2, 0, 0, 0);
    let visible = make_key(Provider::Satellite, 10, 3, 1, 0);
    assert!(cache.request(left));
    let running = cache.next_job().unwrap();
    assert_eq!(running.key, left);
    assert!(cache.request(stale));
    assert!(cache.request(overview));
    assert!(cache.request(visible));
    cache.prioritize_view(&[visible]);
    // The running download of a tile the view left is told to stop.
    assert_eq!(cache.inflight(), 2);
    assert!(matches!(cache.lookup(stale), Lookup::Absent));
    assert!(matches!(cache.lookup(left), Lookup::Absent));
    assert!(cache.downloading.lock().unwrap().keys().next().is_none());
    let stopped = running.cancel.notified();
    tokio::pin!(stopped);
    assert!(futures_ready(stopped.as_mut()));
    assert_eq!(cache.next_job().unwrap().key, visible);
    assert_eq!(cache.next_job().unwrap().key, overview);
    assert!(cache.next_job().is_none());
    for key in [visible, overview] {
        cache.complete(key, Ok(tiny_tile(42)));
    }
    assert_eq!(cache.inflight(), 0);
    assert!(
        cache.request(stale) && cache.request(left),
        "retired and stopped work can be requested again without a failure delay"
    );
}

/// Whether a future completes at its first poll.
fn futures_ready<F: std::future::Future>(future: std::pin::Pin<&mut F>) -> bool {
    let waker = std::task::Waker::noop();
    let mut context = std::task::Context::from_waker(waker);
    future.poll(&mut context).is_ready()
}

#[test]
fn each_source_downloads_at_most_its_parallel_limit() {
    let (cache, _tickets) = test_cache(4096);
    let limit = usize::from(Provider::Streets.source().max_parallel);
    let streets: Vec<_> = (0..=limit as u32)
        .map(|x| make_key(Provider::Streets, 12, x, 0, 0))
        .collect();
    let imagery = make_key(Provider::Satellite, 12, 0, 0, 0);
    for &key in &streets {
        assert!(cache.request(key));
    }
    assert!(cache.request(imagery));
    let jobs: Vec<_> = (0..limit).map(|_| cache.next_job().unwrap()).collect();
    assert!(jobs.iter().all(|job| unkey(job.key).0 == Provider::Streets));
    // The next streets tile waits; the imagery behind it does not.
    assert_eq!(cache.next_job().unwrap().key, imagery);
    assert!(cache.next_job().is_none());
    cache.downloading.lock().unwrap().remove(jobs[0].key);
    cache.complete(jobs[0].key, Ok(tiny_tile(1)));
    assert_eq!(cache.next_job().unwrap().key, streets[limit]);
}

#[test]
fn sources_on_one_host_share_its_downloads_and_its_pauses() {
    let (cache, _tickets) = test_cache(4096);
    // NASA GIBS serves the night lights and both polar caps, 4 at once each.
    let limit = Provider::NightLights.host_limit();
    assert_eq!(
        limit,
        usize::from(Provider::NightLights.source().max_parallel)
    );
    let lights: Vec<_> = (0..limit as u32)
        .map(|x| make_key(Provider::NightLights, 5, x, 0, 0))
        .collect();
    let north = make_key(Provider::PolarNorth, 3, 0, 0, 0);
    let imagery = make_key(Provider::Satellite, 12, 0, 0, 0);
    for &key in lights.iter().chain([&north, &imagery]) {
        assert!(cache.request(key));
    }
    let jobs: Vec<_> = (0..limit).map(|_| cache.next_job().unwrap()).collect();
    assert!(
        jobs.iter()
            .all(|job| unkey(job.key).0 == Provider::NightLights)
    );
    // The polar tile has slots of its own source left, but not of the host.
    assert_eq!(cache.next_job().unwrap().key, imagery);
    assert!(cache.next_job().is_none());
    cache.downloading.lock().unwrap().remove(jobs[0].key);
    cache.complete(jobs[0].key, Ok(tiny_tile(1)));
    assert_eq!(cache.next_job().unwrap().key, north);
    // A throttling answer to one of them pauses the host's other sources too.
    let south = make_key(Provider::PolarSouth, 3, 0, 0, 0);
    assert!(cache.request(south));
    cache.downloading.lock().unwrap().remove(north);
    cache.throttle(north, Duration::from_secs(60));
    assert!(cache.next_job().is_none(), "the host is pausing");
    let paused: Vec<_> = cache
        .diagnostics()
        .into_iter()
        .filter(|source| source.paused)
        .map(|source| source.provider)
        .collect();
    assert!(paused.contains(&Provider::PolarSouth) && paused.contains(&Provider::NightLights));
    assert!(!paused.contains(&Provider::Satellite));
}

#[test]
fn a_throttled_source_pauses_and_its_tile_waits_at_the_front() {
    let (cache, _tickets) = test_cache(4096);
    let first = make_key(Provider::Topo, 9, 0, 0, 0);
    let second = make_key(Provider::Topo, 9, 1, 0, 0);
    assert!(cache.request(first) && cache.request(second));
    let job = cache.next_job().unwrap();
    cache.downloading.lock().unwrap().remove(job.key);
    cache.throttle(job.key, Duration::from_millis(200));
    assert!(matches!(cache.lookup(first), Lookup::Pending));
    assert!(cache.next_job().is_none(), "the source is pausing");
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(cache.next_job().unwrap().key, first);
}

#[test]
fn retired_wake_tickets_stay_bounded_and_duplicate_priorities_do_not_duplicate_jobs() {
    let (cache, mut tickets) = test_cache(4096);
    for view in 0..100 {
        let keys: Vec<_> = (0..MAX_INFLIGHT)
            .map(|offset| make_key(Provider::Streets, 19, view * 100 + offset as u32, 0, 0))
            .collect();
        cache.prioritize_view(&keys);
        assert_eq!(cache.inflight(), MAX_INFLIGHT);
    }
    let visible = make_key(Provider::Streets, 19, 99999, 0, 0);
    cache.prioritize_view(&[visible, visible]);
    cache.prioritize_view(&[visible, visible]);
    assert_eq!(cache.inflight(), 1);
    let mut count = 0;
    while tickets.try_recv().is_ok() {
        count += 1;
    }
    assert!(count <= MAX_INFLIGHT);
    assert_eq!(cache.next_job().unwrap().key, visible);
    assert!(cache.next_job().is_none());
}
#[test]
fn failed_visible_tiles_keep_retry_deadlines_without_raster_invalidation() {
    let (cache, _rx) = test_cache(4096);
    cache.complete(1, Err(TileFailure::Error));
    assert!(cache.retry_delay(&[1]).unwrap() > Duration::ZERO);
    cache.requests.lock().unwrap().insert(
        1,
        RequestState::Failed(Instant::now() - FAILED_TILE_RETRY_DELAY),
    );
    assert_eq!(cache.retry_delay(&[1]), Some(Duration::ZERO));
    cache.prioritize_view(&[1]);
    assert_eq!(cache.inflight(), 1);
    assert_eq!(cache.retry_delay(&[1]), None);
    cache.complete(1, Ok(tiny_tile(10)));
    assert_eq!(cache.retry_delay(&[1]), None);
    assert_eq!(cache.retry_delay(&[2]), Some(Duration::ZERO));
}

#[test]
fn configured_budgets_reach_both_cache_implementations() {
    let directory = std::env::temp_dir().join("globecraft-budget-construction");
    let (send, _receive) = tokio::sync::mpsc::channel(1);
    let budgets = CacheBudgets {
        decoded_bytes: 32 * 1024 * 1024,
        disk_bytes: 64 * 1024 * 1024,
    };
    let cache = TileCache::with_budgets_at(send, budgets, directory);
    assert_eq!(cache.budgets(), budgets);
    assert_eq!(
        cache.ready.policy().max_capacity(),
        Some(budgets.decoded_bytes as u64)
    );
}

/// A 256 px PNG tile, as a tile server answers.
fn png_tile(shade: u8) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(256, 256, image::Rgba([shade, shade, shade, 255]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

/// Serves one tile with an `ETag`; a request carrying that tag gets 304. Every
/// request's head is recorded.
async fn etag_server(body: Vec<u8>, etag: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let heads = Arc::new(Mutex::new(Vec::new()));
    let seen = heads.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let (body, seen) = (body.clone(), seen.clone());
            tokio::spawn(async move {
                let mut buffer = vec![0; 4096];
                let read = socket.read(&mut buffer).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&buffer[..read]).to_lowercase();
                let unchanged = head.contains(&format!("if-none-match: {etag}"));
                seen.lock().unwrap().push(head);
                let reply = if unchanged {
                    format!(
                        "HTTP/1.1 304 Not Modified\r\netag: {etag}\r\nconnection: close\r\n\r\n"
                    )
                    .into_bytes()
                } else {
                    let mut reply = format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: image/png\r\netag: {etag}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                        body.len()
                    )
                    .into_bytes();
                    reply.extend_from_slice(&body);
                    reply
                };
                let _ = socket.write_all(&reply).await;
            });
        }
    });
    (base, heads)
}

#[test]
fn stored_tiles_past_their_age_are_asked_for_again_with_their_etag() {
    let runtime = crate::runtime::ServiceRuntime::new().unwrap();
    let dir = std::env::temp_dir().join(format!("globecraft-revalidate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (base, heads) = runtime
        .handle()
        .block_on(etag_server(png_tile(90), "\"v1\""));
    let key = make_key(Provider::Streets, 12, 2_000, 1_400, 0);
    let wait_for = |what: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !what() {
            assert!(Instant::now() < deadline, "timed out");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    // First visit: downloaded and stored with its tag.
    {
        let cache = TileCache::with_fixture_source(|| {}, runtime.handle(), dir.clone(), &base);
        assert!(cache.request(key));
        wait_for(&|| matches!(cache.lookup(key), Lookup::Ready(_)));
        wait_for(&|| cache.disk.writes_in_progress() == 0);
        let path = cache.disk.path(key).unwrap();
        let (_, validity) = runtime.handle().block_on(cache.disk.read(&path)).unwrap();
        let validity = validity.expect("a downloaded tile keeps its validity");
        assert_eq!(validity.etag.as_deref(), Some("\"v1\""));
        assert!(now_secs() - validity.fetched_secs < 60);
        // Make it 31 days old: past OpenStreetMap's 30.
        let old = Validity {
            fetched_secs: now_secs() - 31 * SECS_PER_DAY,
            ..validity
        };
        runtime
            .handle()
            .block_on(cache.disk.set_validity(&path, old, cache.disk.epoch()))
            .unwrap();
    }
    assert_eq!(heads.lock().unwrap().len(), 1);
    // Next session: shown from disk at once, then asked for with If-None-Match.
    let cache = TileCache::with_fixture_source(|| {}, runtime.handle(), dir.clone(), &base);
    let unchanged_before = crate::download_stats::not_modified();
    assert!(cache.request(key));
    wait_for(&|| matches!(cache.lookup(key), Lookup::Ready(_)));
    wait_for(&|| heads.lock().unwrap().len() == 2);
    assert!(heads.lock().unwrap()[1].contains("if-none-match: \"v1\""));
    wait_for(&|| crate::download_stats::not_modified() > unchanged_before);
    let path = cache.disk.path(key).unwrap();
    wait_for(&|| {
        runtime
            .handle()
            .block_on(cache.disk.read(&path))
            .and_then(|(_, validity)| validity)
            .is_some_and(|validity| now_secs() - validity.fetched_secs < 60)
    });
    drop(cache);
    // A fresh tile is not asked for again.
    let cache = TileCache::with_fixture_source(|| {}, runtime.handle(), dir.clone(), &base);
    assert!(cache.request(key));
    wait_for(&|| matches!(cache.lookup(key), Lookup::Ready(_)));
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(heads.lock().unwrap().len(), 2);
    drop(cache);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn only_changing_sources_are_revalidated_and_old_caches_start_fresh() {
    let now = 1_000_000_000;
    let fetched = |days: i64| Validity {
        fetched_secs: now - days * SECS_PER_DAY,
        ..Validity::default()
    };
    assert_eq!(
        needs_revalidation(Provider::Streets, Some(&fetched(31)), now),
        Some(true)
    );
    assert_eq!(
        needs_revalidation(Provider::Streets, Some(&fetched(29)), now),
        Some(false)
    );
    assert_eq!(
        needs_revalidation(Provider::Streets, None, now),
        Some(false)
    );
    assert_eq!(
        needs_revalidation(Provider::Satellite, Some(&fetched(181)), now),
        Some(true)
    );
    for never in [
        Provider::TerrainDem,
        Provider::Wayback,
        Provider::NightLights,
    ] {
        assert_eq!(needs_revalidation(never, Some(&fetched(10_000)), now), None);
    }
}

#[test]
fn expired_failures_leave_the_request_map_in_passes_and_missing_tiles_stay() {
    let (cache, _rx) = test_cache(4096);
    cache.complete(1, Err(TileFailure::Unavailable));
    let expired = Instant::now() - FAILED_TILE_RETRY_DELAY;
    {
        let mut requests = cache.requests.lock().unwrap();
        for key in 10..10 + REQUEST_PRUNE_MIN_ENTRIES as TileKey {
            requests.insert(key, RequestState::Failed(expired));
        }
    }
    cache.complete(2, Ok(tiny_tile(10)));
    let requests = cache.requests.lock().unwrap();
    assert_eq!(requests.len(), 1, "only the missing tile is remembered");
    assert!(matches!(requests.get(&1), Some(RequestState::Unavailable)));
    drop(requests);
    assert_eq!(
        cache.prune_above.load(Ordering::Relaxed),
        REQUEST_PRUNE_MIN_ENTRIES
    );
}

#[test]
fn a_paused_host_does_not_hold_the_slots_of_other_hosts() {
    let (cache, _tickets) = test_cache(4096);
    let imagery: Vec<_> = (0..MAX_INFLIGHT as u32)
        .map(|x| make_key(Provider::Satellite, 12, x, 0, 0))
        .collect();
    for &key in &imagery {
        assert!(cache.request(key));
    }
    let lights = make_key(Provider::NightLights, 5, 0, 0, 0);
    assert!(!cache.request(lights), "every slot is taken");
    assert_eq!(cache.retry_delay(&[lights]), None);
    // The imagery host answers 429: its tiles wait, and stop holding the slots.
    let job = cache.next_job().unwrap();
    cache.downloading.lock().unwrap().remove(job.key);
    cache.throttle(job.key, Duration::from_secs(60));
    assert_eq!(cache.retry_delay(&[lights]), Some(Duration::ZERO));
    assert!(cache.request(lights), "the paused imagery leaves room");
    assert!(
        !cache.request(make_key(Provider::Satellite, 12, 0, 1, 0)),
        "the paused host gets no more"
    );
    assert_eq!(cache.next_job().unwrap().key, lights);
}

#[test]
fn loaded_colour_takes_the_finest_ready_tile_and_never_requests() {
    let (cache, _rx) = test_cache(1 << 20);
    let (lat, lon): (f64, f64) = (48.137, 11.575);
    let at = |zoom: u8| {
        let n = f64::from(1u32 << zoom);
        let s = lat.to_radians().sin();
        let v = 0.5 - ((1.0 + s) / (1.0 - s)).ln() / (4.0 * std::f64::consts::PI);
        let x = ((lon + 180.0) / 360.0 * n) as u32;
        make_key(Provider::Satellite, zoom, x, (v * n) as u32, 0)
    };
    let colour = |cache: &TileCache, coarsest| {
        cache.loaded_colour(Provider::Satellite, 0, (lat, lon), 0.0001, coarsest)
    };
    assert!(colour(&cache, 12).is_none());
    cache.complete(at(12), Ok(tiny_tile(51)));
    cache.complete(at(15), Ok(tiny_tile(204)));
    assert!((colour(&cache, 12).unwrap().x - 0.8).abs() < 1e-6);
    // A coarser tile than asked for is not used.
    cache.complete(at(10), Ok(tiny_tile(0)));
    assert!(colour(&cache, 16).is_none());
    assert_eq!(cache.inflight(), 0);
}

#[test]
fn only_fine_imagery_colours_the_buildings_again() {
    let (cache, _rx) = test_cache(1 << 20);
    let fine = make_key(Provider::Satellite, FINE_IMAGERY_ZOOM, 1, 1, 0);
    cache.complete(
        make_key(Provider::Satellite, FINE_IMAGERY_ZOOM - 1, 1, 1, 0),
        Ok(tiny_tile(1)),
    );
    cache.complete(make_key(Provider::Streets, 16, 1, 1, 0), Ok(tiny_tile(1)));
    cache.complete(
        make_key(Provider::TerrainDem, 14, 1, 1, 0),
        Ok(tiny_tile(1)),
    );
    cache.complete(
        make_key(Provider::Satellite, 16, 2, 2, 0),
        Err(TileFailure::Error),
    );
    assert_eq!(cache.imagery_generation(), 0);
    cache.complete(fine, Ok(tiny_tile(1)));
    assert_eq!(cache.imagery_generation(), 1);
    assert_eq!(cache.generation(), 5);
}

#[test]
fn a_panicking_download_becomes_an_error_and_its_worker_goes_on() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    runtime.block_on(async {
        let panicked = CatchPanic(Box::pin(async {
            tokio::task::yield_now().await;
            panic!("no certificate verifier");
        }))
        .await;
        assert_eq!(panicked, Err::<(), _>("no certificate verifier".to_owned()));
        let finished = CatchPanic(Box::pin(async {
            tokio::task::yield_now().await;
            7
        }))
        .await;
        assert_eq!(finished, Ok(7));
    });
}

/// The memoised lookup reads the same heights as `loaded_elevation_m`, from the finest
/// loaded level under each point, and none where no elevation is loaded.
#[test]
fn loaded_elevation_matches_the_cache_lookup() {
    let (cache, _rx) = test_cache(64 << 20);
    let dem = |seed: f32| {
        let size = 8;
        let heights = (0..size * size)
            .map(|i| seed + (i % size) as f32 * 7.0 + (i / size) as f32 * 3.0)
            .collect();
        Tile {
            w: 1,
            h: 1,
            px: vec![0, 0, 0, 255],
            elevation: Some(crate::tiles::Elevation::from_heights(size, heights)),
            arrived: None,
            means: Vec::new(),
        }
    };
    // Level 2 over the whole north-east quarter, level 5 in part of it, and an
    // imagery-like tile without heights at level 4 elsewhere.
    for x in 0..4 {
        for y in 0..4 {
            cache.complete(
                make_key(Provider::TerrainDem, 2, x, y, 0),
                Ok(dem((x * 4 + y) as f32)),
            );
        }
    }
    cache.complete(make_key(Provider::TerrainDem, 5, 17, 10, 0), Ok(dem(500.0)));
    cache.complete(make_key(Provider::TerrainDem, 4, 3, 3, 0), Ok(tiny_tile(1)));
    cache.ready.run_pending_tasks();
    for zoom in [3u8, 7, 12] {
        let loaded = LoadedElevation::new(&cache, zoom);
        for i in 0..4000 {
            let lat = -80.0 + 160.0 * ((i * 37) % 1000) as f64 / 1000.0;
            let lon = -179.0 + 358.0 * ((i * 61) % 997) as f64 / 997.0;
            assert_eq!(
                loaded.height_m(lat, lon),
                cache.loaded_elevation_m(lat, lon, zoom),
                "{lat} {lon} at {zoom}"
            );
        }
        // Around the finer tile (latitudes 48.9–55.8, longitudes 11.25–22.5) too.
        let mut finer = 0;
        for i in 0..2000 {
            let lat = 47.0 + 10.0 * (i % 50) as f64 / 50.0;
            let lon = 10.0 + 14.0 * (i / 50) as f64 / 40.0;
            let height = loaded.height_m(lat, lon);
            assert_eq!(height, cache.loaded_elevation_m(lat, lon, zoom));
            finer += usize::from(height.is_some_and(|height| height >= 500.0));
        }
        assert_eq!(finer > 0, zoom >= 5, "the finer tile read at {zoom}");
    }
}

/// The plain basemap downloads nothing: its tiles are one colour, ready at once
/// (Julien, 2026-12-02).
#[test]
fn plain_tiles_are_made_at_once_without_downloads() {
    let plain = Provider::from_code("plain").expect("plain basemap");
    assert!(!plain.is_imagery());
    let (cache, _rx) = test_cache(1 << 24);
    let key = make_key(plain, 2, 1, 3, 0);
    assert!(!cache.request(key), "nothing to request");
    assert_eq!(cache.inflight(), 0);
    let Lookup::Ready(tile) = cache.lookup(key) else {
        panic!("a plain tile is ready at once");
    };
    let (w, h, px) = tile.rgba();
    assert_eq!((w, h), (256, 256));
    let colour = plain.source().plain_colour().unwrap();
    assert!(px.chunks_exact(4).all(|p| p[..3] == colour && p[3] == 255));
    assert!(cache.ready_tiles(plain, 0).iter().any(|(k, _)| *k == key));
}

/// Live check of regional terrain through the whole cache (run by hand: `cargo test -p
/// globecraft-data live_regional_terrain -- --ignored --nocapture`): an elevation tile
/// in Prague is shown from Mapterhorn at once and replaced by the one with ČÚZK's
/// heights once they are downloaded; one finer than Mapterhorn's in Amsterdam comes
/// from AHN over Mapterhorn's coarser tile.
#[test]
#[ignore = "asks public map services"]
fn live_regional_terrain_replaces_the_base_tile() {
    let runtime = crate::runtime::ServiceRuntime::new().unwrap();
    let root = std::env::temp_dir().join(format!("globecraft-regional-{}", std::process::id()));
    let cache = TileCache::with_cache_dir(|| {}, runtime.handle(), root.clone());
    let tile_of = |lat: f64, lon: f64, z: u8| {
        let n = f64::from(1u32 << z);
        let x = ((lon + 180.0) / 360.0 * n) as u32;
        let y = ((1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) / 2.0 * n) as u32;
        make_key(Provider::TerrainDem, z, x, y, 0)
    };
    for (place, key) in [
        ("Prague z15", tile_of(50.087, 14.421, 15)),
        ("Amsterdam z17", tile_of(52.373, 4.893, 17)),
    ] {
        let started = Instant::now();
        assert!(cache.request(key));
        let mut first: Option<(Duration, Arc<Tile>)> = None;
        let mut unavailable_at = None;
        loop {
            match cache.lookup(key) {
                Lookup::Ready(tile) => match &first {
                    None => first = Some((started.elapsed(), tile)),
                    Some((_, shown)) if !Arc::ptr_eq(shown, &tile) => {
                        let (old, new) = (
                            shown.elevation().unwrap().heights(),
                            tile.elevation().unwrap().heights(),
                        );
                        let changed = old.iter().zip(new).filter(|(a, b)| (*a - *b).abs() > 0.05);
                        println!(
                            "{place}: base at {:?}, regional at {:?}, {} of {} heights changed, {:.1} to {:.1} m",
                            first.as_ref().unwrap().0,
                            started.elapsed(),
                            changed.count(),
                            new.len(),
                            new.iter().copied().fold(f32::INFINITY, f32::min),
                            new.iter().copied().fold(f32::NEG_INFINITY, f32::max),
                        );
                        break;
                    }
                    Some(_) => {}
                },
                Lookup::Unavailable if unavailable_at.is_none() => {
                    unavailable_at = Some(started.elapsed());
                    println!("{place}: no Mapterhorn tile, shown after {unavailable_at:?}");
                }
                _ => {}
            }
            if let (Some((_, tile)), Some(_)) = (&first, unavailable_at) {
                let heights = tile.elevation().unwrap().heights();
                println!(
                    "{place}: regional only at {:?}, {:.1} to {:.1} m",
                    started.elapsed(),
                    heights.iter().copied().fold(f32::INFINITY, f32::min),
                    heights.iter().copied().fold(f32::NEG_INFINITY, f32::max)
                );
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(120),
                "{place}: timed out"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

/// Live check of the Seafloor (run by hand: `cargo test -p globecraft-data
/// live_seafloor -- --ignored --nocapture`): an elevation tile over the Atlantic
/// stands at the sea's surface without it and kilometres deep with it.
#[test]
#[ignore = "asks public map services"]
fn live_seafloor_lays_the_atlantics_depths_in() {
    let runtime = crate::runtime::ServiceRuntime::new().unwrap();
    let root = std::env::temp_dir().join(format!("globecraft-seafloor-{}", std::process::id()));
    let deepest = |on: bool| {
        super::super::regional::set_seafloor(on);
        let cache = TileCache::with_cache_dir(|| {}, runtime.handle(), root.join(on.to_string()));
        // Zoom 6 over the Mid-Atlantic Ridge west of the Azores.
        let key = make_key(Provider::TerrainDem, 6, 25, 24, 0);
        assert!(cache.request(key));
        let started = Instant::now();
        loop {
            match cache.lookup(key) {
                Lookup::Ready(tile) => {
                    let heights = tile.elevation().unwrap().heights();
                    return heights.iter().copied().fold(f32::INFINITY, f32::min);
                }
                // Mapterhorn has no tile over the open sea: the sea's surface.
                Lookup::Unavailable if !on => return 0.0,
                Lookup::Unavailable => panic!("no tile"),
                Lookup::Absent if cache.failed(key) => panic!("failed"),
                _ => {}
            }
            assert!(started.elapsed() < Duration::from_secs(60), "timed out");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let surface = deepest(false);
    let floor = deepest(true);
    super::super::regional::set_seafloor(false);
    println!("Atlantic at zoom 6: {surface} m without the Seafloor, {floor} m with it");
    assert_eq!(surface, 0.0);
    assert!(floor < -2_000.0);
    let _ = std::fs::remove_dir_all(root);
}
