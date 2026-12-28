//! When relief frames walk on the GPU and when the CPU draws them: each frame's time,
//! set against the other way's at the same size.
use super::*;

/// Relief frames logged as with `GLOBECRAFT_FRAME_TIMES` (`log_frame_times`).
pub(super) static FRAME_TIMES: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Whether the GPU's relief walk (`gpu::relief`) makes relief frames faster here:
/// it costs the GPU what it saves the CPU, and only the hardware and the view say
/// which is more. The walk's frames cost about the same whatever the view, the CPU's
/// change with it: on a PowerVR phone at 270×601 the walk's frames took 35–60 ms
/// everywhere, the CPU's 11–22 ms over flat land and 73–224 ms over tilted mountains
/// (2026-11-26; a rule that turned the walk off for good after flat checks left the
/// mountains at 5–9 frames a second). So the last frame with the walk stands for its
/// cost at that size, and the CPU marches alone only while it beats that: every
/// `RELIEF_CHECK_EVERY`th frame tries the CPU (the third relief frame first), and once
/// it is faster the CPU draws until one of its frames is slower than the walk's, after
/// which the next walks; every `RELIEF_CHECK_EVERY`th it also tries the walk, unless
/// that took `RELIEF_DECISIVE_WIN` times the CPU's time (a software adapter, ten
/// times the CPU's whole frame, 2026-11-23, stays with the CPU). A walk that ran but
/// did not help counts with the CPU's frame after it: that is what trying it cost. The first walked frame is never timed: it
/// carries the walk's setup (its pipelines, Metal compiling them after a fresh build,
/// the self-check, the first tiles; 1238 against 580 ms per megapixel on an M1 once
/// turned the walk off for a session, 2026-11-24). Frames are only set against frames
/// of their size (a motion frame and a sharp one): a frame's fixed costs weigh more
/// per pixel in a small one. Where the walk wins `RELIEF_SETTLED_WINS` checks in a row
/// clearly (the CPU taking `RELIEF_CLEAR_WIN` times as long or longer), or one by
/// `RELIEF_DECISIVE_WIN`, the checks stop: on an M1 a check frame took 4–6 times as
/// long (about 0.6–1 s at 1920×1200 against 0.14–0.18 s), a hitch every 20 relief
/// frames (2026-11-24).
#[cfg(feature = "gpu")]
#[derive(Default)]
pub(super) struct ReliefTiming {
    frames: u32,
    /// Frames drawn with the walk.
    walked: u32,
    /// The last frame with the walk at each recent size: its pixels, seconds per
    /// megapixel, and whether that walk failed (did not help: the CPU drew after it)
    /// (at most `TIMED_SIZES`).
    walk_costs: Vec<(usize, f64, bool)>,
    wins: u32,
    /// The walk won clearly often enough: no more frames without it.
    settled: bool,
    /// The CPU marches alone for now.
    cpu_for_now: bool,
    /// While `cpu_for_now`: its last frame's pixels and seconds per megapixel.
    last_cpu: Option<(usize, f64)>,
}
/// Frame sizes whose walk costs are kept: the motion and the sharp frame's, and a
/// window's last few sizes.
#[cfg(feature = "gpu")]
pub(super) const TIMED_SIZES: usize = 4;
#[cfg(feature = "gpu")]
pub(super) const RELIEF_CHECK_EVERY: u32 = 20;

/// With `GLOBECRAFT_FRAME_TIMES` set: one log line per relief frame, its size, who
/// drew it, the walk's time (the elevation tiles it uploaded first, and what the CPU prepared) and the whole
/// frame's, to find where a slow frame's time goes; for the GPU's, also its colour
/// passes' time on the device with the readback, and the CPU's repair after them.
#[cfg(feature = "gpu")]
pub(super) fn log_relief_frame(
    request: &RenderRequest,
    drawn_by: &str,
    walk: std::time::Duration,
    total: std::time::Duration,
    (uploads, kept_view, prepared): (usize, bool, std::time::Duration),
    draw: Option<(
        (usize, std::time::Duration, std::time::Duration, usize),
        f32,
    )>,
) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if FRAME_TIMES.load(std::sync::atomic::Ordering::Relaxed)
        || *ON.get_or_init(|| std::env::var_os("GLOBECRAFT_FRAME_TIMES").is_some())
    {
        let ms = |time: std::time::Duration| time.as_secs_f64() * 1000.0;
        let pixels = (request.width * request.height).max(1);
        let draw = draw.map_or_else(
            String::new,
            |((passes, device, repair, repaired), sun_unknown)| {
                format!(
                    " (colour: {passes} pass(es), {:.1} ms on the device with the readback, {:.1} ms CPU repair of {repaired} pixels, {:.1} %; the walk's sun unknown at {:.0} % of its grounds)",
                    ms(device),
                    ms(repair),
                    100.0 * repaired as f64 / pixels as f64,
                    100.0 * sun_unknown
                )
            },
        );
        globecraft_data::log_line!(
            "RELIEF FRAME {}x{} by the {drawn_by}: walk {:.1} ms ({uploads} tiles uploaded{}, {:.1} ms of it before the device), whole {:.1} ms{draw}",
            request.width,
            request.height,
            ms(walk),
            if kept_view {
                ", the view's walk kept"
            } else {
                ""
            },
            ms(prepared),
            ms(total)
        );
    }
}
#[cfg(feature = "gpu")]
pub(super) const RELIEF_SETTLED_WINS: u32 = 3;
#[cfg(feature = "gpu")]
pub(super) const RELIEF_CLEAR_WIN: f64 = 1.5;
/// A win this clear (the frame without the walk taking this many times as long or
/// longer) settles it at once: each check is a frame drawn without the walk, on an M1
/// 106–124 ms at 616×386 against 23–46 with it, and its overlays without the drawn
/// ground 53–68 ms more (2026-11-26).
#[cfg(feature = "gpu")]
pub(super) const RELIEF_DECISIVE_WIN: f64 = 3.0;

