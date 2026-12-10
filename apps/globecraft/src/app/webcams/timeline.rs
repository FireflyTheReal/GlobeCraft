//! A camera's archive in the large view: the day shown (for services that keep days),
//! its pictures, and the past picture picked on the timeline. The pictures around the
//! one picked are fetched ahead (more of them in the direction the timeline moves), so
//! moving through time or playing it shows each at once.
use super::shown::{PictureSlot, Shown};
use eframe::egui;
use globecraft_data::webcams::{ArchiveKind, Frame, PictureAsk, Webcam, WebcamArchive};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// The furthest back the day buttons go.
const MAX_DAYS_BACK: u32 = 3_650;
/// Pictures fetched ahead of the one picked in the direction the timeline moves, and
/// behind it.
const PRELOAD_AHEAD: usize = 8;
const PRELOAD_BEHIND: usize = 3;
/// Pictures fetched at once.
const PRELOAD_PARALLEL: usize = 3;
/// The GPU memory the fetched pictures may take; the ones furthest from the picked
/// one go first (bytes).
const MAX_KEPT_BYTES: usize = 512 * 1024 * 1024;
/// How long each picture shows while the timeline plays.
const PLAY_STEP: Duration = Duration::from_millis(250);

#[derive(Default)]
pub(super) struct ArchiveView {
    /// Days before today (0: today).
    days_back: u32,
    listing: Option<WebcamArchive>,
    frames: Option<Result<Vec<Frame>, String>>,
    /// The frame picked (`None`: the present picture).
    at: Option<usize>,
    /// The frame shown last, kept on screen while the picked one loads.
    shown_at: Option<usize>,
    /// The pictures fetched (or coming), by frame.
    kept: BTreeMap<usize, PictureSlot>,
    /// The timeline moves back in time (towards earlier frames).
    backwards: bool,
    /// While it plays: when the next frame is due.
    playing: Option<Instant>,
}

/// What the large view shows of the archive.
pub(super) struct Timeline<'a> {
    pub(super) kind: ArchiveKind,
    pub(super) days_back: u32,
    /// `None` while the day's list is loading.
    pub(super) frames: Option<&'a Result<Vec<Frame>, String>>,
    pub(super) at: Option<usize>,
    pub(super) loading_picture: bool,
    pub(super) playing: bool,
    /// How many of the day's pictures have been fetched.
    pub(super) kept: usize,
}

impl ArchiveView {
    pub(super) fn receive(&mut self, ctx: &egui::Context) {
        if let Some(frames) = self.listing.as_ref().and_then(WebcamArchive::take) {
            self.listing = None;
            self.frames = Some(frames.map_err(|error| error.to_string()));
        }
        for (index, slot) in &mut self.kept {
            slot.receive(ctx, &format!("webcam-past-{index}"));
        }
        if let Some(at) = self.at
            && self.kept.get(&at).and_then(PictureSlot::picture).is_some()
        {
            self.shown_at = Some(at);
        }
    }

    /// Starts listing the day shown when it is not listed yet; fetches the pictures
    /// around the one picked; steps the timeline while it plays. Called every frame
    /// while the large view is open.
    pub(super) fn list_when_needed(
        &mut self,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        ctx: &egui::Context,
        camera: &Webcam,
        view: usize,
    ) {
        if ArchiveKind::of(camera) == ArchiveKind::None {
            return;
        }
        if self.listing.is_none() && self.frames.is_none() {
            let repaint = ctx.clone();
            self.listing = Some(WebcamArchive::start(
                runtime,
                camera,
                view,
                self.days_back,
                move || repaint.request_repaint(),
            ));
        }
        self.play(runtime, ctx, camera);
        self.preload(runtime, ctx, camera);
    }

    fn frame_count(&self) -> usize {
        self.frames
            .as_ref()
            .and_then(|frames| frames.as_ref().ok())
            .map_or(0, Vec::len)
    }

