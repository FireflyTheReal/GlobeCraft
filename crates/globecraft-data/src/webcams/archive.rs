//! A camera's past pictures, where its service keeps them: Panomax and Foto-Webcam.eu
//! by the day (back to when the camera started), Digitraffic and the USGS river
//! cameras for the last day, Caltrans its last eight pictures, Roundshot the last day
//! of panoramas, JMA's volcano cameras the pictures their pages list, BAS's stations
//! a day of their half-hourly archive.
use super::{Webcam, WebcamSource, allowed_picture};
use chrono::{Datelike, NaiveDate, TimeZone, Timelike};
use std::sync::Arc;

/// The largest archive listing (a Panomax day is about 11 KB).
const MAX_LISTING_BYTES: u64 = 4 * 1024 * 1024;
/// A day of a river camera's pictures, every 15 minutes.
const RIVER_PICTURES_PER_DAY: usize = 96;
/// Caltrans keeps a camera's last pictures, one every this many minutes.
const CALTRANS_PAST_PICTURES: u32 = 8;
const CALTRANS_PAST_MINUTES: u32 = 15;
/// A Foto-Webcam.eu camera without a stated interval takes a picture this often.
const DEFAULT_FOTO_WEBCAM_INTERVAL_SECS: u32 = 600;
const SECONDS_PER_DAY: u32 = 24 * 60 * 60;
/// How the frames are labelled, and Panomax's file times.
const CLOCK: &str = "%H:%M";
const DATE_CLOCK: &str = "%Y-%m-%d %H:%M";
const DATE_CLOCK_UTC: &str = "%Y-%m-%d %H:%M UTC";
const PANOMAX_STAMP: &str = "%H-%M-%S";
/// Digitraffic asks every client to name itself.
const DIGITRAFFIC_USER_HEADER: &str = "Digitraffic-User";
const DIGITRAFFIC_USER: &str = "GlobeCraft";

/// How far back a camera's pictures go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveKind {
    /// None kept.
    None,
    /// The last hours (a day at most).
    Recent,
    /// Day by day.
    Days,
}

impl ArchiveKind {
    pub fn of(camera: &Webcam) -> Self {
        match camera.source {
            WebcamSource::Panomax | WebcamSource::FotoWebcam => Self::Days,
            WebcamSource::Digitraffic
            | WebcamSource::UsgsRivers
            | WebcamSource::Caltrans
            | WebcamSource::Roundshot
            | WebcamSource::AviationWx
            | WebcamSource::JmaVolcano
            | WebcamSource::Bas => Self::Recent,
            _ => Self::None,
        }
    }
}

/// One past picture: when (as its service gives it) and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub label: Arc<str>,
    pub address: Arc<str>,
}

/// A camera's past pictures of a day, fetched in the background.
#[derive(Default)]
pub struct WebcamArchive {
    arrived: Arc<std::sync::Mutex<Listed>>,
}

/// A day's frames once listed.
type Listed = Option<Result<Vec<Frame>, crate::Error>>;

impl WebcamArchive {
    /// Starts listing view `view` of `camera`'s pictures of the day `days_back` days
    /// before today (for a service that keeps only the last day, the last 24 hours).
    pub fn start(
        runtime: &crate::runtime::ServiceRuntime,
        camera: &Webcam,
        view: usize,
        days_back: u32,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let arrived: Arc<std::sync::Mutex<Listed>> = Arc::default();
        let slot = Arc::clone(&arrived);
        let camera = camera.clone();
        runtime.spawn(async move {
            let result = frames(&camera, view, days_back).await.map(|frames| {
                frames
                    .into_iter()
                    .filter(|frame| allowed_picture(camera.source, &frame.address))
                    .collect()
            });
            if let Err(error) = &result {
                crate::log_line!("A webcam's archive did not load: {error}");
            }
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(result);
            }
            repaint();
        });
        Self { arrived }
    }

    /// The frames once they have arrived, oldest first, handed over once.
    pub fn take(&self) -> Option<Result<Vec<Frame>, crate::Error>> {
        self.arrived.lock().ok()?.take()
    }
}

/// Now, from the system clock (chrono is built without its own).
fn utc_now() -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::from_timestamp(globecraft_core::math::now_unix() as i64, 0)
        .unwrap_or_default()
}

