//! Windy's worldwide webcams, with the user's key: its API gives at most 50 cameras
//! an answer and 1,000 a query on the free tier, so it is asked for the most viewed
//! cameras around the view as the view moves, and what it gave is kept.
use super::decode::{Fields, camera, number, place, text_or_number};
use super::{Webcam, WebcamSource};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// Cameras asked for around a view, in pages of the most viewed first.
const PAGE: usize = 50;
const PAGES: usize = 4;
/// The view's reach on the ground, in camera altitudes, within these bounds (km).
const REACH_PER_ALTITUDE: f64 = 1.2;
const MIN_REACH_KM: f64 = 5.0;
const MAX_REACH_KM: f64 = 2_500.0;
const KM_PER_DEGREE: f64 = 111.2;
/// Asked again once the view moved this share of its reach, zoomed by more than this
/// factor, or after this long; never sooner than the pause.
const MOVE_SHARE: f64 = 0.4;
const ZOOM_FACTOR: f64 = 2.0;
const REFRESH: Duration = Duration::from_secs(10 * 60);
const PAUSE: Duration = Duration::from_secs(3);
/// The most cameras kept; the earliest seen go first.
const MAX_KEPT: usize = 20_000;
const MAX_ANSWER_BYTES: u64 = 4 * 1024 * 1024;
const KEY_HEADER: &str = "x-windy-api-key";

/// Where cameras were last asked for.
#[derive(Clone, Copy)]
struct Asked {
    lat: f64,
    lon: f64,
    reach_km: f64,
    at: Instant,
}

#[derive(Default)]
pub(super) struct WindyFeed {
    rx: Option<Receiver<Result<Vec<Webcam>, crate::Error>>>,
    asked: Option<Asked>,
    kept: HashMap<std::sync::Arc<str>, Webcam>,
    /// Ids in the order they were first seen.
    order: Vec<std::sync::Arc<str>>,
    error: Option<String>,
}

impl WindyFeed {
    /// Takes what arrived and asks again when the view has moved; whether the cameras
    /// changed.
    pub(super) fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        view: crate::ViewQuery,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> bool {
        let mut changed = false;
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Ok(cameras)) => {
                    self.keep(cameras);
                    self.error = None;
                    self.rx = None;
                    changed = true;
                }
                Ok(Err(error)) => {
                    self.error = Some(error.to_string());
                    self.rx = None;
                }
                Err(TryRecvError::Disconnected) => self.rx = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if !enabled || self.rx.is_some() {
            return changed;
        }
        let Some(key) = crate::keys::get(crate::keys::WINDY) else {
            return changed;
        };
        let reach_km = (view.altitude_km * REACH_PER_ALTITUDE).clamp(MIN_REACH_KM, MAX_REACH_KM);
        let due = self.asked.is_none_or(|asked| {
            let moved_km = (view.latitude - asked.lat)
                .hypot((view.longitude - asked.lon) * view.latitude.to_radians().cos())
                * KM_PER_DEGREE;
            let zoomed = reach_km / asked.reach_km;
            asked.at.elapsed() >= PAUSE
                && (moved_km > MOVE_SHARE * asked.reach_km
                    || !(1.0 / ZOOM_FACTOR..=ZOOM_FACTOR).contains(&zoomed)
                    || asked.at.elapsed() >= REFRESH)
        });
        if !due {
            return changed;
        }
        self.asked = Some(Asked {
            lat: view.latitude,
            lon: view.longitude,
            reach_km,
            at: Instant::now(),
        });
        let bbox = bbox(view.latitude, view.longitude, reach_km);
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        runtime.spawn(async move {
            let _ = tx.send(around(&key, &bbox).await);
            repaint();
        });
        changed
    }

    fn keep(&mut self, cameras: Vec<Webcam>) {
        for camera in cameras {
            if self
                .kept
                .insert(camera.id.clone(), camera.clone())
                .is_none()
            {
                self.order.push(camera.id);
            }
        }
        if self.order.len() > MAX_KEPT {
            for id in self.order.drain(..self.order.len() - MAX_KEPT) {
                self.kept.remove(&id);
            }
        }
    }

    pub(super) fn cameras(&self) -> impl Iterator<Item = Webcam> + '_ {
        self.order
            .iter()
            .filter_map(|id| self.kept.get(id).cloned())
    }

    pub(super) fn count(&self) -> usize {
        self.kept.len()
    }

    pub(super) fn error(&self) -> Option<String> {
        self.error.clone()
    }
}

/// The box around a place `reach_km` each way, as Windy writes it: north, east,
/// south, west.
pub(super) fn bbox(lat: f64, lon: f64, reach_km: f64) -> String {
    let lat_step = reach_km / KM_PER_DEGREE;
    let lon_step = (reach_km / (KM_PER_DEGREE * lat.to_radians().cos().max(0.05))).min(180.0);
    format!(
        "{:.4},{:.4},{:.4},{:.4}",
        (lat + lat_step).min(85.0),
        (lon + lon_step).min(180.0),
        (lat - lat_step).max(-85.0),
        (lon - lon_step).max(-180.0)
    )
}

/// The most viewed cameras in `bbox`, a few pages of them.
async fn around(key: &str, bbox: &str) -> Result<Vec<Webcam>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Webcams)?;
    let mut cameras = Vec::new();
    for page in 0..PAGES {
        let request = client
            .get(WebcamSource::Windy.list())
            .header(KEY_HEADER, key)
            .query(&[
                ("bbox", bbox.to_owned()),
                ("limit", PAGE.to_string()),
                ("offset", (page * PAGE).to_string()),
                ("include", "location,images,urls".to_owned()),
            ]);
        let bytes = crate::http::body(request, MAX_ANSWER_BYTES).await?;
        let json: Value = serde_json::from_slice(&bytes)?;
        let found = cameras_in(&json);
        let last = found.len() < PAGE;
        cameras.extend(found);
        if last {
            break;
        }
    }
    Ok(cameras)
}

/// The list's own decoder entry: an answer of the webcams API.
pub(super) fn cameras(json: &Value) -> Vec<Webcam> {
    cameras_in(json)
}

/// Windy's `webcams[]`: `webcamId`, `title`, `status`, `location.latitude/longitude`,
/// `images.current.preview` and `images.daylight.preview` (its last picture by day),
/// `urls.detail`.
fn cameras_in(json: &Value) -> Vec<Webcam> {
    let webcams = json["webcams"].as_array().into_iter().flatten();
    webcams
        .filter(|webcam| {
            webcam["status"]
                .as_str()
                .is_none_or(|status| status == "active")
        })
        .filter_map(|webcam| {
            let images = &webcam["images"];
            let views = ["current", "daylight"]
                .iter()
                .filter_map(|kind| images[kind]["preview"].as_str())
                .map(str::to_owned)
                .collect();
            let location = &webcam["location"];
            camera(
                WebcamSource::Windy,
                Fields {
                    id: text_or_number(&webcam["webcamId"])?,
                    name: webcam["title"].as_str().unwrap_or_default().to_owned(),
                    at: place(
                        number(&location["latitude"]),
                        number(&location["longitude"]),
                    )?,
                    heading_deg: None,
                    fov_deg: None,
                    views,
                    page: webcam["urls"]["detail"].as_str().map(str::to_owned),
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}
/// Windy's timelapse player for a camera over `span`.
pub(super) fn player(id: &str, span: super::TimelapseSpan) -> String {
    format!(
        "https://webcams.windy.com/webcams/public/embed/player/{id}/{}",
        span.code()
    )
}
