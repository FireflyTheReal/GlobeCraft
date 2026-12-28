use super::App;
use super::time::night_lights_credit;
use eframe::egui;
use globecraft_core::layers::MapLayer;
use globecraft_core::{
    camera::{Basis, Cam},
    math::{ll_to_v3, now_unix},
};
use globecraft_render::RenderCfg;
use globecraft_render::worker::{RenderRequest, RenderWorker};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Raster scale of the swipe compare's frame while the camera moves.
const COMPARE_MOTION_SCALE: f32 = 0.5;

struct PreparedFrame {
    image: egui::ColorImage,
    /// The swipe compare's release of the same view, and that release.
    compare: Option<(egui::ColorImage, u16)>,
    overlays: Option<super::overlays::PreparedOverlay>,
    /// The border set being exchanged out, projected for the same view.
    fading_out: Option<super::overlays::PreparedOverlay>,
    aircraft: Option<Arc<globecraft_render::aircraft::AircraftGeometry>>,
    live_layers: Option<Arc<globecraft_render::live_layers::LiveGeometry>>,
    /// The frame's drawn ground (relief frames the GPU's walk went through).
    depth: Option<Arc<globecraft_render::overlays::DepthMap>>,
    /// The pictures over the frame (`screen_rasters`), for its view.
    rasters: Vec<globecraft_render::screen_raster::ScreenRaster>,
}

/// The compare release's raster, handed from the render step to the prepare step of
/// the same job.
type CompareRaster = Arc<std::sync::Mutex<Option<(usize, usize, u16, Vec<u8>)>>>;
/// The last relief frame's drawn ground (`FrameRenderer::take_depth`).
type DepthSlot = Arc<std::sync::Mutex<Option<Arc<globecraft_render::overlays::DepthMap>>>>;

pub(super) struct Renderer {
    worker: RenderWorker<PreparedFrame>,
    displayed: Option<(Cam, Basis)>,
    /// The displayed frame's view key (`RasterView::keys`' presentation), and whether
    /// it is a still frame at full size, not a moving one: what a pre-rendered tour
    /// waits for before it keeps a frame.
    displayed_view_key: Option<(u64, bool)>,
    displayed_rect: Option<egui::Rect>,
    displayed_grid_step: Option<f64>,
    /// The displayed frame's drawn ground (`overlays::DepthMap`): layers projected for
    /// its view hide what lies behind the relief by it.
    pub(super) displayed_depth: Option<Arc<globecraft_render::overlays::DepthMap>>,
    /// The relief setting the displayed frame's overlays were projected with (`None`
    /// before the first frame). Drawing must use it: the live one carries the tile
    /// cache's generation, which moves with every arriving tile, so overlays prepared
    /// with a frame never matched it while tiles streamed in and lines flickered.
    displayed_ground: Option<Option<globecraft_render::overlays::OverlayGround>>,
    pub(super) displayed_sky: bool,
    /// The space the displayed frame leaves to the sky layer, if it leaves it.
    pub(super) displayed_sky_behind: Option<super::sky_layer::SkyBehind>,
    pub(super) displayed_credits: String,
    waiting: Vec<globecraft_data::tiles::TileKey>,
    required: Vec<globecraft_data::tiles::TileKey>,
    retry_at: Option<std::time::Instant>,
    /// Microseconds the last frame took the renderer (`backend.render`).
    render_us: Arc<AtomicU64>,
    /// The last request was a still frame: the next moving one abandons it
    /// (`RenderWorker::submit_preempting`).
    submitted_still: bool,
    /// Which of `view::MOTION_STEPS` moving relief frames are drawn at.
    pub(super) motion_step: usize,
    /// The pictures over the frame on screen.
    pub(super) rasters: super::screen_rasters::ScreenRasters,
}

