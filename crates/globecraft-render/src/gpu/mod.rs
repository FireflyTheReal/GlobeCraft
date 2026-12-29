//! GPU sampling and shading of overview frames, without egui dependencies.
mod overview;
pub(crate) mod relief;
mod relief_mesh;
mod relief_view;
mod repair;
mod shader;
#[cfg(test)]
mod tests;
use crate::{RenderedView, worker::RenderRequest};
use globecraft_data::tiles::{Lookup, Tile, TileCache, TileKey};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
};

const TILE_EDGE_PX: u32 = 256;
const GPU_TILE_BUDGET_BYTES: u32 = 128 * 1024 * 1024;
const TILE_BYTES: u32 = TILE_EDGE_PX * TILE_EDGE_PX * 4;
const MAX_ATLAS_LAYERS: u32 = GPU_TILE_BUDGET_BYTES / TILE_BYTES;
const GLOBAL_RESIDENT_ZOOM: u8 = 3;
const MAX_RESIDENCY_PASSES: usize = 2;
const WORKGROUP_SIZE: u32 = 256;
/// Workgroups along one dispatch axis at most (WebGPU's `maxComputeWorkgroupsPerDimension`).
const MAX_WORKGROUPS_PER_AXIS: u32 = 65_535;
/// Mean colours held per atlas tile (`Tile::means`: 8×8, 4×4, 2×2 and 1 blocks), for
/// matching imagery levels' colours (`colour_match`).
const MEANS_PER_TILE: usize = 85;

/// Why the GPU did not draw a frame, the buffer back, and whether the device failed.
type Refused = (String, Vec<u8>, bool);

/// Waits up to `limit` for the device's submitted work. A wait the driver reports as
/// timed out before `limit` has passed is waited again: on a PowerVR DXT-48-1536
/// phone (Vulkan driver 26.1) it reported 5 s waits as timed out after 20–80 ms, and
/// every such frame took the GPU renderer down (2026-11-26).
pub(super) fn wait_for_device(
    device: &wgpu::Device,
    limit: std::time::Duration,
) -> Result<(), wgpu::PollError> {
    static EARLY_LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let started = std::time::Instant::now();
    loop {
        let left = limit.saturating_sub(started.elapsed());
        match device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(left),
        }) {
            Ok(_) => return Ok(()),
            Err(wgpu::PollError::Timeout) if started.elapsed() < limit => {
                if !EARLY_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    globecraft_data::log_line!(
                        "GPU wait reported as timed out after {:.1} ms of {limit:?}; waiting on",
                        started.elapsed().as_secs_f64() * 1000.0
                    );
                }
                std::thread::sleep(EARLY_TIMEOUT_PAUSE);
            }
            Err(error) => return Err(error),
        }
    }
}
/// Whether frames go to the device in small pieces, each waited for by itself.
static IN_BANDS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// A band's rows of a pass, a multiple of `BAND_UNIT` (which the shaders count in).
const BAND_ROWS: u32 = 128;
const BAND_UNIT: u32 = 16;
/// How long one band may take before the device counts as failed: nothing more is given to
/// a device that hangs.
const BAND_WAIT_LIMIT: std::time::Duration =
    std::time::Duration::from_millis(if cfg!(test) { 60_000 } else { 700 });