/// Today where the Alpine services keep their days.
fn day(days_back: u32) -> NaiveDate {
    let now = utc_now().with_timezone(&chrono_tz::Europe::Berlin);
    now.date_naive() - chrono::Days::new(u64::from(days_back))
}

async fn frames(camera: &Webcam, view: usize, days_back: u32) -> Result<Vec<Frame>, crate::Error> {
    let view = camera
        .views
        .get(view)
        .ok_or_else(|| crate::Error::msg("the camera has no such view"))?;
    match camera.source {
        WebcamSource::Panomax => panomax(&camera.id, day(days_back)).await,
        WebcamSource::FotoWebcam => Ok(foto_webcam(
            view,
            camera.interval_secs,
            day(days_back),
            utc_now(),
        )),
        WebcamSource::Digitraffic => digitraffic(&camera.id, view).await,
        WebcamSource::UsgsRivers => {
            let names = super::picture::river_pictures(&camera.id, RIVER_PICTURES_PER_DAY).await?;
            Ok(river(view, names))
        }
        WebcamSource::Caltrans => Ok(caltrans(view)),
        WebcamSource::AviationWx => {
            let client = crate::http::client(crate::http::Policy::Webcams)?;
            let history = super::weather::aviationwx_history(view)
                .ok_or_else(|| crate::Error::msg("an AviationWX camera without a history"))?;
            Ok(super::weather::aviationwx_frames(
                &json(client.get(history)).await?,
            ))
        }
        WebcamSource::Roundshot => {
            let client = crate::http::client(crate::http::Policy::Webcams)?;
            Ok(super::roundshot::frames(&json(client.get(&**view)).await?))
        }
        // Its archive's month folder lists a picture every half hour.
        WebcamSource::Bas => {
            let folder = super::polar::bas_archive(view, globecraft_core::math::now_unix())
                .ok_or_else(|| crate::Error::msg("a BAS camera address without its station"))?;
            let client = crate::http::client(crate::http::Policy::Webcams)?;
            let bytes = crate::http::body(client.get(&folder), MAX_LISTING_BYTES).await?;
            Ok(super::polar::bas_frames(
                &folder,
                &String::from_utf8_lossy(&bytes),
            ))
        }
        // Its page lists its pictures of the last hours.
        WebcamSource::JmaVolcano => {
            let client = crate::http::client(crate::http::Policy::Webcams)?;
            let bytes = crate::http::body(client.get(&**view), MAX_LISTING_BYTES).await?;
            Ok(super::science::jma_frames(&String::from_utf8_lossy(&bytes)))
        }
        _ => Ok(Vec::new()),
    }
}

/// Caltrans' last pictures beside the current one (`…/image/{name}/{name}.jpg`):
/// `…/image/{name}/previous/{name}-{n}.jpg`, `n` pictures ago, oldest first.
pub(super) fn caltrans(view: &str) -> Vec<Frame> {
    let Some((directory, file)) = view.rsplit_once('/') else {
        return Vec::new();
    };
    let Some(name) = file.strip_suffix(".jpg") else {
        return Vec::new();
    };
    (1..=CALTRANS_PAST_PICTURES)
        .rev()
        .map(|ago| Frame {
            label: format!("−{} min", ago * CALTRANS_PAST_MINUTES).into(),
            address: format!("{directory}/previous/{name}-{ago}.jpg").into(),
        })
        .collect()
}

async fn json(request: reqwest::RequestBuilder) -> Result<serde_json::Value, crate::Error> {
    let bytes = crate::http::body(request, MAX_LISTING_BYTES).await?;
    crate::http::parse_json(bytes).await
}

/// Panomax's day (`/1.0/cams/{cam}/images/day/{date}`): its `storage` and the times of
/// its `images`, each `panodata{storage}.panomax.com/cams/{cam}/{Y}/{M}/{D}/{time}`.
async fn panomax(cam: &str, date: NaiveDate) -> Result<Vec<Frame>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Webcams)?;
    let day = json(client.get(format!(
        "https://api.panomax.com/1.0/cams/{cam}/images/day/{date}"
    )))
    .await?;
    Ok(panomax_frames(cam, date, &day))
}