/// Frames up to this size are drawn without the walk now and then, larger ones only where the
/// walk's takes longer than `SLOW_FRAME_SECONDS`.
#[cfg(feature = "gpu")]
pub(super) const CHECKED_PIXELS: usize = 400_000;
#[cfg(feature = "gpu")]
pub(super) const SLOW_FRAME_SECONDS: f64 = 0.25;

#[cfg(feature = "gpu")]
impl ReliefTiming {
    pub(super) fn walk_cost(&self, pixels: usize) -> Option<f64> {
        self.walk_record(pixels).map(|(cost, _)| cost)
    }
    /// The walk's last cost at `pixels` and whether that walk failed.
    fn walk_record(&self, pixels: usize) -> Option<(f64, bool)> {
        self.walk_costs
            .iter()
            .find(|(size, ..)| *size == pixels)
            .map(|&(_, cost, failed)| (cost, failed))
    }
    /// Whether the next relief frame, of `pixels`, takes the walk.
    pub(super) fn walks(&self, pixels: usize) -> bool {
        if self.settled {
            return true;
        }
        if self.cpu_for_now {
            let Some((walk, failed)) = self.walk_record(pixels) else {
                return true;
            };
            // A failed walk is tried again at each check however slow it was: its time
            // was the missing tiles' (and the CPU frame after it), not the walk's. Kept
            // out, an M1 turning top-down over the Alps from a cold cache drew every
            // frame on the CPU after two failed walks (35 against about 25 ms a frame,
            // the sharp frame 754 against about 310 ms; 2026-12-01).
            let check = (self.frames + 1).is_multiple_of(RELIEF_CHECK_EVERY);
            return self
                .last_cpu
                .filter(|(size, _)| *size == pixels)
                .is_some_and(|(_, cpu)| {
                    cpu > walk || (check && (failed || walk < cpu * RELIEF_DECISIVE_WIN))
                });
        }
        // A check costs a frame of the CPU's: a full-size one, up to 1.5 s on an M1, only
        // where the walk's is slow too.
        let walk_seconds = self
            .walk_cost(pixels)
            .map(|cost| cost * pixels as f64 / 1e6);
        let worth_it = pixels <= CHECKED_PIXELS
            || walk_seconds.is_some_and(|seconds| seconds > SLOW_FRAME_SECONDS);
        !(worth_it && (self.frames == 2 || (self.frames + 1).is_multiple_of(RELIEF_CHECK_EVERY)))
    }
    /// Times a relief frame: `walked` with the walk, `kept_view` when the walk was the
    /// last one's with only the sun's part walked again (a timeline moved, `relief::
    /// Walked::kept_view`). Such a frame costs about a tenth of a walk, so it says
    /// nothing about the walk's cost: timed, it made a CPU check frame look three times
    /// as slow, settling the walk for good where the CPU was faster (a phone over flat
    /// land, 2026-11-26 audit).
    /// `failed`: the walk ran but did not help, so the CPU drew the frame after it.
    pub(super) fn note(
        &mut self,
        walked: bool,
        failed: bool,
        kept_view: bool,
        seconds_per_megapixel: f64,
        pixels: usize,
    ) {
        if walked && kept_view {
            return;
        }
        self.frames += 1;
        if walked {
            self.walked += 1;
            if self.walked > 1 {
                self.walk_costs.retain(|(size, ..)| *size != pixels);
                self.walk_costs
                    .insert(0, (pixels, seconds_per_megapixel, failed));
                self.walk_costs.truncate(TIMED_SIZES);
            }
            let beats_cpu = self
                .last_cpu
                .is_some_and(|(size, cpu)| size == pixels && seconds_per_megapixel < cpu);
            if self.cpu_for_now && beats_cpu {
                (self.cpu_for_now, self.last_cpu) = (false, None);
                globecraft_data::log_line!(
                    "The GPU's relief walk is faster again here ({:.0} ms per megapixel); it walks",
                    seconds_per_megapixel * 1000.0
                );
            }
            return;
        }
        let Some(walk) = self.walk_cost(pixels) else {
            return;
        };
        if self.cpu_for_now {
            self.last_cpu = Some((pixels, seconds_per_megapixel));
            return;
        }
        self.wins = if seconds_per_megapixel >= walk * RELIEF_CLEAR_WIN {
            self.wins + 1
        } else {
            0
        };
        self.settled =
            self.wins >= RELIEF_SETTLED_WINS || seconds_per_megapixel >= walk * RELIEF_DECISIVE_WIN;
        if seconds_per_megapixel < walk {
            (self.cpu_for_now, self.last_cpu) = (true, Some((pixels, seconds_per_megapixel)));
            globecraft_data::log_line!(
                "The CPU alone made relief frames faster here ({:.0} against {:.0} ms per megapixel with the walk); it marches alone while it stays faster",
                seconds_per_megapixel * 1000.0,
                walk * 1000.0
            );
        }
    }
}