impl Renderer {
    pub(super) fn new(
        cache: Arc<globecraft_data::tiles::TileCache>,
        ctx: egui::Context,
        allow_gpu: bool,
    ) -> Self {
        let admission_cache = cache.clone();
        let mut backend = globecraft_render::backend::FrameRenderer::from_environment(
            allow_gpu,
            globecraft_data::gpu_start_marker(),
        );
        let mut overlay_preparer =
            globecraft_render::overlays::OverlayPreparer::with_elevation(cache.clone());
        // The last published overlay, reused while the geometry is (tile-only frames).
        let mut last_overlay: Option<super::overlays::PreparedOverlay> = None;
        // A second preparer for the border set fading out, so the two sets do not
        // evict each other's index.
        let mut fading_preparer =
            globecraft_render::overlays::OverlayPreparer::with_elevation(cache.clone());
        let mut last_fading: Option<super::overlays::PreparedOverlay> = None;
        let overlay_ctx = ctx.clone();
        let mut live_preparer =
            globecraft_render::live_layers::LivePreparer::with_elevation(cache.clone());
        let mut aircraft_preparer = globecraft_render::aircraft::AircraftPreparer::default();
        // The swipe compare renders in the same job as the main frame, right after it:
        // both images arrive together for the same camera, their missing tiles reach
        // the cache as one list, and a tile of either release wakes the next frame.
        let compare_raster = CompareRaster::default();
        let compare_out = compare_raster.clone();
        // The relief frame's drawn ground, from the render step to the prepare step
        // (both on the frame worker, one after the other): the overlays hide what lies
        // behind the relief by it.
        let depth_slot: DepthSlot = Arc::default();
        let depth_out = depth_slot.clone();
        let render_us = Arc::new(AtomicU64::new(0));
        let render_timing = render_us.clone();
        let rasters = super::screen_rasters::ScreenRasters::new(ctx.clone());
        Self {
            worker: RenderWorker::with_prepare(
                move |request, buffer| {
                    #[cfg(feature = "profiling")]
                    let mut profile = globecraft_data::profiling::Span::new("frame.raster");
                    #[cfg(feature = "profiling")]
                    {
                        profile.values.width = request.width;
                        profile.values.height = request.height;
                        profile.values.inflight = cache.inflight();
                        // The view, so a capture shows where slow frames happened.
                        profile.values.altitude_m = (request.cam.alt * 1000.0) as usize;
                        profile.values.tilt_decideg = (request.cam.tilt * 10.0) as usize;
                    }
                    let render_started = std::time::Instant::now();
                    let mut frame = backend.render(request, &cache, buffer);
                    render_timing.store(
                        render_started.elapsed().as_micros() as u64,
                        Ordering::Relaxed,
                    );
                    #[cfg(feature = "gpu")]
                    if let Ok(mut slot) = depth_slot.lock() {
                        *slot = backend.take_depth();
                    }
                    if let Some(compare) = request.compare {
                        let size = |n: usize| ((n as f32 * compare.scale).round() as usize).max(1);
                        let compare_request = RenderRequest {
                            width: size(request.width),
                            height: size(request.height),
                            cam: request.cam,
                            basis: request.basis,
                            cfg: match compare.lidar {
                                // The LiDAR view: the relief without imagery, sun, air,
                                // clouds or lights, in its colours and hillshade; above
                                // the relief, the global height map's (`terrain: None`).
                                Some((lidar, terrain)) => RenderCfg {
                                    provider: globecraft_data::tiles::Provider::from_code(
                                        super::lidar_view::PLAIN_BASEMAP_CODE,
                                    )
                                    .unwrap_or(request.cfg.provider),
                                    terrain: (!terrain.faded_out()).then_some(terrain),
                                    rel: 0,
                                    atmo: false,
                                    sun: None,
                                    lod_scale: request.cfg.lod_scale * compare.scale,
                                    night_lights: None,
                                    clouds: None,
                                    glint: None,
                                    aurora: None,
                                    polar_day: None,
                                    lidar: Some(lidar),
                                    ..request.cfg.clone()
                                },
                                None => RenderCfg {
                                    rel: compare.rel,
                                    lod_scale: request.cfg.lod_scale * compare.scale,
                                    ..request.cfg.clone()
                                },
                            },
                            overlays: None,
                            aircraft: None,
                            live_layers: None,
                            rasters: Vec::new(),
                            compare: None,
                            presentation: request.presentation,
                        };
                        let second = backend.render(&compare_request, &cache, Vec::new());
                        frame.waiting.extend(second.waiting);
                        frame.requests.extend(second.requests);
                        if let Ok(mut slot) = compare_raster.lock() {
                            *slot = Some((
                                compare_request.width,
                                compare_request.height,
                                compare.rel,
                                second.pixels,
                            ));
                        }
                    }
                    frame
                },
                move || ctx.request_repaint(),
                move |frame| {
                    admission_cache.prioritize_view(&frame.required_tiles());
                },
                move |request, pixels| {
                    let prepare_started = std::time::Instant::now();
                    #[cfg(feature = "profiling")]
                    let _prepare = globecraft_data::profiling::Span::new("frame.prepare");
                    #[cfg(feature = "profiling")]
                    let conversion = globecraft_data::profiling::Span::new("frame.convert");
                    let image = egui::ColorImage::from_rgba_premultiplied(
                        [request.width, request.height],
                        pixels,
                    );
                    #[cfg(feature = "profiling")]
                    drop(conversion);
                    let depth = depth_out.lock().ok().and_then(|mut slot| slot.take());
                    let geometry = request.overlays.as_ref().map(|input| {
                        let geometry =
                            overlay_preparer.prepare(globecraft_render::overlays::OverlayInput {
                                view: input.view,
                                data: input.data.clone(),
                                fading_out: None,
                                depth: depth.clone(),
                            });
                        super::overlays::PreparedOverlay::reuse_or_new(
                            &mut last_overlay,
                            geometry,
                            &overlay_ctx,
                        )
                    });
                    let overlays_took = prepare_started.elapsed();
                    let fading_out = request.overlays.as_ref().and_then(|input| {
                        let data = input.fading_out.clone()?;
                        let geometry =
                            fading_preparer.prepare(globecraft_render::overlays::OverlayInput {
                                view: input.view,
                                data,
                                fading_out: None,
                                depth: depth.clone(),
                            });
                        Some(super::overlays::PreparedOverlay::reuse_or_new(
                            &mut last_fading,
                            geometry,
                            &overlay_ctx,
                        ))
                    });
                    let compare = request
                        .compare
                        .and_then(|_| compare_out.lock().ok()?.take())
                        .map(|(width, height, rel, pixels)| {
                            let image =
                                egui::ColorImage::from_rgba_premultiplied([width, height], &pixels);
                            (image, rel)
                        });
                    let prepared = PreparedFrame {
                        image,
                        compare,
                        overlays: geometry,
                        fading_out,
                        live_layers: request.live_layers.clone().map(|mut input| {
                            input.unix_secs = now_unix();
                            input.depth = depth.clone();
                            live_preparer.prepare(input)
                        }),
                        aircraft: request.aircraft.clone().map(|mut input| {
                            input.unix_secs = now_unix();
                            aircraft_preparer.prepare(input)
                        }),
                        depth,
                        rasters: globecraft_render::screen_raster::project_all(
                            &request.rasters,
                            &request.basis.screen(),
                        ),
                    };
                    log_prepare(request, overlays_took, prepare_started.elapsed());
                    prepared
                },
            )
            .expect("start frame renderer"),
            displayed: None,
            displayed_view_key: None,
            displayed_depth: None,
            displayed_rect: None,
            displayed_grid_step: None,
            displayed_ground: None,
            displayed_sky: false,
            displayed_sky_behind: None,
            displayed_credits: String::new(),
            waiting: Vec::new(),
            required: Vec::new(),
            retry_at: None,
            render_us,
            submitted_still: false,
            motion_step: 0,
            rasters,
        }
    }
    pub(super) fn tiles_changed(&self, cache: &globecraft_data::tiles::TileCache) -> bool {
        self.waiting
            .iter()
            .any(|&key| matches!(cache.lookup(key), globecraft_data::tiles::Lookup::Ready(_)))
    }
    pub(super) fn refill_requests(
        &mut self,
        cache: &globecraft_data::tiles::TileCache,
        changed: bool,
        ctx: &egui::Context,
    ) {
        let now = std::time::Instant::now();
        if changed || self.retry_at.is_some_and(|deadline| now >= deadline) {
            cache.prioritize_view(&self.required);
            self.retry_at = cache.retry_delay(&self.required).map(|delay| now + delay);
        }
        if let Some(deadline) = self.retry_at {
            ctx.request_repaint_after(deadline.saturating_duration_since(now));
        }
    }
    /// Whether the last frame still misses imagery it wants.
    pub(super) fn waits_for_tiles(&self) -> bool {
        !self.required.is_empty()
    }
    pub(super) fn is_idle(&self) -> bool {
        self.worker.is_idle()
    }
    /// Whether the displayed frame is the still frame of the view with key `view`.
    pub(super) fn shows_still(&self, view: u64) -> bool {
        self.displayed_view_key == Some((view, true))
    }
    pub(super) fn picking_basis(&self, fallback: Basis) -> Basis {
        displayed_basis(self.displayed, fallback)
    }
    /// The relief setting of the displayed frame's overlays, or `current` before one.
    pub(super) fn displayed_ground(
        &self,
        current: Option<globecraft_render::overlays::OverlayGround>,
    ) -> Option<globecraft_render::overlays::OverlayGround> {
        self.displayed_ground.unwrap_or(current)
    }
    pub(super) fn displayed_grid_step(&self) -> Option<f64> {
        self.displayed_grid_step
    }
    pub(super) fn displayed_rect(&self) -> Option<egui::Rect> {
        self.displayed_rect
    }
    pub(super) fn displayed_view(&self) -> Option<(Cam, Basis)> {
        self.displayed
    }
    /// The displayed frame's drawn ground, when it is the frame of this view.
    pub(super) fn depth_for(
        &self,
        basis: &Basis,
        rect: egui::Rect,
    ) -> Option<Arc<globecraft_render::overlays::DepthMap>> {
        self.displayed_depth.clone().filter(|_| {
            self.displayed_rect == Some(rect)
                && self.displayed.is_some_and(|(_, shown)| shown == *basis)
        })
    }
}

