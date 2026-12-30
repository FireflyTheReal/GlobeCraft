use super::*;
use globecraft_core::{camera::Cam, math::ll_to_v3};

struct ReferenceFrame {
    name: &'static str,
    cfg: RenderCfg,
    loaded: bool,
    expected: &'static [u8],
}

/// The pixels showing a polar cap (or close to one): the fixtures were recorded
/// before the caps' imagery (`polar`), which now draws there, from the built-in
/// picture when no tile is loaded. The rest of each frame is compared unchanged.
fn polar_cap_pixels(basis: &globecraft_core::camera::Basis, w: usize, h: usize) -> Vec<bool> {
    /// A pixel this close to the cap's first latitude counts as the cap's.
    const MARGIN_DEG: f64 = 0.5;
    let rect = emath::Rect::from_min_size(emath::Pos2::ZERO, emath::vec2(w as f32, h as f32));
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            basis
                .pick(rect, emath::Pos2::new(x as f32 + 0.5, y as f32 + 0.5))
                .is_some_and(|(lat, _)| lat.abs() >= crate::polar::CAP_START_DEG - MARGIN_DEG)
        })
        .collect()
}

/// Where to write a fixture frame instead of comparing it: set
/// `GLOBECRAFT_RECORD_FIXTURES` after an intended change to the picture, review the
/// difference, and note the change in `tests/fixtures/README.md`.
fn recorded(name: &str) -> Option<std::path::PathBuf> {
    std::env::var_os("GLOBECRAFT_RECORD_FIXTURES").map(|_| {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(format!("{name}.rgba"))
    })
}

#[test]
fn raster_matches_regression_fixtures() {
    let (w, h) = (64, 48);
    let basis = Cam {
        lat: -15.0,
        lon: -50.0,
        heading: 25.0,
        alt: 14000.0,
        tilt: 0.0,
        look_up: 0.0,
    }
    .basis(w as f64 / h as f64);
    let config = |grid, atmo, sun| RenderCfg {
        grid,
        grid_step: 10.0,
        atmo,
        sun,
        ..RenderCfg::plain(Provider::Satellite)
    };
    let sun = Some(ll_to_v3(20.0, 45.0));
    let scenarios = [
        ReferenceFrame {
            name: "plain",
            cfg: config(false, false, None),
            loaded: false,
            expected: include_bytes!("../tests/fixtures/plain.rgba"),
        },
        ReferenceFrame {
            name: "atmosphere",
            cfg: config(false, true, None),
            loaded: false,
            expected: include_bytes!("../tests/fixtures/atmosphere.rgba"),
        },
        ReferenceFrame {
            name: "grid-sun",
            cfg: config(true, true, sun),
            loaded: false,
            expected: include_bytes!("../tests/fixtures/grid-sun.rgba"),
        },
        ReferenceFrame {
            name: "loaded",
            cfg: config(true, true, sun),
            loaded: true,
            expected: include_bytes!("../tests/fixtures/loaded.rgba"),
        },
    ];
    let tile = Arc::new(Tile::decode(include_bytes!("../tests/fixtures/tile.png")).unwrap());
    for ReferenceFrame {
        name,
        cfg,
        loaded,
        expected,
    } in scenarios
    {
        let lookup = |key| {
            if loaded && key == make_key(Provider::Satellite, 0, 0, 0, 0) {
                Lookup::Ready(tile.clone())
            } else {
                Lookup::Absent
            }
        };
        let (buf, misses) = render_pixels(w, h, &basis, &cfg, &lookup);
        assert!(!misses.is_empty(), "missing tiles must still be reported");
        assert_eq!(buf.len(), expected.len());
        if let Some(path) = recorded(name).filter(|_| cfg.atmo) {
            std::fs::write(path, &buf).unwrap();
            continue;
        }
        let caps = polar_cap_pixels(&basis, w, h);
        for (i, (actual, reference)) in buf.iter().zip(expected).enumerate() {
            if caps[i / 4] {
                continue;
            }
            // Permit one quantization step for platform floating-point differences.
            assert!(
                actual.abs_diff(*reference) <= 1,
                "{name}: channel {i}: {actual} != {reference}"
            );
        }
    }
}

