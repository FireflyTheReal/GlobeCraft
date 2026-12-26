use super::App;
use eframe::egui;
use globecraft_core::math::now_unix;
use globecraft_data::{
    tiles::Provider,
    wayback::{WaybackRelease, load_wayback_releases, set_wayback_releases},
};
use std::sync::mpsc;
/// A swipe compare between the current release and another (see `RenderCfg::compare`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Compare {
    /// The release index shown right of the split.
    pub(super) index: usize,
    /// Where the split runs, as a fraction of the view's width.
    pub(super) split: f32,
}
/// The split stays this far from the view's edges, so its handle can be grabbed.
/// Esri Wayback: the releases once listed, the one shown, the swipe compare.
#[derive(Default)]
pub(super) struct WaybackState {
    pub(super) releases: Vec<WaybackRelease>,
    pub(super) index: usize,
    /// Wayback swipe compare: the release shown right of the split, and where the
    /// split runs (a fraction of the view's width).
    pub(super) compare: Option<Compare>,
    /// The swipe compare's release of the displayed view, and which release it is.
    pub(super) compare_texture: Option<(egui::TextureHandle, u16)>,
    pub(super) rx: Option<mpsc::Receiver<Result<Vec<WaybackRelease>, globecraft_data::Error>>>,
    pub(super) started: bool,
    /// The day of the app's time the release was last picked for.
    pub(super) time_date: Option<String>,
    pub(super) error: Option<String>,
}

pub(super) const MIN_SPLIT: f32 = 0.02;

impl App {
    /// The swipe compare, when the Wayback basemap is showing and a compare is set.
    pub(super) fn active_compare(&self) -> Option<Compare> {
        self.wayback
            .compare
            .filter(|_| self.effective_provider() == Provider::Wayback)
            .filter(|compare| compare.index < self.wayback.releases.len())
    }

    /// Starts a compare with the newest release (or the next one, when the newest is
    /// already showing), or ends it.
    pub(super) fn set_wayback_compare(&mut self, enabled: bool) {
        self.wayback.compare = (enabled && self.wayback.releases.len() > 1).then(|| Compare {
            index: if self.wayback.index == 0 { 1 } else { 0 },
            split: self.wayback.compare.map_or(0.5, |old| old.split),
        });
        self.frame.last_state = 0;
    }

    pub(super) fn ensure_wayback(&mut self, ctx: &egui::Context) {
        if self.settings.layers.basemap != Provider::Wayback || self.wayback.started {
            return;
        }
        self.wayback.started = true;
        self.wayback.error = None;
        let (tx, rx) = mpsc::channel();
        self.wayback.rx = Some(rx);
        let ctx = ctx.clone();
        self.runtime.spawn(async move {
            let _ = tx.send(load_wayback_releases().await);
            ctx.request_repaint();
        });
    }

    pub(super) fn poll_wayback(&mut self) {
        let Some(rx) = &self.wayback.rx else { return };
        match rx.try_recv() {
            Ok(Ok(list)) => {
                self.wayback.rx = None;
                set_wayback_releases(list.clone());
                // default: the latest release that is at least ~5 years old, so the difference is visible
                let year = 1970 + (now_unix() / 31_556_952.0) as i32;
                let limit = format!("{}-12-31", year - 5);
                self.wayback.index = list.iter().position(|r| r.date <= limit).unwrap_or(0);
                self.wayback.releases = list;
                self.wayback.time_date = None;
                self.frame.last_state = 0;
                self.frame.wake.dependencies_may_have_changed();
            }
            Ok(Err(e)) => {
                self.wayback.rx = None;
                self.wayback.started = false;
                self.wayback.error = Some(e.to_string());
                self.settings.layers.basemap = Provider::Satellite;
            }
            Err(mpsc::TryRecvError::Disconnected) => self.wayback.rx = None,
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    /// Away from the real time, Wayback shows the newest release on or before the
    /// app's day (roadmap 4.H). Picked again only when that day changes, so a release
    /// chosen by hand stays until the time moves.
    pub(super) fn wayback_follow_time(&mut self) {
        if self.time.is_live() || self.wayback.releases.is_empty() {
            self.wayback.time_date = None;
            return;
        }
        let date = globecraft_core::time::date_utc(self.scene_unix());
        if self.wayback.time_date.as_deref() == Some(date.as_str()) {
            return;
        }
        let index =
            release_on_or_before(self.wayback.releases.iter().map(|r| r.date.as_str()), &date);
        self.wayback.time_date = Some(date);
        self.set_wayback(index);
    }

    /// While Wayback shows, the timeline's steps go release to release (E7): the time
    /// moves to the next release's day, older or newer, at the same time of day, and
    /// `wayback_follow_time` shows that release. `None` past the first or last release
    /// (or without Wayback), where the steps go tick by tick.
    pub(super) fn wayback_step_time(&self, unix: f64, forward: bool) -> Option<f64> {
        if self.effective_provider() != Provider::Wayback {
            return None;
        }
        let date = globecraft_core::time::date_utc(unix);
        let next = release_step(
            self.wayback.releases.iter().map(|r| r.date.as_str()),
            &date,
            forward,
        )?;
        on_release_day(next, unix)
    }

    /// The time a click at `time` on the timeline picks: a Wayback release's day (at
    /// the time of day of `unix`) when the click is within `reach` seconds of its mark.
    pub(super) fn wayback_mark_at(&self, time: f64, reach: f64, unix: f64) -> Option<f64> {
        if self.effective_provider() != Provider::Wayback {
            return None;
        }
        self.wayback
            .releases
            .iter()
            .filter_map(|r| Some((globecraft_core::time::parse_iso(&r.date)?, r.date.as_str())))
            .filter(|(at, _)| (at - time).abs() <= reach)
            .min_by(|a, b| (a.0 - time).abs().total_cmp(&(b.0 - time).abs()))
            .and_then(|(_, date)| on_release_day(date, unix))
    }

    pub(super) fn set_wayback(&mut self, idx: usize) {
        if idx < self.wayback.releases.len() && idx != self.wayback.index {
            self.wayback.index = idx;
            self.frame.last_state = 0;
        }
    }

    pub(super) fn effective_provider(&self) -> Provider {
        if self.world().is_some() {
            return Provider::Worlds;
        }
        if self.settings.layers.basemap == Provider::Wayback && self.wayback.releases.is_empty() {
            Provider::Satellite // until the list of dates is loaded
        } else {
            self.settings.layers.basemap
        }
    }
    /// The basemap drawn and its release (the Wayback date shown, else 0).
    pub(super) fn imagery_source(&self) -> (Provider, u16) {
        let provider = self.effective_provider();
        let release = if let Some(world) = self.world() {
            world.index()
        } else if provider == Provider::Wayback {
            self.wayback.index as u16
        } else {
            0
        };
        (provider, release)
    }
}

/// The release a timeline step lands on from `date`, in a list sorted newest first:
/// forward the oldest one after it, back the newest one before it.
fn release_step<'a>(
    mut dates: impl Iterator<Item = &'a str>,
    date: &str,
    forward: bool,
) -> Option<&'a str> {
    if forward {
        dates.take_while(|release| *release > date).last()
    } else {
        dates.find(|release| *release < date)
    }
}