/// Raster size and the displayed-density scale that chose it, passed together
/// into a frame request so the level of detail and the sampling resolution
/// stay decidable in one place.
pub(super) struct RenderSize {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) lod_scale: f32,
}

impl App {
    /// What a frame of the current view shows (basemap, lighting, terrain, layers), for
    /// a raster of `width`×`height` sampled at `lod_scale` of the displayed density.
    pub(super) fn frame_config(
        &mut self,
        width: usize,
        height: usize,
        lod_scale: f32,
    ) -> RenderCfg {
        let grid_step = globecraft_render::grid_step(self.cam.alt, width, height);
        // The frame's moment, as its key holds it.
        let time = self.frame_time();
        let sun = if self.layer(MapLayer::Sunlight) {
            let (la, lo) = self.subsolar(time);
            Some(ll_to_v3(la, lo))
        } else {
            None
        };
        let (prov, rel) = self.imagery_source();
        let sky = if let Some(image) = self.sky.image.clone().filter(|_| self.sky_ready()) {
            let (latitude, longitude) = self.subsolar(time);
            match globecraft_render::celestial::SkyBackdrop::new(
                image,
                time,
                self.cam,
                ll_to_v3(latitude, longitude),
                // Switched on, the Milky Way shows at any hour (user, 2026-10-27).
                true,
            ) {
                Ok(sky) => Some(match self.world_sky(time) {
                    Some(over) => sky.on_world(&over),
                    None => sky,
                }),
                Err(error) => {
                    self.status = error.to_string();
                    None
                }
            }
        } else {
            None
        };
        let terrain = self.terrain_active().then(|| self.lidar_terrain());
        let atmo = self.layer(MapLayer::Atmosphere);
        RenderCfg {
            sky,
            terrain,
            sun_ridge: sun.filter(|_| atmo).and_then(|sun| {
                let basis = self.view_basis(1.0);
                globecraft_render::SunRidge::seen(&basis, sun, terrain, &self.tiles.cache)
            }),
            rel,
            grid: self.layer(MapLayer::Grid),
            grid_step,
            atmo,
            sun,
            lod_scale,
            night_lights: (self.layer(MapLayer::NightLights) && self.explorer.on_earth())
                .then(|| self.night_lights_edition()),
            stars: self
                .layer(MapLayer::Stars)
                .then(|| globecraft_core::celestial::CelestialFrame::at_unix(time).ok())
                .flatten()
                .map(|frame| match self.world_sky(time) {
                    Some(over) => frame.on_world(&over),
                    None => frame,
                }),
            // The sky layer draws space at full resolution behind the frame.
            sky_behind: true,
            clouds: self.frame_clouds(),
            // The Earth's seas: other worlds have none of them.
            glint: sun
                .filter(|_| self.explorer.on_earth())
                .and_then(|_| self.live.maps.water_map()),
            aurora: self.frame_aurora(),
            polar_day: self.polar_day(),
            map_texel_px: self.ctx.pixels_per_point(),
            ..RenderCfg::plain(prov)
        }
    }