#[test]
fn local_tile_lookup_is_deduplicated_and_keeps_the_nearest_miss() {
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let lookup = |_| {
        calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Lookup::Absent
    };
    let mut loc = Local {
        lookup: &lookup,
        map: HashMap::default(),
        dem: Vec::new(),
        dem_placed: Vec::new(),
        dem_index: HashMap::default(),
        polar_shift: Default::default(),
        polar_heights: Default::default(),
        now: std::time::Instant::now(),
    };
    for dist in [100.0, 80.0, 40.0, 30.0, 50.0] {
        assert!(loc.tile_color(1, dist, 0.0, 0.0, 1.0).is_none());
    }
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(loc.misses().collect::<Vec<_>>(), vec![(1, 30.0)]);
}
struct BatchReference {
    name: &'static str,
    width: usize,
    height: usize,
    provider: Provider,
    cam: Cam,
}
fn batch_references() -> [BatchReference; 6] {
    [
        BatchReference {
            name: "odd-satellite",
            width: 65,
            height: 49,
            provider: Provider::Satellite,
            cam: Cam {
                lat: -15.0,
                lon: -50.0,
                heading: 25.0,
                alt: 14_000.0,
                tilt: 0.0,
                look_up: 0.0,
            },
        },
        BatchReference {
            name: "polar-streets",
            width: 67,
            height: 51,
            provider: Provider::Streets,
            cam: Cam {
                lat: 89.9,
                lon: 179.9,
                heading: -130.0,
                alt: 1_000.0,
                tilt: 0.0,
                look_up: 0.0,
            },
        },
        BatchReference {
            name: "dateline-topo",
            width: 63,
            height: 47,
            provider: Provider::Topo,
            cam: Cam {
                lat: -40.0,
                lon: 179.9,
                heading: 70.0,
                alt: 500.0,
                tilt: 0.0,
                look_up: 0.0,
            },
        },
        BatchReference {
            name: "narrow-wayback",
            width: 3,
            height: 9,
            provider: Provider::Wayback,
            cam: Cam {
                lat: 0.0,
                lon: -180.0,
                heading: 180.0,
                alt: 30_000.0,
                tilt: 0.0,
                look_up: 0.0,
            },
        },
        BatchReference {
            name: "one-pixel-column",
            width: 1,
            height: 7,
            provider: Provider::Satellite,
            cam: Cam {
                lat: -15.0,
                lon: -50.0,
                heading: 25.0,
                alt: 14_000.0,
                tilt: 0.0,
                look_up: 0.0,
            },
        },
        BatchReference {
            name: "low-altitude",
            width: 7,
            height: 5,
            provider: Provider::Satellite,
            cam: Cam {
                lat: 89.9,
                lon: -179.9,
                heading: -20.0,
                // The closest distance when the fixture was recorded.
                alt: 0.15,
                tilt: 0.0,
                look_up: 0.0,
            },
        },
    ]
}
pub(crate) fn batch_reference_config(provider: Provider) -> RenderCfg {
    RenderCfg {
        rel: 7,
        grid: true,
        grid_step: 10.0,
        atmo: true,
        sun: Some(ll_to_v3(20.0, 45.0)),
        ..RenderCfg::plain(provider)
    }
}

#[test]
fn ray_batches_preserve_partial_rows_provider_pixels_and_missing_tile_priorities() {
    let tile = Arc::new(Tile::decode(include_bytes!("../tests/fixtures/tile.png")).unwrap());
    let frames: [&[u8]; 6] = [
        include_bytes!("../tests/fixtures/batches/odd-satellite.rgba"),
        include_bytes!("../tests/fixtures/batches/polar-streets.rgba"),
        include_bytes!("../tests/fixtures/batches/dateline-topo.rgba"),
        include_bytes!("../tests/fixtures/batches/narrow-wayback.rgba"),
        include_bytes!("../tests/fixtures/batches/one-pixel-column.rgba"),
        include_bytes!("../tests/fixtures/batches/low-altitude.rgba"),
    ];
    let expected_misses: [&[u8]; 6] = [
        include_bytes!("../tests/fixtures/batches/odd-satellite.misses"),
        include_bytes!("../tests/fixtures/batches/polar-streets.misses"),
        include_bytes!("../tests/fixtures/batches/dateline-topo.misses"),
        include_bytes!("../tests/fixtures/batches/narrow-wayback.misses"),
        include_bytes!("../tests/fixtures/batches/one-pixel-column.misses"),
        include_bytes!("../tests/fixtures/batches/low-altitude.misses"),
    ];
    for ((case, expected), expected_misses) in batch_references()
        .into_iter()
        .zip(frames)
        .zip(expected_misses)
    {
        let cfg = batch_reference_config(case.provider);
        let lookup = |key| {
            if key == make_key(case.provider, 0, 0, 0, 7) {
                Lookup::Ready(tile.clone())
            } else {
                Lookup::Absent
            }
        };
        let (buf, mut misses) = render_pixels(
            case.width,
            case.height,
            &case.cam.basis(case.width as f64 / case.height as f64),
            &cfg,
            &lookup,
        );
        assert_eq!(buf.len(), expected.len(), "{}", case.name);
        if let Some(path) = recorded(&format!("batches/{}", case.name)) {
            std::fs::write(path, &buf).unwrap();
        }
        let expected = if recorded(case.name).is_some() {
            &buf[..]
        } else {
            expected
        };
        let caps = polar_cap_pixels(
            &case.cam.basis(case.width as f64 / case.height as f64),
            case.width,
            case.height,
        );
        for (i, (actual, reference)) in buf.iter().zip(expected).enumerate() {
            if caps[i / 4] && crate::polar::under(case.provider) {
                continue;
            }
            assert!(
                actual.abs_diff(*reference) <= 1,
                "{}: channel {i}: {actual} != {reference}",
                case.name
            );
        }
        misses.sort_unstable_by_key(|&(key, _)| key);
        // The polar caps (added after these fixtures were recorded) ask for tiles of
        // their own sources, which a view near a pole does and no other; the case's own
        // requests are compared with the fixture unchanged. Only under satellite
        // imagery: a street map keeps its own colours to the pole.
        let (polar, misses): (Vec<_>, Vec<_>) = misses.into_iter().partition(|&(key, _)| {
            matches!(unkey(key).0, p if p == Provider::PolarNorth || p == Provider::PolarSouth)
        });
        // Coarse views of a cap use the built-in picture and ask for nothing.
        assert!(
            polar.is_empty()
                || (case.cam.lat.abs() > crate::polar::CAP_START_DEG
                    && crate::polar::under(case.provider)),
            "{}: polar requests",
            case.name
        );
        let bytes: Vec<u8> = misses
            .into_iter()
            .flat_map(|(key, dist)| key.to_le_bytes().into_iter().chain(dist.to_le_bytes()))
            .collect();
        assert_eq!(
            bytes, expected_misses,
            "{}: padding must not add requests or change priority",
            case.name
        );
    }
}

