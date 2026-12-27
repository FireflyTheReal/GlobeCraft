//! The globe for the native Android and iPadOS apps.
//!
//! The host app (Kotlin or Swift) owns the window, the gestures and every control; this
//! crate owns the camera, the tiles, the renderer and the data behind the controls
//! (search, borders and names, the space station, offline regions). The host calls
//! [`Globe::tick`] once per display refresh while [`Globe::busy`] says there is work,
//! and shows [`Globe::frame`] with [`Globe::overlays`] drawn over it when it changed.
//! Gestures and overlays are in points (the host's density-independent units).
//!
//! Android: `android.rs` (JNI, draws into a `Surface`). iOS: the C functions in `ffi.rs`
//! (header `include/globecraft_mobile.h`).

use emath::{Rect, pos2, vec2};
use globecraft_core::{
    body::Body,
    camera::{Basis, Cam},
    earth_model::EarthModel,
    flight::Flight,
    language::{Lang, LanguagePreference},
    math::{ll_to_v3, wrap_lon},
    placemark::Placemark,
    tour::Scene,
};
use globecraft_data::{
    runtime::ServiceRuntime,
    tiles::{Provider, TileCache},
};
use globecraft_render::{
    RenderCfg, TerrainCfg,
    backend::{BackendPreference, FrameRenderer},
    overlays::{
        BorderDashes, DepthMap, OverlayGeometry, OverlayGround, OverlayInput, OverlayLayers,
        OverlayPreparer, OverlayView,
    },
    view::{MOTION_STEPS, next_motion_step},
    worker::{RenderRequest, RenderWorker},
};
use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

#[cfg(target_os = "android")]
#[allow(unsafe_code)]
mod android;
mod areas;
pub mod budgets;
mod buildings;
mod calls;
mod craft;
#[allow(unsafe_code)]
mod ffi;
mod flights;
mod gather;
mod ground;
mod jobs;
mod layers;
mod look;
pub mod mesh;
mod mountains;
mod night;
mod offline;
pub mod overlays;
mod places;
mod placing;
mod planes;
pub mod scene;
mod ships;
mod sky;
mod small_sky;
mod space;
mod vectors;
mod view;
pub mod wind;
mod worlds;
mod worlds_gpu;

pub use night::{close_up, faint_stars, night_sky};
pub use overlays::OverlayFrame;

/// How long after the last gesture frames stay at motion resolution.
/// The globe moving on after a gesture (see [`Globe::fling`]).
#[derive(Clone, Copy, Default)]
struct Momentum {
    pan: (f32, f32),
    zoom: f32,
    at: (f32, f32),
    /// Turning and tilting, degrees a second.
    turn: f32,
    tilt: f32,
}

impl Momentum {
    fn stopped(&self) -> bool {
        self.pan.0.hypot(self.pan.1) < MIN_FLING_POINTS_S
            && self.zoom.abs() < MIN_FLING_ZOOM_S
            && self.turn.abs().max(self.tilt.abs()) < MIN_FLING_DEG_S
    }
}

/// A moving frame shows the last still frame's blocks while its shape is within this
/// share of theirs (the screen has not turned).
const KEPT_BUILDINGS_ASPECT_SLACK: f32 = 0.02;

/// Momentum fades by e in this time (seconds), as Google Maps' feels.
const MOMENTUM_TIME_S: f32 = 0.33;
/// Flings slower than these stop; faster than these are held to them.
const MIN_FLING_POINTS_S: f32 = 20.0;
const MIN_FLING_ZOOM_S: f32 = 0.05;
const MAX_FLING_POINTS_S: f32 = 5000.0;
const MAX_FLING_ZOOM_S: f32 = 6.0;
const MIN_FLING_DEG_S: f32 = 2.0;
const MAX_FLING_DEG_S: f32 = 400.0;
/// A long pause between ticks (the app was away) moves at most this much.
const MAX_COAST_STEP_S: f64 = 0.05;

/// The stars' dots on the phone, against the desktop's: a phone is held close and
/// its pixels are small.
const STAR_DOT_SCALE: f64 = 2.0;

/// Pictures on the ground with their pictures, and the sample that lays them.
type GroundOverlays = (
    Vec<(
        globecraft_core::placemark::GroundOverlay,
        Arc<image::RgbaImage>,
    )>,
    globecraft_render::screen_raster::Sample,
);

const SETTLE: Duration = Duration::from_millis(150);
/// Raster size while a gesture moves the globe, relative to a still frame's, unless
/// the host sets another (the phone's motion quality setting).
const MOTION_SCALE_DEFAULT: f32 = 0.5;
/// The motion quality the host may choose, as a share of a still frame's sides.
const MOTION_SCALE_RANGE: (f32, f32) = (0.25, 1.0);
/// Most pixels a still frame the CPU draws has; the host scales it to the screen.
/// A phone's 1080 × 2404 (2.6 million) took the CPU 150–1,600 ms a frame on a
/// PowerVR DXT-48-1536 phone, 540 × 1202 46–333 ms (2026-11-24).
const MAX_CPU_FRAME_PIXELS: f32 = 650_000.0;
/// A still relief frame the GPU draws shrinks a step when it took longer than this,
/// and grows a step when it took less than `STILL_GROW_BELOW`: still frames as sharp
/// as the phone keeps under half a second.
const STILL_SHRINK_ABOVE: Duration = Duration::from_millis(450);
const STILL_GROW_BELOW: Duration = Duration::from_millis(180);
/// A still relief frame's sides change by this factor per step.
const STILL_STEP: f32 = 0.85;
/// The run log's last bytes the host can share ([`Globe::log_tail`]).
const LOG_TAIL_BYTES: u64 = 64 * 1024;
/// A flight to a search result or a place takes about this long.
const FLIGHT_SECS: f64 = 2.5;
/// Turning north up again takes this long.
const NORTH_UP_SECS: f64 = 0.4;
/// Altitude of a flight to the user's location, km.
const LOCATE_ALTITUDE_KM: f64 = 4.0;
/// Most degrees the view leans over the horizon when held up (look-around).
const LOOK_MAX_TILT_DEG: f64 = 85.0;
/// Seconds the timeline may move the sun from now: a year either way.
const MAX_TIME_OFFSET_SECS: f64 = 366.0 * 86_400.0;

/// Basemaps the phone does not offer (see [`Globe::basemaps_json`]).
const NOT_ON_PHONE: [&str; 1] = ["streets"];
/// Where the borders and names come from.
const BORDER_CREDIT: &str =
    "Borders and names: Natural Earth, © OpenStreetMap contributors (OpenFreeMap)";
/// The widest cloud map kept on the phone (the desktop keeps 8192): 4096 × 2048 and
/// its smaller levels, about 11 MB.
const CLOUD_MAP_PX: u32 = 4096;
/// The library's Earth Yesterday (MODIS of the day before): its polar caps follow.
const YESTERDAY_PRESET: &str = "gibs_true_colour";
/// The relief's exaggeration the host may set.
const EXAGGERATION_RANGE: (f32, f32) = (0.5, 5.0);
/// The rain radar's opacity over the ground.
const RADAR_OPACITY: f32 = 0.85;
/// Where the planes come from.
const AIRCRAFT_CREDIT: &str = "Aircraft: ADSB.lol (ODbL), The OpenSky Network";
/// Where the space station's orbit comes from.
const STATION_CREDIT: &str = "Orbits: CelesTrak";

/// A finished frame: premultiplied RGBA, `width` × `height` pixels, rows packed.
#[derive(Default)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

/// What the globe shows (the Layers sheet).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layers {
    pub basemap: Provider,
    pub relief: bool,
    /// Country and state lines.
    pub borders: bool,
    /// Country, state and city names.
    pub labels: bool,
    /// The sun lights one side; off: evenly lit.
    pub sunlight: bool,
    /// City lights on the night side.
    pub night_lights: bool,
    /// The space station's marker and passes.
    pub station: bool,
    /// Live aircraft round the view.
    pub aircraft: bool,
    /// The stars, the Moon and the planets behind the globe.
    pub stars: bool,
    /// Today's clouds (loaded on Wi-Fi only: the map is a large download).
    pub clouds: bool,
    /// The rain radar (RainViewer, the last two hours).
    pub radar: bool,
    /// 3D buildings close up (the desktop's blocks and national models).
    pub buildings: bool,
    /// Trees close up, on their own switch since 11 Dec (they came with the buildings
    /// before: the phone keeps them so for layers saved then). Off at first.
    pub trees: bool,
}

impl Layers {
    /// Anything in 3D close up: buildings or trees.
    pub fn three_d(&self) -> bool {
        self.buildings || self.trees
    }
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            basemap: Provider::Satellite,
            relief: true,
            borders: true,
            labels: true,
            sunlight: true,
            night_lights: true,
            station: false,
            aircraft: false,
            stars: true,
            clouds: false,
            radar: false,
            buildings: false,
            trees: false,
        }
    }
}