    /// Under Earth Yesterday, the day it shows (the day before the app's,
    /// `user_data::day_before`), for the polar caps (`RenderCfg::polar_day`).
    pub(super) fn polar_day(&self) -> Option<u16> {
        self.command_state(
            "data.source",
            &serde_json::json!({"preset": super::ui::topics::YESTERDAY}),
        )
        .checked
        .then(|| {
            globecraft_data::tiles::source::daily_edition(
                self.scene_unix() - globecraft_core::time::DAY_SECS,
            )
        })
    }

    pub(super) fn request_render(
        &mut self,
        size: RenderSize,
        aspect: f64,
        presentation: u64,
        rect: egui::Rect,
        pixels_per_point: f32,
    ) {
        let basis = self.view_basis(aspect);
        let mut cfg = self.frame_config(size.width, size.height, size.lod_scale);
        let grid_step = cfg.grid_step;
        // While the camera moves the compare side renders at a lower resolution, so it
        // costs a quarter of the main frame; at rest it is full size.
        let scale = if size.lod_scale < 1.0 {
            COMPARE_MOTION_SCALE
        } else {
            1.0
        };
        // From afar the LiDAR view shows the global height map: on disk or asked for.
        if self.active_lidar_view().is_some() && self.earth_shown() {
            globecraft_data::tiles::global_heights::ensure_on(self.runtime.handle());
        }
        let compare = match (self.lidar_relief(), self.active_compare()) {
            (Some(lidar), _) => Some(globecraft_render::worker::CompareRelease {
                rel: globecraft_render::worker::CompareRelease::LIDAR_REL,
                scale,
                lidar: Some((lidar, self.lidar_view_terrain())),
            }),
            (None, Some(compare)) => Some(globecraft_render::worker::CompareRelease {
                rel: compare.index as u16,
                scale,
                lidar: None,
            }),
            (None, None) => None,
        };
        if compare.is_none() {
            self.wayback.compare_texture = None;
        }
        // The frame reaches below the screen where the roofs need it, sampled as
        // finely as the screen's part.
        let below = if compare.is_none() {
            self.roofs_below(&basis)
        } else {
            0.0
        };
        cfg.lod_scale *= (1.0 + below) as f32;
        let frame_height = ((size.height as f64 * (1.0 + below)).round() as usize).max(1);
        // The first moving frame after a still one does not wait for it: a still frame
        // of a tilted relief view takes a few hundred milliseconds, and a gesture that
        // began meanwhile caught up only after it (Julien, 2026-11-26).
        let still = size.lod_scale >= 1.0;
        let preempt = !still && self.frame.renderer.submitted_still;
        self.frame.renderer.submitted_still = still;
        let submit = |worker: &RenderWorker<PreparedFrame>, request| {
            if preempt {
                worker.submit_preempting(request);
            } else {
                worker.submit(request);
            }
        };
        let rasters = self.raster_jobs(rect, pixels_per_point);
        let rasters = self.frame.renderer.rasters.needed(rasters, &basis);
        submit(
            &self.frame.renderer.worker,
            RenderRequest {
                width: size.width,
                height: frame_height,
                cam: self.cam,
                basis: basis.extended_below(below),
                cfg,
                compare,
                presentation,
                aircraft: (self.layer(MapLayer::Flights) && self.explorer.on_earth())
                    .then(|| self.aircraft_input(basis, rect, self.cam.alt, pixels_per_point)),
                live_layers: (self.layer(MapLayer::Roads)
                    || self.layer(MapLayer::Buildings)
                    || self.layer(MapLayer::PointClouds)
                    || self.layer(MapLayer::Traffic)
                    || self.layer(MapLayer::Vessels)
                    || self.layer(MapLayer::Satellites)
                    || self.map_data_shown())
                .then(|| self.live_layer_input(basis, rect, self.cam, pixels_per_point)),
                rasters,
                overlays: Some(globecraft_render::overlays::OverlayInput {
                    view: globecraft_render::overlays::OverlayView {
                        basis,
                        rect,
                        altitude_km: self.cam.alt,
                        state_visible_max_km: self.settings.state_max_altitude_km,
                        grid_step_deg: self.layer(MapLayer::GridLabels).then_some(grid_step),
                        layers: self.overlay_layers(),
                        dashes: globecraft_render::overlays::BorderDashes::of(
                            &self.settings.map_style,
                        ),
                        ground: self.overlay_ground(),
                    },
                    data: self.borders.shown.clone(),
                    fading_out: self.borders.arrivals.fading_out(std::time::Instant::now()),
                    // The frame worker adds the frame's drawn ground.
                    depth: None,
                }),
            },
        );
    }