#[test]
fn tracked_frames_watch_pending_tiles_without_enqueuing_them_again() {
    let case = &batch_references()[0];
    let cfg = batch_reference_config(case.provider);
    let basis = case.cam.basis(case.width as f64 / case.height as f64);
    let (_, missing, waiting) =
        render_pixels_tracked(case.width, case.height, &basis, &cfg, &|_| Lookup::Pending);
    assert!(missing.is_empty());
    assert!(!waiting.is_empty());
    let (_, absent, absent_waiting) =
        render_pixels_tracked(case.width, case.height, &basis, &cfg, &|_| Lookup::Absent);
    let keys: std::collections::HashSet<_> = absent.into_iter().map(|(key, _)| key).collect();
    assert_eq!(keys, waiting.into_iter().collect());
    assert_eq!(keys, absent_waiting.into_iter().collect());
}

#[test]
fn unavailable_tiles_fall_back_to_coarser_levels_without_waiting() {
    let case = &batch_references()[0];
    let cfg = batch_reference_config(case.provider);
    let basis = case.cam.basis(case.width as f64 / case.height as f64);
    // Only the root tile exists; every finer level is unavailable at the source.
    let root = Arc::new(Tile::decode(include_bytes!("../tests/fixtures/tile.png")).unwrap());
    let lookup = |key: TileKey| {
        if unkey(key).1 == 0 {
            Lookup::Ready(root.clone())
        } else {
            Lookup::Unavailable
        }
    };
    let (_, missing, waiting) =
        render_pixels_tracked(case.width, case.height, &basis, &cfg, &lookup);
    assert!(
        missing.is_empty(),
        "unavailable tiles must not be requested"
    );
    assert!(waiting.is_empty(), "nothing is left to wait for");
}

#[test]
fn reused_buffers_overwrite_all_pixels_and_preserve_allocation() {
    let case = &batch_references()[0];
    let cfg = batch_reference_config(case.provider);
    let basis = case.cam.basis(case.width as f64 / case.height as f64);
    let lookup = |_| Lookup::Absent;
    let (expected, _, _) = render_pixels_tracked(case.width, case.height, &basis, &cfg, &lookup);
    let mut buffer = vec![123; expected.len() + 128];
    let pointer = buffer.as_ptr();
    buffer.truncate(expected.len());
    let (pixels, _, _) = render_pixels_into(
        case.width,
        case.height,
        0..case.height,
        &basis,
        &cfg,
        &lookup,
        buffer,
    );
    assert_eq!(pixels.as_ptr(), pointer);
    assert_eq!(pixels, expected);
}

#[test]
fn celestial_backdrop_changes_only_sky_and_preserves_tile_priorities() {
    let (width, height) = (65, 49);
    let cam = Cam {
        lat: 40.0,
        lon: -100.0,
        heading: 20.0,
        alt: 14_000.0,
        tilt: 0.0,
        look_up: 0.0,
    };
    let basis = cam.basis(width as f64 / height as f64);
    let mut cfg = batch_reference_config(Provider::Satellite);
    let (off, off_misses) = render_pixels(width, height, &basis, &cfg, &|_| Lookup::Absent);
    let image = Arc::new(
        globecraft_data::sky::SkyImage::decode(include_bytes!(
            "../../../assets/sky/milkyway-2020-4k-sdr.jpg"
        ))
        .unwrap(),
    );
    cfg.sky = Some(
        crate::celestial::SkyBackdrop::new(image, 1_760_000_000.0, cam, DVec3::X, true).unwrap(),
    );
    let (on, on_misses) = render_pixels(width, height, &basis, &cfg, &|_| Lookup::Absent);
    assert_eq!(
        off_misses
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>(),
        on_misses
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>()
    );
    let rays = RayCaster::new(width, height, &basis);
    let mut changed = 0;
    for y in 0..height {
        for x in 0..width {
            let ray = &rays.cast(x, y)[0];
            let offset = (y * width + x) * 4;
            if ray.discriminant >= 0.0 && ray.camera_dot < 0.0 {
                assert_eq!(&off[offset..offset + 4], &on[offset..offset + 4]);
            } else if off[offset..offset + 4] != on[offset..offset + 4] {
                changed += 1;
            }
        }
    }
    assert!(changed > 100);
}

