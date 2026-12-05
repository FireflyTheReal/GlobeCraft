//! A camera's archive in the large view: the day shown (for services that keep days),
//! its pictures, and the past picture picked on the timeline.
use super::shown::{PictureSlot, Shown};
use eframe::egui;
use globecraft_data::webcams::{ArchiveKind, Frame, PictureAsk, Webcam, WebcamArchive};

/// The furthest back the day buttons go.
const MAX_DAYS_BACK: u32 = 3_650;

#[derive(Default)]
pub(super) struct ArchiveView {
    /// Days before today (0: today).
    days_back: u32,
    listing: Option<WebcamArchive>,
    frames: Option<Result<Vec<Frame>, String>>,
    /// The frame picked (`None`: the present picture).
    at: Option<usize>,
    past: PictureSlot,
}

/// What the large view shows of the archive.
pub(super) struct Timeline<'a> {
    pub(super) kind: ArchiveKind,
    pub(super) days_back: u32,
    /// `None` while the day's list is loading.
    pub(super) frames: Option<&'a Result<Vec<Frame>, String>>,
    pub(super) at: Option<usize>,
    pub(super) loading_picture: bool,
}

impl ArchiveView {
    pub(super) fn receive(&mut self, ctx: &egui::Context) {
        if let Some(frames) = self.listing.as_ref().and_then(WebcamArchive::take) {
            self.listing = None;
            self.frames = Some(frames.map_err(|error| error.to_string()));
        }
        self.past.receive(ctx, "webcam-past");
    }

    /// Starts listing the day shown when it is not listed yet.
    pub(super) fn list_when_needed(
        &mut self,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        ctx: &egui::Context,
        camera: &Webcam,
        view: usize,
    ) {
        if ArchiveKind::of(camera) == ArchiveKind::None
            || self.listing.is_some()
            || self.frames.is_some()
        {
            return;
        }
        let ctx = ctx.clone();
        self.listing = Some(WebcamArchive::start(
            runtime,
            camera,
            view,
            self.days_back,
            move || ctx.request_repaint(),
        ));
    }

    /// Another day: `step` days later (positive) or earlier; back to the present.
    pub(super) fn step_day(&mut self, step: i32) {
        let days_back =
            (i64::from(self.days_back) - i64::from(step)).clamp(0, i64::from(MAX_DAYS_BACK));
        self.days_back = days_back as u32;
        (self.listing, self.frames, self.at) = (None, None, None);
        self.past = PictureSlot::default();
    }

    /// Picks frame `at` (`None`: the present).
    pub(super) fn pick(
        &mut self,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        ctx: &egui::Context,
        camera: &Webcam,
        at: Option<usize>,
    ) {
        self.at = at;
        let frame = at.and_then(|at| self.frames.as_ref()?.as_ref().ok()?.get(at));
        match frame {
            Some(frame) => {
                let ask = PictureAsk::Past(frame.address.clone());
                self.past.ask(runtime, ctx, camera, ask);
            }
            None => self.past = PictureSlot::default(),
        }
    }

    /// The past picture picked, once it arrived.
    pub(super) fn past_picture(&self) -> Option<&Shown> {
        self.at?;
        self.past.picture()
    }

    /// What the large view shows of `camera`'s archive.
    pub(super) fn timeline(&self, camera: &Webcam) -> Timeline<'_> {
        Timeline {
            kind: ArchiveKind::of(camera),
            days_back: self.days_back,
            frames: self.frames.as_ref(),
            at: self.at,
            loading_picture: self.past.loading(),
        }
    }
}