    pub(super) fn poll_render(&mut self, presentation: u64, ctx: &egui::Context) {
        let Some(frame) = self.frame.renderer.worker.take_completed(presentation) else {
            return;
        };
        // Moving relief frames follow their time (`view::next_motion_step`).
        let below = frame.request.basis.below();
        if frame.request.cfg.terrain.is_some()
            && f64::from(frame.request.cfg.lod_scale) / (1.0 + below) < 1.0
        {
            let took = std::time::Duration::from_micros(
                self.frame.renderer.render_us.load(Ordering::Relaxed),
            );
            self.frame.renderer.motion_step =
                globecraft_render::view::next_motion_step(self.frame.renderer.motion_step, took);
        }
        #[cfg(feature = "profiling")]
        globecraft_data::profiling::Span::elapsed(
            "frame.delivery",
            frame.submitted,
            globecraft_data::profiling::Values {
                width: frame.request.width,
                height: frame.request.height,
                ..Default::default()
            },
        );
        #[cfg(feature = "profiling")]
        let _upload = globecraft_data::profiling::Span::new("ui.texture_submit");
        let (w, h, buf) = (frame.request.width, frame.request.height, frame.pixels);

        let PreparedFrame {
            image: img,
            compare,
            overlays,
            fading_out,
            aircraft,
            live_layers,
            depth,
            rasters,
        } = frame.prepared;
        self.frame.renderer.displayed_depth = depth;
        self.frame.renderer.rasters.accept(ctx, rasters);
        if let Some(geometry) = live_layers {
            self.live.geometry.accept(geometry);
        }
        // Planes projected for this frame are shown with it even when a newer list
        // arrived meanwhile (every few seconds now): rejecting them left the planes
        // undrawn while the view moved, as nothing else matches a moving view.
        if let Some(geometry) = aircraft
            && geometry.view.map_scale == self.settings.map_scale
            && geometry.view.pixels_per_point == ctx.pixels_per_point()
        {
            self.live.aircraft_overlay.accept(geometry, now_unix());
        }
        if let Some(geometry) = overlays {
            self.borders.overlay_cache.accept(geometry);
        }
        self.borders.overlay_cache.accept_fading_out(fading_out);
        match compare {
            Some((image, rel)) => {
                let size = image.size;
                match &mut self.wayback.compare_texture {
                    Some((texture, shown)) if texture.size() == size => {
                        texture.set_partial([0, 0], image, egui::TextureOptions::LINEAR);
                        *shown = rel;
                    }
                    Some((texture, shown)) => {
                        texture.set(image, egui::TextureOptions::LINEAR);
                        *shown = rel;
                    }
                    None => {
                        let texture =
                            ctx.load_texture("globe-compare", image, egui::TextureOptions::LINEAR);
                        self.wayback.compare_texture = Some((texture, rel));
                    }
                }
            }
            None => self.wayback.compare_texture = None,
        }
        // A new frame of the view on screen (tiles arrived, or the view came to
        // rest) fades in over the picture it replaces instead of popping in (roadmap
        // 1.6). The two textures swap roles, so the old picture costs no upload.
        // A playing time replaces its frames as a moving camera does: faded, each one
        // trailed the last and the sun moved in jumps (user, 2026-11-19).
        let playing = self.time.speed() != 0.0;
        let same_place = same_view(
            self.frame.texture.is_some(),
            self.frame.renderer.displayed,
            self.frame.renderer.displayed_rect,
            frame.request.cam,
            frame.request.overlays.as_ref().map(|input| input.view.rect),
        );
        // A dragged timeline moves the sun between frames of the same view: faded in
        // over 250 ms, each frame trailed the last and the sun showed twice (Julien,
        // 2026-11-26 19:17: "chopped/double"), so it replaces the last one at once.
        let shown_sun = std::mem::replace(&mut self.frame.shown_sun, frame.request.cfg.sun);
        let sun_moved = shown_sun
            .zip(frame.request.cfg.sun)
            .is_some_and(|(shown, now)| shown.angle_between(now) > SUN_STEP_UNFADED.to_radians());
        // A pre-rendered tour keeps each frame as it is: a fade under way would be in it.
        let same_view = !playing && same_place && !sun_moved && self.places.prerender.is_none();
        let fading = self.frame.fade_from.is_some()
            && self
                .frame
                .fade_started
                .is_some_and(|started| started.elapsed() < self.frame.fade_length);
        if !playing {
            self.frame.playback_frames = None;
        }
        if playing && same_place {
            // While the time plays, each frame fades in over about the time until the
            // next one comes: the light and the sun move on between frames instead
            // of jumping a step each frame (user, 2026-11-24: "the sun's disc jumping
            // in the sky, day and night shading moving in steps"). Faded over 250 ms,
            // as at rest, each one trailed the last (user, 2026-11-19).
            let now = std::time::Instant::now();
            let interval = self.frame.playback_frames.map_or(
                PLAYBACK_FADE_FIRST.as_secs_f32(),
                |(last, mean)| {
                    mean + PLAYBACK_INTERVAL_WEIGHT
                        * (now.duration_since(last).as_secs_f32() - mean)
                },
            );
            self.frame.playback_frames = Some((now, interval));
            std::mem::swap(&mut self.frame.texture, &mut self.frame.fade_from);
            std::mem::swap(
                &mut self.frame.texture_screen,
                &mut self.frame.fade_from_screen,
            );
            self.frame.fade_started = Some(now);
            self.frame.fade_length = playback_fade(interval);
        } else if same_view && fading {
            // A fade under way goes on from the same picture toward this newer
            // one. Starting over from the half-shown picture showed the rest of it
            // at once: while relief and imagery loaded, a frame every tenth of a
            // second, each one popped in (user, 2026-11-16).
        } else if same_view {
            std::mem::swap(&mut self.frame.texture, &mut self.frame.fade_from);
            std::mem::swap(
                &mut self.frame.texture_screen,
                &mut self.frame.fade_from_screen,
            );
            self.frame.fade_started = Some(std::time::Instant::now());
            self.frame.fade_length = super::globe::FRAME_FADE;
        } else {
            self.frame.fade_started = None;
        }
        match &mut self.frame.texture {
            Some(t) if t.size() == [w, h] => {
                t.set_partial([0, 0], img, egui::TextureOptions::LINEAR)
            }
            Some(t) => t.set(img, egui::TextureOptions::LINEAR),
            None => {
                self.frame.texture =
                    Some(ctx.load_texture("globe", img, egui::TextureOptions::LINEAR))
            }
        }
        let screen = (1.0 / (1.0 + below)) as f32;
        self.frame.texture_screen = screen;
        if let Some(previous) = self.frame.image.replace(super::frame::Frame {
            width: w,
            height: h,
            pixels: Arc::new(buf),
            screen,
        }) && let Ok(previous) = Arc::try_unwrap(previous.pixels)
        {
            self.frame.renderer.worker.recycle(previous);
        }
        self.frame.renderer.waiting = frame.waiting;
        self.frame.renderer.required = frame.required;
        self.frame.renderer.retry_at = None;
        // Recheck dependencies even if a tile finished before frame publication.
        // Recheck dependencies even if a tile finished before frame publication.
        self.frame.wake.dependencies_may_have_changed();
        self.frame.renderer.displayed_rect =
            frame.request.overlays.as_ref().map(|input| input.view.rect);
        self.frame.renderer.displayed_ground = frame
            .request
            .overlays
            .as_ref()
            .map(|input| input.view.ground);
        self.frame.renderer.displayed_grid_step = frame
            .request
            .cfg
            .grid
            .then_some(frame.request.cfg.grid_step);
        self.frame.renderer.displayed_sky = frame.request.cfg.sky.is_some();
        let cfg = &frame.request.cfg;
        self.frame.renderer.displayed_sky_behind =
            cfg.sky_behind.then(|| super::sky_layer::SkyBehind {
                basis: frame.request.basis.screen(),
                backdrop: cfg.sky.clone(),
                stars: cfg.stars,
                air: globecraft_render::stars::AirLight::of(cfg),
            });
        self.frame.renderer.displayed_credits = frame
            .request
            .cfg
            .provider
            .attribution(globecraft_core::language::Lang::En)
            .to_string();
        if let Some(edition) = frame.request.cfg.night_lights {
            self.frame.renderer.displayed_credits.push_str("; ");
            self.frame
                .renderer
                .displayed_credits
                .push_str(&night_lights_credit(
                    edition,
                    globecraft_core::language::Lang::En,
                ));
        }
        if self.frame.renderer.displayed_sky {
            self.frame.renderer.displayed_credits.push_str("; ");
            self.frame
                .renderer
                .displayed_credits
                .push_str(globecraft_data::sky::CREDIT);
            self.frame
                .renderer
                .displayed_credits
                .push_str("; https://svs.gsfc.nasa.gov/4851/; GlobeCraft SDR derivative");
        }
        self.frame.renderer.displayed = Some((frame.request.cam, frame.request.basis.screen()));
        self.frame.renderer.displayed_view_key = Some((
            frame.request.presentation,
            f64::from(frame.request.cfg.lod_scale) / (1.0 + below) >= 1.0,
        ));
    }