#[test]
fn filter_ratio_exponent_threshold_is_a_1_25_texels_per_pixel_ratio() {
    assert!((tuning::TILE_FILTER_RATIO_EXONENT_MIN.exp2() - 1.25).abs() < 1e-12);
}

/// A 256-pixel tile of one colour, as the network loader would decode it.
fn solid_tile(rgb: [u8; 3]) -> Arc<Tile> {
    let image = image::RgbaImage::from_pixel(256, 256, image::Rgba([rgb[0], rgb[1], rgb[2], 255]));
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    Arc::new(Tile::decode(&bytes).unwrap())
}

#[test]
fn without_level_blend_every_pixel_shows_one_level() {
    // Even levels red, odd levels blue: a blended pixel mixes both.
    let (red, blue) = (solid_tile([255, 0, 0]), solid_tile([0, 0, 255]));
    let lookup = |key: TileKey| {
        if unkey(key).1.is_multiple_of(2) {
            Lookup::Ready(red.clone())
        } else {
            Lookup::Ready(blue.clone())
        }
    };
    let (width, height) = (96, 64);
    // A tilted view spans several levels, so some pixels sit in the fade band.
    let basis = Cam {
        lat: 45.0,
        lon: 7.0,
        heading: 0.0,
        alt: 300.0,
        tilt: 70.0,
        look_up: 0.0,
    }
    .basis(width as f64 / height as f64);
    let mut cfg = batch_reference_config(Provider::Satellite);
    cfg.atmo = false;
    cfg.sky = None;
    cfg.sun = None;
    // The same view in each colour alone: a single-level pixel equals one of them
    // (up to rounding in the texel averaging).
    let near = |a: &[u8], b: &[u8]| a.iter().zip(b).all(|(x, y)| x.abs_diff(*y) <= 2);
    let (all_red, _, _) =
        render_pixels_tracked(width, height, &basis, &cfg, &|_| Lookup::Ready(red.clone()));
    let (all_blue, _, _) = render_pixels_tracked(width, height, &basis, &cfg, &|_| {
        Lookup::Ready(blue.clone())
    });
    let mixed = |pixels: &[u8]| {
        pixels
            .chunks(RGBA_CHANNELS)
            .zip(all_red.chunks(RGBA_CHANNELS))
            .zip(all_blue.chunks(RGBA_CHANNELS))
            .filter(|((pixel, red), blue)| !near(pixel, red) && !near(pixel, blue))
            .count()
    };
    let (blended, _, _) = render_pixels_tracked(width, height, &basis, &cfg, &lookup);
    cfg.level_blend = false;
    let (single, _, _) = render_pixels_tracked(width, height, &basis, &cfg, &lookup);
    assert!(
        mixed(&blended) > 0,
        "the fixture view must cross a fade band"
    );
    assert_eq!(mixed(&single), 0);
}

/// Synthetic mountains around 30.3° N 79.8° E (heights in metres).
fn probe_height(lat: f64, lon: f64) -> f32 {
    let (x, y) = ((lon - 79.8) * 96.0, (lat - 30.3) * 111.0);
    let h = 2500.0
        + 2000.0 * (x / 7.0).sin() * (y / 9.0).cos()
        + 1200.0 * ((x + y) / 3.3).sin()
        + 400.0 * (x / 0.9).sin() * (y / 1.1).sin();
    h.max(0.0) as f32
}

pub(crate) fn probe_dem_tile(z: u8, tx: u32, ty: u32) -> Arc<Tile> {
    probe_dem_tile_shifted(z, tx, ty, 0.0)
}

/// [`probe_dem_tile`] with every height `shift_m` higher (lower when negative: the
/// mountains as a sea's floor).
pub(crate) fn probe_dem_tile_shifted(z: u8, tx: u32, ty: u32, shift_m: f32) -> Arc<Tile> {
    Arc::new(probe_dem(z, tx, ty, shift_m))
}

/// [`probe_dem_tile_shifted`] as arriving at `at`.
#[cfg(feature = "gpu")]
pub(crate) fn probe_dem_tile_arriving(
    (z, tx, ty): (u8, u32, u32),
    shift_m: f32,
    at: std::time::Instant,
) -> Arc<Tile> {
    Arc::new(probe_dem(z, tx, ty, shift_m).arriving(at))
}

fn probe_dem(z: u8, tx: u32, ty: u32, shift_m: f32) -> Tile {
    let size = 512;
    let n = f64::from(1u32 << z);
    let heights = (0..size * size)
        .map(|i| {
            let (px, py) = ((i % size) as f64 + 0.5, (i / size) as f64 + 0.5);
            let u = (f64::from(tx) + px / size as f64) / n;
            let v = (f64::from(ty) + py / size as f64) / n;
            let lon = u * 360.0 - 180.0;
            let lat = (PI * (1.0 - 2.0 * v)).sinh().atan().to_degrees();
            probe_height(lat, lon) + shift_m
        })
        .collect();
    Tile::from_elevation(globecraft_data::tiles::Elevation::from_heights(
        size, heights,
    ))
}