pub(super) fn panomax_frames(cam: &str, date: NaiveDate, day: &serde_json::Value) -> Vec<Frame> {
    let Some(storage) = day["storage"].as_u64() else {
        return Vec::new();
    };
    let (year, month, dom) = (date.year(), date.month(), date.day());
    day["images"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|image| image["available"] != false)
        .filter_map(|image| {
            let time = chrono::NaiveTime::parse_from_str(image["time"].as_str()?, "%H:%M:%S").ok()?;
            let stamp = time.format(PANOMAX_STAMP);
            Some(Frame {
                label: format!("{date} {}", time.format(CLOCK)).into(),
                address: format!(
                    "https://panodata{storage}.panomax.com/cams/{cam}/{year}/{month:02}/{dom:02}/{stamp}_default.jpg"
                )
                .into(),
            })
        })
        .collect()
}

/// Foto-Webcam.eu keeps every picture at `…/{Y}/{M}/{D}/{HHMM}_lm.jpg` beside
/// `current/` (1200 pixels wide), one every `interval` seconds of the day, up to `now`.
pub(super) fn foto_webcam(
    view: &str,
    interval: Option<u32>,
    date: NaiveDate,
    now: chrono::DateTime<chrono::Utc>,
) -> Vec<Frame> {
    let Some(base) = view.strip_suffix("/current/1200.jpg") else {
        return Vec::new();
    };
    let step = interval
        .unwrap_or(DEFAULT_FOTO_WEBCAM_INTERVAL_SECS)
        .clamp(60, SECONDS_PER_DAY);
    let now = now.with_timezone(&chrono_tz::Europe::Berlin);
    let end = if date == now.date_naive() {
        now.num_seconds_from_midnight()
    } else if date > now.date_naive() {
        return Vec::new();
    } else {
        SECONDS_PER_DAY - 1
    };
    let (year, month, dom) = (date.year(), date.month(), date.day());
    (0..=end)
        .step_by(step as usize)
        .map(|secs| {
            let (hour, minute) = (secs / 3600, secs / 60 % 60);
            Frame {
                label: format!("{date} {hour:02}:{minute:02}").into(),
                address: format!("{base}/{year}/{month:02}/{dom:02}/{hour:02}{minute:02}_lm.jpg")
                    .into(),
            }
        })
        .collect()
}

/// Digitraffic's last 24 hours of a station (`/stations/{id}/history`): each preset's
/// `history` of `lastModified` and `imageUrl`. The view's preset is the picture's name.
async fn digitraffic(station: &str, view: &str) -> Result<Vec<Frame>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Webcams)?;
    let history = json(
        client
            .get(format!(
                "https://tie.digitraffic.fi/api/weathercam/v1/stations/{station}/history"
            ))
            .header(DIGITRAFFIC_USER_HEADER, DIGITRAFFIC_USER),
    )
    .await?;
    Ok(digitraffic_frames(view, &history))
}

pub(super) fn digitraffic_frames(view: &str, history: &serde_json::Value) -> Vec<Frame> {
    let preset = view
        .rsplit('/')
        .next()
        .and_then(|name| name.strip_suffix(".jpg"))
        .unwrap_or_default();
    let presets = history["presets"].as_array().into_iter().flatten();
    presets
        .filter(|candidate| candidate["id"] == preset)
        .flat_map(|candidate| candidate["history"].as_array().into_iter().flatten())
        .filter_map(|picture| {
            let at = chrono::DateTime::parse_from_rfc3339(picture["lastModified"].as_str()?)
                .ok()?
                .with_timezone(&chrono_tz::Europe::Helsinki);
            Some(Frame {
                label: at.format(DATE_CLOCK).to_string().into(),
                address: picture["imageUrl"].as_str()?.into(),
            })
        })
        .collect()
}

/// A river camera's pictures, named `{cam}___{YYYY-MM-DDTHH-MM-SSZ}.jpg`, newest
/// first, as frames oldest first.
pub(super) fn river(directory: &str, names: Vec<String>) -> Vec<Frame> {
    let mut frames: Vec<Frame> = names
        .into_iter()
        .map(|name| {
            let label = name
                .rsplit_once("___")
                .and_then(|(_, stamp)| stamp.strip_suffix(".jpg"))
                .and_then(|stamp| {
                    chrono::NaiveDateTime::parse_from_str(stamp, "%Y-%m-%dT%H-%M-%SZ").ok()
                })
                .map(|at| chrono::Utc.from_utc_datetime(&at))
                .map_or_else(|| name.clone(), |at| at.format(DATE_CLOCK_UTC).to_string());
            Frame {
                label: label.into(),
                address: format!("{directory}{name}").into(),
            }
        })
        .collect();
    frames.reverse();
    frames
}