    /// How far below the screen a frame of the view `basis` reaches (share of the
    /// screen's height): with buildings shown close by in a view tilted past the
    /// screen's lower edge, the ground under the roofs nearest that edge lies below
    /// it, and a roof shows the frame's picture of that ground. The lower the camera,
    /// the farther below it lies.
    fn roofs_below(&self, basis: &Basis) -> f64 {
        let shown = self.layer(MapLayer::Buildings)
            && self.explorer.on_earth()
            && self.cam.alt <= globecraft_data::buildings::MAX_ALTITUDE_KM
            // Below this tilt the point under the camera is on screen, and every block
            // leans away from it: toward the screen's edges, past its ground.
            && basis.tilt_deg > basis.half_tan().atan().to_degrees();
        if !shown {
            return 0.0;
        }
        let above_ground_m = (self.eye_height_km() - self.motion.ground_km).max(0.0)
            * globecraft_core::METERS_PER_KM;
        roof_ground_below(above_ground_m)
    }
}

/// How far below the screen the frame reaches for a camera `above_ground_m` over the
/// ground, in steps (`ROOF_GROUND_STEPS`): a frame of a new height on every step of a
/// zoom left the blocks behind the ground, as their pass waits for the frame's picture
/// at its new size (Julien, 2026-11-30).
fn roof_ground_below(above_ground_m: f64) -> f64 {
    let steps = (ROOF_GROUND_REACH_M / above_ground_m.max(1.0)).min(MAX_ROOF_GROUND_BELOW)
        * ROOF_GROUND_STEPS;
    // Less than half a step (higher than about 280 m) is not worth a taller frame.
    if steps < 0.5 {
        return 0.0;
    }
    steps.ceil() / ROOF_GROUND_STEPS
}

