//! The space station overhead (mobile plan, Phase 3: "ISS passes over me"): CelesTrak's
//! elements, loaded once asked for, give the station's place now (a marker on the
//! globe) and its next passes over a place (the desktop's F3 prediction).

use globecraft_data::{runtime::ServiceRuntime, satellites::LiveSatellites};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// The International Space Station's NORAD catalogue number.
const ISS_NORAD: &str = "25544";
/// Passes listed at most.
const MAX_PASSES: usize = 5;
/// How long passes wait for CelesTrak's answer before the host is told it failed.
const ELEMENTS_WAIT: std::time::Duration = std::time::Duration::from_secs(45);

#[derive(Default)]
pub(crate) struct Station {
    satellites: LiveSatellites,
    /// The host asked for passes over this place (when) and has not had them yet.
    wanted: Option<(f64, f64)>,
    asked: Option<std::time::Instant>,
    /// Set when CelesTrak's answer arrived.
    arrived: Arc<AtomicBool>,
    enabled: bool,
}

impl Station {
    /// Asks for the station's passes over (`lat`, `lon`); they arrive by [`Self::poll`].
    pub(crate) fn want_passes(&mut self, lat: f64, lon: f64) {
        self.enabled = true;
        self.wanted = Some((lat, lon));
        self.asked = Some(std::time::Instant::now());
    }

    pub(crate) fn show(&mut self, on: bool) {
        self.enabled = on || self.wanted.is_some();
    }

    /// Passes were asked for and have not been predicted yet.
    pub(crate) fn waiting(&self) -> bool {
        self.wanted.is_some()
    }

    /// Keeps the elements fresh while wanted; returns the passes JSON once they can be
    /// predicted: `{"name","passes":[{"rise","peak","set","peak_deg","visible"}]}` (Unix
    /// seconds), with `error` (and no passes) when the orbit could not be loaded.
    pub(crate) fn poll(&mut self, runtime: &ServiceRuntime, now_unix: f64) -> Option<String> {
        let arrived = self.arrived.clone();
        self.satellites.update(runtime, self.enabled, move || {
            arrived.store(true, Ordering::Release)
        });
        let (lat, lon) = self.wanted?;
        let Some(station) = self.iss() else {
            if self.asked.is_some_and(|at| at.elapsed() > ELEMENTS_WAIT) {
                self.wanted = None;
                let status = self.satellites.status(globecraft_core::language::Lang::En);
                return Some(
                    serde_json::json!({ "name": "ISS", "passes": [], "error": status }).to_string(),
                );
            }
            return None;
        };
        let passes: Vec<_> = station
            .passes(lat, lon, now_unix, MAX_PASSES)
            .iter()
            .map(|pass| {
                serde_json::json!({
                    "rise": pass.rise_unix,
                    "peak": pass.peak_unix,
                    "set": pass.set_unix,
                    "peak_deg": pass.peak_deg,
                    "visible": pass.visible,
                })
            })
            .collect();
        let answer = serde_json::json!({ "name": station.name, "passes": passes }).to_string();
        self.wanted = None;
        Some(answer)
    }

    fn iss(&self) -> Option<&globecraft_data::satellites::Satellite> {
        self.satellites
            .snapshot()
            .iter()
            .find(|satellite| satellite.norad == ISS_NORAD)
    }

    /// Where the station is over the ground now, while shown.
    pub(crate) fn position(&self, now_unix: f64) -> Option<(f64, f64)> {
        if !self.enabled {
            return None;
        }
        self.iss()?.ground_position(now_unix)
    }

    /// The station while its layer shows.
    pub(crate) fn shown(&self) -> Option<globecraft_data::satellites::Satellite> {
        self.enabled.then(|| self.iss().cloned()).flatten()
    }

    /// Whether a CelesTrak answer arrived since the last call.
    pub(crate) fn take_arrival(&self) -> bool {
        self.arrived.swap(false, Ordering::AcqRel)
    }
}