/// What the camera rides with (Follow): a plane by its transponder address, a
/// satellite by its catalogue number.
#[derive(Clone, Debug, PartialEq)]
enum Follow {
    Plane(String),
    Satellite(String),
    /// The selected ship.
    Ship(String),
}

/// What the frame worker hands back with a frame: its overlays' screen geometry.
/// What the render worker prepares for the host with each frame: all that lies over it.
struct Prepared {
    geometry: Option<Arc<OverlayGeometry>>,
    overlays: OverlayFrame,
    drawn: scene::Drawn,
}

/// The frame on screen: its camera, for projecting markers onto it.
struct Shown {
    basis: Basis,
    rect: Rect,
    alt_km: f64,
}

pub struct Globe {
    // Declared first, dropped first: the worker and the cache stop before the runtime.
    worker: RenderWorker<Prepared>,
    /// The frame worker draws the last still frame's blocks into moving frames.
    moving_buildings: Arc<AtomicBool>,
    cache: Arc<TileCache>,
    runtime: ServiceRuntime,
    pub cam: Cam,
    /// The view in pixels, and pixels per point.
    width: usize,
    height: usize,
    scale: f32,
    layers: Layers,
    lang: Lang,
    /// Set by the tile cache when tiles arrive: the frame shown may now be sharper.
    tiles_arrived: Arc<AtomicBool>,
    /// The camera, the size or a setting changed since the last request.
    changed: bool,
    last_gesture: Option<Instant>,
    last_tick: Instant,
    /// The last request was a motion frame, so a full one follows once gestures stop.
    motion_frame: bool,
    /// Which of `view::MOTION_STEPS` moving relief frames are drawn at.
    motion_step: usize,
    motion_scale: f32,
    /// A still relief frame's sides relative to the screen's when the GPU draws.
    still_gpu_scale: f32,
    presentation: u64,
    frame: Frame,
    shown: Option<Shown>,
    overlay_frame: OverlayFrame,
    /// What lies over the frame shown, and the borders it was drawn with.
    drawn: scene::Drawn,
    geometry: Option<Arc<OverlayGeometry>>,
    /// The scene the render worker draws from, and when it was gathered.
    scene: Arc<Mutex<Arc<scene::Scene>>>,
    gathered: Option<Instant>,
    picked_satellite: gather::PickedSatellite,
    /// Aircraft and satellites on the ground below them (Settings › Globe).
    flat: bool,
    /// Microseconds the last frame took to render.
    render_us: Arc<AtomicU64>,
    flight: Option<Flight>,
    /// The globe still moving after a quick drag or pinch let go.
    momentum: Option<Momentum>,
    /// Seconds the timeline moved the sun from now.
    time_offset_secs: f64,
    boundaries: overlays::Boundaries,
    station: sky::Station,
    planes: planes::Planes,
    /// The aircraft picked on the globe: its track, route and card.
    picked_flight: globecraft_data::aircraft::route::FlightSelection,
    /// The desktop's live feeds and Data Sources library.
    extras: layers::Extras,
    extras_revision: u64,
    /// The measuring ruler (Measure).
    ruler: globecraft_core::ruler::Ruler,
    /// The point of the height profile a finger is on.
    profile_mark: Option<(f64, f64)>,
    /// Esri Wayback's releases (newest first) once loaded, and the one shown.
    wayback: Vec<String>,
    wayback_index: usize,
    wayback_out: jobs::Slot<Result<Vec<globecraft_data::wayback::WaybackRelease>, String>>,
    wayback_asked: bool,
    /// The relief's vertical exaggeration (1: true heights).
    exaggeration: f32,
    /// 3D buildings round the camera, painted into each frame.
    buildings: buildings::Buildings,
    /// The relief under the looked-at point: the camera's height counts from it.
    ground: ground::Ground,
    /// Looking around with the phone in hand, from where the eye stands.
    looking: Option<look::Look>,
    /// The mountains round a place, while they are looked at.
    mountains: Option<mountains::Mountains>,
    /// What the night sky asked for last.
    night: night::Night,
    /// How far the phone is tilted sideways while looking around (degrees, its right
    /// side down positive): the view turns against it, so the horizon stays level.
    roll_deg: f64,
    /// Latitude and longitude lines; the air's glow.
    grid: bool,
    atmosphere: bool,
    /// Today's clouds (the desktop's live cloud map).
    maps: globecraft_data::live_maps::LiveMaps,
    maps_generation: u64,
    overview: offline::Overview,
    /// Areas to be saved once the network is not metered.
    areas_waiting: std::collections::BTreeSet<u64>,
    /// The network costs money (mobile data): no prefetching or offline downloads.
    metered: bool,
    /// The user's position and its accuracy in metres, from the host.
    location: Option<(f64, f64, f64)>,
    /// A dropped pin (search result or a tapped place).
    pin: Option<(f64, f64)>,
    /// The Moon, Mars and the others instead of the Earth.
    worlds: worlds::Worlds,
    /// The solar system from outside.
    space: space::Space,
    worlds_gpu: worlds_gpu::WorldsGpu,
    /// Less motion: the view jumps instead of flying, and does not glide on.
    jumps: bool,
    /// The asteroids and comets of the night sky.
    small_sky: small_sky::SmallSky,
    /// Places opened from KML files (this session only).
    places: Vec<(Body, Placemark)>,
    /// The user's own places, kept in `my-places.kml` in the app's folder.
    my_places: Vec<(Body, Placemark)>,
    app_dir: std::path::PathBuf,
    search_out: jobs::Slot<String>,
    /// An airport's board of flights, answered as a message.
    board_out: jobs::Slot<String>,
    kml_out: jobs::Slot<Result<jobs::KmlContent, String>>,
    /// Paths and polygons, and tours, from KML files.
    kml_paths: Vec<(Body, globecraft_core::placemark::PlacePath)>,
    /// Pictures on the ground from opened KML files, and their sample.
    ground_overlays: Option<GroundOverlays>,
    tours: Vec<globecraft_core::tour::Tour>,
    /// The tour playing.
    tour: Option<globecraft_core::tour::TourPlayer>,
    /// What the camera rides with.
    following: Option<Follow>,
    /// The viewshed: where it is taken from, the sweep shown, the one under way.
    viewshed_at: Option<(f64, f64)>,
    viewshed_shown: Option<Arc<globecraft_render::sight::Viewshed>>,
    viewshed_out: jobs::Slot<globecraft_render::sight::Viewshed>,
    viewshed_sweeps: u8,
    viewshed_generation: u64,
    /// Line of sight along the ruler's first line.
    sight: bool,
    wind: wind::Wind,
    /// Municipal lines and the land-sea border by day (Settings › Globe).
    municipal: bool,
    coastlines: bool,
    /// Answers waiting for the host: search results, passes, KML errors.
    messages: Vec<String>,
    /// A search is under way, and KML files are being read: the host keeps ticking
    /// to collect their answers.
    search_pending: bool,
    kml_pending: bool,
}

/// How often the run log is brought to the disk while another world is shown.
const LOG_KEPT_EVERY: Duration = Duration::from_secs(1);