/// How far below the screen the ground under near roofs reaches, times the camera's
/// height above the ground (metres): a block about 20 m tall leans past its ground
/// by about 0.43 of its height over the camera's, as a share of the screen's height.
const ROOF_GROUND_REACH_M: f64 = 8.7;
/// The most a frame reaches below the screen for the roofs (share of the screen's
/// height): its cost grows with it, and blocks the camera is that close to fill
/// the view.
const MAX_ROOF_GROUND_BELOW: f64 = 0.5;
/// The steps of a frame's reach below the screen (a sixteenth of the screen's height).
const ROOF_GROUND_STEPS: f64 = 16.0;

/// The least the sun moves between two frames of a view for the newer one to replace
/// the older unfaded (degrees): a dragged timeline lands on whole minutes (0.25°); the
/// live time moves it this far in about 5 s, so tiles arriving still fade in.
const SUN_STEP_UNFADED: f64 = 0.02;

/// Two frames show the same view when their cameras and viewport rectangles match exactly.
/// While the time plays: the fade before the time between frames is known…
const PLAYBACK_FADE_FIRST: std::time::Duration = std::time::Duration::from_millis(30);
/// …how fast the running mean of that time follows it…
const PLAYBACK_INTERVAL_WEIGHT: f32 = 0.3;
/// …and the longest fade: with frames further apart than this (3D terrain, tilted),
/// a longer fade drags the light behind the time.
const PLAYBACK_FADE_MAX: std::time::Duration = std::time::Duration::from_millis(120);

/// How long a frame of a playing time fades in: the time between frames (seconds),
/// up to `PLAYBACK_FADE_MAX`.
fn playback_fade(interval_secs: f32) -> std::time::Duration {
    std::time::Duration::from_secs_f32(interval_secs.clamp(0.0, PLAYBACK_FADE_MAX.as_secs_f32()))
}

fn same_view(
    has_texture: bool,
    displayed: Option<(Cam, Basis)>,
    displayed_rect: Option<egui::Rect>,
    cam: Cam,
    rect: Option<egui::Rect>,
) -> bool {
    has_texture
        && displayed.is_some_and(|(displayed, _)| same_camera(displayed, cam))
        && displayed_rect.is_some_and(|displayed| Some(displayed) == rect)
}

