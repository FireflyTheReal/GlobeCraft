//! The pictures laid over the globe from the ground (`globecraft_render::screen_raster`):
//! the rain radar, the temperature's, pressure's and precipitation's colours, the
//! user's web maps and pictures on the ground. Each frame asks for them for its own
//! view and they arrive with it, projected on the frame worker; only their data
//! changing in a view at rest projects them on their own thread. The interface's
//! thread only uploads and draws them (audit 2026-12-01: every moving frame projected
//! them there).
use super::App;
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle};
use globecraft_core::camera::Basis;
use globecraft_core::layers::MapLayer;
use globecraft_render::screen_raster::{RasterData, RasterJob, RasterWorker, ScreenRaster};
use globecraft_render::surface_weather::{
    ZERO_CELSIUS_K, field_sample, opaque, precipitation_colour, pressure_colour, temperature_colour,
};
use std::collections::HashMap;

/// The pictures are as fine as the globe's frame (its pixels per screen pixel, the
/// resolution settings), between these widths (pixels).
const MIN_WIDTH_PX: usize = 120;
const MAX_WIDTH_PX: usize = 4096;
/// How much of the imagery shows through the temperature's and the pressure's colour.
const TEMPERATURE_ALPHA: f32 = 0.5;
const PRESSURE_ALPHA: f32 = 0.45;
/// The precipitation's own scale holds its opacity.
const PRECIPITATION_ALPHA: f32 = 1.0;

/// A picture on screen: what it shows (its pixels are in the texture).
struct Shown {
    raster: ScreenRaster,
    texture: TextureHandle,
}

/// The pictures shown, and the projection asked for while their data changed in a
/// view at rest.
pub(super) struct ScreenRasters {
    shown: HashMap<&'static str, Shown>,
    worker: RasterWorker,
    asked: Option<(Vec<RasterJob>, Basis)>,
}

impl ScreenRasters {
    pub(super) fn new(ctx: egui::Context) -> Self {
        Self {
            shown: HashMap::new(),
            worker: RasterWorker::new(move || ctx.request_repaint())
                .expect("start screen-raster projection"),
            asked: None,
        }
    }

    /// Shows the pictures projected with a frame of their view.
    pub(super) fn accept(&mut self, ctx: &egui::Context, rasters: Vec<ScreenRaster>) {
        for mut raster in rasters {
            let rgba = std::mem::take(&mut raster.rgba);
            let image = ColorImage::from_rgba_unmultiplied([raster.width, raster.height], &rgba);
            let mut slot = self.shown.remove(raster.name).map(|shown| shown.texture);
            super::textures::show(&mut slot, ctx, raster.name, image);
            if let Some(texture) = slot {
                self.shown.insert(raster.name, Shown { raster, texture });
            }
        }
    }

    /// The jobs a frame of the view `basis` must bring: not those whose very picture
    /// is shown (a frame of a view at rest is drawn again for every tile that
    /// arrives).
    pub(super) fn needed(&self, jobs: Vec<RasterJob>, basis: &Basis) -> Vec<RasterJob> {
        jobs.into_iter()
            .filter(|job| {
                self.shown
                    .get(job.name)
                    .is_none_or(|shown| !job.made(&shown.raster, basis))
            })
            .collect()
    }

    /// Draws `jobs`' pictures of the view `basis` in their order, and asks for those
    /// whose data changed: until they come, the last picture of the same view
    /// stays.
    pub(super) fn paint(&mut self, painter: &egui::Painter, basis: &Basis, jobs: &[RasterJob]) {
        if let Some(done) = self.worker.take_completed() {
            // Only what still shows the current data of this view: a frame may have
            // brought newer since.
            let current: Vec<ScreenRaster> = done
                .into_iter()
                .filter(|raster| jobs.iter().any(|job| job.shown_by(raster, basis)))
                .collect();
            self.accept(painter.ctx(), current);
        }
        // A layer turned off lets its texture go.
        self.shown
            .retain(|name, _| jobs.iter().any(|job| job.name == *name));
        let stale: Vec<RasterJob> = jobs
            .iter()
            .filter(|job| {
                self.shown
                    .get(job.name)
                    .is_none_or(|shown| !job.shown_by(&shown.raster, basis))
            })
            .cloned()
            .collect();
        let asked_already = self.asked.as_ref().is_some_and(|(asked, asked_basis)| {
            asked_basis == basis
                && asked.len() == stale.len()
                && asked
                    .iter()
                    .zip(&stale)
                    .all(|(a, b)| a.name == b.name && a.rect == b.rect && a.data == b.data)
        });
        if stale.is_empty() {
            self.asked = None;
        } else if !asked_already {
            self.worker.submit(stale.clone(), *basis);
            self.asked = Some((stale, *basis));
        }
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        for job in jobs {
            // Drawn over the screen's area of the frame, stretched with it while the
            // window is resized.
            if let Some(shown) = self.shown.get(job.name)
                && shown.raster.basis == *basis
            {
                painter.image(shown.texture.id(), job.rect, whole, Color32::WHITE);
            }
        }
    }
}

