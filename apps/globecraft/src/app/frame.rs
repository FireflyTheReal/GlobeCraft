//! The displayed frame (roadmap 10.2: one of the feature states split out of `App`).
use super::{render_wake, rendering, still_shot, ui};
use eframe::egui;
use std::{sync::Arc, time::Instant};

/// The globe's picture: the renderer, the frame on screen and the one it fades
/// from, and what decides when the next one is asked for.
pub(super) struct FrameState {
    pub(super) renderer: rendering::Renderer,
    pub(super) texture: Option<egui::TextureHandle>,
    /// The share of `texture`'s rows the screen shows: below one where its view
    /// reaches below the screen (`Basis::extended_below`).
    pub(super) texture_screen: f32,
    /// The globe's frame's pixels per screen pixel as last asked for (the
    /// resolution settings, at rest or moving): the data layers drawn over it are
    /// projected as finely (Julien, 2026-11-30: "everything should be tied
    /// together").
    pub(super) raster_scale: f32,
    /// The picture shown before the current one, while the current one fades in over
    /// it (a new frame of the same view: tiles arrived, or the view came to rest).
    pub(super) fade_from: Option<egui::TextureHandle>,
    /// The share of `fade_from`'s rows the screen shows.
    pub(super) fade_from_screen: f32,
    pub(super) fade_started: Option<Instant>,
    /// How long the fade under way lasts: `globe::FRAME_FADE`, or while the time plays
    /// about the time between frames (`playback_fade`).
    pub(super) fade_length: std::time::Duration,
    /// While the time plays: when the last frame came, and the time between frames
    /// (a running mean, seconds).
    pub(super) playback_frames: Option<(Instant, f32)>,
    /// The sun of the frame on screen (`RenderCfg::sun`): a frame whose sun moved
    /// while the time does not play (a dragged timeline) replaces it unfaded.
    pub(super) shown_sun: Option<glam::DVec3>,
    /// Space behind the frame, at the screen's full resolution.
    pub(super) sky_layer: super::sky_layer::SkyLayer,
    /// The frame on screen as pixels.
    pub(super) image: Option<Frame>,
    /// The state key of the view the last frame was asked for; 0 asks for a new one.
    pub(super) last_state: u64,
    /// The view's presentation key this pass (`RasterView::keys`).
    pub(super) view_key: u64,
    pub(super) wake: render_wake::RenderWakeup,
    pub(super) last_render: Instant,
    /// The last move the user made (`App::touch_by_user`).
    pub(super) last_input: Instant,
    /// The Poster dialog's fields while it is open (E10).
    pub(super) poster_draft: Option<super::poster::PosterDraft>,
    pub(super) last_interact: Instant,
    /// The globe's size last frame: a pane dragged wider or narrower renders like a
    /// moving camera, so the view follows the edge at once.
    pub(super) last_viewport: egui::Vec2,
    /// The globe's area on screen last frame, whatever size was rendered.
    pub(super) last_globe_size: egui::Vec2,
    /// The side pane slides open or shut, or its edge is dragged, this frame
    /// (`ui::panes`): the globe renders at the width it has with the pane shut.
    pub(super) pane_moving: bool,
    /// When the globe's size last changed other than by the side pane (the window
    /// resized): frames are rendered only while the one shown leaves the globe's
    /// area uncovered, as wide as the screen (`App::globe_view`).
    pub(super) window_resized_at: Option<Instant>,
    pub(super) scale_bar: globecraft_render::scale_bar::ScaleBarCache,
    /// Where the credits and the scale bar stood last: names keep clear of them.
    pub(super) margins: globecraft_render::overlays::PlacedLabels,
    /// A high-quality screenshot rendering in the background.
    pub(super) still_shot: Option<still_shot::StillShot>,
    /// A Normal screenshot waiting to capture the screen.
    pub(super) capture: Option<still_shot::ScreenCapture>,
    /// The streaming diagnostics overlay shows (`ui.tileDiagnostics`; not saved).
    pub(super) diagnostics: bool,
    pub(super) download_meter: ui::tile_diagnostics::DownloadMeter,
    pub(super) download_log: DownloadLog,
}

/// A drawn frame: RGBA pixels, row by row.
pub(super) struct Frame {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) pixels: Arc<Vec<u8>>,
    /// The share of its rows the screen shows (its upper ones): below one where its
    /// view reaches below the screen (`Basis::extended_below`).
    pub(super) screen: f32,
}

impl Frame {
    /// The rows the screen shows.
    pub(super) fn screen_height(&self) -> usize {
        ((self.height as f32 * self.screen).round() as usize).clamp(1, self.height.max(1))
    }
}

/// When the download totals were last written to the run log, and what they were.
pub(super) struct DownloadLog {
    pub(super) at: Instant,
    pub(super) bytes: u64,
}

impl FrameState {
    pub(super) fn new(renderer: rendering::Renderer) -> Self {
        Self {
            renderer,
            texture: None,
            texture_screen: 1.0,
            fade_from: None,
            fade_from_screen: 1.0,
            raster_scale: 1.0,
            fade_started: None,
            fade_length: super::globe::FRAME_FADE,
            playback_frames: None,
            shown_sun: None,
            sky_layer: Default::default(),
            image: None,
            last_state: 0,
            wake: render_wake::RenderWakeup::default(),
            last_render: Instant::now(),
            last_interact: Instant::now(),
            last_input: Instant::now(),
            poster_draft: None,
            view_key: 0,
            last_viewport: egui::Vec2::ZERO,
            last_globe_size: egui::Vec2::ZERO,
            pane_moving: false,
            window_resized_at: None,
            scale_bar: Default::default(),
            margins: Default::default(),
            still_shot: None,
            capture: None,
            diagnostics: false,
            download_meter: Default::default(),
            download_log: DownloadLog {
                at: Instant::now(),
                bytes: 0,
            },
        }
    }
}