/// Sends the frames from now on to the device in small pieces, or whole again. Slower, but
/// a phone's screen is drawn between them, and what hangs is given up after the first.
pub fn draw_in_bands(on: bool) {
    IN_BANDS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The bands of a pass `rows` high, if frames are drawn in them: each its first row as the
/// shaders have it (over the width's 16 bits) and its rows.
fn bands(rows: u32) -> Option<impl Iterator<Item = (u32, u32)>> {
    let on = IN_BANDS.load(std::sync::atomic::Ordering::Relaxed);
    let firsts = (0..rows).step_by(BAND_ROWS as usize);
    on.then(|| firsts.map(move |first| ((first / BAND_UNIT) << 16, BAND_ROWS.min(rows - first))))
}

/// The pause before waiting again after a wait the driver ended early.
const EARLY_TIMEOUT_PAUSE: std::time::Duration = std::time::Duration::from_millis(1);

/// How a relief frame begins (`GpuRenderer::relief_starts`).
pub(crate) enum ReliefStarts {
    /// The walk's planes.
    Walked(Vec<f32>),
    /// Drawn flat for now, waiting for these elevation tiles.
    Flat(Vec<TileKey>),
    /// The CPU marches.
    Cpu,
}
struct Slot {
    key: TileKey,
    source: Weak<Tile>,
    /// The last frame that looked it up (`GpuRenderer::frame`).
    used: u64,
}
pub(crate) struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    overview: overview::Overview,
    atlas: wgpu::Texture,
    view: wgpu::TextureView,
    /// Each atlas layer's tile's mean colours (`MEANS_PER_TILE`; w -1 without them).
    means: wgpu::Buffer,
    slots: Vec<Option<Slot>>,
    preferred: Vec<TileKey>,
    /// Frames drawn, for the slots' age.
    frame: u64,
    failure: Arc<Mutex<Option<String>>>,
    /// Whether the adapter is a software rasterizer (allowed only on request).
    #[cfg_attr(not(test), allow(dead_code))]
    software: bool,
    /// The adapter's name and backend, for diagnostics.
    adapter: String,
    /// The relief march (`relief`), made with the first relief frame; `None` inside
    /// once it failed its check on this adapter.
    relief: Option<Option<relief::ReliefMarch>>,
    relief_maker: relief::Maker,
    /// The elevation tiles for the next relief walk (`relief::next_tiles`), and the
    /// ones the last walk read, and those of these that are missing.
    relief_tiles: Vec<TileKey>,
    relief_read: Vec<TileKey>,
    relief_lacking: Vec<TileKey>,
    /// Elevation tiles the last walk uploaded first (`GLOBECRAFT_FRAME_TIMES`).
    pub(crate) relief_uploads: usize,
    /// The last walk kept the view's walk before it (`relief::Walked::kept_view`).
    pub(crate) relief_kept_view: bool,
    /// How long the CPU prepared the last walk: its tiles, the mesh's pieces, the commands.
    pub(crate) relief_prepared: std::time::Duration,
    /// The last `relief_starts` walked, whether or not its walk helped, and the share
    /// of its rays that gave up.
    pub(crate) relief_ran: bool,
    pub(crate) relief_untrusted: f32,
    /// The share of the last walk's grounds whose sun it did not know.
    pub(crate) relief_sun_unknown: f32,
    /// The last frame drawn: its passes (`MAX_RESIDENCY_PASSES`), their time on the
    /// device with the readback, the CPU's repair of what they left, and the pixels
    /// it repaired in the last pass (`GLOBECRAFT_FRAME_TIMES`).
    pub(crate) last_draw: (usize, std::time::Duration, std::time::Duration, usize),
}
/// The share of colour channels that may differ from the CPU renderer by more than one
/// level (of 255): the shader's f32 trigonometry moves a few texel lookups by a
/// fraction of a texel, which shows on sharp imagery edges and nowhere else.
#[cfg(test)]
pub(crate) const PARITY_SHARE_OVER_ONE: f64 = 0.001;
/// With real imagery (the frame benchmark) the f32 level of detail also lands on the
/// other side of the CPU's area-filter and fade thresholds along thin contours: up to
/// this share of channels, by at most this many levels.
/// The start-up self-check holds an adapter to the same bounds.
pub(crate) const IMAGERY_SHARE_OVER_ONE: f64 = 0.01;
pub(crate) const IMAGERY_MAX_DIFFERENCE: u8 = 16;

/// Set to accept a software GPU adapter (lavapipe, WARP): for checking parity where
/// there is no GPU, never faster than the CPU renderer.
const ALLOW_SOFTWARE_ENV: &str = "GLOBECRAFT_GPU_ALLOW_SOFTWARE";
/// wgpu's default limit on one storage buffer binding (128 MiB): every device has it.
const DEFAULT_STORAGE_BYTES: usize = 128 << 20;