pub(crate) fn probe_image_tile(z: u8, tx: u32, ty: u32) -> Arc<Tile> {
    let hue = [(200, 80, 60), (60, 160, 80), (70, 90, 200), (190, 170, 60)]
        [((tx + ty + u32::from(z)) % 4) as usize];
    let image = image::RgbaImage::from_fn(256, 256, |x, y| {
        let line = x % 32 == 0 || y % 32 == 0;
        let c = if line { (240, 240, 240) } else { hue };
        image::Rgba([c.0, c.1, c.2, 255])
    });
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    Arc::new(Tile::decode(&bytes).unwrap())
}

/// Timed renders per view in `terrain_views` (the fastest counts).
const PROBE_RUNS: usize = 5;

#[test]
#[ignore = "manual: renders synthetic relief views to GLOBECRAFT_PROBE_DIR with timings"]
fn terrain_views() {
    use std::collections::HashMap;
    use std::sync::Mutex;
    let dir = std::path::PathBuf::from(std::env::var("GLOBECRAFT_PROBE_DIR").unwrap());
    let tiles: Mutex<HashMap<TileKey, Arc<Tile>>> = Mutex::new(HashMap::new());
    let lookup = |key: TileKey| {
        let (provider, z, x, y, _) = unkey(key);
        if provider == Provider::Satellite && z > 14 {
            return Lookup::Unavailable;
        }
        let mut tiles = tiles.lock().unwrap();
        let tile =
            tiles.entry(key).or_insert_with(|| {
                if provider == Provider::TerrainDem {
                    // PROBE_GROWING: every level is arriving, growing in throughout (a
                    // jump to a new place).
                    if std::env::var_os("PROBE_GROWING").is_some() {
                        let tile = Arc::try_unwrap(probe_dem_tile(z, x, y)).ok().unwrap();
                        Arc::new(tile.arriving(
                            std::time::Instant::now() + std::time::Duration::from_secs(3600),
                        ))
                    } else {
                        probe_dem_tile(z, x, y)
                    }
                } else {
                    probe_image_tile(z, x, y)
                }
            });
        Lookup::Ready(tile.clone())
    };
    // PROBE_SCALE: a motion frame's size (its level of detail held to the full one's).
    let scale = std::env::var("PROBE_SCALE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(1.0);
    let (width, height) = ((960.0 * scale) as usize, (600.0 * scale) as usize);
    // PROBE_POLAR: the views at 86.5° S, past Web Mercator's limit, on made-up caps
    // (a 2,500 m plateau with 800 m swells) standing in for the global height map.
    let polar = std::env::var_os("PROBE_POLAR").is_some();
    if polar {
        crate::terrain::cap::install(crate::terrain::cap::Caps::from_fn(|lat, lon| {
            (2_500.0
                + 800.0 * (lat * 1_200f64.to_radians()).sin() * (lon * 7f64.to_radians()).cos())
                as f32
        }));
    }
    let (lat, lon) = if polar { (-86.5, 30.0) } else { (30.3, 79.8) };
    for (name, alt, tilt, heading) in [
        ("top-16km", 16.0, 0.0, 0.0),
        ("tilt-16km", 16.0, 70.0, 0.0),
        ("tilt-52km", 52.0, 75.0, 0.0),
        ("tilt-6km", 6.0, 72.0, 30.0),
        ("tilt82-3km", 3.0, 82.0, 30.0),
        ("tilt85-3km", 3.0, 85.0, 30.0),
    ] {
        if std::env::var("PROBE_VIEW").is_ok_and(|only| only != name) {
            continue;
        }
        let basis = Cam {
            lat,
            lon,
            heading,
            alt,
            tilt,
            look_up: 0.0,
        }
        .basis_for_model(
            width as f64 / height as f64,
            globecraft_core::earth_model::EarthModel::Wgs84,
        );
        let mut cfg = batch_reference_config(Provider::Satellite);
        cfg.sky = None;
        cfg.atmo = true;
        cfg.terrain = Some(crate::TerrainCfg::new(1.0, 1.0));
        // PROBE_SUN: a low afternoon sun from the west-south-west, 15° up: the
        // relief's shadows (roadmap C5).
        if std::env::var_os("PROBE_SUN").is_some() {
            let up = globecraft_core::math::ll_to_v3(lat, lon);
            let east = glam::DVec3::Z.cross(up).normalize();
            let north = up.cross(east);
            // PROBE_RISE: the sun's height, degrees.
            let rise = std::env::var("PROBE_RISE")
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(15.0);
            let (rise, bearing) = (rise.to_radians(), 250f64.to_radians());
            cfg.sun = Some(
                (up * rise.sin() + (north * bearing.cos() + east * bearing.sin()) * rise.cos())
                    .normalize(),
            );
        }
        cfg.lod_scale = scale;
        // PROBE_SHARP: without smoothing (Settings › Graphics).
        if std::env::var_os("PROBE_SHARP").is_some() {
            cfg.terrain = cfg.terrain.map(crate::TerrainCfg::without_smoothing);
        }
        // Warm the tile map, then time: the fastest of a few runs, as the machine's
        // other work only ever adds time.
        let (mut pixels, _, _) = render_pixels_tracked(width, height, &basis, &cfg, &lookup);
        let fastest = |cfg: &RenderCfg, pixels: &mut Vec<u8>| {
            (0..PROBE_RUNS)
                .map(|_| {
                    let started = std::time::Instant::now();
                    *pixels = render_pixels_tracked(width, height, &basis, cfg, &lookup).0;
                    started.elapsed()
                })
                .min()
                .unwrap()
        };
        let elapsed = fastest(&cfg, &mut pixels);
        // Counted on one thread, outside the timing.
        crate::terrain::COUNTS.with(|c| c.set((0, 0)));
        let (steps, lookups) = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .unwrap()
            .install(|| {
                crate::terrain::COUNTS.with(|c| c.set((0, 0)));
                render_pixels_tracked(width, height, &basis, &cfg, &lookup);
                crate::terrain::COUNTS.with(|c| c.get())
            });
        let flat = RenderCfg {
            terrain: None,
            ..cfg.clone()
        };
        let flat_elapsed = fastest(&flat, &mut Vec::new());
        println!(
            "{name}: {:.0} ms ({:.0} ms without relief), {:.1} steps, {:.2} look-ups per pixel",
            elapsed.as_secs_f64() * 1e3,
            flat_elapsed.as_secs_f64() * 1e3,
            steps as f64 / (width * height) as f64,
            lookups as f64 / (width * height) as f64
        );
        image::RgbaImage::from_raw(width as u32, height as u32, pixels)
            .unwrap()
            .save(dir.join(format!("{name}.png")))
            .unwrap();
    }
}

#[test]
fn a_fixed_level_shows_one_tile_tier_across_the_picture() {
    // Even levels red, odd levels blue.
    let (red, blue) = (solid_tile([255, 0, 0]), solid_tile([0, 0, 255]));
    let lookup = |key: TileKey| {
        if unkey(key).1.is_multiple_of(2) {
            Lookup::Ready(red.clone())
        } else {
            Lookup::Ready(blue.clone())
        }
    };
    let (width, height) = (120, 80);
    let mut cfg = batch_reference_config(Provider::Satellite);
    cfg.atmo = false;
    cfg.sky = None;
    cfg.sun = None;
    cfg.level_blend = false;
    let tiers = |pixels: &[u8]| {
        let reds = pixels
            .chunks(RGBA_CHANNELS)
            .filter(|p| p[0] > 200 && p[2] < 50)
            .count();
        let blues = pixels
            .chunks(RGBA_CHANNELS)
            .filter(|p| p[2] > 200 && p[0] < 50)
            .count();
        (reds, blues)
    };
    // An altitude where the curved globe spans two levels from centre to edge.
    let basis = [300.0, 600.0, 900.0, 1500.0, 2500.0, 4000.0]
        .into_iter()
        .map(|alt| {
            Cam {
                lat: 54.0,
                lon: 8.0,
                heading: 0.0,
                alt,
                tilt: 0.0,
                look_up: 0.0,
            }
            .basis(width as f64 / height as f64)
        })
        .find(|basis| {
            let (pixels, _, _) = render_pixels_tracked(width, height, basis, &cfg, &lookup);
            let (reds, blues) = tiers(&pixels);
            reds > 0 && blues > 0
        })
        .expect("a view spanning two tiers");
    cfg.fixed_level = dominant_level(width, height, &basis, &cfg);
    let (fixed, _, _) = render_pixels_tracked(width, height, &basis, &cfg, &lookup);
    let (reds, blues) = tiers(&fixed);
    assert!(
        reds == 0 || blues == 0,
        "{reds} red and {blues} blue pixels"
    );
}

#[test]
fn night_lights_glow_on_the_night_side_and_everywhere_without_sun() {
    let (ground, lights) = (solid_tile([90, 110, 70]), solid_tile([250, 220, 120]));
    let lookup = |key: TileKey| {
        if unkey(key).0 == Provider::NightLights {
            Lookup::Ready(lights.clone())
        } else {
            Lookup::Ready(ground.clone())
        }
    };
    let (width, height) = (64, 48);
    let cam = Cam {
        lat: 48.0,
        lon: 11.0,
        heading: 0.0,
        alt: 400.0,
        tilt: 0.0,
        look_up: 0.0,
    };
    let basis = cam.basis(width as f64 / height as f64);
    let mut cfg = batch_reference_config(Provider::Satellite);
    cfg.atmo = false;
    cfg.sky = None;
    // The sun on the far side: the whole view is night.
    cfg.sun = Some(-ll_to_v3(cam.lat, cam.lon));
    let brightness = |pixels: &[u8]| pixels.iter().map(|&c| u64::from(c)).sum::<u64>();
    let (dark, _, _) = render_pixels_tracked(width, height, &basis, &cfg, &lookup);
    cfg.night_lights = Some(0);
    let (lit, missing, _) = render_pixels_tracked(width, height, &basis, &cfg, &lookup);
    assert!(missing.is_empty());
    assert!(brightness(&lit) > brightness(&dark) * 2);
    // By day the lights add nothing.
    cfg.sun = Some(ll_to_v3(cam.lat, cam.lon));
    let (day_lit, _, _) = render_pixels_tracked(width, height, &basis, &cfg, &lookup);
    cfg.night_lights = None;
    let (day, _, _) = render_pixels_tracked(width, height, &basis, &cfg, &lookup);
    assert_eq!(day_lit, day);
    // Without the sun it is night everywhere, ground and air drawn as the night side
    // is (they differed, user 2026-11-18).
    cfg.night_lights = Some(0);
    for atmo in [false, true] {
        cfg.atmo = atmo;
        cfg.sun = Some(-ll_to_v3(cam.lat, cam.lon));
        let (night_side, _, _) = render_pixels_tracked(width, height, &basis, &cfg, &lookup);
        cfg.sun = None;
        let (everywhere, _, _) = render_pixels_tracked(width, height, &basis, &cfg, &lookup);
        let most = night_side
            .iter()
            .zip(&everywhere)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(most <= 2, "atmosphere {atmo}: {most}");
    }
}

/// Black Marble has one pixel for a whole quarter: near the ground towns were white at
/// night (seen 2026-12-30).
#[test]
fn night_lights_light_the_ground_near_by_and_glow_from_afar() {
    let town = Vec4::new(1.0, 1.0, 1.0, 1.0);
    let (roof, road) = (Vec4::splat(0.7), Vec4::splat(0.2));
    let apart = |km: f32| town_light(town, roof, km).x - town_light(town, road, km).x;
    assert!(town_light(town, roof, 1.5).x < 0.5, "not white");
    assert!(apart(1.5) > 0.25, "roof and road apart: {}", apart(1.5));
    assert_eq!(town_light(town, road, LIGHTS_FAR_KM), town);
    let steps = [1.0, 10.0, 20.0, 40.0, 80.0, 160.0, 5000.0];
    let glow = steps.map(|km| town_light(town, road, km).x);
    assert!(glow.is_sorted(), "{glow:?}");
}

#[test]
fn night_lights_cover_the_poles_where_their_tiles_end() {
    let (ground, lights) = (solid_tile([90, 110, 70]), solid_tile([250, 220, 120]));
    let lookup = |key: TileKey| {
        if unkey(key).0 == Provider::NightLights {
            Lookup::Ready(lights.clone())
        } else {
            Lookup::Ready(ground.clone())
        }
    };
    let (width, height) = (64, 48);
    let mut cfg = batch_reference_config(Provider::Satellite);
    cfg.atmo = false;
    cfg.sky = None;
    cfg.sun = None;
    cfg.night_lights = Some(0);
    // Every meridian meets at the pole: the grid would cover it.
    cfg.grid = false;
    let centre = (height / 2 * width + width / 2) * RGBA_CHANNELS;
    // Over each pole the lights add their edge colour, not the day imagery (green).
    for (lat, edge) in [(89.9, [4, 5, 15]), (-89.9, [43, 51, 85])] {
        let cam = Cam {
            lat,
            lon: 30.0,
            heading: 0.0,
            alt: 300.0,
            tilt: 0.0,
            look_up: 0.0,
        };
        let basis = cam.basis(width as f64 / height as f64);
        cfg.night_lights = Some(0);
        let (pixels, _, _) = render_pixels_tracked(width, height, &basis, &cfg, &lookup);
        // The same night without the lights: the ground's own share.
        cfg.night_lights = None;
        cfg.sun = Some(-ll_to_v3(lat, 30.0));
        let (dark, _, _) = render_pixels_tracked(width, height, &basis, &cfg, &lookup);
        cfg.sun = None;
        let pole: Vec<u8> = (centre..centre + 3).map(|i| pixels[i] - dark[i]).collect();
        assert!(
            pole.iter().zip(edge).all(|(&c, e)| c.abs_diff(e) <= 2),
            "{lat}: {pole:?}"
        );
    }
}

#[test]
#[ignore = "manual: how much the picture changes where relief switches on"]
fn relief_switch_on_probe() {
    use std::collections::HashMap;
    use std::sync::Mutex;
    let dir = std::path::PathBuf::from(std::env::var("GLOBECRAFT_PROBE_DIR").unwrap());
    let tiles: Mutex<HashMap<TileKey, Arc<Tile>>> = Mutex::new(HashMap::new());
    let lookup = |key: TileKey| {
        let (provider, z, x, y, _) = unkey(key);
        let mut tiles = tiles.lock().unwrap();
        let tile = tiles.entry(key).or_insert_with(|| {
            if provider == Provider::TerrainDem {
                probe_dem_tile(z, x, y)
            } else {
                probe_image_tile(z, x, y)
            }
        });
        Lookup::Ready(tile.clone())
    };
    let (width, height) = (960, 600);
    for tilt in [0.0, 60.0] {
        let basis = Cam {
            lat: 30.3,
            lon: 79.8,
            heading: 0.0,
            alt: 199.9,
            tilt,
            look_up: 0.0,
        }
        .basis_for_model(
            width as f64 / height as f64,
            globecraft_core::earth_model::EarthModel::Wgs84,
        );
        let mut cfg = batch_reference_config(Provider::Satellite);
        cfg.sky = None;
        cfg.atmo = true;
        let flat = render_pixels_tracked(width, height, &basis, &cfg, &lookup).0;
        for fade in [
            0.0,
            crate::relief_fade(199.9, true),
            crate::relief_fade(180.0, true),
            1.0,
        ] {
            cfg.terrain = Some(crate::TerrainCfg::new(1.0, fade));
            let relief = render_pixels_tracked(width, height, &basis, &cfg, &lookup).0;
            let diff: Vec<u32> = flat
                .iter()
                .zip(&relief)
                .map(|(a, b)| u32::from(a.abs_diff(*b)))
                .collect();
            let mean = diff.iter().sum::<u32>() as f64 / diff.len() as f64;
            let big = diff.iter().filter(|d| **d > 8).count() as f64 / diff.len() as f64;
            println!(
                "tilt {tilt} fade {fade:.4}: mean diff {mean:.2}, {:.1} % channels off by >8",
                big * 100.0
            );
            image::RgbaImage::from_raw(width as u32, height as u32, relief)
                .unwrap()
                .save(dir.join(format!("switch-{tilt}-{fade:.6}.png")))
                .unwrap();
        }
        image::RgbaImage::from_raw(width as u32, height as u32, flat)
            .unwrap()
            .save(dir.join(format!("switch-{tilt}-flat.png")))
            .unwrap();
    }
}

/// Required tiles come coarse first, and at each level the elevation before the
/// imagery.
#[test]
fn required_tiles_put_elevation_first_at_each_level() {
    use globecraft_data::tiles::{Provider, make_key};
    let imagery = |z| make_key(Provider::Satellite, z, 1, 1, 0);
    let elevation = |z| make_key(Provider::TerrainDem, z, 1, 1, 0);
    let view = RenderedView {
        pixels: Vec::new(),
        waiting: vec![imagery(9), elevation(12)],
        requests: vec![imagery(12), elevation(9), imagery(14)],
    };
    assert_eq!(
        view.required_tiles(),
        [
            elevation(9),
            imagery(9),
            elevation(12),
            imagery(12),
            imagery(14)
        ]
    );
}

/// A frame abandoned before its rows were drawn (`cancel`) leaves them undrawn.
#[test]
fn an_abandoned_frame_skips_its_rows() {
    let cam = Cam {
        lat: 46.0,
        lon: 8.0,
        heading: 0.0,
        alt: 20.0,
        tilt: 60.0,
        look_up: 0.0,
    };
    let (w, h) = (64, 48);
    let cfg = batch_reference_config(globecraft_data::tiles::Provider::Satellite);
    let basis = cam.basis_for_model(
        w as f64 / h as f64,
        globecraft_core::earth_model::EarthModel::Wgs84,
    );
    let lookup = |_key| Lookup::Unavailable;
    let draw = || render_pixels_with(w, h, 0..h, &basis, &cfg, &lookup, Vec::new(), None).pixels;
    assert!(draw().iter().any(|&channel| channel != 0));
    let flag = Arc::new(std::sync::atomic::AtomicBool::new(true));
    assert!(
        cancel::with_flag(&flag, draw)
            .iter()
            .all(|&channel| channel == 0)
    );
}

/// Under Earth Yesterday (`RenderCfg::polar_day`) the cap past the Mercator limit
/// asks for that day's MODIS in the polar projection, over any basemap, and no Blue
/// Marble: the stretched Mercator pole showed there (Julien, 2026-12-02 19:19).
#[test]
fn earth_yesterdays_day_fills_the_polar_cap() {
    use globecraft_data::tiles::unkey;
    let (w, h) = (48, 48);
    let basis = Cam {
        lat: 89.0,
        lon: 0.0,
        heading: 0.0,
        alt: 300.0,
        tilt: 0.0,
        look_up: 0.0,
    }
    .basis(1.0);
    let asked = |cfg: &RenderCfg| {
        let keys = std::sync::Mutex::new(std::collections::HashSet::new());
        let lookup = |key: TileKey| {
            keys.lock().unwrap().insert(key);
            Lookup::Absent
        };
        render_pixels_with(w, h, 0..h, &basis, cfg, &lookup, Vec::new(), None);
        keys.into_inner().unwrap()
    };
    let day = 9_812;
    for base in [Provider::Satellite, Provider::Streets] {
        let keys = asked(&RenderCfg {
            polar_day: Some(day),
            ..RenderCfg::plain(base)
        });
        let polar: Vec<_> = keys
            .iter()
            .map(|key| unkey(*key))
            .filter(|(provider, ..)| {
                matches!(
                    *provider,
                    Provider::PolarNorth | Provider::PolarNorthDay | Provider::PolarSouthDay
                )
            })
            .collect();
        assert!(!polar.is_empty(), "{base:?}");
        assert!(
            polar
                .iter()
                .all(|(provider, .., rel)| *provider == Provider::PolarNorthDay && *rel == day),
            "{polar:?}"
        );
    }
    // Without it, no day's tiles: Satellite keeps Blue Marble's cap.
    let keys = asked(&RenderCfg::plain(Provider::Satellite));
    assert!(
        keys.iter()
            .all(|key| unkey(*key).0 != Provider::PolarNorthDay)
    );
}