impl Globe {
    /// Starts the network runtime, the tile cache and the renderer. `app_dir` is the
    /// app's own writable folder (caches and settings go below it); `memory_bytes` the
    /// device's RAM (0: unknown); `language` a code such as `en` or `pt-BR`.
    pub fn new(
        app_dir: std::path::PathBuf,
        memory_bytes: u64,
        language: &str,
    ) -> std::io::Result<Self> {
        globecraft_data::use_app_dir(app_dir.clone());
        let my_places = places::read_my_places(&app_dir);
        globecraft_data::run_log::init();
        // Every relief frame's time split goes to the shared log.
        globecraft_render::backend::log_frame_times();
        let runtime = ServiceRuntime::new()?;
        let tiles_arrived = Arc::new(AtomicBool::new(true));
        let arrived = tiles_arrived.clone();
        let budgets = budgets::for_device(memory_bytes, 0);
        globecraft_data::log_line!(
            "Mobile: {} MB RAM, {} MB for decoded tiles",
            memory_bytes >> 20,
            budgets.decoded_bytes >> 20
        );
        let cache = TileCache::with_budgets(
            move || arrived.store(true, Ordering::Release),
            runtime.handle(),
            budgets,
        );
        let render_us = Arc::new(AtomicU64::new(0));
        let timing = render_us.clone();
        let render_cache = cache.clone();
        let admission_cache = cache.clone();
        // The relief frame's drawn ground, from the render step to the prepare step
        // (both on the frame worker, one after the other), so names behind ridges hide.
        let depth: Arc<Mutex<Option<Arc<DepthMap>>>> = Arc::default();
        let depth_out = depth.clone();
        let mut preparer = OverlayPreparer::with_elevation(cache.clone());
        let scene_kept: Arc<Mutex<Arc<scene::Scene>>> = Arc::default();
        let (scene_in, scene_cache) = (scene_kept.clone(), cache.clone());
        // The blocks keep their places in the world: a moving frame shows the last
        // still frame's again from where the camera is (`BuildingMesh::reprojected`).
        let mut live = globecraft_render::live_layers::LivePreparer::with_elevation(cache.clone())
            .keeping_world();
        let mut kept_buildings: Option<(
            Arc<globecraft_render::live_layers::BuildingMesh>,
            emath::Rect,
        )> = None;
        let moving_buildings = Arc::new(AtomicBool::new(false));
        let buildings_moving = moving_buildings.clone();
        // The GPU when it passes its self-check against the CPU renderer, else the CPU.
        let mut backend = FrameRenderer::new(BackendPreference::Auto)
            .with_start_marker(globecraft_data::gpu_start_marker());
        let mut without_gpu = FrameRenderer::new(BackendPreference::Cpu);
        let mut log_kept = Instant::now();
        let worlds_gpu = worlds_gpu::WorldsGpu::new(&app_dir);
        let gpu_of_worlds = worlds_gpu.clone();
        let worker = RenderWorker::with_prepare(
            move |request, buffer| {
                let started = Instant::now();
                let of_world = request.cfg.provider == Provider::Worlds;
                let drawing = if gpu_of_worlds.may_draw(of_world) {
                    &mut backend
                } else {
                    if log_kept.elapsed() > LOG_KEPT_EVERY {
                        log_kept = Instant::now();
                        let log = std::fs::File::open(globecraft_data::run_log::path());
                        log.and_then(|log| log.sync_data()).ok();
                    }
                    &mut without_gpu
                };
                let mut view = drawing.render(request, &render_cache, buffer);
                let (width, height) = (request.width, request.height);
                // The stars behind the frame, then the clouds over it: the desktop
                // draws both in its own layers; the phones get them in the frame.
                if request.cfg.stars.is_some() {
                    globecraft_render::stars::paint_behind_sized(
                        &mut view.pixels,
                        width,
                        height,
                        0..height,
                        &request.basis,
                        &request.cfg,
                        STAR_DOT_SCALE,
                    );
                }
                // Pictures on the ground (the rain radar) under the clouds.
                for job in &request.rasters {
                    let picture = globecraft_render::screen_raster::project_screen_raster(
                        &request.basis,
                        job.rect,
                        job.width,
                        job.height,
                        &*job.sample,
                    );
                    lay_over(
                        &mut view.pixels,
                        width,
                        height,
                        &picture,
                        job.width,
                        job.height,
                    );
                }
                // The buildings over the ground and the radar, under the clouds.
                if let Some(input) = request.live_layers.clone() {
                    let rect = input.view.rect;
                    let began = Instant::now();
                    let geometry = live.prepare(input);
                    let projected = began.elapsed();
                    globecraft_render::live_layers::paint_buildings(
                        &geometry.buildings,
                        rect,
                        globecraft_render::live_layers::FramePixels {
                            pixels: &mut view.pixels,
                            width,
                            height,
                        },
                        1.0,
                    );
                    globecraft_data::log_line!(
                        "BUILDINGS {width}x{height}: {} triangles, projected in {:.0} ms, painted in {:.0} ms",
                        geometry.buildings.indices.len() / 3,
                        projected.as_secs_f64() * 1e3,
                        (began.elapsed() - projected).as_secs_f64() * 1e3
                    );
                    kept_buildings = Some((geometry.buildings.clone(), rect));
                } else if buildings_moving.load(Ordering::Relaxed) {
                    // A moving frame: the last still frame's blocks seen again from
                    // here (they had gone while the map moved: Julien, 11 Dec), unless
                    // the screen turned since.
                    if let Some((mesh, rect)) = &kept_buildings
                        && ((rect.aspect_ratio() * height as f32 / width.max(1) as f32) - 1.0).abs()
                            < KEPT_BUILDINGS_ASPECT_SLACK
                    {
                        let began = Instant::now();
                        let seen = mesh.reprojected(&request.basis, *rect);
                        let reprojected = began.elapsed();
                        globecraft_render::live_layers::paint_buildings(
                            &seen,
                            *rect,
                            globecraft_render::live_layers::FramePixels {
                                pixels: &mut view.pixels,
                                width,
                                height,
                            },
                            1.0,
                        );
                        globecraft_data::log_line!(
                            "BUILDINGS moving {width}x{height}: {} triangles, seen again in {:.0} ms, painted in {:.0} ms",
                            seen.indices.len() / 3,
                            reprojected.as_secs_f64() * 1e3,
                            (began.elapsed() - reprojected).as_secs_f64() * 1e3
                        );
                    }
                } else {
                    kept_buildings = None;
                }
                if let Some(clouds) = &request.cfg.clouds {
                    globecraft_render::clouds::paint_from_above(
                        &mut view.pixels,
                        width,
                        height,
                        &request.basis,
                        clouds,
                    );
                }
                timing.store(started.elapsed().as_micros() as u64, Ordering::Relaxed);
                *depth.lock().unwrap_or_else(PoisonError::into_inner) = backend.take_depth();
                view
            },
            // The host polls once per display refresh; nothing to wake.
            || {},
            move |view| admission_cache.prioritize_view(&view.required_tiles()),
            move |request, _pixels| {
                let depth = depth_out
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
                let geometry = request.overlays.as_ref().map(|input| {
                    preparer.prepare(OverlayInput {
                        view: input.view,
                        data: input.data.clone(),
                        fading_out: None,
                        depth,
                    })
                });
                // The newest scene, seen by this frame's camera.
                let scene = scene_in
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                Prepared {
                    overlays: geometry
                        .as_ref()
                        .zip(scene.lang)
                        .map(|(geometry, lang)| overlays::frame_overlays(geometry, lang))
                        .unwrap_or_default(),
                    drawn: scene::draw(
                        &scene,
                        &request.basis,
                        request.cam.alt,
                        &scene_cache,
                        geometry.as_deref(),
                    ),
                    geometry,
                }
            },
        )?;
        let boundaries = overlays::Boundaries::start(&runtime)?;
        // The app may have ended on another world and begin anew in the same process.
        globecraft_core::body::show(globecraft_core::body::Body::Earth);
        let planes = planes::Planes::new(&runtime);
        let lang = LanguagePreference::System.resolve(language);
        globecraft_data::map_names::set_language(lang);
        Ok(Self {
            worker,
            moving_buildings,
            cache,
            runtime,
            cam: Cam {
                lat: 48.0,
                lon: 10.0,
                heading: 0.0,
                alt: 12_000.0,
                tilt: 0.0,
                look_up: 0.0,
            },
            width: 1,
            height: 1,
            scale: 1.0,
            layers: Layers::default(),
            lang,
            tiles_arrived,
            changed: true,
            last_gesture: None,
            last_tick: Instant::now(),
            motion_frame: false,
            motion_step: 0,
            motion_scale: MOTION_SCALE_DEFAULT,
            still_gpu_scale: 1.0,
            presentation: 0,
            frame: Frame::default(),
            shown: None,
            overlay_frame: OverlayFrame::default(),
            drawn: scene::Drawn::default(),
            geometry: None,
            scene: scene_kept,
            gathered: None,
            picked_satellite: gather::PickedSatellite::default(),
            flat: false,
            render_us,
            flight: None,
            momentum: None,
            time_offset_secs: 0.0,
            boundaries,
            station: sky::Station::default(),
            planes,
            picked_flight: Default::default(),
            extras: layers::Extras::default(),
            extras_revision: 0,
            ruler: Default::default(),
            profile_mark: None,
            wayback: Vec::new(),
            wayback_index: 0,
            wayback_out: jobs::Slot::default(),
            wayback_asked: false,
            exaggeration: 1.0,
            buildings: buildings::Buildings::default(),
            ground: ground::Ground::default(),
            looking: None,
            mountains: None,
            night: night::Night::default(),
            space: space::Space::default(),
            worlds_gpu,
            jumps: false,
            small_sky: small_sky::SmallSky::default(),
            roll_deg: 0.0,
            grid: false,
            atmosphere: true,
            maps: Default::default(),
            maps_generation: 0,
            overview: offline::Overview::default(),
            areas_waiting: Default::default(),
            metered: true,
            location: None,
            pin: None,
            worlds: worlds::Worlds::default(),
            places: Vec::new(),
            my_places,
            app_dir,
            search_out: jobs::Slot::default(),
            board_out: jobs::Slot::default(),
            kml_out: jobs::Slot::default(),
            kml_paths: Vec::new(),
            ground_overlays: None,
            tours: Vec::new(),
            tour: None,
            following: None,
            viewshed_at: None,
            viewshed_shown: None,
            viewshed_out: jobs::Slot::default(),
            viewshed_sweeps: 0,
            viewshed_generation: 0,
            sight: false,
            wind: wind::Wind::default(),
            municipal: false,
            coastlines: false,
            messages: Vec::new(),
            search_pending: false,
            kml_pending: false,
        })
    }