#[cfg(test)]
mod relief_timing_tests {
    use super::*;

    const PIXELS: usize = 640 * 600;

    /// Draws `frames` relief frames of `pixels` the way `timing` says, each taking
    /// `with` or `without` seconds per megapixel.
    fn drive(timing: &mut ReliefTiming, with: f64, without: f64, frames: u32, pixels: usize) {
        for _ in 0..frames {
            let walks = timing.walks(pixels);
            timing.note(
                walks,
                false,
                false,
                if walks { with } else { without },
                pixels,
            );
        }
    }

    /// The CPU marches alone while it beats the walk's last frame, and the frame after
    /// one of its frames is slower walks again (a PowerVR phone, 2026-11-26: the walk's
    /// frames 245 ms per megapixel everywhere, the CPU's 75 over flat land, 450–1000
    /// over mountains).
    #[test]
    fn the_cheaper_way_draws_as_the_view_changes() {
        let mut timing = ReliefTiming::default();
        drive(&mut timing, 0.245, 0.075, 3, PIXELS);
        assert!(timing.cpu_for_now && !timing.settled);
        let walked = timing.walked;
        drive(&mut timing, 0.245, 0.075, 10 * RELIEF_CHECK_EVERY, PIXELS);
        assert_eq!(
            timing.walked, walked,
            "no walk three times the CPU's is tried"
        );
        // Mountains: one CPU frame, then the walk.
        drive(&mut timing, 0.245, 0.7, 1, PIXELS);
        assert!(timing.cpu_for_now && timing.walks(PIXELS));
        drive(&mut timing, 0.245, 0.7, 1, PIXELS);
        assert!(!timing.cpu_for_now);
        // Each check over mountains costs one CPU frame; three clear ones settle it.
        let walked = timing.walked;
        drive(&mut timing, 0.245, 0.7, 3 * RELIEF_CHECK_EVERY, PIXELS);
        assert!(timing.settled && timing.walked - walked >= 3 * RELIEF_CHECK_EVERY - 3);
        drive(&mut timing, 0.245, 0.075, 10 * RELIEF_CHECK_EVERY, PIXELS);
        assert!(!timing.cpu_for_now);
    }

    /// Close mountains with tiles arriving (a PowerVR phone, 2026-11-26): trying the
    /// walk cost more than the CPU alone, so the CPU draws; every `RELIEF_CHECK_EVERY`th
    /// frame tries the walk again, and once it got cheaper than the CPU, it walks.
    #[test]
    fn a_walk_that_got_cheaper_is_found() {
        let mut timing = ReliefTiming::default();
        drive(&mut timing, 0.45, 0.35, 3, PIXELS);
        assert!(timing.cpu_for_now);
        let walked = timing.walked;
        drive(&mut timing, 0.45, 0.35, 5 * RELIEF_CHECK_EVERY, PIXELS);
        assert!(timing.cpu_for_now);
        assert_eq!(timing.walked - walked, 5, "one tried walk in each check");
        drive(&mut timing, 0.2, 0.35, RELIEF_CHECK_EVERY, PIXELS);
        assert!(!timing.cpu_for_now && timing.walks(PIXELS));
    }

