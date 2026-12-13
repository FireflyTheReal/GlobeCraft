//! The switch for the live feeds: aircraft, vessels, satellites, the aurora forecast,
//! traffic, clouds and radar. Their data comes from tracking, weather and traffic
//! services and changes by the minute.
//!
//! A build without the `live` feature keeps the feeds' types and decoders (the
//! renderer and the interface are written against them) but never starts a download:
//! every place that would start one asks [`ENABLED`] first.

/// Whether this build has the live feeds.
pub const ENABLED: bool = cfg!(feature = "live");

/// Retries after a failure wait this many times longer each time, at most.
const MAX_RETRY_DOUBLINGS: u32 = 3;

/// One download kept up to date: the one under way, when the last one started and
/// why the last one failed. Each feed had its own copy of this and they had drifted
/// (audit 2026-12-01); failures now also wait longer each time.
pub(crate) struct Fetch<T> {
    rx: Option<std::sync::mpsc::Receiver<Result<T, crate::Error>>>,
    attempted: Option<std::time::Instant>,
    /// Failures in a row.
    failures: u32,
    error: Option<crate::Error>,
}

impl<T> Default for Fetch<T> {
    fn default() -> Self {
        Self {
            rx: None,
            attempted: None,
            failures: 0,
            error: None,
        }
    }
}

impl<T: Send + 'static> Fetch<T> {
    /// The download that finished, if one did; a failure is kept as the error.
    /// `source` names the service in the error of a download that vanished.
    pub(crate) fn receive(&mut self, source: &str) -> Option<T> {
        let result = match self.rx.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err(crate::Error::msg(format!("{source} disconnected")))
            }
        };
        self.rx = None;
        match result {
            Ok(value) => {
                (self.error, self.failures) = (None, 0);
                Some(value)
            }
            Err(error) => {
                self.error = Some(error);
                self.failures = self.failures.saturating_add(1);
                None
            }
        }
    }

    /// Starts `download` when `wanted`, none is under way and it is due: never tried,
    /// `refresh` after a success (never again without one), or after a failure
    /// `retry`, twice that after two, up to `MAX_RETRY_DOUBLINGS` doublings.
    pub(crate) fn start_when_due<F>(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        wanted: bool,
        (refresh, retry): (Option<std::time::Duration>, std::time::Duration),
        repaint: impl Fn() + Send + Sync + 'static,
        download: impl FnOnce() -> F,
    ) where
        F: Future<Output = Result<T, crate::Error>> + Send + 'static,
    {
        if !wanted || self.rx.is_some() {
            return;
        }
        let wait = if self.error.is_some() {
            Some(retry * 2u32.pow(self.failures.saturating_sub(1).min(MAX_RETRY_DOUBLINGS)))
        } else {
            refresh
        };
        let due = match self.attempted {
            None => true,
            Some(at) => wait.is_some_and(|wait| at.elapsed() >= wait),
        };
        if !due {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        self.attempted = Some(std::time::Instant::now());
        let download = download();
        runtime.spawn(async move {
            let _ = tx.send(download.await);
            repaint();
        });
    }

    /// As a download that just succeeded (data set by tests and screenshots).
    pub(crate) fn loaded(&mut self) {
        (self.error, self.failures) = (None, 0);
        self.attempted = Some(std::time::Instant::now());
    }

    pub(crate) fn error(&self) -> Option<&crate::Error> {
        self.error.as_ref()
    }

    /// Whether a download is under way.
    pub(crate) fn busy(&self) -> bool {
        self.rx.is_some()
    }

    /// How long the download under way has taken so far.
    pub(crate) fn waiting(&self) -> Option<std::time::Duration> {
        self.attempted
            .filter(|_| self.rx.is_some())
            .map(|at| at.elapsed())
    }
}

#[cfg(test)]
mod fetch_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn failures_wait_longer_each_time_and_a_success_resets_them() {
        let runtime = crate::runtime::ServiceRuntime::new().unwrap();
        let mut fetch = Fetch::<u32>::default();
        let times = (None, Duration::from_secs(60));
        let wait = |fetch: &mut Fetch<u32>| {
            for _ in 0..500 {
                if fetch.rx.is_none() {
                    return;
                }
                let _ = fetch.receive("test");
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("the download did not finish");
        };
        fetch.start_when_due(
            &runtime,
            true,
            times,
            || {},
            || async { Err(crate::Error::msg("down")) },
        );
        wait(&mut fetch);
        assert_eq!(fetch.failures, 1);
        assert!(fetch.error().is_some());
        // Not due again a minute after the first failure began…
        fetch.attempted = Some(std::time::Instant::now() - Duration::from_secs(61));
        fetch.failures = 2;
        fetch.start_when_due(&runtime, true, times, || {}, || async { Ok(1) });
        assert!(fetch.rx.is_none(), "two failures wait two minutes");
        fetch.attempted = Some(std::time::Instant::now() - Duration::from_secs(121));
        fetch.start_when_due(&runtime, true, times, || {}, || async { Ok(7) });
        assert!(fetch.rx.is_some());
        let mut got = None;
        for _ in 0..500 {
            got = got.or(fetch.receive("test"));
            if got.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(got, Some(7));
        assert_eq!(fetch.failures, 0);
        assert!(fetch.error().is_none());
        // Without a refresh, a success is not fetched again.
        fetch.attempted = Some(std::time::Instant::now() - Duration::from_secs(100_000));
        fetch.start_when_due(&runtime, true, times, || {}, || async { Ok(9) });
        assert!(fetch.rx.is_none());
    }
}

#[cfg(all(test, not(feature = "live")))]
mod tests {
    use crate::runtime::ServiceRuntime;

    /// Every feed, asked to load in a build without them, starts nothing: no status
    /// turns to loading or to an error, and nothing arrives.
    #[test]
    fn a_build_without_live_feeds_starts_no_download() {
        let runtime = ServiceRuntime::new().unwrap();
        let lang = globecraft_core::language::Lang::En;
        let mut vessels = crate::vessels::LiveVessels::default();
        let mut satellites = crate::satellites::LiveSatellites::default();
        let mut aurora = crate::aurora::LiveAurora::default();
        let mut maps = crate::live_maps::LiveMaps::default();
        let before = (
            vessels.status(lang),
            satellites.status(lang),
            aurora.status(lang),
            maps.generation(),
        );
        for _ in 0..3 {
            vessels.update(&runtime, true, || {});
            satellites.update(&runtime, true, || {});
            aurora.update(&runtime, true, || {});
            maps.update(&runtime, true, true, true, || {});
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(vessels.snapshot().is_empty() && satellites.snapshot().is_empty());
        assert!(
            aurora.grid().is_none()
                && maps.cloud().is_none()
                && maps.radar().is_none()
                && maps.water().is_none()
        );
        let after = (
            vessels.status(lang),
            satellites.status(lang),
            aurora.status(lang),
            maps.generation(),
        );
        assert_eq!(before, after);
    }
}