    /// The view's size in pixels and the screen's pixels per point.
    pub fn set_size(&mut self, width: usize, height: usize, scale: f32) {
        (self.width, self.height) = (width.max(1), height.max(1));
        self.scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        self.presentation += 1;
        self.changed = true;
    }

    fn rect(&self) -> Rect {
        Rect::from_min_size(
            pos2(0.0, 0.0),
            vec2(self.width as f32, self.height as f32) / self.scale,
        )
    }

    fn aspect(&self) -> f64 {
        self.width as f64 / self.height as f64
    }

    fn moved(&mut self) {
        self.last_gesture = Some(Instant::now());
        self.flight = None;
        // A finger takes the camera back from a tour or a craft it rode with.
        self.tour = None;
        self.following = None;
        if let Some(look) = &mut self.looking {
            look.moved = true;
        }
        self.changed = true;
    }

    // --- Gestures ---------------------------------------------------------------------

    /// A one-finger drag by (`dx`, `dy`) points: the ground follows the finger.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        if self.in_space() {
            return self.space_pan(dx, dy);
        }
        let height = self.rect().height();
        let level = self.levelled(vec2(dx, dy));
        self.cam.pan_for_model(
            level.x as f64,
            level.y as f64,
            height,
            EarthModel::default(),
        );
        self.moved();
    }

    /// A pinch by `scale` (above 1: fingers apart, closer) around the point (`x`, `y`).
    pub fn pinch(&mut self, scale: f32, x: f32, y: f32) {
        if !(scale.is_finite() && scale > 0.0) {
            return;
        }
        if self.in_space() {
            return self.space_pinch(scale);
        }
        let (rect, aspect) = (self.rect(), self.aspect());
        let at = rect.center() + self.levelled(pos2(x, y) - rect.center());
        self.cam.zoom_at_over_ground(
            1.0 / scale as f64,
            Some(at),
            rect,
            aspect,
            EarthModel::default(),
            self.ground.km,
        );
        self.moved();
    }

    /// The fingers let go while moving: the globe carries on at `pan` points a second
    /// (the ground's drag) and zooms at `zoom` (natural log of the pinch's scale a
    /// second, above 0 closer) around (`x`, `y`), slowing to a stop as on a map app.
    pub fn fling(&mut self, pan: (f32, f32), zoom: f32, x: f32, y: f32) {
        let clamp = |v: f32, most: f32| {
            if v.is_finite() {
                v.clamp(-most, most)
            } else {
                0.0
            }
        };
        let momentum = Momentum {
            pan: (
                clamp(pan.0, MAX_FLING_POINTS_S),
                clamp(pan.1, MAX_FLING_POINTS_S),
            ),
            zoom: clamp(zoom, MAX_FLING_ZOOM_S),
            at: (x, y),
            ..Momentum::default()
        };
        self.momentum = (!momentum.stopped() && !self.jumps).then_some(momentum);
        // How each let-go went, for the phone's log (a pinch's glide did not show on
        // Julien's phone and nothing said why: 11 Dec).
        globecraft_data::log_line!(
            "FLING {:.0} {:.0} points a second, zoom {:.2} a second (ln){}",
            momentum.pan.0,
            momentum.pan.1,
            momentum.zoom,
            if self.momentum.is_some() {
                ""
            } else {
                ": too slow, stopped"
            }
        );
        self.changed = true;
    }

    /// Two fingers let go while turning or tilting: the globe turns on at `turn` and
    /// leans on at `tilt` degrees a second, besides any zoom it glides with.
    pub fn fling_turn(&mut self, turn: f32, tilt: f32) {
        let clamp = |v: f32| {
            if v.is_finite() {
                v.clamp(-MAX_FLING_DEG_S, MAX_FLING_DEG_S)
            } else {
                0.0
            }
        };
        let momentum = Momentum {
            turn: clamp(turn),
            tilt: clamp(tilt),
            ..self.momentum.unwrap_or_default()
        };
        self.momentum = (!momentum.stopped() && !self.jumps).then_some(momentum);
        self.changed = true;
    }

    /// A finger touched the globe: any momentum stops.
    pub fn stop_fling(&mut self) {
        self.momentum = None;
    }

    /// Moves the globe on by its momentum over `dt` seconds, slowing it.
    fn coast(&mut self, dt: f64) {
        let Some(mut momentum) = self.momentum else {
            return;
        };
        let dt = dt.min(MAX_COAST_STEP_S) as f32;
        let (dx, dy) = (momentum.pan.0 * dt, momentum.pan.1 * dt);
        if dx != 0.0 || dy != 0.0 {
            self.pan(dx, dy);
        }
        if momentum.zoom != 0.0 {
            self.pinch((momentum.zoom * dt).exp(), momentum.at.0, momentum.at.1);
        }
        if momentum.turn != 0.0 {
            self.rotate(momentum.turn * dt);
        }
        if momentum.tilt != 0.0 {
            self.tilt(momentum.tilt * dt);
        }
        let slow = (-dt / MOMENTUM_TIME_S).exp();
        momentum.pan = (momentum.pan.0 * slow, momentum.pan.1 * slow);
        momentum.zoom *= slow;
        momentum.turn *= slow;
        momentum.tilt *= slow;
        self.momentum = (!momentum.stopped()).then_some(momentum);
    }

    /// A two-finger turn by `degrees`, clockwise on screen: the map turns with it.
    pub fn rotate(&mut self, degrees: f32) {
        self.cam.heading = wrap_lon(self.cam.heading - degrees as f64);
        self.moved();
    }

    /// A two-finger vertical drag: positive `degrees` lean the view toward the horizon.
    pub fn tilt(&mut self, degrees: f32) {
        let tilt = self.cam.view_tilt() + degrees as f64;
        self.cam.tilt_view(tilt);
        self.moved();
    }

    /// Looks the way the phone is held (look-around with the motion sensors): compass
    /// `heading_deg`, and `pitch_deg` above looking straight down.
    pub fn look(&mut self, heading_deg: f32, pitch_deg: f32) {
        if !(heading_deg.is_finite() && pitch_deg.is_finite()) {
            return;
        }
        self.cam.heading = wrap_lon(heading_deg as f64);
        self.cam
            .tilt_view((pitch_deg as f64).clamp(0.0, LOOK_MAX_TILT_DEG));
        self.moved();
    }

    /// The camera's compass heading, degrees (for the compass button).
    pub fn heading(&self) -> f64 {
        self.cam.heading
    }

    /// Turns north up and the view straight down again.
    pub fn north_up(&mut self) {
        if self.in_space() {
            return self.level_space();
        }
        // Looking around: down onto the spot stood over.
        let (lat, lon, alt) =
            self.take_stand()
                .unwrap_or((self.cam.lat, self.cam.lon, self.cam.alt));
        let flight = Flight::new_for_model(self.cam, lat, lon, alt, EarthModel::default())
            .with_orientation(Some(0.0), Some(0.0))
            .with_duration(NORTH_UP_SECS);
        self.set_out(flight);
    }

    /// Flies to (`lat`, `lon`) at `alt_km` and drops a pin there.
    pub fn fly_to(&mut self, lat: f64, lon: f64, alt_km: f64) {
        if !(lat.is_finite() && lon.is_finite() && alt_km.is_finite()) {
            return;
        }
        let flight = Flight::new_for_model(
            self.cam,
            lat.clamp(-90.0, 90.0),
            wrap_lon(lon),
            alt_km.max(0.2),
            EarthModel::default(),
        )
        .with_duration(FLIGHT_SECS);
        self.set_out(flight);
        self.pin = Some((lat, lon));
    }

    /// Flies, or with less motion is there at once.
    fn set_out(&mut self, flight: Flight) {
        if self.jumps {
            self.cam = flight.destination();
            self.flight = None;
            self.last_gesture = Some(Instant::now());
        } else {
            self.flight = Some(flight);
        }
        self.changed = true;
    }

    pub fn clear_pin(&mut self) {
        self.pin = None;
    }

    // --- Settings ---------------------------------------------------------------------

    pub fn layers(&self) -> Layers {
        self.layers
    }

    pub fn set_layers(&mut self, layers: Layers) {
        if layers != self.layers {
            self.station.show(layers.station);
            self.layers = layers;
            self.presentation += 1;
            self.changed = true;
        }
    }

    pub fn set_relief(&mut self, on: bool) {
        self.set_earth_layers(Layers {
            relief: on,
            ..self.earth_layers()
        });
    }

    /// The basemap by its code (`satellite`, `streets`, `topo`…); false if unknown.
    pub fn set_basemap(&mut self, code: &str) -> bool {
        let Some(basemap) = Provider::from_code(code).filter(|p| !NOT_ON_PHONE.contains(&p.code()))
        else {
            return false;
        };
        self.set_earth_layers(Layers {
            basemap,
            ..self.earth_layers()
        });
        true
    }

    /// The basemaps offered, as JSON `[{"code","name"}]`: the desktop's, but OSM's
    /// own tile server (its policy rules out apps like this one).
    pub fn basemaps_json(&self) -> String {
        let list: Vec<_> = Provider::basemaps()
            .filter(|p| !NOT_ON_PHONE.contains(&p.code()))
            .map(|p| serde_json::json!({ "code": p.code(), "name": p.name(self.lang) }))
            .collect();
        serde_json::Value::Array(list).to_string()
    }

    /// The credits of what the globe shows, one source per line.
    pub fn credits(&self) -> String {
        if let Some(credits) = self.world_credits() {
            return credits;
        }
        let mut lines = vec![self.layers.basemap.source().attribution.clone()];
        if self.layers.relief {
            lines.push(Provider::TerrainDem.source().attribution.clone());
        }
        if self.layers.night_lights {
            lines.push(Provider::NightLights.source().attribution.clone());
        }
        if self.layers.borders || self.layers.labels {
            lines.push(BORDER_CREDIT.to_owned());
        }
        if self.layers.station {
            lines.push(STATION_CREDIT.to_owned());
        }
        if self.layers.aircraft {
            lines.push(AIRCRAFT_CREDIT.to_owned());
        }
        if self.layers.clouds {
            lines.push(self.lang.text("live-cloud-credit").to_owned());
        }
        if self.layers.radar {
            lines.push(self.lang.text("sidebar-radar-source").to_owned());
        }
        lines.extend(self.extras.credits(self.lang));
        lines.retain(|line| !line.is_empty());
        lines.join("\n")
    }

    /// Moving frames' sides as a share of a still frame's (0.25–1).
    pub fn set_motion_quality(&mut self, share: f32) {
        if share.is_finite() {
            self.motion_scale = share.clamp(MOTION_SCALE_RANGE.0, MOTION_SCALE_RANGE.1);
        }
    }

    /// Sets how much the view takes in from top to bottom, degrees; tells what it is now.
    pub fn set_field_of_view(&mut self, degrees: Option<f64>) -> f64 {
        use globecraft_core::fov;
        if let Some(degrees) = degrees.filter(|degrees| degrees.is_finite()) {
            fov::set(degrees);
            self.changed = true;
        }
        2.0 * fov::half_tan().atan().to_degrees()
    }

    /// Moves the sun `secs` from now (the timeline); 0 is now.
    pub fn set_time_offset(&mut self, secs: f64) {
        if secs.is_finite() {
            self.time_offset_secs = secs.clamp(-MAX_TIME_OFFSET_SECS, MAX_TIME_OFFSET_SECS);
            self.changed = true;
        }
    }

    fn scene_unix(&self) -> f64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |since| since.as_secs_f64())
            + self.time_offset_secs
    }

    fn now_unix() -> f64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |since| since.as_secs_f64())
    }

    // --- Lifecycle --------------------------------------------------------------------

    /// The network is metered (mobile data): overview prefetching and offline regions
    /// wait for Wi-Fi.
    pub fn set_metered(&mut self, metered: bool) {
        self.metered = metered;
    }

    /// The app went to the background or the system is short of memory: decoded tiles
    /// go (they come back from disk). The host stops ticking meanwhile.
    pub fn trim_memory(&mut self) {
        self.cache.drop_decoded();
        self.worker.recycle(std::mem::take(&mut self.frame.pixels));
        self.frame = Frame::default();
        self.presentation += 1;
        self.changed = true;
        globecraft_data::log_line!("Mobile: decoded tiles dropped (memory trim)");
    }

    // --- Frames -----------------------------------------------------------------------

    fn moving(&self, now: Instant) -> bool {
        self.flight.is_some()
            || self
                .last_gesture
                .is_some_and(|at| now.duration_since(at) < SETTLE)
    }

    fn config(&self, width: usize, height: usize, lod_scale: f32, unix: f64) -> RenderCfg {
        let (lat, lon) = self.subsolar(unix);
        let date = globecraft_core::time::date_utc(unix);
        let on_earth = self.away().is_none();
        RenderCfg {
            sky: None,
            provider: self.layers.basemap,
            terrain: self.layers.relief.then(|| {
                TerrainCfg::new(
                    self.exaggeration,
                    globecraft_render::relief_fade(self.relief_altitude_km(), true),
                )
            }),
            rel: self.release(),
            grid: self.grid,
            grid_step: globecraft_render::grid_step(self.cam.alt, width, height),
            atmo: match self.away() {
                None => self.atmosphere,
                Some(_) => self.air_there(),
            },
            sun: self.layers.sunlight.then(|| ll_to_v3(lat, lon)),
            lod_scale,
            level_blend: true,
            fixed_level: None,
            night_lights: self
                .layers
                .night_lights
                .then(|| Provider::NightLights.source().edition_for(&date)),
            stars: self.layers.stars.then(|| self.stars_over(unix)).flatten(),
            // Sky pixels carry the air's glow over transparency, drawn over the hosts'
            // black (Android's surface, iOS's `backgroundColor`): the same picture,
            // but the GPU draws it. Without, the CPU drew every sky pixel after the
            // GPU's frame, 17–48 % of a tilted phone frame, 15–60 ms of a 135×301
            // one on a PowerVR phone (2026-11-26).
            sky_behind: true,
            clouds: self.cloud_cfg(unix),
            glint: self
                .layers
                .sunlight
                .then(|| {
                    (on_earth && self.extras.is_on("glint")).then(|| self.maps.water().cloned())
                })
                .flatten()
                .flatten(),
            aurora: self
                .extras
                .aurora()
                .filter(|_| on_earth)
                .map(|grid| globecraft_render::aurora::AuroraCfg { grid, opacity: 1.0 }),
            // Earth Yesterday's caps: the same day's MODIS past the Mercator limit.
            polar_day: (on_earth && self.extras.is_on(&format!("lib:{YESTERDAY_PRESET}"))).then(
                || {
                    globecraft_data::tiles::source::daily_edition(
                        unix - globecraft_core::time::DAY_SECS,
                    )
                },
            ),
            map_texel_px: self.scale,
            ..RenderCfg::plain(self.layers.basemap)
        }
    }

    /// The rain radar laid on the ground of a `width` × `height` frame, at half its
    /// size (the radar's own pixels are kilometres wide).
    fn radar_job(
        &self,
        width: usize,
        height: usize,
    ) -> Vec<globecraft_render::screen_raster::RasterJob> {
        use globecraft_render::screen_raster::{RasterData, RasterJob};
        let mut jobs = Vec::new();
        if self.away().is_some() {
            return jobs;
        }
        // The weather's colours, the library's web maps, then the radar.
        for (data, sample) in self.extras.weather() {
            jobs.push(RasterJob {
                name: "weather",
                rect: self.rect(),
                width: width.div_ceil(4),
                height: height.div_ceil(4),
                data,
                sample,
            });
        }
        let library = self.extras.rasters();
        if !library.is_empty() {
            let data = library
                .iter()
                .fold(RasterData::default(), |data, (snapshot, _)| {
                    data.hold(snapshot.clone())
                });
            jobs.push(RasterJob {
                name: "library",
                rect: self.rect(),
                width: width.div_ceil(2),
                height: height.div_ceil(2),
                data,
                sample: globecraft_render::weather::user_raster_sample(library),
            });
        }
        if let Some((_, sample)) = &self.ground_overlays {
            jobs.push(RasterJob {
                name: "ground_overlays",
                rect: self.rect(),
                width: width.div_ceil(2),
                height: height.div_ceil(2),
                data: RasterData::default(),
                sample: sample.clone(),
            });
        }
        if let Some(viewshed) = &self.viewshed_shown {
            jobs.push(RasterJob {
                name: "viewshed",
                rect: self.rect(),
                width: width.div_ceil(2),
                height: height.div_ceil(2),
                data: RasterData::default().hold(viewshed.clone()),
                sample: globecraft_render::sight::viewshed_sample(viewshed.clone()),
            });
        }
        if let Some(radar) = self.maps.radar().filter(|_| self.layers.radar) {
            jobs.push(RasterJob {
                name: "radar",
                rect: self.rect(),
                width: width.div_ceil(2),
                height: height.div_ceil(2),
                data: RasterData::default().hold(radar.clone()),
                sample: globecraft_render::weather::radar_sample(radar.clone(), RADAR_OPACITY),
            });
        }
        jobs
    }

    /// The imagery release drawn: Wayback's chosen one (by its index), else the
    /// newest.
    fn release(&self) -> u16 {
        if let Some(world) = self.world() {
            world.index()
        } else if self.layers.basemap == Provider::Wayback {
            self.wayback_index.min(u16::MAX as usize) as u16
        } else {
            0
        }
    }

    /// Today's clouds for the frame, lit as the globe is, once their map has loaded.
    fn cloud_cfg(&self, unix: f64) -> Option<globecraft_render::clouds::CloudsCfg> {
        use globecraft_render::clouds::{CloudLight, CloudsCfg};
        if !self.layers.clouds {
            return None;
        }
        let light = if self.layers.sunlight {
            let (lat, lon) = self.subsolar(unix);
            CloudLight::Sun(ll_to_v3(lat, lon))
        } else {
            CloudLight::Even
        };
        Some(CloudsCfg {
            map: self.maps.cloud()?.clone(),
            opacity: 1.0,
            light,
        })
    }

    /// A still frame's size relative to the screen's pixels: all of them when the GPU
    /// draws without relief; with relief as many as keep a still frame under half a
    /// second; at most `MAX_CPU_FRAME_PIXELS` when the CPU draws.
    fn still_scale(&self) -> f32 {
        let pixels = (self.width * self.height) as f32;
        let cpu_cap = (MAX_CPU_FRAME_PIXELS / pixels).sqrt().min(1.0);
        if globecraft_render::backend::status().adapter.is_none() {
            return cpu_cap;
        }
        if self.layers.relief {
            self.still_gpu_scale.max(cpu_cap)
        } else {
            1.0
        }
    }

    fn overlay_input(&self, basis: Basis, unix: f64) -> Option<OverlayInput> {
        let layers = self.layers;
        if !(layers.borders || layers.labels) {
            return None;
        }
        let sun = self.subsolar(unix);
        Some(OverlayInput {
            view: OverlayView {
                basis,
                rect: self.rect(),
                altitude_km: self.cam.alt,
                state_visible_max_km: globecraft_data::settings::STATE_MAX_ALTITUDE_DEFAULT_KM,
                grid_step_deg: None,
                layers: OverlayLayers {
                    countries: layers.borders,
                    states: layers.borders,
                    cities: self.municipal,
                    labels: layers.labels,
                    // To the minute, as the desktop: the sea outlines move with the sun.
                    sun: layers
                        .sunlight
                        .then(|| ((sun.0 * 60.0).round() / 60.0, (sun.1 * 60.0).round() / 60.0)),
                    coastlines: self.coastlines,
                },
                dashes: BorderDashes::of(&globecraft_data::settings::map_style::MapStyle::default()),
                ground: layers.relief.then(|| OverlayGround {
                    exaggeration: 1.0,
                    generation: self.cache.elevation_generation(),
                }),
            },
            data: self.boundaries.data.clone(),
            fading_out: None,
            depth: None,
        })
    }

    fn request(&mut self, now: Instant) {
        let moving = self.moving(now);
        let motion = self.motion_scale
            * if self.layers.relief {
                MOTION_STEPS[self.motion_step]
            } else {
                1.0
            };
        let lod_scale = self.still_scale() * if moving { motion } else { 1.0 };
        let size = |n: usize| ((n as f32 * lod_scale).round() as usize).max(1);
        let (width, height) = (size(self.width), size(self.height));
        let unix = self.scene_unix();
        let basis = self
            .ground
            .basis(&self.cam, self.aspect())
            .rolled(self.roll_deg);
        let request = RenderRequest {
            width,
            height,
            cam: self.cam,
            basis,
            cfg: self.config(width, height, lod_scale, unix),
            overlays: self.overlay_input(basis, unix),
            aircraft: None,
            // Buildings made in still frames only: projecting a city takes longer
            // than a moving frame may (Delft: a third of a second on the phone).
            // Moving frames show the last still frame's again (`moving_buildings`).
            live_layers: (self.layers.three_d() && !moving)
                .then(|| {
                    self.buildings.input(buildings::FrameLook {
                        basis,
                        width,
                        height,
                        cam: self.cam,
                        sunlight: self.layers.sunlight,
                        imagery: buildings::imagery(
                            self.layers.basemap,
                            self.release(),
                            &self.cache,
                        ),
                        ground: self.layers.relief.then(|| OverlayGround {
                            exaggeration: self.exaggeration,
                            generation: self.cache.elevation_generation(),
                        }),
                        unix_secs: unix,
                    })
                })
                .flatten(),
            compare: None,
            presentation: self.presentation,
            rasters: self.radar_job(width, height),
        };
        // The first moving frame after a still one does not wait for it: a still
        // relief frame took the phone 250–450 ms, and a gesture begun meanwhile caught
        // up only after it (Julien, 2026-11-26).
        self.moving_buildings
            .store(self.layers.three_d() && moving, Ordering::Relaxed);
        if moving && !self.motion_frame {
            self.worker.submit_preempting(request);
        } else {
            self.worker.submit(request);
        }
        self.motion_frame = moving;
        self.changed = false;
    }

    /// Loads the cloud map while the clouds show (on Wi-Fi: it is a large download);
    /// a new map draws a new frame. The hosts tick every few seconds while the clouds
    /// show, so a map that arrives is seen.
    fn update_clouds(&mut self) {
        let shown = self.layers.clouds && !self.metered;
        // The radar's tiles are small: on any network.
        let offset = self.time_offset_secs != 0.0;
        self.maps.update(
            &self.runtime,
            globecraft_data::live_maps::CloudWish {
                shown,
                time: offset.then(|| self.scene_unix()),
                playing: 0.0,
                max_px: CLOUD_MAP_PX,
                loop_range: None,
            },
            globecraft_data::live_maps::RadarWish {
                shown: self.layers.radar,
                time: offset.then(|| self.scene_unix()),
            },
            self.away().is_none() && self.extras.is_on("glint") && self.layers.sunlight,
            || {},
        );
        let generation = self.maps.generation();
        if generation != self.maps_generation {
            self.maps_generation = generation;
            self.changed = true;
        }
    }

    /// Loads Wayback's releases once its basemap is chosen; a new list draws again.
    fn update_wayback(&mut self) {
        if self.layers.basemap == Provider::Wayback && !self.wayback_asked {
            self.wayback_asked = true;
            let out = self.wayback_out.clone();
            self.runtime.spawn(async move {
                let list = globecraft_data::wayback::load_wayback_releases().await;
                out.put(list.map_err(|error| error.to_string()));
            });
        }
        match self.wayback_out.take() {
            Some(Ok(list)) => {
                self.wayback = list.iter().map(|release| release.date.clone()).collect();
                globecraft_data::wayback::set_wayback_releases(list);
                self.presentation += 1;
                self.changed = true;
            }
            Some(Err(error)) => {
                globecraft_data::log_line!("Mobile: Wayback releases: {error}");
                self.wayback_asked = false;
            }
            None => {}
        }
    }

    /// Wayback's releases (dates, newest first) and the one shown.
    pub fn wayback_json(&self) -> String {
        serde_json::json!({ "dates": self.wayback, "index": self.wayback_index }).to_string()
    }

    pub fn set_wayback(&mut self, index: usize) {
        if index < self.wayback.len().max(1) && index != self.wayback_index {
            self.wayback_index = index;
            self.presentation += 1;
            self.changed = true;
        }
    }

    /// The relief's exaggeration, the grid and the air (Settings › Globe).
    pub fn set_globe_options(
        &mut self,
        exaggeration: Option<f32>,
        grid: Option<bool>,
        atmosphere: Option<bool>,
    ) {
        if let Some(e) = exaggeration.filter(|e| e.is_finite()) {
            self.exaggeration = e.clamp(EXAGGERATION_RANGE.0, EXAGGERATION_RANGE.1);
        }
        self.grid = grid.unwrap_or(self.grid);
        self.atmosphere = atmosphere.unwrap_or(self.atmosphere);
        self.presentation += 1;
        self.changed = true;
    }

    /// Municipal lines and the land-sea border by day.
    pub fn set_lines(&mut self, municipal: Option<bool>, coastlines: Option<bool>) {
        self.municipal = municipal.unwrap_or(self.municipal);
        self.coastlines = coastlines.unwrap_or(self.coastlines);
        self.changed = true;
    }

    /// Aircraft and satellites at their real height, or on the ground below them.
    pub fn set_heights(&mut self, on: bool) {
        self.flat = !on;
        self.changed = true;
    }

    pub fn globe_options_json(&self) -> String {
        serde_json::json!({
            "exaggeration": self.exaggeration, "grid": self.grid, "atmosphere": self.atmosphere,
            "municipal": self.municipal, "coastlines": self.coastlines, "heights": !self.flat,
            "seafloor": globecraft_data::tiles::regional::seafloor(),
            "surface": globecraft_data::tiles::regional::surface(),
        })
        .to_string()
    }

    /// The regional terrain models: `[{"code","name","on"}]`.
    pub fn terrain_sources_json(&self) -> String {
        let list: Vec<_> = globecraft_data::tiles::regional::sources()
            .map(|p| {
                serde_json::json!({
                    "code": p.code(), "name": p.name(self.lang),
                    "on": globecraft_data::tiles::regional::is_on(p),
                })
            })
            .collect();
        serde_json::Value::Array(list).to_string()
    }

    /// Switches a regional terrain model, the seafloor or the surface models; the
    /// elevation made so far is made again.
    pub fn set_terrain(&mut self, code: &str, on: bool) -> bool {
        use globecraft_data::tiles::regional;
        let changed = match code {
            "seafloor" => regional::set_seafloor(on),
            "surface" => regional::set_surface(on),
            _ => match regional::sources().find(|p| p.code() == code) {
                Some(provider) => regional::set_on(provider, on),
                None => return false,
            },
        };
        if changed {
            self.cache.forget_elevation();
            self.changed = true;
        }
        true
    }

    /// The tours from KML files, by name.
    pub fn tours_json(&self) -> String {
        let list: Vec<_> = self
            .tours
            .iter()
            .map(|t| serde_json::json!({ "name": t.name, "secs": t.duration_secs() }))
            .collect();
        serde_json::Value::Array(list).to_string()
    }

    /// Plays the tour at `index` (a finger on the globe stops it); false if none.
    pub fn play_tour(&mut self, index: usize) -> bool {
        let Some(tour) = self.tours.get(index) else {
            return false;
        };
        self.tour = Some(globecraft_core::tour::TourPlayer::new(
            tour,
            EarthModel::default(),
        ));
        self.flight = None;
        self.following = None;
        self.changed = true;
        true
    }

    pub fn stop_tour(&mut self) {
        self.tour = None;
    }

    /// The tour played goes on by `dt` seconds, to another world or into the solar system
    /// if it leads there.
    fn play_on(&mut self, now: Instant, dt: f64) {
        let Some(mut player) = self.tour.take() else {
            return;
        };
        let now_unix = Self::now_unix();
        let scene = match self.in_space() {
            true => Scene::Space(self.space.cam()),
            false => Scene::World(self.world_shown()),
        };
        let view = (self.cam, scene);
        let Some(shown) = player.advance(dt, view, now_unix + self.time_offset_secs) else {
            return;
        };
        match shown.scene {
            Scene::World(world) => {
                if world != self.world_shown() || self.in_space() {
                    self.go_to_world(world.code());
                }
                self.cam = shown.cam;
            }
            Scene::Space(cam) => {
                self.go_to_world(space::SPACE);
                self.space.show_view(&cam, shown.leaving);
            }
        }
        self.time_offset_secs = shown.time - now_unix;
        self.last_gesture = Some(now);
        self.changed = true;
        self.tour = Some(player);
    }

    /// Rides with `id` (`plane:<hex>`, `sat:<norad>` or `ship:<mmsi>`) until a finger moves the
    /// globe; false if it is not known.
    pub fn follow(&mut self, id: &str) -> bool {
        let follow = if let Some(hex) = id.strip_prefix("plane:") {
            Follow::Plane(hex.to_owned())
        } else if let Some(norad) = id.strip_prefix("sat:") {
            Follow::Satellite(norad.to_owned())
        } else if let Some(mmsi) = id.strip_prefix("ship:") {
            Follow::Ship(mmsi.to_owned())
        } else {
            return false;
        };
        if self.follow_position(&follow).is_none() {
            return false;
        }
        self.following = Some(follow);
        self.flight = None;
        self.tour = None;
        self.changed = true;
        true
    }

    /// Where the followed craft is now (over the ground).
    fn follow_position(&self, follow: &Follow) -> Option<(f64, f64)> {
        match follow {
            Follow::Plane(hex) => self.plane_position(hex),
            Follow::Satellite(norad) => self.extras.satellite_position(norad, self.scene_unix()),
            Follow::Ship(mmsi) => {
                self.extras
                    .ship_position(mmsi, self.scene_unix(), Self::now_unix())
            }
        }
    }

    /// The next passes of the satellite `norad` over the user (or the view's centre),
    /// as the station's passes are given.
    pub fn satellite_passes(&self, norad: &str) -> Option<String> {
        let (lat, lon) = self
            .location
            .map_or((self.cam.lat, self.cam.lon), |(lat, lon, _)| (lat, lon));
        self.extras.passes(norad, lat, lon, Self::now_unix())
    }

    /// Selects the ship with this MMSI (its voyage shows until another or none, an empty
    /// one, is), and its card.
    pub fn select_ship(&mut self, mmsi: &str) -> Option<String> {
        if !self.extras.select_ship(mmsi) {
            return None;
        }
        self.extras.update_ship(&self.runtime);
        self.ship_card()
    }

    /// The selected ship's card as it stands, for the hosts to ask again.
    pub fn ship_card(&self) -> Option<String> {
        let card = self.extras.ship_card(Self::now_unix(), self.lang)?;
        Some(card.to_string())
    }

    /// The live feeds and the library: what the Layers sheet lists.
    pub fn catalogue_json(&self) -> String {
        self.extras.catalogue(self.lang).to_string()
    }

    pub fn set_extra(&mut self, id: &str, on: bool) -> bool {
        let known = self.extras.set(id, on);
        if known {
            self.changed = true;
        }
        known
    }

    /// Whether anything shown moves or loads by itself: the hosts look again on a timer.
    pub fn live(&self) -> bool {
        self.away().is_none() && self.extras.live()
    }

    /// Moves the wind's particles on (the host asks some thirty times a second while
    /// the wind shows) and gives their strokes, `wind::STROKE_FLOATS` floats each.
    pub fn wind_strokes(&mut self) -> &[f32] {
        let unix = self.scene_unix();
        let field = self.extras.wind(unix);
        match &self.shown {
            Some(shown) => self.wind.step(field.as_deref(), &shown.basis, shown.rect),
            None => self.wind.strokes.clear(),
        }
        &self.wind.strokes
    }

    /// Asks for the board of the airport `code` (desktop's airport board): the
    /// planes near it with a callsign, arriving or leaving, and where from or to.
    /// Answers `{"board":{"code","flights":[{"hex","callsign","arriving","other",
    /// "alt_ft","km"}]}}` as a message; false for an unknown airport.
    pub fn airport_board(&mut self, code: &str) -> bool {
        let airports = self.extras.airports();
        let Some(airport) = airports.as_ref().and_then(|a| a.by_code(code)) else {
            return false;
        };
        let asked = globecraft_data::aircraft::board::BoardAirport {
            codes: [&airport.iata, &airport.icao]
                .into_iter()
                .flatten()
                .map(|code| code.to_string())
                .collect(),
            lat: airport.lat,
            lon: airport.lon,
        };
        let listed = self.layers.aircraft.then(|| self.planes.aircraft());
        let (out, code) = (self.board_out.clone(), code.to_owned());
        self.runtime.handle().spawn(async move {
            use globecraft_data::aircraft::board;
            // Without the aircraft layer nothing is listed yet.
            let planes = match listed {
                Some(planes) => Ok(planes),
                None => board::around(&asked).await,
            };
            let flights = match planes {
                Ok(planes) => {
                    let near = board::near(&asked, &planes);
                    board::board(asked, near, airports).await
                }
                Err(error) => Err(error),
            };
            let answer = match flights {
                Ok(flights) => {
                    let flights: Vec<_> = flights
                        .iter()
                        .map(|f| {
                            serde_json::json!({
                                "hex": f.hex, "callsign": f.callsign.trim(), "arriving": f.arriving,
                                "other": format!("{} {}", f.other.code, f.other.name).trim().to_owned(),
                                "alt_ft": f.altitude_feet.map(f64::round),
                                "km": (f.distance_km * 10.0).round() / 10.0,
                            })
                        })
                        .collect();
                    serde_json::json!({ "board": { "code": code, "flights": flights } })
                }
                Err(error) => {
                    serde_json::json!({ "board": { "code": code, "error": error.to_string() } })
                }
            };
            out.put(answer.to_string());
        });
        true
    }

    /// Whether the wind's layer is on (the host then asks for strokes on a timer).
    pub fn wind_on(&self) -> bool {
        self.away().is_none() && self.extras.is_on("wind")
    }

    /// Collects background answers into `messages`.
    fn collect_messages(&mut self) {
        if let Some(answer) = self.board_out.take() {
            self.messages.push(answer);
        }
        if let Some(answer) = self.search_out.take() {
            self.messages.push(answer);
            // Searches share one slot: a later answer replaces an earlier one.
            self.search_pending = false;
        }
        let kml = self.kml_out.take();
        if kml.is_some() {
            // Files share one slot too: one answer stands for all opened so far.
            self.kml_pending = false;
            self.gathered = None;
            self.changed = true;
        }
        match kml {
            Some(Ok(content)) => {
                let list = self.placed_json(&content.markers);
                self.places.extend(content.markers);
                self.kml_paths.extend(content.paths);
                self.tours.extend(content.tours);
                if !content.overlays.is_empty() {
                    let mut overlays = self
                        .ground_overlays
                        .as_ref()
                        .map(|o| o.0.clone())
                        .unwrap_or_default();
                    overlays.extend(content.overlays);
                    let sample =
                        globecraft_render::ground_overlays::ground_overlay_sample(overlays.clone());
                    self.ground_overlays = Some((overlays, sample));
                }
                let tours: Vec<_> = self.tours.iter().map(|tour| tour.name.clone()).collect();
                self.messages
                    .push(serde_json::json!({ "places": list, "tours": tours }).to_string());
                self.changed = true;
            }
            Some(Err(error)) => self
                .messages
                .push(serde_json::json!({ "kml_error": error }).to_string()),
            None => {}
        }
        if let Some(passes) = self.station.poll(&self.runtime, Self::now_unix()) {
            self.messages.push(passes);
        }
    }

    /// Asks for a frame if anything changed and collects a finished one. Returns true
    /// when [`Globe::frame`] holds a new frame to show.
    pub fn tick(&mut self) -> bool {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64();
        self.last_tick = now;
        self.play_on(now, dt);
        if let Some(follow) = &self.following {
            match self.follow_position(follow) {
                Some((lat, lon)) => {
                    if (lat - self.cam.lat).abs() > 1e-7 || (lon - self.cam.lon).abs() > 1e-7 {
                        self.cam.lat = lat;
                        self.cam.lon = lon;
                        self.changed = true;
                    }
                }
                None => self.following = None,
            }
        }
        if self.flight.is_some() {
            self.momentum = None;
        }
        self.coast(dt);
        self.level_out(dt);
        if let Some(flight) = &mut self.flight {
            self.cam = flight.advance(dt);
            if flight.is_finished() {
                self.flight = None;
                self.last_gesture = Some(now);
            }
            self.changed = true;
        }
        // The camera over the relief, unless a flight or tour is moving it, or it stands
        // still to look around.
        if self.flight.is_none()
            && self.tour.is_none()
            && self.looking.is_none()
            && self.ground.follow(
                &mut self.cam,
                &self.cache,
                self.layers.relief,
                f64::from(self.exaggeration),
            )
        {
            self.changed = true;
        }
        self.collect_messages();
        if self
            .boundaries
            .update(&self.cam, self.layers.borders || self.layers.labels)
        {
            self.changed = true;
        }
        self.planes.update(&self.cam, self.layers.aircraft);
        if self.buildings.update(
            &self.runtime,
            self.layers.buildings,
            self.layers.trees,
            &self.cam,
        ) {
            self.changed = true;
        }
        self.update_clouds();
        if self.away().is_none() {
            let unix = self.scene_unix();
            let date = globecraft_data::user_data::day_before(unix);
            self.extras
                .update(&self.runtime, &self.cam, unix, &date, self.metered);
            self.extras.update_ship(&self.runtime);
        }
        self.update_picked_flight();
        let revision = self.extras.frame_revision();
        if revision != self.extras_revision {
            self.extras_revision = revision;
            self.changed = true;
        }
        self.update_wayback();
        self.update_viewshed();
        if self.station.take_arrival() {
            self.changed = true;
        }
        if self.away().is_none() {
            self.overview.pump(&self.cache, self.metered);
            self.tend_areas();
        }
        if self.shape().is_some() {
            return self.tick_shape();
        }
        if self.in_space() {
            return self.tick_space(dt);
        }
        let settled = self.motion_frame && !self.moving(now);
        if self.changed || settled || self.tiles_arrived.swap(false, Ordering::AcqRel) {
            if self.scene_is_old() {
                self.gather();
            }
            self.request(now);
        }
        let Some(done) = self.worker.take_completed(self.presentation) else {
            return false;
        };
        let took = Duration::from_micros(self.render_us.load(Ordering::Relaxed));
        let lod = done.request.cfg.lod_scale;
        let was_motion = lod < self.still_scale() * 0.99;
        let relief_frame = self.layers.relief && done.request.cfg.terrain.is_some();
        if relief_frame && was_motion {
            self.motion_step = next_motion_step(self.motion_step, took);
        } else if relief_frame && globecraft_render::backend::status().adapter.is_some() {
            // A still relief frame: as sharp as the phone draws it in under half a second.
            if took > STILL_SHRINK_ABOVE {
                self.still_gpu_scale = (self.still_gpu_scale * STILL_STEP).max(0.3);
            } else if took < STILL_GROW_BELOW && self.still_gpu_scale < 1.0 {
                self.still_gpu_scale = (self.still_gpu_scale / STILL_STEP).min(1.0);
                self.changed = true;
            }
        }
        self.overlay_frame = done.prepared.overlays;
        self.drawn = done.prepared.drawn;
        self.geometry = done.prepared.geometry;
        self.shown = Some(Shown {
            basis: done.request.basis,
            rect: self.rect(),
            alt_km: done.request.cam.alt,
        });
        let previous = std::mem::replace(
            &mut self.frame,
            Frame {
                width: done.request.width,
                height: done.request.height,
                pixels: done.pixels,
            },
        );
        self.worker.recycle(previous.pixels);
        true
    }

    /// Whether the host should keep calling [`Globe::tick`]: a frame is being drawn or
    /// wanted, tiles or data are still downloading, or a flight is under way.
    pub fn busy(&self) -> bool {
        self.changed
            || (!self.metered && self.away().is_none() && self.extras.ships_loading())
            || self.motion_frame
            || self.flight.is_some()
            || self.levelling()
            || self.space_reads()
            || self.momentum.is_some()
            || self.tour.is_some()
            || self.following.is_some()
            || !self.worker.is_idle()
            || self.tiles_arrived.load(Ordering::Acquire)
            || self.cache.inflight() > 0
            || self.boundaries.is_loading()
            || !self.messages.is_empty()
            || self.search_pending
            || self.kml_pending
            || self.station.waiting()
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// The borders and names of the frame shown, in points.
    pub fn overlays(&self) -> &OverlayFrame {
        &self.overlay_frame
    }

    /// The run log's last part (`globecraft.log`), for the host to share.
    pub fn log_tail() -> String {
        use std::io::{Read, Seek, SeekFrom};
        let Ok(mut file) = std::fs::File::open(globecraft_data::run_log::path()) else {
            return "No run log yet.".to_owned();
        };
        let length = file.metadata().map_or(0, |meta| meta.len());
        let _ = file.seek(SeekFrom::Start(length.saturating_sub(LOG_TAIL_BYTES)));
        let mut bytes = Vec::new();
        let _ = file.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// One line for the debug overlay: renderer, frame size and time, downloads.
    pub fn stats(&self) -> String {
        let status = globecraft_render::backend::status();
        // On the CPU, say why the GPU renderer is not drawing (if it was refused).
        let renderer = match (status.adapter, status.note) {
            (Some(adapter), _) => adapter,
            (None, Some(note)) => format!("CPU ({note})"),
            (None, None) => "CPU".to_owned(),
        };
        format!(
            "{renderer} · {}×{} in {:.1} ms · GPU {} / CPU {} frames · {} downloads · {:.0} km",
            self.frame.width,
            self.frame.height,
            self.render_us.load(Ordering::Relaxed) as f64 / 1000.0,
            status.gpu_frames,
            status.cpu_frames,
            self.cache.inflight(),
            self.cam.alt,
        )
    }
}

/// Lays a straight-alpha picture `picture_width` × `picture_height` over a
/// premultiplied frame `width` × `height`, stretched to it (nearest pixel).
fn lay_over(
    frame: &mut [u8],
    width: usize,
    height: usize,
    picture: &[u8],
    picture_width: usize,
    picture_height: usize,
) {
    if picture_width == 0 || picture_height == 0 {
        return;
    }
    for y in 0..height {
        let py = (y * picture_height / height).min(picture_height - 1);
        for x in 0..width {
            let px = (x * picture_width / width).min(picture_width - 1);
            let source = &picture[(py * picture_width + px) * 4..][..4];
            let alpha = u32::from(source[3]);
            if alpha == 0 {
                continue;
            }
            let target = &mut frame[(y * width + x) * 4..][..4];
            for channel in 0..3 {
                target[channel] = ((u32::from(source[channel]) * alpha
                    + u32::from(target[channel]) * (255 - alpha))
                    / 255) as u8;
            }
            target[3] = (alpha + u32::from(target[3]) * (255 - alpha) / 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests;