    /// Where the walk pays everywhere (an M1), one decisive check settles it; a narrow
    /// win keeps the checks going; a software adapter's walk is tried twice, then the
    /// CPU keeps the frames.
    #[test]
    fn the_relief_walk_stays_where_it_pays() {
        let mut decisive = ReliefTiming::default();
        drive(&mut decisive, 0.1, 0.35, 3, PIXELS);
        assert!(decisive.settled && decisive.walks(PIXELS));
        let mut narrow = ReliefTiming::default();
        drive(&mut narrow, 0.1, 0.12, 5 * RELIEF_CHECK_EVERY, PIXELS);
        assert!(!narrow.settled && !narrow.cpu_for_now && narrow.wins == 0);
        let mut software = ReliefTiming::default();
        drive(&mut software, 13.0, 0.3, 10 * RELIEF_CHECK_EVERY, PIXELS);
        assert!(software.cpu_for_now && software.walked == 2);
    }

    /// A full-size frame is not drawn on the CPU just to compare (0.9–1.5 s on an M1, 28 Dec
    /// 2026), unless the walk's own takes long.
    #[test]
    fn large_frames_are_checked_only_where_the_walk_is_slow() {
        let large = 1740 * 1096;
        let mut fast = ReliefTiming::default();
        drive(&mut fast, 0.035, 0.45, 3 * RELIEF_CHECK_EVERY, large);
        assert_eq!(fast.walked, 3 * RELIEF_CHECK_EVERY);
        let mut slow = ReliefTiming::default();
        drive(&mut slow, 0.4, 0.2, 3, large);
        assert!(slow.cpu_for_now);
    }

    /// Frames whose walk was kept (only the sun moved: a tenth of a walk's cost) are not
    /// timed: set against them, a CPU check frame looked three times as slow and
    /// settled the walk where the CPU was faster.
    #[test]
    fn a_kept_walk_is_not_the_walks_cost() {
        let mut timing = ReliefTiming::default();
        drive(&mut timing, 0.245, 0.075, 3, PIXELS);
        assert!(timing.cpu_for_now);
        let mut kept = ReliefTiming::default();
        kept.note(true, false, false, 0.245, PIXELS);
        kept.note(true, false, false, 0.245, PIXELS);
        for _ in 0..RELIEF_CHECK_EVERY {
            kept.note(true, false, true, 0.025, PIXELS);
        }
        assert_eq!(kept.walk_cost(PIXELS), Some(0.245));
        kept.note(false, false, false, 0.075, PIXELS);
        assert!(kept.cpu_for_now && !kept.settled);
    }

    /// A walk that failed for missing tiles (a cold cache) is tried again at each check
    /// however slow its frame was, and walks once the tiles are there.
    #[test]
    fn a_failed_walk_is_tried_again_once_the_tiles_arrive() {
        let small = 440 * 276;
        let mut timing = ReliefTiming::default();
        // M1, 2026-12-01: two failed walks of 200 ms (1,650 per megapixel), then CPU
        // frames of 35 ms (290).
        timing.note(true, true, false, 1.65, small);
        timing.note(true, true, false, 1.65, small);
        timing.note(false, false, false, 0.29, small);
        assert!(timing.cpu_for_now);
        let walked = timing.walked;
        let mut tried = false;
        for _ in 0..RELIEF_CHECK_EVERY {
            let walks = timing.walks(small);
            // The tiles arrived: a walk now takes 8 ms (66 per megapixel).
            timing.note(walks, false, false, if walks { 0.066 } else { 0.29 }, small);
            tried |= walks;
        }
        assert!(tried && timing.walked > walked && !timing.cpu_for_now);
    }

    /// The first walked frame (the walk's setup) is not timed, nor is a frame set
    /// against the walk at another size; a size without a timed walk walks to learn
    /// it, without leaving the CPU.
    #[test]
    fn the_walks_setup_and_other_sizes_are_not_compared() {
        // M1, 2026-11-24: the first walked frame 1238 ms per megapixel with the setup,
        // the frame without the walk 580; the walk itself 4–6 times faster after it.
        let mut fresh = ReliefTiming::default();
        fresh.note(true, false, false, 1.238, PIXELS);
        assert!(fresh.walks(PIXELS) && fresh.walk_cost(PIXELS).is_none());
        fresh.note(true, false, false, 0.12, PIXELS);
        assert!(!fresh.walks(PIXELS));
        fresh.note(false, false, false, 0.58, PIXELS);
        assert!(!fresh.cpu_for_now && fresh.wins == 1);
        let small = 616 * 386;
        let mut sizes = ReliefTiming::default();
        sizes.note(true, false, false, 0.2, PIXELS);
        sizes.note(true, false, false, 0.2, PIXELS);
        sizes.note(false, false, false, 0.05, small);
        assert!(!sizes.cpu_for_now && sizes.wins == 0);
        sizes.note(false, false, false, 0.05, PIXELS);
        assert!(sizes.cpu_for_now && sizes.walks(small));
        sizes.note(true, false, false, 0.3, small);
        assert!(sizes.cpu_for_now && !sizes.walks(PIXELS));
    }
}