/// Two frames show the same camera when every camera value matches exactly. The
/// look up counts too: without it, tilting past the horizon cross-faded each frame
/// over the last as if tiles had arrived, and the ground and the sun showed twice
/// (user, 2026-11-24).
fn same_camera(a: Cam, b: Cam) -> bool {
    [a.lat, a.lon, a.alt, a.heading, a.tilt, a.look_up]
        .iter()
        .zip([b.lat, b.lon, b.alt, b.heading, b.tilt, b.look_up])
        .all(|(x, y)| x.to_bits() == y.to_bits())
}

// Input must describe the same globe as the frame being presented.
fn displayed_basis(displayed: Option<(Cam, Basis)>, fallback: Basis) -> Basis {
    displayed.map_or(fallback, |(_, basis)| basis)
}

/// With `GLOBECRAFT_FRAME_TIMES` set: one log line per frame prepared after the globe
/// was drawn (its overlays first, then the rest), as the renderer logs relief frames.
fn log_prepare(request: &RenderRequest, overlays: std::time::Duration, whole: std::time::Duration) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("GLOBECRAFT_FRAME_TIMES").is_some()) {
        let [by_depth, by_line, off_frame, not_sure, heights] =
            globecraft_render::overlays::take_counts();
        globecraft_data::log_line!(
            "FRAME PREPARE {}x{}: overlays {:.1} ms, whole {:.1} ms; hidden-point tests by the drawn ground {by_depth}, by the line {by_line} ({off_frame} off the frame, {not_sure} not sure); {heights} height lookups",
            request.width,
            request.height,
            overlays.as_secs_f64() * 1000.0,
            whole.as_secs_f64() * 1000.0
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zoom changes the frame's height only at a few altitudes, and never below
    /// what the roofs need.
    #[test]
    fn the_reach_below_the_screen_changes_in_steps() {
        let sixteenths: std::collections::BTreeSet<u64> = (10..=2000)
            .map(|metres| (roof_ground_below(f64::from(metres)) * 16.0) as u64)
            .collect();
        assert_eq!(
            sixteenths.into_iter().collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 5, 6, 7, 8]
        );
        assert_eq!(roof_ground_below(300.0), 0.0);
        for metres in [10.0, 40.0, 131.0, 270.0] {
            let reach = roof_ground_below(metres);
            assert!(reach >= (ROOF_GROUND_REACH_M / metres).min(MAX_ROOF_GROUND_BELOW));
            assert!(reach <= MAX_ROOF_GROUND_BELOW);
        }
    }
    #[test]
    fn picking_tracks_displayed_camera_while_new_view_is_pending() {
        let shown = Cam {
            lat: 20.0,
            lon: 30.0,
            heading: 0.0,
            alt: 14000.0,
            tilt: 0.0,
            look_up: 0.0,
        };
        let requested = Cam { lon: 90.0, ..shown };
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let shown_basis = shown.basis(4.0 / 3.0);
        let requested_basis =
            requested.basis_for_model(4.0 / 3.0, globecraft_core::earth_model::EarthModel::Wgs84);
        assert!(displayed_basis(Some((shown, shown_basis)), requested_basis) == shown_basis);
        let pick = displayed_basis(Some((shown, shown_basis)), requested_basis)
            .pick(rect, rect.center())
            .unwrap();
        assert!((pick.0 - shown.lat).abs() < 1e-8);
        assert!((pick.1 - shown.lon).abs() < 1e-8);
        assert_eq!(
            displayed_basis(None, requested_basis).pick(rect, rect.center()),
            requested_basis.pick(rect, rect.center())
        );
    }

    #[test]
    fn a_playing_time_fades_each_frame_over_the_time_between_frames() {
        let ms = |secs: f32| playback_fade(secs).as_secs_f64() * 1e3;
        assert!((ms(0.022) - 22.0).abs() < 0.01);
        assert!((ms(0.4) - PLAYBACK_FADE_MAX.as_secs_f64() * 1e3).abs() < 0.01);
        assert_eq!(ms(-1.0), 0.0);
    }

    #[test]
    fn crossfade_requires_the_same_camera_and_viewport_rect() {
        let shown = Cam {
            lat: 20.0,
            lon: 30.0,
            heading: 0.0,
            alt: 14000.0,
            tilt: 0.0,
            look_up: 0.0,
        };
        let basis = shown.basis(4.0 / 3.0);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        assert!(same_view(
            true,
            Some((shown, basis)),
            Some(rect),
            shown,
            Some(rect)
        ));
        let resized = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));
        assert!(!same_view(
            true,
            Some((shown, basis)),
            Some(rect),
            shown,
            Some(resized)
        ));
        assert!(!same_view(
            true,
            Some((Cam { lon: 31.0, ..shown }, basis)),
            Some(rect),
            shown,
            Some(rect)
        ));
        assert!(!same_view(
            true,
            Some((
                Cam {
                    look_up: 12.0,
                    ..shown
                },
                basis
            )),
            Some(rect),
            shown,
            Some(rect)
        ));
        assert!(!same_view(
            false,
            Some((shown, basis)),
            Some(rect),
            shown,
            Some(rect)
        ));
    }
}