/// The time on release `date`'s day (UTC, as releases are dated) at `unix`'s time of day.
fn on_release_day(date: &str, unix: f64) -> Option<f64> {
    let day = globecraft_core::time::DAY_SECS;
    Some(globecraft_core::time::parse_iso(date)? + unix.rem_euclid(day))
}

/// The index of the newest release dated on or before `date` in a list sorted newest
/// first; the oldest release for days before any.
fn release_on_or_before<'a>(dates: impl ExactSizeIterator<Item = &'a str>, date: &str) -> usize {
    let count = dates.len();
    let mut dates = dates;
    dates
        .position(|release| release <= date)
        .unwrap_or(count.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::{on_release_day, release_on_or_before, release_step};

    const RELEASES: [&str; 3] = ["2024-05-01", "2020-03-11", "2014-02-20"];

    #[test]
    fn timeline_steps_go_release_to_release() {
        let step = |date, forward| release_step(RELEASES.into_iter(), date, forward);
        assert_eq!(step("2022-01-01", false), Some("2020-03-11"));
        assert_eq!(step("2022-01-01", true), Some("2024-05-01"));
        // On a release's day: to its neighbours, not to itself.
        assert_eq!(step("2020-03-11", false), Some("2014-02-20"));
        assert_eq!(step("2020-03-11", true), Some("2024-05-01"));
        // Past the ends the steps fall back to the track's ticks.
        assert_eq!(step("2014-02-20", false), None);
        assert_eq!(step("2025-01-01", true), None);
        assert_eq!(step("2010-01-01", true), Some("2014-02-20"));
    }

    #[test]
    fn a_step_keeps_the_time_of_day_and_shows_that_release() {
        let unix = globecraft_core::time::parse_iso("2022-01-01").unwrap() + 15.5 * 3600.0;
        let to = on_release_day("2020-03-11", unix).unwrap();
        assert_eq!(globecraft_core::time::date_utc(to), "2020-03-11");
        assert_eq!(
            to.rem_euclid(globecraft_core::time::DAY_SECS),
            15.5 * 3600.0
        );
        // The release the time then follows is the one stepped to.
        let date = globecraft_core::time::date_utc(to);
        assert_eq!(release_on_or_before(RELEASES.into_iter(), &date), 1);
    }

    #[test]
    fn the_release_shown_is_the_newest_on_or_before_the_day() {
        let dates = ["2026-10-01", "2024-05-02", "2014-02-20"];
        let pick = |day: &str| release_on_or_before(dates.iter().copied(), day);
        assert_eq!(pick("2026-11-04"), 0);
        assert_eq!(pick("2026-10-01"), 0);
        assert_eq!(pick("2026-09-30"), 1);
        assert_eq!(pick("2015-01-01"), 2);
        assert_eq!(pick("2001-01-01"), 2);
    }
}