    /// Fetches the next pictures wanted: around the one picked (from the present: the
    /// latest ones), ahead in the direction the timeline moves first.
    fn preload(
        &mut self,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        ctx: &egui::Context,
        camera: &Webcam,
    ) {
        let count = self.frame_count();
        if count == 0 {
            return;
        }
        let at = self.at.unwrap_or(count);
        let (ahead, behind) = if self.backwards || self.at.is_none() {
            (PRELOAD_BEHIND, PRELOAD_AHEAD)
        } else {
            (PRELOAD_AHEAD, PRELOAD_BEHIND)
        };
        // The picked one, then alternately later and earlier ones.
        let wanted = std::iter::once(at)
            .chain((1..=ahead.max(behind)).flat_map(|step| {
                {
                    let later = (step <= ahead).then(|| at + step);
                    let earlier = (step <= behind).then(|| at.checked_sub(step)).flatten();
                    if self.backwards || self.at.is_none() {
                        [earlier, later]
                    } else {
                        [later, earlier]
                    }
                }
                .into_iter()
                .flatten()
            }))
            .filter(|index| *index < count);
        let mut loading = self.kept.values().filter(|slot| slot.loading()).count();
        for index in wanted {
            if loading >= PRELOAD_PARALLEL {
                break;
            }
            if self.kept.contains_key(&index) {
                continue;
            }
            let Some(frame) = self
                .frames
                .as_ref()
                .and_then(|frames| frames.as_ref().ok()?.get(index))
            else {
                continue;
            };
            let mut slot = PictureSlot::default();
            slot.ask(
                runtime,
                ctx,
                camera,
                PictureAsk::Past(frame.address.clone()),
            );
            self.kept.insert(index, slot);
            loading += 1;
        }
        // Too much on the GPU: the pictures furthest from the picked one go.
        let mut bytes: usize = self
            .kept
            .values()
            .filter_map(PictureSlot::picture)
            .map(Shown::bytes)
            .sum();
        while bytes > MAX_KEPT_BYTES {
            let Some(furthest) = self
                .kept
                .keys()
                .copied()
                .filter(|index| Some(*index) != self.shown_at)
                .max_by_key(|index| index.abs_diff(at))
            else {
                break;
            };
            if let Some(slot) = self.kept.remove(&furthest) {
                bytes -= slot.picture().map_or(0, Shown::bytes);
            }
        }
    }

    /// Steps to the next frame while playing, once it is due and fetched; stops at
    /// the present.
    fn play(
        &mut self,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        ctx: &egui::Context,
        camera: &Webcam,
    ) {
        let Some(due) = self.playing else {
            return;
        };
        let now = Instant::now();
        if now < due {
            ctx.request_repaint_after(due - now);
            return;
        }
        let count = self.frame_count();
        let next = self.at.map_or(0, |at| at + 1);
        if next >= count {
            self.playing = None;
            self.pick(runtime, ctx, camera, None);
            return;
        }
        if self
            .kept
            .get(&next)
            .and_then(PictureSlot::picture)
            .is_some()
        {
            self.pick(runtime, ctx, camera, Some(next));
            self.playing = Some(now + PLAY_STEP);
        }
        ctx.request_repaint_after(PLAY_STEP);
    }

    /// Plays the timeline from the frame picked (from the day's start at the present),
    /// or stops it.
    pub(super) fn set_playing(&mut self, on: bool) {
        self.playing = on.then(Instant::now);
        if on {
            self.backwards = false;
            if self.at.is_none() {
                // From the start of the day.
                self.at = (self.frame_count() > 0).then_some(0);
            }
        }
    }

    /// Another day: `step` days later (positive) or earlier; back to the present.
    pub(super) fn step_day(&mut self, step: i32) {
        let days_back =
            (i64::from(self.days_back) - i64::from(step)).clamp(0, i64::from(MAX_DAYS_BACK));
        self.days_back = days_back as u32;
        (self.listing, self.frames, self.at, self.shown_at) = (None, None, None, None);
        self.kept.clear();
        self.playing = None;
    }

    /// Picks frame `at` (`None`: the present): shown at once when it was fetched ahead.
    pub(super) fn pick(
        &mut self,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        ctx: &egui::Context,
        camera: &Webcam,
        at: Option<usize>,
    ) {
        if let (Some(from), Some(to)) = (self.at.or(Some(self.frame_count())), at) {
            self.backwards = to < from;
        }
        self.at = at;
        let Some(at) = at else {
            self.shown_at = None;
            return;
        };
        if !self.kept.contains_key(&at)
            && let Some(frame) = self
                .frames
                .as_ref()
                .and_then(|frames| frames.as_ref().ok()?.get(at))
        {
            let mut slot = PictureSlot::default();
            slot.ask(
                runtime,
                ctx,
                camera,
                PictureAsk::Past(frame.address.clone()),
            );
            self.kept.insert(at, slot);
        }
    }

    /// The past picture picked, or while it loads the one shown before.
    pub(super) fn past_picture(&self) -> Option<&Shown> {
        self.at?;
        let picked = self.at.and_then(|at| self.kept.get(&at)?.picture());
        picked.or_else(|| self.kept.get(&self.shown_at?)?.picture())
    }

    /// What the large view shows of `camera`'s archive.
    pub(super) fn timeline(&self, camera: &Webcam) -> Timeline<'_> {
        Timeline {
            kind: ArchiveKind::of(camera),
            days_back: self.days_back,
            frames: self.frames.as_ref(),
            at: self.at,
            loading_picture: self
                .at
                .and_then(|at| self.kept.get(&at))
                .is_some_and(PictureSlot::loading),
            playing: self.playing.is_some(),
            kept: self
                .kept
                .values()
                .filter(|slot| slot.picture().is_some())
                .count(),
        }
    }
}