/// A picture's size over `rect` at `scale` of the screen's `pixels_per_point`.
fn raster_size(rect: Rect, pixels_per_point: f32, scale: f32) -> (usize, usize) {
    let width =
        ((rect.width() * pixels_per_point * scale) as usize).clamp(MIN_WIDTH_PX, MAX_WIDTH_PX);
    let height =
        ((width as f32 * rect.height() / rect.width().max(1.0)) as usize).clamp(1, MAX_WIDTH_PX);
    (width, height)
}

impl App {
    /// The pictures over the globe in `rect`, bottom to top, as finely as the frame
    /// last asked for (`FrameState::raster_scale`).
    pub(super) fn raster_jobs(&mut self, rect: Rect, pixels_per_point: f32) -> Vec<RasterJob> {
        let (width, height) = raster_size(rect, pixels_per_point, self.frame.raster_scale);
        let job = |name, data, sample| RasterJob {
            name,
            rect,
            width,
            height,
            data,
            sample,
        };
        let mut jobs = Vec::new();
        if self.flat_earth.open {
            return jobs;
        }
        self.ask_for_place_icons();
        self.ask_for_screen_pictures();
        // Of all these only the user's own pictures lie on other worlds.
        if !self.explorer.on_earth() {
            let own = self.ground_overlay_sample();
            jobs.extend(own.map(|(data, sample)| job("ground-overlays", data, sample)));
            return jobs;
        }
        let opacity = self.settings.layers.opacity;
        if self.layer(MapLayer::Radar)
            && let Some(radar) = self.live.maps.radar()
        {
            // The radar has its last two hours: dimmed at another time.
            let opacity = opacity.get(MapLayer::Radar) * self.time_dim(MapLayer::Radar);
            jobs.push(job(
                "live-weather-radar",
                RasterData::default()
                    .hold(radar.clone())
                    .setting(opacity.to_bits().into()),
                globecraft_render::weather::radar_sample(radar.clone(), opacity),
            ));
        }
        let unix = self.scene_unix();
        // Under the wind's trails, its speed in colour (as earth.nullschool.net).
        if self.layer(MapLayer::Wind)
            && !self.flat_earth.open
            && let Some(field) = self.live.wind.field(unix)
        {
            let alpha = super::wind::SPEED_MAP_ALPHA * opacity.get(MapLayer::Wind);
            let strength = self.settings.layers.wind_height.strength();
            jobs.push(job(
                "wind-speed",
                RasterData::default()
                    .hold(field.clone())
                    .setting(alpha.to_bits().into()),
                globecraft_render::wind::speed_sample(
                    field,
                    move |speed| super::wind::wind_colour(speed / strength),
                    alpha,
                ),
            ));
        }
        if self.layer(MapLayer::Temperature)
            && let Some(field) = self.live.temperature.field(unix)
        {
            jobs.push(job(
                "surface-temperature",
                RasterData::default().hold(field.clone()),
                field_sample(
                    field,
                    |field| &field.0,
                    |kelvin| opaque(temperature_colour(kelvin - ZERO_CELSIUS_K)),
                    TEMPERATURE_ALPHA,
                ),
            ));
        }
        if let Some(smooth) = self.pressure_field() {
            jobs.push(job(
                "surface-pressure",
                RasterData::default().hold(smooth.clone()),
                field_sample(
                    smooth,
                    |field| field,
                    |pa| opaque(pressure_colour(pa)),
                    PRESSURE_ALPHA,
                ),
            ));
        }
        if self.layer(MapLayer::Precipitation)
            && let Some(field) = self.live.precipitation.field(unix)
        {
            jobs.push(job(
                "surface-precipitation",
                RasterData::default().hold(field.clone()),
                field_sample(
                    field,
                    |field| &field.0,
                    precipitation_colour,
                    PRECIPITATION_ALPHA,
                ),
            ));
        }
        if let Some((data, sample)) = self.user_layers.raster_sample(&self.settings.user_layers) {
            jobs.push(job("user-web-maps", data, sample));
        }
        if let Some((data, sample)) = self.viewshed_sample() {
            jobs.push(job("viewshed", data, sample));
        }
        if let Some((data, sample)) = self.ground_overlay_sample() {
            jobs.push(job("ground-overlays", data, sample));
        }
        jobs
    }

    /// Draws the pictures over the displayed frame's view.
    pub(super) fn paint_screen_rasters(
        &mut self,
        painter: &egui::Painter,
        basis: &Basis,
        rect: Rect,
    ) {
        let jobs = self.raster_jobs(rect, painter.ctx().pixels_per_point());
        self.frame.renderer.rasters.paint(painter, basis, &jobs);
    }
}