impl GpuRenderer {
    #[cfg(test)]
    pub(crate) fn destroy_for_test(&self) {
        self.device.destroy();
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll destroyed device");
    }
    /// Whether the relief walk has run its check on this device (passed or not).
    pub(crate) fn relief_checked(&self) -> bool {
        self.relief.is_some()
    }

    pub(crate) fn supports(request: &RenderRequest) -> bool {
        // The unblended screenshot levels are the CPU's. So is a surface the shader has
        // no kernel for (it has the unit sphere and ellipsoids). Relief is the GPU's
        // with its walk (`render`'s `walk`).
        if !request.cfg.level_blend {
            return false;
        }
        use globecraft_core::{EARTH_RADIUS_KM, earth_model::SurfaceGeometry};
        match request.basis.model.geometry() {
            SurfaceGeometry::Sphere { radius_km } if radius_km == EARTH_RADIUS_KM => {}
            SurfaceGeometry::Ellipsoid { .. } => {}
            SurfaceGeometry::Sphere { .. } => return false,
        }

        overview::supported_zoom(request).is_some()
    }
    /// A renderer whose pictures match the CPU's on this adapter (`self_check`).
    /// Started from inside a frame, the check must not inherit that frame's cancel
    /// flag: an overtaken frame would cut the CPU picture short and fail the check.
    pub(crate) fn new() -> Result<Self, String> {
        let unset = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        crate::cancel::with_flag(&unset, || {
            let mut renderer = pollster::block_on(Self::initialize())?;
            let started = std::time::Instant::now();
            let checked = renderer.self_check();
            globecraft_data::log_line!(
                "GPU self-check (96×72) {} after {:.0} ms",
                if checked.is_ok() { "passed" } else { "failed" },
                started.elapsed().as_secs_f64() * 1000.0
            );
            checked?;
            Ok(renderer)
        })
    }
    /// The adapter's name and backend.
    pub(crate) fn adapter(&self) -> &str {
        &self.adapter
    }
    async fn initialize() -> Result<Self, String> {
        // Vulkan, Metal or DX12 only: wgpu's OpenGL backend lacks what this compute
        // renderer needs, and starting it opens EGL, which can panic on a broken
        // driver (issue #1).
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
                ..Default::default()
            })
            .await
            .map_err(|error| format!("No compatible GPU adapter: {error}"))?;
        let info = adapter.get_info();
        globecraft_data::log_line!(
            "GPU adapter: {} ({:?}, {:?}), driver {} {}",
            info.name,
            info.backend,
            info.device_type,
            info.driver,
            info.driver_info
        );
        // A software rasterizer is slower than the CPU renderer; it is used only when
        // asked for, so the parity tests can run on machines without a GPU (CI).
        if adapter.get_info().device_type == wgpu::DeviceType::Cpu
            && std::env::var_os(ALLOW_SOFTWARE_ENV).is_none()
        {
            return Err("Only a software GPU adapter is available".into());
        }
        let available = adapter.limits();
        let layers = MAX_ATLAS_LAYERS.min(available.max_texture_array_layers);
        // Room for the largest frame's buffers where the device has it.
        let wanted = (overview::MAX_RASTER_PIXELS * relief::PIXEL_BYTES) as u64;
        let storage = available
            .max_storage_buffer_binding_size
            .min(wanted)
            .max(DEFAULT_STORAGE_BYTES as u64);
        let limits = wgpu::Limits {
            max_texture_array_layers: layers,
            max_storage_buffer_binding_size: storage,
            max_buffer_size: available
                .max_buffer_size
                .min(wanted)
                .max(wgpu::Limits::default().max_buffer_size),
            ..Default::default()
        };
        overview::DEVICE_PIXELS.store(
            storage as usize / relief::PIXEL_BYTES,
            std::sync::atomic::Ordering::Relaxed,
        );
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("GlobeCraft compute renderer"),
                // Tests time the relief walk's passes on the device where it can.
                required_features: if cfg!(test) {
                    adapter.features() & wgpu::Features::TIMESTAMP_QUERY
                } else {
                    wgpu::Features::empty()
                },
                required_limits: limits,
                ..Default::default()
            })
            .await
            .map_err(|error| error.to_string())?;
        let failure = Arc::new(Mutex::new(None));
        let errors = failure.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            *errors
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(error.to_string());
        }));
        let lost = failure.clone();
        device.set_device_lost_callback(move |reason, message| {
            *lost
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                Some(format!("GPU device lost ({reason:?}): {message}"));
        });
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("GlobeCraft bounded tile atlas"),
            size: wgpu::Extent3d {
                width: TILE_EDGE_PX,
                height: TILE_EDGE_PX,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = atlas.create_view(&wgpu::TextureViewDescriptor::default());
        let means = overview::buffer(
            &device,
            "GlobeCraft tile mean colours",
            layers as usize * MEANS_PER_TILE * 16,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        let overview = overview::Overview::new(&device);
        if let Some(error) = scope.pop().await {
            return Err(error.to_string());
        }
        if let Some(error) = failure
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            return Err(error);
        }
        globecraft_data::log_line!(
            "GPU globe rendering enabled: {} ({:?}), {} MiB tile atlas",
            adapter.get_info().name,
            adapter.get_info().backend,
            layers * TILE_BYTES / (1024 * 1024)
        );
        Ok(Self {
            device,
            queue,
            overview,
            atlas,
            view,
            means,
            slots: (0..layers).map(|_| None).collect(),
            preferred: Vec::new(),
            frame: 0,
            failure,
            software: adapter.get_info().device_type == wgpu::DeviceType::Cpu,
            adapter: format!(
                "{} ({:?})",
                adapter.get_info().name,
                adapter.get_info().backend
            ),
            relief: None,
            relief_maker: Default::default(),
            relief_tiles: Vec::new(),
            relief_read: Vec::new(),
            relief_lacking: Vec::new(),
            relief_uploads: 0,
            relief_kept_view: false,
            relief_prepared: Default::default(),
            relief_ran: false,
            relief_untrusted: 0.0,
            relief_sun_unknown: 0.0,
            last_draw: Default::default(),
        })
    }

    /// Compiles the relief walk's programs ahead of its first frame (`relief::Maker`).
    pub(crate) fn prepare_relief(&mut self, marker: Option<std::path::PathBuf>) {
        if self.relief.is_none() {
            self.relief_maker.prepare(&self.device, marker);
        }
    }

    /// What the GPU's walk found for each pixel (`relief::Walked::pixels`); `Cpu` where it
    /// did not help or this adapter does not do it (only a lost device is an error: the GPU
    /// renderer goes with it); `Flat` while there is nothing to walk with or over.
    pub(crate) fn relief_starts(
        &mut self,
        request: &RenderRequest,
        cache: &TileCache,
    ) -> Result<ReliefStarts, String> {
        // While it is in the making the frame waits this long for it, then goes on flat.
        const PATIENCE: std::time::Duration = std::time::Duration::from_millis(30);
        self.relief_ran = false;
        let started = std::time::Instant::now();
        if let Some(error) = self
            .failure
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            return Err(error);
        }
        let (device, queue) = (&self.device, &self.queue);
        // Its triangles were switched since: made anew.
        if let Some(Some(march)) = &self.relief
            && march.mesh.is_some() != relief::triangles()
        {
            self.relief = None;
            self.relief_maker = Default::default();
        }
        if self.relief.is_none() {
            let layers = self.slots.len() as u32;
            self.relief = self.relief_maker.march(device, queue, layers, PATIENCE);
        }
        let flat = || {
            let mut tiles = relief::first_tiles(request);
            tiles.retain(|key| !matches!(cache.lookup(*key), Lookup::Unavailable));
            ReliefStarts::Flat(tiles)
        };
        let Some(march) = &mut self.relief else {
            return Ok(flat());
        };
        let Some(march) = march else {
            return Ok(ReliefStarts::Cpu);
        };
        let known = march.view_tiles(request, &self.relief_tiles, |key| cache.lookup(key));
        let tiles = relief::grown_tiles(&known, |key| cache.lookup(key), std::time::Instant::now());
        if tiles.tiles.is_empty() {
            return Ok(flat());
        }
        match march.starts(device, queue, request, &tiles) {
            Ok(walked) => {
                self.relief_ran = true;
                self.relief_untrusted = relief::untrusted_share(&walked.pixels);
                self.relief_sun_unknown = if request.cfg.sun.is_some() {
                    relief::sun_unknown_share(&walked.pixels)
                } else {
                    0.0
                };
                self.relief_read = walked.read;
                self.relief_lacking = walked.lacking;
                self.relief_uploads = walked.uploads;
                self.relief_kept_view = walked.kept_view;
                self.relief_prepared = walked.handed_over - started;
                Ok(if relief::helps(&walked.pixels) {
                    ReliefStarts::Walked(walked.pixels)
                } else {
                    ReliefStarts::Cpu
                })
            }
            // A device that did not finish the walk in time is hung: its failure, so
            // it is made again at once. Taken as the walk's, the frame after waited
            // another 5 s before the device was found failed (audit 2026-12-01).
            Err(error) if error.starts_with(relief::DEVICE_NOT_FINISHED) => Err(error),
            Err(error) => {
                globecraft_data::log_line!("The CPU marches the relief alone: {error}");
                self.relief = Some(None);
                Ok(ReliefStarts::Cpu)
            }
        }
    }
    /// The elevation tiles a relief frame held: with the ones the walk read, the
    /// walk's for the next.
    pub(crate) fn relief_frame_held(&mut self, tiles: Vec<TileKey>) {
        self.relief_tiles = relief::next_tiles(tiles, &self.relief_read);
    }

    /// Draws one small view of a made-up tile on this adapter and on the CPU, and
    /// refuses the adapter when the pictures differ by more than the parity tests
    /// allow: a driver that computes wrong pixels must not draw the globe. Run once
    /// per device, before its first frame.
    fn self_check(&mut self) -> Result<(), String> {
        const WIDTH: usize = 96;
        const HEIGHT: usize = 72;
        // A smooth pattern: f32 texel rounding then moves no channel by more than a level.
        let pattern = image::RgbaImage::from_fn(TILE_EDGE_PX, TILE_EDGE_PX, |x, y| {
            image::Rgba([x as u8, y as u8, ((x + y) / 2) as u8, 255])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(pattern)
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(|error| format!("GPU self-check tile: {error}"))?;
        let tile = Arc::new(
            Tile::decode(png.get_ref()).map_err(|error| format!("GPU self-check tile: {error}"))?,
        );
        let provider = globecraft_data::tiles::Provider::Streets;
        let key = globecraft_data::tiles::make_key(provider, 0, 0, 0, 0);
        let cam = globecraft_core::camera::Cam {
            lat: 40.0,
            lon: 10.0,
            heading: 25.0,
            alt: 9000.0,
            tilt: 0.0,
            look_up: 0.0,
        };
        let request = RenderRequest {
            width: WIDTH,
            height: HEIGHT,
            cam,
            basis: cam.basis_for_model(WIDTH as f64 / HEIGHT as f64, Default::default()),
            cfg: crate::RenderCfg {
                grid_step: 10.0,
                atmo: true,
                sun: Some(globecraft_core::math::ll_to_v3(20.0, 45.0)),
                ..crate::RenderCfg::plain(provider)
            },
            overlays: None,
            aircraft: None,
            live_layers: None,
            rasters: Vec::new(),
            presentation: 0,
            compare: None,
        };
        let lookup = |wanted| {
            if wanted == key {
                globecraft_data::tiles::Lookup::Ready(tile.clone())
            } else {
                globecraft_data::tiles::Lookup::Unavailable
            }
        };
        let slots = self.upload(&[(key, tile.clone())])?;
        let frame = self
            .overview
            .render(
                overview::Context {
                    device: &self.device,
                    queue: &self.queue,
                    atlas: &self.view,
                    means: &self.means,
                    walk: None,
                    again: &|_| false,
                },
                &request,
                &slots,
                &lookup,
                Vec::new(),
            )
            .map_err(|(error, _, _)| format!("GPU self-check: {error}"))?;
        let (expected, _, _) = crate::render_pixels_into(
            WIDTH,
            HEIGHT,
            0..HEIGHT,
            &request.basis,
            &request.cfg,
            &lookup,
            Vec::new(),
        );
        parity(&frame.view.pixels, &expected).map_err(|(over_one, largest)| {
            format!(
                "GPU self-check: {} draws {over_one} of {} colour channels more than one level from the CPU renderer (largest difference {largest})",
                self.adapter,
                expected.len()
            )
        })?;
        Ok(())
    }

    fn upload(&mut self, tiles: &[(TileKey, Arc<Tile>)]) -> Result<HashMap<TileKey, u32>, String> {
        if tiles.len() > self.slots.len() {
            return Err("Decoded provider working set exceeds the bounded GPU atlas".into());
        }
        if tiles.iter().any(|(_, tile)| {
            let (w, h, _) = tile.rgba();
            w != TILE_EDGE_PX as usize || h != TILE_EDGE_PX as usize
        }) {
            return Err("Tile dimensions require the general CPU sampler".into());
        }
        let wanted: std::collections::HashSet<_> = tiles.iter().map(|(key, _)| *key).collect();
        let mut map: HashMap<_, _> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, slot)| slot.as_ref().map(|slot| (slot.key, i as u32)))
            .collect();
        for (key, tile) in tiles {
            let layer = if let Some(&layer) = map.get(key) {
                layer
            } else {
                let layer = self
                    .slots
                    .iter()
                    .position(Option::is_none)
                    .or_else(|| {
                        self.slots.iter().position(|slot| {
                            slot.as_ref()
                                .is_some_and(|slot| !wanted.contains(&slot.key))
                        })
                    })
                    .ok_or("Visible band exceeds GPU residency capacity")?;
                if let Some(old) = &self.slots[layer] {
                    map.remove(&old.key);
                }
                map.insert(*key, layer as u32);
                layer as u32
            };
            let slot = &mut self.slots[layer as usize];
            if slot
                .as_ref()
                .and_then(|slot| slot.source.upgrade())
                .is_some_and(|source| Arc::ptr_eq(&source, tile))
            {
                continue;
            }
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.atlas,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                tile.rgba().2,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(TILE_EDGE_PX * 4),
                    rows_per_image: Some(TILE_EDGE_PX),
                },
                wgpu::Extent3d {
                    width: TILE_EDGE_PX,
                    height: TILE_EDGE_PX,
                    depth_or_array_layers: 1,
                },
            );
            let means: Vec<[f32; 4]> = match tile.means() {
                means if means.len() == MEANS_PER_TILE => {
                    means.iter().map(|mean| mean.to_array()).collect()
                }
                _ => vec![[0.0, 0.0, 0.0, -1.0]; MEANS_PER_TILE],
            };
            self.queue.write_buffer(
                &self.means,
                (layer as usize * MEANS_PER_TILE * 16) as u64,
                bytemuck::cast_slice(&means),
            );
            *slot = Some(Slot {
                key: *key,
                source: Arc::downgrade(tile),
                used: self.frame,
            });
        }
        map.retain(|key, _| wanted.contains(key));
        Ok(map)
    }
    pub(crate) fn render(
        &mut self,
        request: &RenderRequest,
        cache: &TileCache,
        buffer: Vec<u8>,
    ) -> Result<RenderedView, (String, Vec<u8>, bool)> {
        self.draw(request, cache, buffer, None)
            .map(|(view, _)| view)
    }
    /// Draws a relief view flat for now, waiting for the elevation tiles `tiles`: the walk is
    /// still in the making, or no heights are loaded. The CPU took up to a second for such a
    /// frame, and showed the same.
    pub(crate) fn render_flat(
        &mut self,
        request: &RenderRequest,
        cache: &TileCache,
        buffer: Vec<u8>,
        tiles: &[TileKey],
    ) -> Result<RenderedView, Refused> {
        let flat = RenderRequest {
            width: request.width,
            height: request.height,
            cam: request.cam,
            basis: request.basis,
            cfg: crate::RenderCfg {
                terrain: None,
                ..request.cfg.clone()
            },
            overlays: None,
            aircraft: None,
            live_layers: None,
            rasters: Vec::new(),
            compare: None,
            presentation: request.presentation,
        };
        if !Self::supports(&flat) {
            return Err(("The flat view is the CPU's".into(), buffer, false));
        }
        let mut view = self.render(&flat, cache, buffer)?;
        for &key in tiles {
            // Those already here too: the view is then drawn again at once, until the walk
            // is ready.
            view.waiting.push(key);
            if matches!(cache.lookup(key), Lookup::Absent) {
                view.requests.push(key);
            }
        }
        Ok(view)
    }
    /// Draws a relief view from the walk just made for it (`relief_starts`, `walk` its
    /// planes); and the elevation tiles the CPU's part held.
    pub(crate) fn render_relief(
        &mut self,
        request: &RenderRequest,
        cache: &TileCache,
        buffer: Vec<u8>,
        walk: &[f32],
    ) -> Result<(RenderedView, Vec<TileKey>), Refused> {
        let (mut view, held) = self.draw(request, cache, buffer, Some(walk))?;
        // What the walk went over coarser ground for loads as what the CPU misses does
        // (and downloads no frame asks for are stopped).
        for &key in &self.relief_lacking {
            let state = cache.lookup(key);
            if matches!(state, Lookup::Absent | Lookup::Pending) && !view.waiting.contains(&key) {
                view.waiting.push(key);
                if matches!(state, Lookup::Absent) {
                    view.requests.push(key);
                }
            }
        }
        Ok((view, held))
    }
    fn draw(
        &mut self,
        request: &RenderRequest,
        cache: &TileCache,
        buffer: Vec<u8>,
        walk: Option<&[f32]>,
    ) -> Result<(RenderedView, Vec<TileKey>), Refused> {
        if let Some(error) = self
            .failure
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            return Err((error, buffer, true));
        }
        let Some(max_zoom) = overview::supported_zoom(request) else {
            return Err(("View requires precise CPU rendering".into(), buffer, false));
        };
        let lights = request.cfg.night_lights.map_or_else(Vec::new, |edition| {
            cache.ready_tiles(globecraft_data::tiles::Provider::NightLights, edition)
        });
        let tiles: Vec<_> = cache
            .ready_tiles(request.cfg.provider, request.cfg.rel)
            .into_iter()
            .chain(lights)
            .filter(|(key, _)| globecraft_data::tiles::unkey(*key).1 <= max_zoom)
            .collect();
        let ready: HashMap<_, _> = tiles.iter().map(|(key, tile)| (*key, tile)).collect();
        self.frame += 1;
        // The tiles still on the device, the last looked up first: a moving view goes
        // back and forth between its small frames' coarse tiles and the sharp one's.
        let mut resident: Vec<_> = self
            .slots
            .iter()
            .flatten()
            .filter(|slot| {
                let held = slot.source.upgrade();
                let now = ready.get(&slot.key);
                held.is_some_and(|held| now.is_some_and(|now| Arc::ptr_eq(&held, now)))
            })
            .map(|slot| (std::cmp::Reverse(slot.used), slot.key))
            .collect();
        resident.sort_unstable();
        let mut selected: std::collections::HashSet<_> = self
            .preferred
            .iter()
            .copied()
            .filter(|key| ready.contains_key(key))
            .collect();
        let mut buffer = buffer;
        self.last_draw = Default::default();
        for pass in 0..MAX_RESIDENCY_PASSES {
            if selected.len() > self.slots.len() {
                return Err((
                    "Visible tile working set exceeds the bounded GPU atlas".into(),
                    buffer,
                    false,
                ));
            }
            keep_resident(
                &mut selected,
                resident.iter().map(|(_, key)| *key),
                self.slots.len(),
            );
            // Coarse global imagery is cheap and avoids a cold opposite hemisphere.
            // Current-view tiles always take precedence over this optional set.
            let coarse =
                |key: &TileKey| globecraft_data::tiles::unkey(*key).1 <= GLOBAL_RESIDENT_ZOOM;
            keep_resident(
                &mut selected,
                tiles.iter().map(|(key, _)| *key).filter(coarse),
                self.slots.len(),
            );
            let referenced: Vec<_> = tiles
                .iter()
                .filter(|(key, _)| selected.contains(key))
                .cloned()
                .collect();
            let slots = match self.upload(&referenced) {
                Ok(slots) => slots,
                Err(error) => return Err((error, buffer, false)),
            };
            let walked = walk.zip(self.relief.as_ref().and_then(Option::as_ref));
            let frame = self.overview.render(
                overview::Context {
                    device: &self.device,
                    queue: &self.queue,
                    atlas: &self.view,
                    means: &self.means,
                    walk: walked.map(|(planes, march)| (march.output(), planes)),
                    again: &|sampled| {
                        let missing = |key| ready.contains_key(key) && !slots.contains_key(key);
                        sampled.iter().any(missing)
                    },
                },
                request,
                &slots,
                &|key| cache.lookup(key),
                buffer,
            )?;
            self.last_draw.0 += 1;
            self.last_draw.1 += frame.took.0;
            self.last_draw.2 += frame.took.1;
            self.last_draw.3 = frame.repaired;
            if let Some(error) = self
                .failure
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
            {
                return Err((error, frame.view.pixels, true));
            }
            for layer in frame.sampled.iter().filter_map(|key| slots.get(key)) {
                if let Some(slot) = &mut self.slots[*layer as usize] {
                    slot.used = self.frame;
                }
            }
            let wanted: std::collections::HashSet<_> = frame
                .sampled
                .iter()
                .copied()
                .filter(|key| ready.contains_key(key))
                .collect();
            // On the screen: the last to leave the memory.
            cache.keep_fresh(wanted.iter().copied());
            self.preferred = frame.sampled;
            if !frame.again {
                return Ok((frame.view, frame.relief_tiles));
            }
            buffer = frame.view.pixels;
            if pass + 1 == MAX_RESIDENCY_PASSES {
                return Err((
                    "GPU residency could not resolve this view within its bounded passes".into(),
                    buffer,
                    false,
                ));
            }
            selected = wanted;
        }
        unreachable!("nonzero bounded GPU residency passes")
    }
}
/// Adds `more` to the tiles kept on the device, the first first, up to its `layers`.
fn keep_resident(
    kept: &mut std::collections::HashSet<TileKey>,
    more: impl Iterator<Item = TileKey>,
    layers: usize,
) {
    for key in more {
        if kept.len() >= layers {
            break;
        }
        kept.insert(key);
    }
}
/// Whether a GPU picture matches the CPU's within the bounds real imagery is held to;
/// else how many channels are more than one level off, and the largest difference.
fn parity(gpu: &[u8], cpu: &[u8]) -> Result<(), (usize, u8)> {
    let (mut over_one, mut largest) = (0usize, 0u8);
    for difference in gpu.iter().zip(cpu).map(|(gpu, cpu)| gpu.abs_diff(*cpu)) {
        over_one += usize::from(difference > 1);
        largest = largest.max(difference);
    }
    if gpu.len() != cpu.len()
        || over_one as f64 >= cpu.len() as f64 * IMAGERY_SHARE_OVER_ONE
        || largest > IMAGERY_MAX_DIFFERENCE
    {
        return Err((over_one, largest));
    }
    Ok(())
}
fn binding(buffer: &wgpu::Buffer, size: u64) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Buffer(wgpu::BufferBinding {
        buffer,
        offset: 0,
        size: std::num::NonZeroU64::new(size),
    })
}

/// The view's up and forward axes as the shaders' rays use them
/// (`right * nx * aspect * tan + up * ny * tan - forward`, `ny` -1 to 1 down this
/// raster): for a view reaching below the screen (`Basis::extended_below`) they
/// stretch and tilt so each row's ray is the screen's ray through that row.
fn screen_axes(basis: &globecraft_core::camera::Basis) -> (glam::DVec3, glam::DVec3) {
    let rotation = basis.rotation_from_view();
    let below = basis.below();
    (
        rotation.y_axis * (1.0 + below),
        rotation.z_axis + rotation.y_axis * (basis.half_tan() * below),
    )
}
