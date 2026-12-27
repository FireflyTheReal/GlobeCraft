use super::*;
use globecraft_core::{camera::Cam, math::ll_to_v3};
use globecraft_data::tiles::{Lookup, Provider, make_key};

#[test]
#[ignore = "requires a native GPU; run explicitly with --ignored --nocapture"]
fn gpu_overview_matches_cpu() {
    let mut gpu = GpuRenderer::new().expect("native GPU adapter and validated shader");
    // An aurora oval of 80 % from 60° to 75° of latitude, north and south.
    let rows: Vec<serde_json::Value> = (0..360)
        .flat_map(|lon| (-90..=90).map(move |lat: i32| (lon, lat)))
        .map(|(lon, lat)| {
            serde_json::json!([
                lon,
                lat,
                if (60..=75).contains(&lat.abs()) {
                    80
                } else {
                    0
                }
            ])
        })
        .collect();
    let aurora = crate::aurora::AuroraCfg {
        grid: Arc::new(
            globecraft_data::aurora::AuroraGrid::parse(&serde_json::json!({
                "Observation Time": "2026-11-04T04:00:00Z",
                "Forecast Time": "2026-11-04T04:00:00Z",
                "coordinates": rows,
            }))
            .unwrap(),
        ),
        opacity: 1.0,
    };
    // Water in stripes of 10° of longitude, shining more toward the east of each.
    let water = Arc::new(image::GrayImage::from_fn(360, 180, |x, _| {
        image::Luma([((x % 20) * 12) as u8])
    }));
    let sky_image = Arc::new(
        globecraft_data::sky::SkyImage::decode(include_bytes!(
            "../../../../assets/sky/milkyway-2020-4k-sdr.jpg"
        ))
        .unwrap(),
    );
    let image = image::RgbaImage::from_fn(256, 256, |x, y| {
        image::Rgba([x as u8, y as u8, (x ^ y) as u8, 255])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let tile = Arc::new(Tile::decode(bytes.get_ref()).unwrap());
    // The night lights' tile: another pattern, so a mixed-up lookup shows.
    let image = image::RgbaImage::from_fn(256, 256, |x, y| {
        image::Rgba([(x / 2 + y / 2) as u8, 255 - y as u8, 255 - x as u8, 255])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let lights_tile = Arc::new(Tile::decode(bytes.get_ref()).unwrap());
    const LIGHTS_EDITION: u16 = 1;
    let lights_key = make_key(Provider::NightLights, 0, 0, 0, LIGHTS_EDITION);
    let (w, h) = (65, 49);
    // The GPU matches the CPU within one level per channel almost everywhere: its f32
    // trigonometry moves a few texel lookups on the test pattern's sharp edges. The
    // error statistics are reported and bounded (`PARITY_SHARE_OVER_ONE`). A software
    // rasterizer (accepted only with GLOBECRAFT_GPU_ALLOW_SOFTWARE, for CI without a
    // GPU) may hand a frame back to the CPU, as the app does; a GPU must not.
    let software = gpu.software;
    let (mut channels, mut over_one, mut total_error, mut fallbacks) =
        (0usize, 0usize, 0u64, 0usize);
    use globecraft_core::earth_model::EarthModel;
    for (provider, model) in
        Provider::basemaps().flat_map(|provider| EarthModel::ALL.map(|model| (provider, model)))
    {
        for (lat, lon, alt) in [
            (-15.0, -50.0, 14000.0),
            (89.9, 179.9, 1000.0),
            (-89.9, -179.9, 14000.0),
            (0.0, 180.0, 30000.0),
            // The polar caps' edge and a mid-latitude view, where the ellipsoid's
            // normal leans furthest from the sphere's.
            (78.0, 15.0, 5000.0),
            (45.0, 9.0, 2500.0),
            // Under the sun: its glint off the water.
            (20.0, 45.0, 8000.0),
        ] {
            for (enabled, lights) in [(false, false), (true, false), (false, true), (true, true)] {
                let cam = Cam {
                    lat,
                    lon,
                    alt,
                    heading: 25.0,
                    tilt: 0.0,
                    look_up: 0.0,
                };
                let request = RenderRequest {
                    width: w,
                    height: h,
                    cam,
                    basis: cam.basis_for_model(w as f64 / h as f64, model),
                    cfg: crate::RenderCfg {
                        sky: enabled.then(|| {
                            crate::celestial::SkyBackdrop::new(
                                sky_image.clone(),
                                1_760_000_000.0,
                                cam,
                                ll_to_v3(20.0, 45.0),
                                false,
                            )
                            .unwrap()
                        }),
                        rel: 7,
                        grid_step: 10.0,
                        atmo: enabled,
                        sun: enabled.then(|| ll_to_v3(20.0, 45.0)),
                        night_lights: lights.then_some(LIGHTS_EDITION),
                        glint: enabled.then(|| water.clone()),
                        aurora: lights.then(|| aurora.clone()),
                        ..crate::RenderCfg::plain(provider)
                    },
                    overlays: None,
                    aircraft: None,
                    live_layers: None,
                    rasters: Vec::new(),
                    compare: None,
                    presentation: 0,
                };
                for (loaded, pending) in [(false, false), (false, true), (true, false)] {
                    let key = make_key(provider, 0, 0, 0, 7);
                    let slots = gpu
                        .upload(&if loaded {
                            vec![(key, tile.clone()), (lights_key, lights_tile.clone())]
                        } else {
                            Vec::new()
                        })
                        .unwrap();
                    let lookup = |k| {
                        if loaded && k == key {
                            Lookup::Ready(tile.clone())
                        } else if loaded && k == lights_key {
                            Lookup::Ready(lights_tile.clone())
                        } else if pending && (k == key || k == lights_key) {
                            Lookup::Pending
                        } else {
                            Lookup::Absent
                        }
                    };
                    let (cpu, cpu_misses, cpu_waiting) =
                        crate::render_pixels_tracked(w, h, &request.basis, &request.cfg, &lookup);
                    let rendered = gpu.overview.render(
                        overview::Context {
                            device: &gpu.device,
                            queue: &gpu.queue,
                            atlas: &gpu.view,
                            means: &gpu.means,
                            walk: None,
                        },
                        &request,
                        &slots,
                        &lookup,
                        Vec::new(),
                    );
                    let frame = match rendered {
                        Ok(frame) => frame.view,
                        Err((error, _, _)) if software => {
                            println!(
                                "FALLBACK {provider:?} {model:?} ({lat},{lon}) alt={alt}: {error}"
                            );
                            fallbacks += 1;
                            continue;
                        }
                        Err((error, _, _)) => panic!("{error}"),
                    };
                    channels += cpu.len();
                    total_error += frame
                        .pixels
                        .iter()
                        .zip(&cpu)
                        .map(|(a, e)| u64::from(a.abs_diff(*e)))
                        .sum::<u64>();
                    let diffs: Vec<(usize, u8)> = frame
                        .pixels
                        .iter()
                        .zip(&cpu)
                        .enumerate()
                        .map(|(i, (a, e))| (i, a.abs_diff(*e)))
                        .filter(|(_, d)| *d > 1)
                        .collect();
                    over_one += diffs.len();
                    if !diffs.is_empty() {
                        let max = diffs.iter().map(|d| d.1).max().unwrap();
                        let pixels: Vec<(usize, usize)> = diffs
                            .iter()
                            .take(12)
                            .map(|(i, _)| ((i / 4) % w, (i / 4) / w))
                            .collect();
                        println!(
                            "DIFF {provider:?} {model:?} ({lat},{lon}) alt={alt} enabled={enabled} lights={lights} loaded={loaded} pending={pending}: {} channels >1, max {max}, at {pixels:?}",
                            diffs.len()
                        );
                    }
                    assert_eq!(
                        frame
                            .waiting
                            .iter()
                            .copied()
                            .collect::<std::collections::HashSet<_>>(),
                        cpu_waiting.into_iter().collect(),
                        "pending and missing dependencies must match CPU"
                    );
                    let actual: std::collections::HashSet<_> = frame.requests.into_iter().collect();
                    let expected = cpu_misses.into_iter().map(|entry| entry.0).collect();
                    assert_eq!(actual, expected, "requested tile coverage must match CPU");
                }
            }
        }
    }
    let mean = total_error as f64 / channels.max(1) as f64;
    let share = over_one as f64 / channels.max(1) as f64;
    println!(
        "PARITY {}: {channels} channels, mean error {mean:.4}, {:.3}% over 1, {fallbacks} frames handed to the CPU",
        if software { "software adapter" } else { "GPU" },
        share * 100.0
    );
    assert!(
        mean < 0.01 && share < PARITY_SHARE_OVER_ONE,
        "parity too loose: mean error {mean}, {share} of channels over one level"
    );
    assert!(
        software || fallbacks == 0,
        "a GPU must render every overview frame"
    );
    assert!(
        gpu.upload(&[(
            0,
            Arc::new(Tile::decode(include_bytes!("../../tests/fixtures/tile.png")).unwrap())
        )])
        .is_err()
    );
    assert!(
        gpu.upload(
            &(0..MAX_ATLAS_LAYERS as u64 + 1)
                .map(|key| (key, tile.clone()))
                .collect::<Vec<_>>()
        )
        .is_err()
    );
    gpu.device.destroy();
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    assert!(
        gpu.failure.lock().unwrap().is_some(),
        "device loss must be reported for CPU fallback"
    );
}

/// The LiDAR view from afar (`terrain::far`): the GPU colours and shades the globe by
/// the global height map as the CPU does. Installs made-up heights for the process.
#[test]
#[ignore = "requires a native GPU; run explicitly with --ignored --nocapture"]
fn gpu_far_lidar_view_matches_cpu() {
    let mut gpu = GpuRenderer::new().expect("native GPU adapter and validated shader");
    crate::terrain::far::install(crate::terrain::far::FarHeights::from_fn(|lat, lon| {
        (4_000.0 * (lat.to_radians() * 3.0).sin() * (lon.to_radians() * 2.0).cos()) as f32
    }));
    let software = gpu.software;
    let (w, h) = (65, 49);
    let (mut channels, mut over_one, mut total_error) = (0usize, 0usize, 0u64);
    use globecraft_core::earth_model::EarthModel;
    for model in EarthModel::ALL {
        for (lat, lon, alt, grey) in [
            (-15.0, -50.0, 14_000.0, false),
            (45.0, 9.0, 2_500.0, false),
            (20.0, 10.0, 1_000.0, false),
            (20.0, 10.0, 1_000.0, true),
        ] {
            let cam = Cam {
                lat,
                lon,
                alt,
                heading: 25.0,
                tilt: 0.0,
                look_up: 0.0,
            };
            let request = RenderRequest {
                width: w,
                height: h,
                cam,
                basis: cam.basis_for_model(w as f64 / h as f64, model),
                cfg: crate::RenderCfg {
                    lidar: Some(crate::LidarRelief {
                        low_m: -1_400.0,
                        high_m: 6_000.0,
                        grey,
                    }),
                    ..crate::RenderCfg::plain(Provider::Satellite)
                },
                overlays: None,
                aircraft: None,
                live_layers: None,
                rasters: Vec::new(),
                compare: None,
                presentation: 0,
            };
            let slots = gpu.upload(&[]).unwrap();
            let lookup = |_| Lookup::Absent;
            let (cpu, _, _) =
                crate::render_pixels_tracked(w, h, &request.basis, &request.cfg, &lookup);
            let rendered = gpu.overview.render(
                overview::Context {
                    device: &gpu.device,
                    queue: &gpu.queue,
                    atlas: &gpu.view,
                    means: &gpu.means,
                    walk: None,
                },
                &request,
                &slots,
                &lookup,
                Vec::new(),
            );
            let frame = match rendered {
                Ok(frame) => frame.view,
                Err((error, _, _)) if software => {
                    println!("FALLBACK {model:?} ({lat},{lon}) alt={alt}: {error}");
                    continue;
                }
                Err((error, _, _)) => panic!("{error}"),
            };
            channels += cpu.len();
            for (a, e) in frame.pixels.iter().zip(&cpu) {
                total_error += u64::from(a.abs_diff(*e));
                over_one += usize::from(a.abs_diff(*e) > 1);
            }
            // The colours vary over the view: the heights are seen, not one colour.
            let colours: std::collections::HashSet<&[u8]> = cpu.chunks(4).collect();
            assert!(
                grey || colours.len() > 20,
                "{model:?} ({lat},{lon}): {}",
                colours.len()
            );
        }
    }
    let mean = total_error as f64 / channels.max(1) as f64;
    let share = over_one as f64 / channels.max(1) as f64;
    println!(
        "FAR PARITY: {channels} channels, mean error {mean:.4}, {:.3}% over 1",
        share * 100.0
    );
    assert!(channels > 0, "no frame drawn by the GPU");
    assert!(
        mean < 0.05 && share < PARITY_SHARE_OVER_ONE,
        "parity too loose: mean error {mean}, {share} of channels over one level"
    );
}

#[test]
fn unsupported_views_choose_precision_instead_of_truncating_gpu_work() {
    let cam = Cam {
        lat: -15.0,
        lon: -50.0,
        heading: 25.0,
        alt: 14000.0,
        tilt: 0.0,
        look_up: 0.0,
    };
    let mut request = RenderRequest {
        width: 2000,
        height: 1488,
        cam,
        basis: cam.basis(2000.0 / 1488.0),
        cfg: crate::RenderCfg {
            grid_step: 10.0,
            atmo: true,
            ..crate::RenderCfg::plain(Provider::Satellite)
        },
        overlays: None,
        aircraft: None,
        live_layers: None,
        rasters: Vec::new(),
        presentation: 0,
        compare: None,
    };
    assert!(GpuRenderer::supports(&request));
    // The default Earth model and a view of a pole are the GPU's too.
    request.cam.lat = 80.0;
    request.basis = request.cam.basis_for_model(
        request.width as f64 / request.height as f64,
        globecraft_core::earth_model::EarthModel::Wgs84,
    );
    assert!(GpuRenderer::supports(&request));
    let at = |request: &mut RenderRequest, alt: f64, tilt: f64| {
        request.cam.alt = alt;
        request.cam.tilt = tilt;
        request.basis = request.cam.basis_for_model(
            request.width as f64 / request.height as f64,
            globecraft_core::earth_model::EarthModel::Wgs84,
        );
    };
    // Close views are the GPU's too (roadmap D8): from inside the air (G2), with
    // levels to 20 from the map near the camera (G3).
    for (alt, tilt) in [(0.15, 0.0), (0.15, 80.0), (130.0, 60.0), (260.0, 60.0)] {
        at(&mut request, alt, tilt);
        assert!(GpuRenderer::supports(&request), "{alt} km at {tilt}°");
    }
    at(&mut request, 14000.0, 0.0);
    request.cfg.grid = true;
    assert!(!GpuRenderer::supports(&request));
    request.cfg.grid = false;
    request.width = usize::MAX;
    assert!(!GpuRenderer::supports(&request));
    request.width = 0;
    assert!(!GpuRenderer::supports(&request));
}

#[test]
fn motion_and_idle_frames_choose_the_same_level() {
    let cam = Cam {
        lat: 40.0,
        lon: 71.0,
        heading: 0.0,
        alt: 2000.0,
        tilt: 0.0,
        look_up: 0.0,
    };
    let request = |width: usize, height: usize, lod_scale: f32| RenderRequest {
        width,
        height,
        cam,
        basis: cam.basis(width as f64 / height as f64),
        cfg: crate::RenderCfg {
            grid_step: 10.0,
            atmo: true,
            lod_scale,
            ..crate::RenderCfg::plain(Provider::Satellite)
        },
        overlays: None,
        aircraft: None,
        live_layers: None,
        rasters: Vec::new(),
        presentation: 0,
        compare: None,
    };
    // The motion raster is 0.4 of the idle one; both pick the idle raster's level.
    let idle = super::overview::supported_zoom(&request(2000, 1250, 1.0));
    let motion = super::overview::supported_zoom(&request(800, 500, 0.4));
    assert!(idle.is_some());
    assert_eq!(idle, motion);
}

#[test]
fn the_self_check_accepts_rounding_and_refuses_wrong_pictures() {
    let cpu = vec![100u8; 4000];
    let mut gpu = cpu.clone();
    gpu[..2000].fill(101);
    assert_eq!(parity(&gpu, &cpu), Ok(()), "one level is rounding");
    // A few channels two levels off are imagery contours; many are a wrong picture.
    gpu[..39].fill(102);
    assert_eq!(parity(&gpu, &cpu), Ok(()));
    gpu[..40].fill(102);
    assert_eq!(parity(&gpu, &cpu), Err((40, 2)));
    let mut gpu = cpu.clone();
    gpu[7] = 100 + IMAGERY_MAX_DIFFERENCE + 1;
    assert_eq!(parity(&gpu, &cpu), Err((1, IMAGERY_MAX_DIFFERENCE + 1)));
    assert!(parity(&cpu[..8], &cpu).is_err(), "a short picture");
}

/// The relief march (`relief`) on synthetic Himalayan relief (`terrain_views`' views):
/// with its starts the CPU draws the same picture, and marches fewer steps.
#[test]
#[ignore = "requires a native GPU; run explicitly with --ignored --nocapture"]
fn gpu_relief_march_keeps_the_cpu_picture() {
    relief_march_keeps_the_cpu_picture(false);
}

/// The same with the Seafloor: the mountains 6.5 km under the sea's surface, every one
/// of them below it, the walk going on to the 11 km floor as the CPU's march does.
#[test]
#[ignore = "requires a native GPU; run explicitly with --ignored --nocapture"]
fn gpu_relief_march_keeps_the_cpu_picture_under_the_sea() {
    relief_march_keeps_the_cpu_picture(true);
}

/// Heights this far down for the Seafloor's walk: under the sea everywhere.
const UNDER_THE_SEA_M: f32 = -6_500.0;

fn relief_march_keeps_the_cpu_picture(seafloor: bool) {
    relief_variant();
    use std::sync::Mutex;
    let mut gpu = GpuRenderer::new().expect("native GPU adapter and validated shader");
    let tiles: Mutex<HashMap<TileKey, Arc<Tile>>> = Mutex::new(HashMap::new());
    let lookup = |key: TileKey| {
        let (provider, z, x, y, _) = globecraft_data::tiles::unkey(key);
        if provider == Provider::Satellite && z > 14 {
            return Lookup::Unavailable;
        }
        let mut tiles = tiles.lock().unwrap();
        Lookup::Ready(Arc::clone(tiles.entry(key).or_insert_with(|| {
            if provider == Provider::TerrainDem {
                let shift = if seafloor { UNDER_THE_SEA_M } else { 0.0 };
                crate::tests::probe_dem_tile_shifted(z, x, y, shift)
            } else {
                crate::tests::probe_image_tile(z, x, y)
            }
        })))
    };
    // `GLOBECRAFT_RELIEF_PROBE_SIZE=1920x1200` times a full window on a real GPU.
    let (width, height) = std::env::var("GLOBECRAFT_RELIEF_PROBE_SIZE")
        .ok()
        .and_then(|size| {
            let (w, h) = size.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        // Not whole workgroups (8 pixels) across or down: the edges' partial ones count.
        .unwrap_or((324, 203));
    let mut failures = Vec::new();
    // `GLOBECRAFT_RELIEF_PROBE_VIEWS=tilt-16km,top-16km` runs only those.
    let only = std::env::var("GLOBECRAFT_RELIEF_PROBE_VIEWS").ok();
    for (name, alt, tilt, heading) in [
        ("top-16km", 16.0, 0.0, 0.0),
        ("tilt-16km", 16.0, 70.0, 0.0),
        ("tilt-52km", 52.0, 75.0, 0.0),
        ("tilt-6km", 6.0, 72.0, 30.0),
        ("tilt85-3km", 3.0, 85.0, 30.0),
    ] {
        if only
            .as_ref()
            .is_some_and(|only| !only.split(',').any(|view| view == name))
        {
            continue;
        }
        let cam = Cam {
            lat: 30.3,
            lon: 79.8,
            heading,
            alt,
            tilt,
            look_up: 0.0,
        };
        let mut cfg = crate::tests::batch_reference_config(Provider::Satellite);
        cfg.grid = false;
        let relief = crate::TerrainCfg::new(1.0, 1.0);
        cfg.terrain = Some(if seafloor {
            relief.with_seafloor()
        } else {
            relief
        });
        // A low sun in the west: long shadows.
        cfg.sun = Some(globecraft_core::math::ll_to_v3(15.0, -10.0));
        let request = RenderRequest {
            width,
            height,
            cam,
            basis: cam.basis_for_model(
                width as f64 / height as f64,
                globecraft_core::earth_model::EarthModel::Wgs84,
            ),
            cfg,
            overlays: None,
            aircraft: None,
            live_layers: None,
            rasters: Vec::new(),
            presentation: 0,
            compare: None,
        };
        // Counted on one thread.
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .unwrap();
        let render = |starts: Option<&[f32]>| {
            pool.install(|| {
                crate::terrain::COUNTS.with(|c| c.set((0, 0)));
                let frame = crate::render_pixels_with(
                    width,
                    height,
                    0..height,
                    &request.basis,
                    &request.cfg,
                    &lookup,
                    Vec::new(),
                    starts,
                );
                (frame, crate::terrain::COUNTS.with(|c| c.get().0))
            })
        };
        let (frame, cpu_steps) = render(None);
        let (expected, held) = (frame.pixels, frame.relief_tiles);
        let march = gpu
            .relief
            .get_or_insert_with(|| Some(relief::ReliefMarch::new(&gpu.device, 128)))
            .as_mut()
            .unwrap();
        // Frames one after another, as the backend draws them: each walk holds the
        // tiles the CPU's last frame held and the ones the last walk read (up to 64
        // more uploaded each frame). From the second frame on, every frame takes as
        // many of the GPU's grounds (they did not come and go, 2026-11-23; with six
        // uploads a frame a camera low among the relief waited 7 frames).
        let count = width * height;
        let taken = |pixels: &[f32]| {
            pixels[3 * count..4 * count]
                .iter()
                .filter(|&&t| t > 0.5)
                .count()
        };
        let mut tiles = held;
        let mut taken_by_frame = Vec::new();
        let mut uploads_by_frame = Vec::new();
        let mut starts = Vec::new();
        for _ in 0..16 {
            let grown = relief::grown_tiles(&tiles, lookup, std::time::Instant::now());
            let walked = march
                .starts(&gpu.device, &gpu.queue, &request, &grown)
                .expect("relief march");
            taken_by_frame.push(taken(&walked.pixels));
            uploads_by_frame.push(walked.uploads);
            let frame = render(Some(&walked.pixels)).0;
            tiles = relief::next_tiles(frame.relief_tiles, &walked.read);
            starts = walked.pixels;
        }
        let most = *taken_by_frame.iter().max().unwrap();
        println!(
            "{name}: grounds taken frame by frame {taken_by_frame:?}, tiles uploaded {uploads_by_frame:?}"
        );
        assert!(
            taken_by_frame[1..]
                .iter()
                .all(|&taken| taken * 10 >= most * 9),
            "{name}: {taken_by_frame:?}"
        );
        let walked = std::time::Instant::now();
        let grown = relief::grown_tiles(&tiles, lookup, std::time::Instant::now());
        march.forget_view();
        let timed = march
            .starts(&gpu.device, &gpu.queue, &request, &grown)
            .expect("relief march");
        let (uploads, took) = (timed.uploads, timed.took);
        let walk_time = walked.elapsed();
        println!(
            "{name}: the GPU's walk {walk_time:?} ({uploads} tiles uploaded first): on the device {:?} (the cones, the view, the sun's quarter, its other rows, its odd columns), waited {:?}, copied {:?}",
            took.0, took.1, took.2
        );
        if !relief::helps(&starts) {
            println!("{name}: the walk gave up on most rays; the CPU's cones start them");
            continue;
        }
        // The same walk without the sun's share: what the walk toward the sun costs.
        let sunless = RenderRequest {
            cfg: crate::RenderCfg {
                sun: None,
                ..request.cfg.clone()
            },
            basis: cam.basis_for_model(
                width as f64 / height as f64,
                globecraft_core::earth_model::EarthModel::Wgs84,
            ),
            overlays: None,
            aircraft: None,
            live_layers: None,
            rasters: Vec::new(),
            compare: None,
            ..request
        };
        let walked = std::time::Instant::now();
        march.forget_view();
        let without_sun = march
            .starts(&gpu.device, &gpu.queue, &sunless, &grown)
            .expect("relief march")
            .pixels;
        let sunless_time = walked.elapsed();
        let (frame, gpu_steps) = render(Some(&starts));
        let pixels = frame.pixels;
        let result = parity(&pixels, &expected);
        // The march started from the camera: how much the start alone moves the
        // picture (the CPU's linear steps between exact measurements).
        let mut zeros = vec![0.0; width * height];
        zeros.resize(4 * width * height, -1.0);
        let from_camera = render(Some(&zeros)).0.pixels;
        let hits = crate::relief_hits(
            width,
            height,
            &request.basis,
            &request.cfg,
            &lookup,
            crate::HitMarch::Frame,
        );
        // The GPU's grounds are measured exactly: so is the march they are checked against.
        let exact_hits = crate::relief_hits(
            width,
            height,
            &request.basis,
            &request.cfg,
            &lookup,
            crate::HitMarch::Exact,
        );
        let (mut past, mut share, mut counted, mut most) = (0, 0.0, 0, 0.0f64);
        let known = starts[2 * count..3 * count]
            .iter()
            .filter(|&&seen| seen >= 0.0)
            .count();
        let met = starts[count..2 * count]
            .iter()
            .filter(|&&hit| hit >= 0.0)
            .count();
        let trusted = starts[3 * count..4 * count]
            .iter()
            .filter(|&&trusted| trusted > 0.5)
            .count();
        println!(
            "{name}: the GPU met the ground for {met} pixels ({trusted} taken as they are), knew the sun's share for {known}"
        );
        // The sun's share where both met the ground at the same place.
        let (mut compared, mut off, mut total) = (0, 0, 0.0);
        for (i, &(hit, seen)) in hits.iter().enumerate() {
            let (gpu_hit, gpu_seen) = (f64::from(starts[count + i]), starts[2 * count + i]);
            if hit.is_finite() && gpu_seen >= 0.0 && (gpu_hit - hit).abs() <= hit * 1e-3 {
                compared += 1;
                total += f64::from((gpu_seen - seen).abs());
                off += usize::from((gpu_seen - seen).abs() > 0.25);
            }
        }
        println!(
            "{name}: sun's share compared at {compared} pixels: mean difference {:.3}, {off} off by more than a quarter",
            total / compared.max(1) as f64
        );
        for (&start, &(hit, _)) in starts[..count].iter().zip(&hits) {
            if hit.is_finite() {
                past += usize::from(f64::from(start) > hit);
                most = most.max(f64::from(start) / hit - 1.0);
                share += f64::from(start) / hit;
                counted += 1;
            }
        }
        println!(
            "{name}: {past} starts past the ground (at most {:.4} % of the way); on average {:.0} % of the way",
            most * 100.0,
            share / counted.max(1) as f64 * 100.0
        );
        let differ = |a: &[u8], b: &[u8]| {
            a.iter()
                .zip(b)
                .filter(|(a, b)| a.abs_diff(**b) > 16)
                .count()
        };
        println!(
            "{name}: channels off by more than 16: GPU's walk {}, cones {} (against the march from the camera)",
            differ(&pixels, &from_camera),
            differ(&expected, &from_camera)
        );
        if let Ok(dir) = std::env::var("GLOBECRAFT_PROBE_DIR") {
            let save = |pixels: &[u8], what: &str| {
                image::RgbaImage::from_raw(width as u32, height as u32, pixels.to_vec())
                    .unwrap()
                    .save(format!("{dir}/{name}-{what}.png"))
                    .unwrap();
            };
            save(&expected, "cpu");
            save(&pixels, "gpu");
            let shade: Vec<u8> = starts[2 * width * height..]
                .iter()
                .flat_map(|&t| {
                    let level = (t * 255.0).clamp(0.0, 255.0) as u8;
                    [level, level, level, 255]
                })
                .collect();
            save(&shade, "starts");
        }
        println!(
            "{name}: {:.1} CPU march steps per pixel after the GPU's walk ({:.1} after the cones), {result:?}",
            gpu_steps as f64 / (width * height) as f64,
            cpu_steps as f64 / (width * height) as f64,
        );
        let _ = result;
        let timed = |starts: Option<&[f32]>| {
            (0..3)
                .map(|_| {
                    let started = std::time::Instant::now();
                    crate::render_pixels_with(
                        width,
                        height,
                        0..height,
                        &request.basis,
                        &request.cfg,
                        &lookup,
                        Vec::new(),
                        starts,
                    );
                    started.elapsed()
                })
                .min()
                .unwrap()
        };
        let mut flat = request.cfg.clone();
        flat.terrain = None;
        let flat_time = (0..3)
            .map(|_| {
                let started = std::time::Instant::now();
                crate::render_pixels_with(
                    width,
                    height,
                    0..height,
                    &request.basis,
                    &flat,
                    &lookup,
                    Vec::new(),
                    None,
                );
                started.elapsed()
            })
            .min()
            .unwrap();
        println!(
            "{name}: the CPU's part {:?} after the GPU's walk ({walk_time:?}), {:?} after the walk without the sun ({sunless_time:?}), {:?} with the cones, {flat_time:?} without relief",
            timed(Some(&starts)),
            timed(Some(&without_sun)),
            timed(None)
        );
        // Every view runs before the checks fail, so one run on a real GPU tells all.
        let past = relief::past_the_ground(&starts[..count], &hits);
        for (i, (&start, &(hit, _))) in starts[..count].iter().zip(&hits).enumerate() {
            if f64::from(start) > hit * (1.0 + relief::PAST_THE_GROUND_SHARE) {
                println!(
                    "{name}: past the ground at ({}, {}): start {start:e}, the CPU's ground {hit:e}, the GPU's {:e} (trusted {})",
                    i % width,
                    i / width,
                    starts[count + i],
                    starts[3 * count + i]
                );
            }
        }
        let wrong = relief::trusted_past_the_ground(&starts, &exact_hits);
        println!("{name}: {wrong} grounds taken from the GPU past the CPU's");
        for (i, &(hit, _)) in exact_hits.iter().enumerate() {
            let gpu = f64::from(starts[count + i]);
            if starts[3 * count + i] > 0.5 && gpu > hit * (1.0 + relief::PAST_THE_GROUND_SHARE) {
                println!(
                    "{name}: taken past the ground at ({}, {}): the GPU's {gpu:e}, the CPU's {hit:e}",
                    i % width,
                    i / width
                );
            }
        }
        if past > 0 || gpu_steps > cpu_steps || wrong * relief::TRUSTED_PAST_PER > count {
            failures.push(name);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
    let march = gpu.relief.take().flatten().unwrap();
    drop(march);
    let mut checked = relief::ReliefMarch::new(&gpu.device, 128);
    checked
        .self_check(&gpu.device, &gpu.queue)
        .expect("the self-check passes");
}

/// Close cameras (roadmap D8): from 1,000 km down into the air (G1b, G2), the GPU's
/// picture matches the CPU's within the bounds real imagery is held to: levels to 13,
/// Esri's levels 11 and 12 matched in colour, the air seen from above it and from
/// inside it (its tables narrowed to the camera, the integrated table low down) with
/// the sun high, low and set, with and without the night lights. Views whose eye is low take a coarser level of detail,
/// so they stay within level 13 until the levels past it are the GPU's (G3).
#[test]
#[ignore = "requires a native GPU; run explicitly with --ignored --nocapture"]
fn gpu_close_overview_matches_cpu() {
    overview_variant();
    use std::sync::Mutex;
    let mut gpu = GpuRenderer::new().expect("native GPU adapter and validated shader");
    let tiles: Mutex<HashMap<TileKey, Arc<Tile>>> = Mutex::new(HashMap::new());
    let asked: Mutex<std::collections::HashSet<TileKey>> = Mutex::new(Default::default());
    let lookup = |key: TileKey| {
        asked.lock().unwrap().insert(key);
        let (provider, z, x, y, _) = globecraft_data::tiles::unkey(key);
        let mut tiles = tiles.lock().unwrap();
        Lookup::Ready(Arc::clone(
            tiles
                .entry(key)
                .or_insert_with(|| smooth_tile(provider, z, x, y)),
        ))
    };
    let (w, h) = (160usize, 100usize);
    let mut failures = Vec::new();
    use globecraft_core::body::Body;
    for (provider, world) in [
        (Provider::Satellite, Body::Earth),
        (Provider::Streets, Body::Earth),
        // Dusty airs over the same map: Mars' thin one, Titan's deep and high one.
        (Provider::Streets, Body::Mars),
        (Provider::Streets, Body::Titan),
    ] {
        globecraft_core::body::show(world);
        for (lat, lon, alt, tilt, heading, sun_east, fine, fov) in [
            (45.0, 9.0, 900.0, 0.0, 0.0, 30.0, false, 45.0),
            (45.0, 9.0, 500.0, 30.0, 40.0, 30.0, false, 45.0),
            (30.3, 79.8, 200.0, 0.0, 0.0, 30.0, false, 45.0),
            (30.3, 79.8, 150.0, 45.0, 10.0, 30.0, false, 45.0),
            (-33.9, 151.2, 125.0, 20.0, 200.0, 30.0, false, 45.0),
            (64.0, -150.0, 260.0, 60.0, 90.0, 30.0, false, 45.0),
            (20.0, -150.0, 2000.0, 80.0, 90.0, 30.0, false, 45.0),
            // Inside the air: from its top down to the integrated table's heights,
            // the sun high, low over the horizon and just set.
            (45.0, 9.0, 90.0, 0.0, 0.0, 30.0, false, 45.0),
            (64.0, -150.0, 130.0, 60.0, 90.0, 30.0, false, 45.0),
            (30.3, 79.8, 40.0, 30.0, 120.0, 80.0, false, 45.0),
            (-33.9, 151.2, 25.0, 50.0, 300.0, 86.0, false, 45.0),
            (45.0, 9.0, 12.0, 70.0, 90.0, 30.0, false, 45.0),
            (45.0, 9.0, 8.0, 0.0, 0.0, 95.0, false, 45.0),
            (10.0, -60.0, 3.0, 75.0, 270.0, 88.0, false, 45.0),
            // Close (G3): the levels of a 1,200-pixel-high view, to 20 near the
            // camera, from the map near it; across the antimeridian and far north.
            (45.0, 9.0, 8.0, 0.0, 0.0, 30.0, true, 45.0),
            (30.3, 79.8, 3.0, 45.0, 10.0, 30.0, true, 45.0),
            (64.0, -150.0, 1.0, 70.0, 90.0, 80.0, true, 45.0),
            (-33.9, 151.2, 0.3, 0.0, 0.0, 30.0, true, 45.0),
            (10.0, -60.0, 0.15, 80.0, 270.0, 30.0, true, 45.0),
            (46.5, 179.99, 2.0, 30.0, 90.0, 30.0, true, 45.0),
            (78.0, 15.0, 5.0, 20.0, 180.0, 30.0, true, 45.0),
            // Other fields of view: wide from above, inside the air and close, and narrow.
            (30.3, 79.8, 150.0, 45.0, 10.0, 30.0, false, 90.0),
            (45.0, 9.0, 12.0, 60.0, 90.0, 30.0, false, 100.0),
            (30.3, 79.8, 3.0, 45.0, 10.0, 30.0, true, 80.0),
            (45.0, 9.0, 900.0, 0.0, 0.0, 30.0, false, 20.0),
        ] {
            for (lit, lights) in [(false, false), (true, false), (false, true), (true, true)] {
                let cam = Cam {
                    lat,
                    lon,
                    alt,
                    heading,
                    tilt,
                    look_up: 0.0,
                };
                let request = RenderRequest {
                    width: w,
                    height: h,
                    cam,
                    basis: cam
                        .basis_for_model(
                            w as f64 / h as f64,
                            globecraft_core::earth_model::EarthModel::Wgs84,
                        )
                        .with_field_of_view(fov),
                    cfg: crate::RenderCfg {
                        provider,
                        rel: 7,
                        atmo: lit,
                        sun: lit.then(|| {
                            ll_to_v3(lat - 20.0 * (sun_east / 30.0_f64).min(1.0), lon + sun_east)
                        }),
                        grid: false,
                        lod_scale: 1.0,
                        level_blend: true,
                        night_lights: lights.then_some(1),
                        // The sky behind the frame, as the app draws it (the GPU's,
                        // G5), but for one case: the sky drawn into the frame (the
                        // CPU's).
                        sky_behind: lit || lights,
                        ..crate::tests::batch_reference_config(provider)
                    },
                    overlays: None,
                    aircraft: None,
                    live_layers: None,
                    rasters: Vec::new(),
                    compare: None,
                    presentation: 0,
                };
                // The levels of a view up to 2,000 pixels high, no finer than 13, or
                // those of a 1,200-pixel view.
                let mut request = request;
                let c = request.basis.c;
                let eye_km = (c
                    .dot(c * request.basis.model.geometry().inverse_axes_squared())
                    .sqrt()
                    - 1.0)
                    * globecraft_core::EARTH_RADIUS_KM;
                let lod_height = if fine {
                    1200.0
                } else {
                    (eye_km * 21.0).clamp(16.0, 2000.0)
                };
                request.cfg.lod_scale = (h as f64 / lod_height) as f32;
                let name = format!(
                    "{provider:?} on {world:?} ({lat},{lon}) {alt} km tilt {tilt} view {fov}° (eye {eye_km:.0} km) sun east {sun_east} lit {lit} lights {lights}"
                );
                assert!(GpuRenderer::supports(&request), "{name}");
                asked.lock().unwrap().clear();
                let (cpu, _, _) =
                    crate::render_pixels_tracked(w, h, &request.basis, &request.cfg, &lookup);
                let used: Vec<_> = {
                    let asked = asked.lock().unwrap();
                    let tiles = tiles.lock().unwrap();
                    asked.iter().map(|key| (*key, tiles[key].clone())).collect()
                };
                let deepest = used
                    .iter()
                    .map(|(key, _)| globecraft_data::tiles::unkey(*key).1)
                    .max()
                    .unwrap();
                let slots = gpu.upload(&used).expect("the view's tiles fit the atlas");
                let frame = gpu
                    .overview
                    .render(
                        overview::Context {
                            device: &gpu.device,
                            queue: &gpu.queue,
                            atlas: &gpu.view,
                            means: &gpu.means,
                            walk: None,
                        },
                        &request,
                        &slots,
                        &lookup,
                        Vec::new(),
                    )
                    .unwrap_or_else(|(error, _, _)| panic!("{name}: {error}"));
                let result = parity(&frame.view.pixels, &cpu);
                println!(
                    "{name}: {} tiles to level {deepest}, parity {result:?}, waiting {}, CPU pixels {}",
                    used.len(),
                    frame.view.waiting.len(),
                    frame.repaired
                );
                if result.is_err() {
                    failures.push(name);
                }
            }
        }
    }
    globecraft_core::body::show(Body::Earth);
    assert!(failures.is_empty(), "{failures:?}");
}

/// Relief views drawn by the GPU from its walk (roadmap D8, G4): the ground the walk
/// met and the CPU would take as its own, its slope, the sun's share there and the
/// sun rising earlier over high ground, as the CPU draws the same frame from the same
/// walk; the CPU draws the rest (its part printed). With the sun low and high, without
/// it (hill shading), with more exaggeration and the relief half faded in, and as the
/// LiDAR view draws it.
#[test]
#[ignore = "needs a native GPU adapter; run explicitly to verify relief parity"]
fn gpu_relief_view_matches_cpu() {
    overview_variant();
    relief_variant();
    use std::sync::Mutex;
    let mut gpu = GpuRenderer::new().expect("native GPU adapter and validated shader");
    let tiles: Mutex<HashMap<TileKey, Arc<Tile>>> = Mutex::new(HashMap::new());
    let asked: Mutex<std::collections::HashSet<TileKey>> = Mutex::new(Default::default());
    let lookup = |key: TileKey| {
        let (provider, z, x, y, _) = globecraft_data::tiles::unkey(key);
        if provider == Provider::Satellite && z > 14 {
            return Lookup::Unavailable;
        }
        if provider != Provider::TerrainDem {
            asked.lock().unwrap().insert(key);
        }
        let mut tiles = tiles.lock().unwrap();
        Lookup::Ready(Arc::clone(tiles.entry(key).or_insert_with(|| {
            if provider == Provider::TerrainDem {
                crate::tests::probe_dem_tile(z, x, y)
            } else {
                smooth_tile(provider, z, x, y)
            }
        })))
    };
    let (width, height) = std::env::var("GLOBECRAFT_RELIEF_PROBE_SIZE")
        .ok()
        .and_then(|size| {
            let (w, h) = size.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or((320, 200));
    let mut failures = Vec::new();
    for (name, alt, tilt, heading, fov) in [
        ("top-16km", 16.0, 0.0, 0.0, 45.0),
        ("tilt-16km", 16.0, 70.0, 0.0, 45.0),
        ("tilt-52km", 52.0, 75.0, 0.0, 45.0),
        ("tilt-6km", 6.0, 72.0, 30.0, 45.0),
        ("wide-tilt-16km", 16.0, 60.0, 0.0, 85.0),
    ] {
        // The LiDAR view: heights in colour under its steep hill shading.
        let lidar = Some(crate::LidarRelief {
            low_m: 500.0,
            high_m: 6_000.0,
            grey: false,
        });
        for (light, sun, exaggeration, fade, lidar) in [
            (
                "low sun",
                Some(globecraft_core::math::ll_to_v3(15.0, -10.0)),
                1.0,
                1.0,
                None,
            ),
            (
                "high sun",
                Some(globecraft_core::math::ll_to_v3(25.0, 70.0)),
                1.0,
                1.0,
                None,
            ),
            ("no sun", None, 1.0, 1.0, None),
            (
                "low sun, 2× and half faded",
                Some(globecraft_core::math::ll_to_v3(15.0, -10.0)),
                2.0,
                0.5,
                None,
            ),
            ("LiDAR view", None, 1.0, 1.0, lidar),
            ("LiDAR view, 2× and half faded", None, 2.0, 0.5, lidar),
            (
                "LiDAR view in grey",
                None,
                1.0,
                1.0,
                lidar.map(|lidar| crate::LidarRelief {
                    grey: true,
                    ..lidar
                }),
            ),
        ] {
            let cam = Cam {
                lat: 30.3,
                lon: 79.8,
                heading,
                alt,
                tilt,
                look_up: 0.0,
            };
            let mut cfg = crate::tests::batch_reference_config(Provider::Satellite);
            cfg.grid = false;
            cfg.terrain = Some(crate::TerrainCfg::new(exaggeration, fade));
            cfg.sun = sun;
            cfg.lidar = lidar;
            // The sky behind the frame, as the app draws it (the GPU's, G5).
            cfg.sky_behind = true;
            let request = RenderRequest {
                width,
                height,
                cam,
                basis: cam
                    .basis_for_model(
                        width as f64 / height as f64,
                        globecraft_core::earth_model::EarthModel::Wgs84,
                    )
                    .with_field_of_view(fov),
                cfg,
                overlays: None,
                aircraft: None,
                live_layers: None,
                rasters: Vec::new(),
                presentation: 0,
                compare: None,
            };
            let name = format!("{name}, {light}");
            assert!(GpuRenderer::supports(&request), "{name}");
            let render = |starts: Option<&[f32]>| {
                crate::render_pixels_with(
                    width,
                    height,
                    0..height,
                    &request.basis,
                    &request.cfg,
                    &lookup,
                    Vec::new(),
                    starts,
                )
            };
            // Frames one after another, as the backend draws them, until the walk
            // holds what the CPU's frames held.
            let mut held = render(None).relief_tiles;
            let march = gpu
                .relief
                .get_or_insert_with(|| Some(relief::ReliefMarch::new(&gpu.device, 128)))
                .as_mut()
                .unwrap();
            let mut planes = Vec::new();
            for _ in 0..4 {
                let grown = relief::grown_tiles(&held, lookup, std::time::Instant::now());
                let walked = march
                    .starts(&gpu.device, &gpu.queue, &request, &grown)
                    .expect("relief march");
                held = relief::next_tiles(render(Some(&walked.pixels)).relief_tiles, &walked.read);
                planes = walked.pixels;
            }
            asked.lock().unwrap().clear();
            let cpu = render(Some(&planes)).pixels;
            let used: Vec<_> = {
                let asked = asked.lock().unwrap();
                let tiles = tiles.lock().unwrap();
                asked.iter().map(|key| (*key, tiles[key].clone())).collect()
            };
            let slots = gpu.upload(&used).expect("the view's tiles fit the atlas");
            let march = gpu.relief.as_ref().unwrap().as_ref().unwrap();
            let drawn = std::time::Instant::now();
            let frame = gpu
                .overview
                .render(
                    overview::Context {
                        device: &gpu.device,
                        queue: &gpu.queue,
                        atlas: &gpu.view,
                        means: &gpu.means,
                        walk: Some((march.output(), &planes)),
                    },
                    &request,
                    &slots,
                    &lookup,
                    Vec::new(),
                )
                .unwrap_or_else(|(error, _, _)| panic!("{name}: {error}"));
            let drawn = drawn.elapsed();
            let result = parity(&frame.view.pixels, &cpu);
            println!(
                "{name}: parity {result:?}, drawn in {drawn:?} after the walk ({:?} on the device with the readback, {:?} the CPU's part), the CPU's part {:.1} % ({} pixels), waiting {}",
                frame.took.0,
                frame.took.1,
                100.0 * frame.repaired as f64 / (width * height) as f64,
                frame.repaired,
                frame.view.waiting.len()
            );
            if result.is_err() {
                failures.push(name);
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

/// Smooth colour over the globe at every level with a faint pattern in each tile, a
/// sharp texel pattern past level 13 (so a place a fraction of a texel off shows);
/// Esri's imagery a third darker to level 11 (its mosaics) than from 12
/// (photographs), which colour matching evens out.
fn smooth_tile(provider: Provider, z: u8, x: u32, y: u32) -> Arc<Tile> {
    // Smooth colour over the globe at every level with a faint pattern in each
    // tile; Esri's imagery a third darker to level 11 (its mosaics) than from
    // 12 (photographs), which colour matching evens out.
    let gain = if provider == Provider::Satellite && z <= 11 {
        0.7
    } else {
        1.0
    };
    let image = image::RgbaImage::from_fn(256, 256, |px, py| {
        let u = (f64::from(x) + f64::from(px) / 256.0) / f64::from(1u32 << z);
        let v = (f64::from(y) + f64::from(py) / 256.0) / f64::from(1u32 << z);
        let wave = |f: f64| (0.5 + 0.5 * (f * std::f64::consts::TAU).sin()) as f32;
        // Past level 13 a sharp texel pattern, so a place a fraction of a
        // texel off shows.
        let detail = if z > 13 {
            if (px / 2 + py / 2) % 2 == 0 { 0.9 } else { 1.0 }
        } else if (px / 16 + py / 16) % 2 == 0 {
            0.98
        } else {
            1.0
        };
        let channel = |value: f32| (value * gain * detail * 255.0) as u8;
        image::Rgba([
            channel(wave(u * 37.0)),
            channel(wave(v * 53.0 + 0.3)),
            channel(wave((u + v) * 29.0 + 0.6)),
            255,
        ])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    Arc::new(Tile::decode(bytes.get_ref()).unwrap())
}

/// The relief walk's passes timed on the device, alone (`GLOBECRAFT_RELIEF_PROBE_SIZE`
/// for the size): the fastest of five walks of each view once its tiles are held, and
/// what the walk found (to see a faster walk still finds the same grounds).
#[test]
#[ignore = "requires a native GPU; run explicitly with --ignored --nocapture"]
fn gpu_relief_walk_timing() {
    let mut gpu = GpuRenderer::new().expect("native GPU adapter and validated shader");
    let tiles: std::sync::Mutex<HashMap<TileKey, Arc<Tile>>> = Default::default();
    let lookup = |key: TileKey| {
        let (provider, z, x, y, _) = globecraft_data::tiles::unkey(key);
        if provider == Provider::Satellite && z > 14 {
            return Lookup::Unavailable;
        }
        let mut tiles = tiles.lock().unwrap();
        Lookup::Ready(Arc::clone(tiles.entry(key).or_insert_with(|| {
            if provider == Provider::TerrainDem {
                crate::tests::probe_dem_tile(z, x, y)
            } else {
                crate::tests::probe_image_tile(z, x, y)
            }
        })))
    };
    let (width, height) = std::env::var("GLOBECRAFT_RELIEF_PROBE_SIZE")
        .ok()
        .and_then(|size| {
            let (w, h) = size.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or((320, 200));
    // `GLOBECRAFT_RELIEF_ABLATION=<name>`: the walk with one of its parts done twice
    // (the copy adds nothing to the results), so the time it adds is what that part
    // costs on this GPU (no shader profiler on an M1 for compute work).
    if let Ok(ablation) = std::env::var("GLOBECRAFT_RELIEF_ABLATION") {
        *relief::SHADER_PATCH.lock().unwrap() = walk_ablation(&ablation);
        println!("ABLATION {ablation}");
    }
    let march = gpu
        .relief
        .get_or_insert_with(|| Some(relief::ReliefMarch::new(&gpu.device, 128)))
        .as_mut()
        .unwrap();
    for (name, alt, tilt, heading) in [
        ("top-16km", 16.0, 0.0, 0.0),
        ("tilt-16km", 16.0, 70.0, 0.0),
        ("tilt-52km", 52.0, 75.0, 0.0),
        ("tilt-6km", 6.0, 72.0, 30.0),
    ] {
        // `GLOBECRAFT_RELIEF_PROBE_VIEWS=tilt-16km` walks only those (a GPU capture).
        if std::env::var("GLOBECRAFT_RELIEF_PROBE_VIEWS")
            .is_ok_and(|only| !only.split(',').any(|view| view == name))
        {
            continue;
        }
        let cam = Cam {
            lat: 30.3,
            lon: 79.8,
            heading,
            alt,
            tilt,
            look_up: 0.0,
        };
        let mut cfg = crate::tests::batch_reference_config(Provider::Satellite);
        cfg.grid = false;
        cfg.terrain = Some(crate::TerrainCfg::new(1.0, 1.0));
        cfg.sun = Some(globecraft_core::math::ll_to_v3(15.0, -10.0));
        let request = RenderRequest {
            width,
            height,
            cam,
            basis: cam.basis_for_model(
                width as f64 / height as f64,
                globecraft_core::earth_model::EarthModel::Wgs84,
            ),
            cfg,
            overlays: None,
            aircraft: None,
            live_layers: None,
            rasters: Vec::new(),
            presentation: 0,
            compare: None,
        };
        let held = crate::render_pixels_with(
            width,
            height,
            0..height,
            &request.basis,
            &request.cfg,
            &lookup,
            Vec::new(),
            None,
        )
        .relief_tiles;
        let grown = relief::grown_tiles(&held, lookup, std::time::Instant::now());
        let mut best: Option<[std::time::Duration; relief::TIMED_PASSES]> = None;
        let mut planes = Vec::new();
        // `GLOBECRAFT_RELIEF_PROBE_RUNS`: walks of each view (a GPU capture: 2).
        let runs = std::env::var("GLOBECRAFT_RELIEF_PROBE_RUNS")
            .ok()
            .and_then(|runs| runs.parse().ok())
            .unwrap_or(8);
        for run in 0..runs {
            march.forget_view();
            let walked = march
                .starts(&gpu.device, &gpu.queue, &request, &grown)
                .expect("relief march");
            // The first runs upload the tiles.
            if let (Some(took), true) = (walked.took.0, run >= 3) {
                best =
                    Some(best.map_or(took, |best| std::array::from_fn(|i| best[i].min(took[i]))));
            }
            planes = walked.pixels;
        }
        let count = width * height;
        let hits: Vec<f64> = planes[count..2 * count]
            .iter()
            .filter(|&&hit| hit >= 0.0)
            .map(|&hit| f64::from(hit))
            .collect();
        let trusted = planes[3 * count..4 * count]
            .iter()
            .filter(|&&t| t > 0.5)
            .count();
        let seen: f64 = planes[2 * count..3 * count]
            .iter()
            .filter(|&&s| s >= 0.0)
            .map(|&s| f64::from(s))
            .sum();
        // A pass the device refused walks nothing, and says so only here.
        let failure = gpu
            .failure
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        assert!(failure.is_none(), "{name}: {failure:?}");
        assert!(
            hits.iter().any(|&hit| hit > 0.0),
            "{name}: the walk met no ground"
        );
        println!(
            "WALK {name}: on the device {:?} (the cones, the view, the sun's quarter, its other rows, its odd columns); {} grounds (mean distance {:.6e}), {trusted} trusted, sun's shares summing to {seen:.1}",
            best.map(|best| best.map(|d| d.as_secs_f64() * 1000.0)),
            hits.len(),
            hits.iter().sum::<f64>() / hits.len().max(1) as f64,
        );
    }
}

/// A camera that moved into tiles the GPU does not hold yet (the finest levels round
/// it): the walk stands in coarser held levels over the open air, so it still answers
/// most rays, and none of its starts passes the ground.
#[test]
#[ignore = "requires a native GPU; run explicitly with --ignored --nocapture"]
fn a_level_not_held_yet_is_stood_in_for_over_the_open_air() {
    // The finest level the walk is given in this view.
    const HELD_LEVELS: u8 = 12;
    let mut gpu = GpuRenderer::new().expect("native GPU adapter and validated shader");
    let tiles = std::sync::Mutex::new(HashMap::<TileKey, Arc<Tile>>::new());
    let lookup = |key: TileKey| {
        let (provider, z, x, y, _) = globecraft_data::tiles::unkey(key);
        if provider == Provider::Satellite && z > 14 {
            return Lookup::Unavailable;
        }
        let mut tiles = tiles.lock().unwrap();
        Lookup::Ready(Arc::clone(tiles.entry(key).or_insert_with(|| {
            if provider == Provider::TerrainDem {
                crate::tests::probe_dem_tile(z, x, y)
            } else {
                crate::tests::probe_image_tile(z, x, y)
            }
        })))
    };
    let (width, height) = (324, 203);
    let cam = Cam {
        lat: 30.3,
        lon: 79.8,
        heading: 0.0,
        alt: 16.0,
        tilt: 70.0,
        look_up: 0.0,
    };
    let mut cfg = crate::tests::batch_reference_config(Provider::Satellite);
    cfg.grid = false;
    cfg.terrain = Some(crate::TerrainCfg::new(1.0, 1.0));
    cfg.sun = Some(ll_to_v3(15.0, -10.0));
    let request = RenderRequest {
        width,
        height,
        cam,
        basis: cam.basis_for_model(
            width as f64 / height as f64,
            globecraft_core::earth_model::EarthModel::Wgs84,
        ),
        cfg,
        overlays: None,
        aircraft: None,
        live_layers: None,
        rasters: Vec::new(),
        presentation: 0,
        compare: None,
    };
    let held = crate::render_pixels_with(
        width,
        height,
        0..height,
        &request.basis,
        &request.cfg,
        &lookup,
        Vec::new(),
        None,
    )
    .relief_tiles;
    let finest = held
        .iter()
        .map(|&key| globecraft_data::tiles::unkey(key).1)
        .max()
        .unwrap();
    assert!(finest > HELD_LEVELS + 1, "the view needs level {finest}");
    let coarse: Vec<TileKey> = held
        .into_iter()
        .filter(|&key| globecraft_data::tiles::unkey(key).1 <= HELD_LEVELS)
        .collect();
    let march = gpu
        .relief
        .get_or_insert_with(|| Some(relief::ReliefMarch::new(&gpu.device, 128)))
        .as_mut()
        .unwrap();
    let grown = relief::grown_tiles(&coarse, lookup, std::time::Instant::now());
    let starts = march
        .starts(&gpu.device, &gpu.queue, &request, &grown)
        .expect("relief march")
        .pixels;
    let count = width * height;
    let gave_up = starts[3 * count..]
        .iter()
        .filter(|&&trusted| trusted < 0.0)
        .count();
    println!(
        "levels to {HELD_LEVELS} of {finest} held: the walk gave up on {gave_up} of {count} rays"
    );
    assert!(relief::helps(&starts), "gave up on {gave_up} of {count}");
    let hits = crate::relief_hits(
        width,
        height,
        &request.basis,
        &request.cfg,
        &lookup,
        crate::HitMarch::Exact,
    );
    let past = starts[..count]
        .iter()
        .zip(&hits)
        .filter(|&(&start, &(hit, _))| hit.is_finite() && f64::from(start) > hit * (1.0 + 1e-4))
        .count();
    assert_eq!(past, 0, "starts past the ground");
}

/// The shader patches of a walk ablation (`gpu_relief_walk_timing`): each does one part
/// of a step a second time and adds it times a zero the compiler cannot see.
fn walk_ablation(name: &str) -> Vec<(String, String)> {
    let zero = (
        "fn walk(".to_string(),
        "fn dbg_zero() -> f32 { return f32(relief.raster.w >> 31u); }\nfn walk(".to_string(),
    );
    let patch = |from: &str, to: &str| (from.to_string(), to.to_string());
    let mut patches = vec![zero];
    patches.extend(match name {
        "none" => vec![],
        // The point's place on the map (atan2, log, normalize).
        "spot" => vec![patch(
            "        let at = spot(p, dir);\n",
            "        let at = spot(p, dir);\n        let at_dup = spot(p * (1.0 + 1e-7 * dbg_zero()) + dir * 1e-9, dir);\n        t += dbg_zero() * (at_dup.rate.x + at_dup.uv.y + at_dup.climb);\n",
        )],
        // The level from the distance.
        "zoom" => vec![patch(
            "        let wanted = clamp(",
            "        t += dbg_zero() * log2(2.0 * PI * EARTH_RADIUS_M * max(at.latitude_cosine, MIN_LATITUDE_COSINE) / (DEM_TEXELS * max(t * 1.0001 * EARTH_RADIUS_M * angle, 0.01) * PIXELS_PER_TEXEL));\n        let wanted = clamp(",
        )],
        // A tile looked up in the hash table every step.
        "hash" => vec![patch(
            "        var level = wanted;\n",
            "        var level = wanted;\n        t += dbg_zero() * f32(layer_of(u32(wanted), u32(at.uv.x * 4096.0), u32(at.uv.y * 4096.0)));\n",
        )],
        // A second block maximum, another mip, at every mip tried.
        "mip" => vec![patch(
            "            var top = block_top(own, mip);\n",
            "            var top = block_top(own, mip);\n            top = max(top, block_top(own, max(mip - 1, 0)) - 1e30 * (1.0 - dbg_zero()));\n",
        )],
        // A second texel maximum (the next texel) at every texel step.
        "peaks" => vec![patch(
            "        var top = texel_top(own);\n",
            "        var top = texel_top(own);\n        top = max(top, texel_top(Place(own.layer, own.at + vec2<f32>(1.0, 1.0))) - 1e30 * (1.0 - dbg_zero()));\n",
        )],
        // The cell's heights along the ray twice, at the next cell.
        "cell" => vec![patch(
            "            along = bilinear_along(own, rate);\n",
            "            along = bilinear_along(own, rate);\n            along += dbg_zero() * bilinear_along(Place(own.layer, own.at + vec2<f32>(1.0, 1.0)), rate);\n",
        )],
        // Not a doubling: the walk with one tile cache for the levels on either side
        // and the stand-ins (fewer registers: 576 threads a group on an M1, not 512).
        "caches" => vec![
            patch(
                "    var fine_looked = own_looked;\n    var fallback_looked = own_looked;\n",
                "",
            ),
            patch("&fallback_looked)", "&coarse_looked)"),
            patch(
                "fine_at = locate(level + 1, d, at.uv, &fine_looked)",
                "fine_at = locate(level + 1, d, at.uv, &coarse_looked)",
            ),
        ],
        other => panic!("unknown ablation {other}"),
    });
    patches
}

/// `GLOBECRAFT_RELIEF_ABLATION=<name>` in the parity tests: the walk's variant must
/// keep the CPU's picture before it is timed.
fn relief_variant() {
    if let Ok(name) = std::env::var("GLOBECRAFT_RELIEF_ABLATION") {
        *relief::SHADER_PATCH.lock().unwrap() = walk_ablation(&name);
        println!("ABLATION {name}");
    }
}

/// `GLOBECRAFT_OVERVIEW_VARIANT=<name>`: the overview shader with a variant, to time it
/// against the shader as it is (the parity tests print the device's time).
fn overview_variant() {
    let Ok(name) = std::env::var("GLOBECRAFT_OVERVIEW_VARIANT") else {
        return;
    };
    // A variant is a list of (from, to) replacements in the shader's source; none is
    // kept now (the air tables' loops and the area average's order were timed,
    // 2026-11-26).
    *super::shader::SHADER_PATCH.lock().unwrap() = match name.as_str() {
        "none" => vec![],
        other => panic!("unknown overview variant {other}"),
    };
    println!("OVERVIEW VARIANT {name}");
}

/// A walk that keeps the view's walk (only the sun moved, the tiles held the same)
/// finds what a whole walk finds: the same planes, bit for bit.
#[test]
#[ignore = "requires a native GPU; run explicitly with --ignored --nocapture"]
fn a_kept_view_walks_toward_the_sun_as_a_whole_walk_does() {
    let mut gpu = GpuRenderer::new().expect("native GPU adapter and validated shader");
    let lookup = |key: TileKey| {
        let (provider, z, x, y, _) = globecraft_data::tiles::unkey(key);
        Lookup::Ready(if provider == Provider::TerrainDem {
            crate::tests::probe_dem_tile(z, x, y)
        } else {
            crate::tests::probe_image_tile(z, x, y)
        })
    };
    let (width, height) = (160, 100);
    let cam = Cam {
        lat: 30.3,
        lon: 79.8,
        heading: 0.0,
        alt: 16.0,
        tilt: 70.0,
        look_up: 0.0,
    };
    let at = |sun_lon: f64| {
        let mut cfg = crate::tests::batch_reference_config(Provider::Satellite);
        cfg.grid = false;
        cfg.terrain = Some(crate::TerrainCfg::new(1.0, 1.0));
        cfg.sun = Some(globecraft_core::math::ll_to_v3(15.0, sun_lon));
        RenderRequest {
            width,
            height,
            cam,
            basis: cam.basis_for_model(
                width as f64 / height as f64,
                globecraft_core::earth_model::EarthModel::Wgs84,
            ),
            cfg,
            overlays: None,
            aircraft: None,
            live_layers: None,
            rasters: Vec::new(),
            presentation: 0,
            compare: None,
        }
    };
    let (morning, evening) = (at(-10.0), at(150.0));
    let held = crate::render_pixels_with(
        width,
        height,
        0..height,
        &morning.basis,
        &morning.cfg,
        &lookup,
        Vec::new(),
        None,
    )
    .relief_tiles;
    let march = gpu
        .relief
        .get_or_insert_with(|| Some(relief::ReliefMarch::new(&gpu.device, 128)))
        .as_mut()
        .unwrap();
    let grown = relief::grown_tiles(&held, lookup, std::time::Instant::now());
    // Until every tile is uploaded: then the walks hold the same ones.
    for _ in 0..8 {
        if march
            .starts(&gpu.device, &gpu.queue, &morning, &grown)
            .expect("relief march")
            .uploads
            == 0
        {
            break;
        }
    }
    let kept = march
        .starts(&gpu.device, &gpu.queue, &evening, &grown)
        .expect("relief march");
    assert!(kept.kept_view, "only the sun moved");
    march.forget_view();
    let whole = march
        .starts(&gpu.device, &gpu.queue, &evening, &grown)
        .expect("relief march");
    assert!(!whole.kept_view);
    let count = width * height;
    let seen = |pixels: &[f32]| pixels[2 * count..3 * count].to_vec();
    assert_ne!(
        seen(&kept.pixels),
        seen(
            &march
                .starts(&gpu.device, &gpu.queue, &morning, &grown)
                .unwrap()
                .pixels
        ),
        "the two suns light the relief differently"
    );
    assert!(
        kept.pixels
            .iter()
            .zip(&whole.pixels)
            .all(|(a, b)| a.to_bits() == b.to_bits()),
        "the kept view's planes differ from a whole walk's"
    );
}

/// A GPU started inside an abandoned frame still passes its self-check.
#[test]
#[ignore = "requires a native GPU; run explicitly with --ignored --nocapture"]
fn a_gpu_started_in_an_abandoned_frame_passes_its_check() {
    let abandoned = Arc::new(std::sync::atomic::AtomicBool::new(true));
    crate::cancel::with_flag(&abandoned, GpuRenderer::new).expect("self-check passes");
}

/// Julien's close view over flat land (Bremen at 35 m, tilted 65°, 1 Dec) on the real
/// heights: the elevation tiles in `GLOBECRAFT_DEM_DIR` (`z-x-y.webp`, Mapterhorn's),
/// 24.5 m where none is given; sharp test imagery, so ground a fraction of a texel off
/// shows; the view orbits the ground raised to the relief, as the app's. Saves the
/// GPU's and the CPU's pictures and their difference in `GLOBECRAFT_SHOTS`, prints the
/// walk's planes and how far its grounds lie from the CPU's march.
#[test]
#[ignore = "needs a native GPU adapter and GLOBECRAFT_DEM_DIR"]
fn gpu_close_flat_relief_matches_cpu() {
    use std::sync::Mutex;
    const FLAT_M: f32 = 24.5;
    let dir =
        std::path::PathBuf::from(std::env::var("GLOBECRAFT_DEM_DIR").expect("GLOBECRAFT_DEM_DIR"));
    let shots = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&shots).expect("screenshot folder");
    // `GLOBECRAFT_CLOSE_VARIANT`: the walk with a change, to find what a GPU gets wrong.
    let variant = std::env::var("GLOBECRAFT_CLOSE_VARIANT").unwrap_or_else(|_| "base".into());
    let patch = |from: &str, to: &str| (from.to_string(), to.to_string());
    *relief::SHADER_PATCH.lock().unwrap() = match variant.as_str() {
        "base" => vec![],
        // Three times the refinements of the met ground.
        "refine12" => vec![patch(
            "const HIT_REFINEMENTS: i32 = 2;",
            "const HIT_REFINEMENTS: i32 = 12;",
        )],
        // Heights from the absolute position again.
        "farheight" => vec![patch("if dot(d, d) >= relief.near_frac.z {", "if true {")],
        other => panic!("unknown variant {other}"),
    };
    let mut gpu = GpuRenderer::new().expect("native GPU adapter and validated shader");
    // As the app: as many layers as the atlas has slots.
    let layers = gpu.slots.len() as u32;
    println!(
        "variant {variant}, adapter: {}, {layers} layers",
        gpu.adapter()
    );
    let tiles: Mutex<HashMap<TileKey, Arc<Tile>>> = Mutex::new(HashMap::new());
    let asked: Mutex<std::collections::HashSet<TileKey>> = Mutex::new(Default::default());
    let lookup = |key: TileKey| {
        let (provider, z, x, y, _) = globecraft_data::tiles::unkey(key);
        if provider != Provider::TerrainDem {
            asked.lock().unwrap().insert(key);
        }
        let mut tiles = tiles.lock().unwrap();
        Lookup::Ready(Arc::clone(tiles.entry(key).or_insert_with(|| {
            if provider != Provider::TerrainDem {
                return smooth_tile(provider, z, x, y);
            }
            if let Ok(bytes) = std::fs::read(dir.join(format!("{z}-{x}-{y}.f32"))) {
                let heights: Vec<f32> = bytes
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect();
                let size = (heights.len() as f64).sqrt() as usize;
                return Arc::new(Tile::from_elevation(
                    globecraft_data::tiles::Elevation::from_heights(size, heights),
                ));
            }
            match std::fs::read(dir.join(format!("{z}-{x}-{y}.webp"))) {
                Ok(bytes) => {
                    Arc::new(Tile::decode_elevation(&bytes, false).expect("elevation tile"))
                }
                Err(_) => Arc::new(Tile::from_elevation(
                    globecraft_data::tiles::Elevation::from_heights(512, vec![FLAT_M; 512 * 512]),
                )),
            }
        })))
    };
    // GLOBECRAFT_CLOSE_SIZE=<w>x<h>: the frame's size (the app's globe area).
    let (width, height) = std::env::var("GLOBECRAFT_CLOSE_SIZE")
        .ok()
        .and_then(|size| {
            let (w, h) = size.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or((480, 300));
    println!("{width}×{height}");
    // GLOBECRAFT_CLOSE_VIEW=<lat>,<lon>,<alt km>,<heading>,<tilt>,<ground m>: another
    // view (Bremen's flat land by default).
    let view: Vec<f64> = std::env::var("GLOBECRAFT_CLOSE_VIEW")
        .ok()
        .map(|view| {
            view.split(',')
                .filter_map(|v| v.trim().parse().ok())
                .collect()
        })
        .unwrap_or_else(|| vec![53.18555, 8.62089, 0.035, 65.0, 65.0, f64::from(FLAT_M)]);
    assert_eq!(view.len(), 6, "GLOBECRAFT_CLOSE_VIEW needs six numbers");
    let cam = Cam {
        lat: view[0],
        lon: view[1],
        heading: view[3],
        alt: view[2],
        tilt: view[4],
        look_up: 0.0,
    };
    let ground_m = view[5];
    let mut cfg = crate::tests::batch_reference_config(Provider::Satellite);
    cfg.grid = false;
    cfg.terrain = Some(crate::TerrainCfg::new(1.0, 1.0));
    // The sun of 1 July 10:00 UTC, as the probe's.
    cfg.sun = Some(globecraft_core::math::ll_to_v3(23.1, 29.0));
    cfg.sky_behind = true;
    let request = RenderRequest {
        width,
        height,
        cam,
        // As the app: the view orbits the ground point raised to the relief there.
        basis: cam.basis_over_ground(
            width as f64 / height as f64,
            globecraft_core::earth_model::EarthModel::Wgs84,
            ground_m / 1000.0,
        ),
        cfg,
        overlays: None,
        aircraft: None,
        live_layers: None,
        rasters: Vec::new(),
        presentation: 0,
        compare: None,
    };
    assert!(GpuRenderer::supports(&request));
    let render = |starts: Option<&[f32]>| {
        crate::render_pixels_with(
            width,
            height,
            0..height,
            &request.basis,
            &request.cfg,
            &lookup,
            Vec::new(),
            starts,
        )
    };
    let plain = render(None);
    let mut held = plain.relief_tiles;
    let march = gpu
        .relief
        .get_or_insert_with(|| Some(relief::ReliefMarch::new(&gpu.device, layers)))
        .as_mut()
        .unwrap();
    let mut planes = Vec::new();
    for _ in 0..4 {
        let grown = relief::grown_tiles(&held, lookup, std::time::Instant::now());
        let walked = march
            .starts(&gpu.device, &gpu.queue, &request, &grown)
            .expect("relief march");
        held = relief::next_tiles(render(Some(&walked.pixels)).relief_tiles, &walked.read);
        planes = walked.pixels;
    }
    let n = width * height;
    let (hits, taken, unknown) = (
        planes[n..2 * n].iter().filter(|t| **t >= 0.0).count(),
        planes[3 * n..4 * n].iter().filter(|f| **f == 1.0).count(),
        planes[3 * n..4 * n].iter().filter(|f| **f < 0.0).count(),
    );
    let sunless = planes[2 * n..3 * n].iter().filter(|s| **s < 0.0).count();
    println!(
        "walk: {hits} of {n} rays met the ground, {taken} taken as the CPU's, {unknown} without an answer, {sunless} without the sun's share"
    );
    // The CPU from the walk's starts only (its grounds not taken): which part is off.
    let mut starts_only = planes.clone();
    starts_only[n..2 * n].fill(-1.0);
    starts_only[3 * n..4 * n].fill(0.0);
    let from_starts = render(Some(&starts_only)).pixels;
    let off_starts = from_starts
        .chunks(4)
        .zip(plain.pixels.chunks(4))
        .filter(|(a, b)| (0..3).any(|i| a[i].abs_diff(b[i]) > 8))
        .count();
    println!("the CPU from the walk's starts only against the CPU alone: {off_starts}");
    asked.lock().unwrap().clear();
    let cpu = render(Some(&planes)).pixels;
    let used: Vec<_> = {
        let asked = asked.lock().unwrap();
        let tiles = tiles.lock().unwrap();
        asked.iter().map(|key| (*key, tiles[key].clone())).collect()
    };
    let mut used = used;
    let mut frame = None;
    for _ in 0..4 {
        let slots = gpu.upload(&used).expect("the view's tiles fit the atlas");
        let march = gpu.relief.as_ref().unwrap().as_ref().unwrap();
        let drawn = gpu
            .overview
            .render(
                overview::Context {
                    device: &gpu.device,
                    queue: &gpu.queue,
                    atlas: &gpu.view,
                    means: &gpu.means,
                    walk: Some((march.output(), &planes)),
                },
                &request,
                &slots,
                &lookup,
                Vec::new(),
            )
            .unwrap_or_else(|(error, _, _)| panic!("{error}"));
        let more: Vec<_> = drawn
            .view
            .waiting
            .iter()
            .filter(|key| !used.iter().any(|(held, _)| held == *key))
            .filter_map(|key| match lookup(*key) {
                Lookup::Ready(tile) => Some((*key, tile)),
                _ => None,
            })
            .collect();
        frame = Some(drawn);
        if more.is_empty() {
            break;
        }
        used.extend(more);
    }
    let frame = frame.expect("a frame");
    // Where the two CPU pictures disagree: the walk's ground against the CPU's march.
    {
        let r = globecraft_core::EARTH_RADIUS_M;
        let hits = crate::relief_hits(
            width,
            height,
            &request.basis,
            &request.cfg,
            &lookup,
            crate::HitMarch::Frame,
        );
        let mut deltas: Vec<f64> = Vec::new();
        for (index, (a, b)) in cpu.chunks(4).zip(plain.pixels.chunks(4)).enumerate() {
            if (0..3).any(|i| a[i].abs_diff(b[i]) > 8) && hits[index].0.is_finite() {
                deltas.push((f64::from(planes[n + index]) - hits[index].0) * r);
            }
        }
        deltas.sort_by(f64::total_cmp);
        if !deltas.is_empty() {
            let at = |q: f64| deltas[((deltas.len() - 1) as f64 * q) as usize];
            println!(
                "differing pixels: walk minus the CPU's march, m: min {:.2}, 10% {:.2}, median {:.2}, 90% {:.2}, max {:.2}",
                at(0.0),
                at(0.1),
                at(0.5),
                at(0.9),
                at(1.0)
            );
        }
    }
    let save = |name: &str, pixels: &[u8]| {
        image::RgbaImage::from_raw(width as u32, height as u32, pixels.to_vec())
            .expect("frame size")
            .save(shots.join(format!("{name}.png")))
            .expect("save");
    };
    let tag = std::env::var("GLOBECRAFT_SHOT_NAME").unwrap_or_else(|_| "close".into());
    save(&format!("{tag}-gpu"), &frame.view.pixels);
    save(&format!("{tag}-cpu"), &cpu);
    save(&format!("{tag}-plain-cpu"), &plain.pixels);
    let diff: Vec<u8> = frame
        .view
        .pixels
        .chunks(4)
        .zip(cpu.chunks(4))
        .flat_map(|(g, c)| {
            let d = (0..3).map(|i| g[i].abs_diff(c[i])).max().unwrap_or(0);
            let v = if d > 8 { 255 } else { 0 };
            [v, v, v, 255]
        })
        .collect();
    save(&format!("{tag}-diff"), &diff);
    let off = diff.chunks(4).filter(|p| p[0] == 255).count();
    let plain_off = plain
        .pixels
        .chunks(4)
        .zip(cpu.chunks(4))
        .filter(|(a, b)| (0..3).any(|i| a[i].abs_diff(b[i]) > 8))
        .count();
    println!(
        "GPU against the CPU from the walk: {off} of {n} pixels over 8 levels ({:.2} %), parity {:?}; the CPU alone against it: {plain_off}; the CPU's part {} pixels",
        100.0 * off as f64 / n as f64,
        parity(&frame.view.pixels, &cpu),
        frame.repaired
    );
    // The walk's grounds as the CPU's own march finds them: 4,880 pixels of 144,000
    // apart with three plain false-position steps, 341 with two Illinois steps.
    assert!(
        plain_off * 100 < n,
        "{plain_off} of {n} pixels off the CPU's own"
    );
    assert!(parity(&frame.view.pixels, &cpu).is_ok());
}

/// The overview shader, with its constants in place, compiles: checked on any adapter,
/// a software one too (the parity tests need a native one).
#[test]
fn the_overview_shader_compiles() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("No GPU adapter: skipped");
        return;
    };
    let (device, _) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let _module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("overview"),
        source: wgpu::ShaderSource::Wgsl(super::shader::source().into()),
    });
    let error = pollster::block_on(scope.pop());
    assert!(error.is_none(), "{error:?}");
}

struct Printed;
impl log::Log for Printed {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        if record.level() <= log::Level::Warn {
            println!("LOG {} {}: {}", record.level(), record.target(), record.args());
        }
    }
    fn flush(&self) {}
}
#[test]
#[ignore = "CI experiment"]
fn windows_variants() {
    log::set_logger(&Printed).unwrap();
    log::set_max_level(log::LevelFilter::Warn);
    type Patch = Vec<(&'static str, &'static str)>;
    let variants: Vec<(&str, Patch)> = vec![
        ("quick as it is", vec![(r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
"####, r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    return;
"####)]),
        ("quick single returns", vec![(r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
"####, r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    return;
"####), (r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    if view.air_look.w <= 0.0 { return light; }
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####, r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    var kept = 0.0;
    if view.air_look.w > 0.0 { kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING)); }
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####), (r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        return entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    return entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
}
"####, r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    var light = entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        light = entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    return light;
}
"####)]),
        ("quick no branches", vec![(r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
"####, r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    return;
"####), (r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    if view.air_look.w <= 0.0 { return light; }
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####, r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = view.air_look.w / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####), (r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        return entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    return entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
}
"####, r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
    return select(entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread))), entry.xyz*dust + view.dust_many.xyz*entry.w, view.air_look.w > 0.0);
}
"####)]),
        ("quick one site", vec![(r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
"####, r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    return;
"####), (r####"            var nu = mu * sun_cosine;
            if sunlit { nu = dot(dir, sun); }
            let way = inside_way_out(r, mu);
"####, r####"            nu = mu * sun_cosine;
            if sunlit { nu = dot(dir, sun); }
            let way = inside_way_out(r, mu);
"####), (r####"            scattered = air_drawn(air_radiance(inside_scattered(way, false, nu), nu) * view.air_adapt.rgb);
"####, r####"            entry = inside_scattered(way, false, nu);
            adapt = view.air_adapt.rgb;
"####), (r####"                var nu = mu_top * sun_cosine;
"####, r####"                nu = mu_top * sun_cosine;
"####), (r####"                scattered = air_drawn(air_radiance(air_scattering_at(air_top(), mu_top, mu_s, nu, false), nu));
"####, r####"                entry = air_scattering_at(air_top(), mu_top, mu_s, nu, false);
"####), (r####"                let entry = -r * mu - sqrt(reach);
"####, r####"                let start = -r * mu - sqrt(reach);
"####), (r####"                let mu_top = clamp((r * mu + entry) / air_top(), -1.0, 1.0);
"####, r####"                let mu_top = clamp((r * mu + start) / air_top(), -1.0, 1.0);
"####), (r####"                    mu_s = clamp((r * sun_cosine + entry * nu) / air_top(), -1.0, 1.0);
"####, r####"                    mu_s = clamp((r * sun_cosine + start * nu) / air_top(), -1.0, 1.0);
"####), (r####"    var scattered = vec3<f32>(0.0);
    var through = vec3<f32>(1.0);
    var air = false;
"####, r####"    var entry = vec4<f32>(0.0);
    var nu = 0.0;
    var adapt = vec3<f32>(1.0);
    var through = vec3<f32>(1.0);
    var air = false;
"####), (r####"    if air {
        let light = scattered * AIR_EXPOSURE;
"####, r####"    if air {
        let light = air_drawn(air_radiance(entry, nu) * adapt) * AIR_EXPOSURE;
"####)]),
        ("quick one site, single returns", vec![(r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
"####, r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    return;
"####), (r####"            var nu = mu * sun_cosine;
            if sunlit { nu = dot(dir, sun); }
            let way = inside_way_out(r, mu);
"####, r####"            nu = mu * sun_cosine;
            if sunlit { nu = dot(dir, sun); }
            let way = inside_way_out(r, mu);
"####), (r####"            scattered = air_drawn(air_radiance(inside_scattered(way, false, nu), nu) * view.air_adapt.rgb);
"####, r####"            entry = inside_scattered(way, false, nu);
            adapt = view.air_adapt.rgb;
"####), (r####"                var nu = mu_top * sun_cosine;
"####, r####"                nu = mu_top * sun_cosine;
"####), (r####"                scattered = air_drawn(air_radiance(air_scattering_at(air_top(), mu_top, mu_s, nu, false), nu));
"####, r####"                entry = air_scattering_at(air_top(), mu_top, mu_s, nu, false);
"####), (r####"                let entry = -r * mu - sqrt(reach);
"####, r####"                let start = -r * mu - sqrt(reach);
"####), (r####"                let mu_top = clamp((r * mu + entry) / air_top(), -1.0, 1.0);
"####, r####"                let mu_top = clamp((r * mu + start) / air_top(), -1.0, 1.0);
"####), (r####"                    mu_s = clamp((r * sun_cosine + entry * nu) / air_top(), -1.0, 1.0);
"####, r####"                    mu_s = clamp((r * sun_cosine + start * nu) / air_top(), -1.0, 1.0);
"####), (r####"    var scattered = vec3<f32>(0.0);
    var through = vec3<f32>(1.0);
    var air = false;
"####, r####"    var entry = vec4<f32>(0.0);
    var nu = 0.0;
    var adapt = vec3<f32>(1.0);
    var through = vec3<f32>(1.0);
    var air = false;
"####), (r####"    if air {
        let light = scattered * AIR_EXPOSURE;
"####, r####"    if air {
        let light = air_drawn(air_radiance(entry, nu) * adapt) * AIR_EXPOSURE;
"####), (r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    if view.air_look.w <= 0.0 { return light; }
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####, r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    var kept = 0.0;
    if view.air_look.w > 0.0 { kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING)); }
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####), (r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        return entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    return entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
}
"####, r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    var light = entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        light = entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    return light;
}
"####)]),
        ("quick one site, no branches", vec![(r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
"####, r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    return;
"####), (r####"            var nu = mu * sun_cosine;
            if sunlit { nu = dot(dir, sun); }
            let way = inside_way_out(r, mu);
"####, r####"            nu = mu * sun_cosine;
            if sunlit { nu = dot(dir, sun); }
            let way = inside_way_out(r, mu);
"####), (r####"            scattered = air_drawn(air_radiance(inside_scattered(way, false, nu), nu) * view.air_adapt.rgb);
"####, r####"            entry = inside_scattered(way, false, nu);
            adapt = view.air_adapt.rgb;
"####), (r####"                var nu = mu_top * sun_cosine;
"####, r####"                nu = mu_top * sun_cosine;
"####), (r####"                scattered = air_drawn(air_radiance(air_scattering_at(air_top(), mu_top, mu_s, nu, false), nu));
"####, r####"                entry = air_scattering_at(air_top(), mu_top, mu_s, nu, false);
"####), (r####"                let entry = -r * mu - sqrt(reach);
"####, r####"                let start = -r * mu - sqrt(reach);
"####), (r####"                let mu_top = clamp((r * mu + entry) / air_top(), -1.0, 1.0);
"####, r####"                let mu_top = clamp((r * mu + start) / air_top(), -1.0, 1.0);
"####), (r####"                    mu_s = clamp((r * sun_cosine + entry * nu) / air_top(), -1.0, 1.0);
"####, r####"                    mu_s = clamp((r * sun_cosine + start * nu) / air_top(), -1.0, 1.0);
"####), (r####"    var scattered = vec3<f32>(0.0);
    var through = vec3<f32>(1.0);
    var air = false;
"####, r####"    var entry = vec4<f32>(0.0);
    var nu = 0.0;
    var adapt = vec3<f32>(1.0);
    var through = vec3<f32>(1.0);
    var air = false;
"####), (r####"    if air {
        let light = scattered * AIR_EXPOSURE;
"####, r####"    if air {
        let light = air_drawn(air_radiance(entry, nu) * adapt) * AIR_EXPOSURE;
"####), (r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    if view.air_look.w <= 0.0 { return light; }
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####, r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = view.air_look.w / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####), (r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        return entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    return entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
}
"####, r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
    return select(entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread))), entry.xyz*dust + view.dust_many.xyz*entry.w, view.air_look.w > 0.0);
}
"####)]),
        ("quick drawn single, radiance as is", vec![(r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
"####, r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    return;
"####), (r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    if view.air_look.w <= 0.0 { return light; }
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####, r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    var kept = 0.0;
    if view.air_look.w > 0.0 { kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING)); }
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####)]),
        ("quick radiance single, drawn as is", vec![(r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
"####, r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    return;
"####), (r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        return entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    return entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
}
"####, r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    var light = entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        light = entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    return light;
}
"####)]),
        ("quick drawn off", vec![(r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
"####, r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    return;
"####), (r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    if view.air_look.w <= 0.0 { return light; }
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####, r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> { return light; }
"####)]),
        ("quick again", vec![(r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
"####, r####"fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    return;
"####)]),
        ("full single returns", vec![(r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    if view.air_look.w <= 0.0 { return light; }
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####, r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    var kept = 0.0;
    if view.air_look.w > 0.0 { kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING)); }
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####), (r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        return entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    return entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
}
"####, r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    var light = entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        light = entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    return light;
}
"####)]),
        ("full no branches", vec![(r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    if view.air_look.w <= 0.0 { return light; }
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####, r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = view.air_look.w / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####), (r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        return entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    return entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
}
"####, r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
    return select(entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread))), entry.xyz*dust + view.dust_many.xyz*entry.w, view.air_look.w > 0.0);
}
"####)]),
        ("full one site", vec![(r####"            var nu = mu * sun_cosine;
            if sunlit { nu = dot(dir, sun); }
            let way = inside_way_out(r, mu);
"####, r####"            nu = mu * sun_cosine;
            if sunlit { nu = dot(dir, sun); }
            let way = inside_way_out(r, mu);
"####), (r####"            scattered = air_drawn(air_radiance(inside_scattered(way, false, nu), nu) * view.air_adapt.rgb);
"####, r####"            entry = inside_scattered(way, false, nu);
            adapt = view.air_adapt.rgb;
"####), (r####"                var nu = mu_top * sun_cosine;
"####, r####"                nu = mu_top * sun_cosine;
"####), (r####"                scattered = air_drawn(air_radiance(air_scattering_at(air_top(), mu_top, mu_s, nu, false), nu));
"####, r####"                entry = air_scattering_at(air_top(), mu_top, mu_s, nu, false);
"####), (r####"                let entry = -r * mu - sqrt(reach);
"####, r####"                let start = -r * mu - sqrt(reach);
"####), (r####"                let mu_top = clamp((r * mu + entry) / air_top(), -1.0, 1.0);
"####, r####"                let mu_top = clamp((r * mu + start) / air_top(), -1.0, 1.0);
"####), (r####"                    mu_s = clamp((r * sun_cosine + entry * nu) / air_top(), -1.0, 1.0);
"####, r####"                    mu_s = clamp((r * sun_cosine + start * nu) / air_top(), -1.0, 1.0);
"####), (r####"    var scattered = vec3<f32>(0.0);
    var through = vec3<f32>(1.0);
    var air = false;
"####, r####"    var entry = vec4<f32>(0.0);
    var nu = 0.0;
    var adapt = vec3<f32>(1.0);
    var through = vec3<f32>(1.0);
    var air = false;
"####), (r####"    if air {
        let light = scattered * AIR_EXPOSURE;
"####, r####"    if air {
        let light = air_drawn(air_radiance(entry, nu) * adapt) * AIR_EXPOSURE;
"####)]),
        ("full one site, single returns", vec![(r####"            var nu = mu * sun_cosine;
            if sunlit { nu = dot(dir, sun); }
            let way = inside_way_out(r, mu);
"####, r####"            nu = mu * sun_cosine;
            if sunlit { nu = dot(dir, sun); }
            let way = inside_way_out(r, mu);
"####), (r####"            scattered = air_drawn(air_radiance(inside_scattered(way, false, nu), nu) * view.air_adapt.rgb);
"####, r####"            entry = inside_scattered(way, false, nu);
            adapt = view.air_adapt.rgb;
"####), (r####"                var nu = mu_top * sun_cosine;
"####, r####"                nu = mu_top * sun_cosine;
"####), (r####"                scattered = air_drawn(air_radiance(air_scattering_at(air_top(), mu_top, mu_s, nu, false), nu));
"####, r####"                entry = air_scattering_at(air_top(), mu_top, mu_s, nu, false);
"####), (r####"                let entry = -r * mu - sqrt(reach);
"####, r####"                let start = -r * mu - sqrt(reach);
"####), (r####"                let mu_top = clamp((r * mu + entry) / air_top(), -1.0, 1.0);
"####, r####"                let mu_top = clamp((r * mu + start) / air_top(), -1.0, 1.0);
"####), (r####"                    mu_s = clamp((r * sun_cosine + entry * nu) / air_top(), -1.0, 1.0);
"####, r####"                    mu_s = clamp((r * sun_cosine + start * nu) / air_top(), -1.0, 1.0);
"####), (r####"    var scattered = vec3<f32>(0.0);
    var through = vec3<f32>(1.0);
    var air = false;
"####, r####"    var entry = vec4<f32>(0.0);
    var nu = 0.0;
    var adapt = vec3<f32>(1.0);
    var through = vec3<f32>(1.0);
    var air = false;
"####), (r####"    if air {
        let light = scattered * AIR_EXPOSURE;
"####, r####"    if air {
        let light = air_drawn(air_radiance(entry, nu) * adapt) * AIR_EXPOSURE;
"####), (r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    if view.air_look.w <= 0.0 { return light; }
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####, r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    var kept = 0.0;
    if view.air_look.w > 0.0 { kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING)); }
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####), (r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        return entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    return entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
}
"####, r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    var light = entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        light = entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    return light;
}
"####)]),
        ("full one site, no branches", vec![(r####"            var nu = mu * sun_cosine;
            if sunlit { nu = dot(dir, sun); }
            let way = inside_way_out(r, mu);
"####, r####"            nu = mu * sun_cosine;
            if sunlit { nu = dot(dir, sun); }
            let way = inside_way_out(r, mu);
"####), (r####"            scattered = air_drawn(air_radiance(inside_scattered(way, false, nu), nu) * view.air_adapt.rgb);
"####, r####"            entry = inside_scattered(way, false, nu);
            adapt = view.air_adapt.rgb;
"####), (r####"                var nu = mu_top * sun_cosine;
"####, r####"                nu = mu_top * sun_cosine;
"####), (r####"                scattered = air_drawn(air_radiance(air_scattering_at(air_top(), mu_top, mu_s, nu, false), nu));
"####, r####"                entry = air_scattering_at(air_top(), mu_top, mu_s, nu, false);
"####), (r####"                let entry = -r * mu - sqrt(reach);
"####, r####"                let start = -r * mu - sqrt(reach);
"####), (r####"                let mu_top = clamp((r * mu + entry) / air_top(), -1.0, 1.0);
"####, r####"                let mu_top = clamp((r * mu + start) / air_top(), -1.0, 1.0);
"####), (r####"                    mu_s = clamp((r * sun_cosine + entry * nu) / air_top(), -1.0, 1.0);
"####, r####"                    mu_s = clamp((r * sun_cosine + start * nu) / air_top(), -1.0, 1.0);
"####), (r####"    var scattered = vec3<f32>(0.0);
    var through = vec3<f32>(1.0);
    var air = false;
"####, r####"    var entry = vec4<f32>(0.0);
    var nu = 0.0;
    var adapt = vec3<f32>(1.0);
    var through = vec3<f32>(1.0);
    var air = false;
"####), (r####"    if air {
        let light = scattered * AIR_EXPOSURE;
"####, r####"    if air {
        let light = air_drawn(air_radiance(entry, nu) * adapt) * AIR_EXPOSURE;
"####), (r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    if view.air_look.w <= 0.0 { return light; }
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = 1.0 / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####, r####"fn air_drawn(light: vec3<f32>) -> vec3<f32> {
    let exposed = light * AIR_EXPOSURE;
    let most = max(max(exposed.x, exposed.y), exposed.z);
    let kept = view.air_look.w / (1.0 + (most/AIR_DAZZLING)*(most/AIR_DAZZLING));
    return light / (vec3<f32>(1.0) + (vec3<f32>(most) - exposed)*kept);
}
"####), (r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    if view.air_look.w > 0.0 {
        let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
        return entry.xyz*dust + view.dust_many.xyz*entry.w;
    }
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    return entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread)));
}
"####, r####"fn air_radiance(entry: vec4<f32>, nu: f32) -> vec3<f32> {
    let spread = HAZE_SPREAD - HAZE_FORWARD*nu;
    let both = 1.0 + nu*nu;
    var haze = vec3<f32>(0.0);
    if entry.x > 0.0 { let ratio = entry.w/entry.x; haze = vec3<f32>(entry.w,entry.y*ratio*HAZE_GREEN,entry.z*ratio*HAZE_BLUE); }
    let dust = vec3<f32>(lobes(view.dust_red,nu),lobes(view.dust_green,nu),lobes(view.dust_blue,nu));
    return select(entry.xyz*(AIR_PHASE*both) + haze*(HAZE_PHASE*both/(spread*sqrt(spread))), entry.xyz*dust + view.dust_many.xyz*entry.w, view.air_look.w > 0.0);
}
"####)])
    ];
    for (name, patch) in variants {
        *super::shader::SHADER_PATCH.lock().unwrap() = (patch.iter())
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let started = std::time::Instant::now();
        let made = std::panic::catch_unwind(|| GpuRenderer::new().err());
        println!("VARIANT {name}: {made:?} after {} ms", started.elapsed().as_millis());
    }
}
