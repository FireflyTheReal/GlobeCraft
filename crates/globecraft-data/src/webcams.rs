//! Live webcams (Julien 2026-12-05): public camera lists that need no key, read every
//! few hours, and the current picture of the camera the user picks. Which services
//! and why are in `docs/research/WEBCAM_SOURCES.md`; every one is official or the
//! operator's own list, never a directory of unsecured private cameras.
//!
//! A camera's picture is fetched only from its service's own image hosts
//! ([`WebcamSource::image_hosts`]): an address in a list is not trusted to point
//! anywhere else.
use globecraft_core::math::now_unix;
use std::sync::Arc;
use std::time::Duration;

mod decode;
#[cfg(test)]
mod tests;

/// The lists change by the week (a camera added, one taken down): read again after
/// this, and after a failure this long, then longer.
const REFRESH: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY: Duration = Duration::from_secs(5 * 60);
/// The largest list: DGT's DATEX II publication is about 4 MB, Panomax's 1.4 MB.
const MAX_LIST_BYTES: u64 = 32 * 1024 * 1024;
/// The largest picture: a Panomax panorama at its default size is about 2 MB.
const MAX_PICTURE_BYTES: u64 = 24 * 1024 * 1024;
/// A picture is scaled down to at most this many pixels on its longer side: room for
/// a panorama strip (Panomax 7889 × 800) within a GPU texture's usual limit.
const MAX_PICTURE_SIDE: u32 = 8192;
/// Digitraffic asks every client to name itself in this header.
const DIGITRAFFIC_USER_HEADER: &str = "Digitraffic-User";
const DIGITRAFFIC_USER: &str = "GlobeCraft";

/// Who publishes a camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WebcamSource {
    /// Panomax 360° and wide panoramas (Alps and beyond).
    Panomax,
    /// Foto-Webcam.eu, high-resolution Alpine cameras.
    FotoWebcam,
    /// Fintraffic's road-weather cameras (Finland).
    Digitraffic,
    /// The Spanish traffic authority's road cameras (DGT, DATEX II).
    Dgt,
    /// New Zealand's transport agency (NZTA Waka Kotahi).
    Nzta,
    /// Transport for London's JamCams.
    Tfl,
    /// USGS volcano cameras (Alaska, Cascades, Hawaii, Yellowstone).
    UsgsAshCam,
    /// GeoNet's volcano cameras (New Zealand).
    GeoNet,
}

impl WebcamSource {
    pub const ALL: [Self; 8] = [
        Self::Panomax,
        Self::FotoWebcam,
        Self::Digitraffic,
        Self::Dgt,
        Self::Nzta,
        Self::Tfl,
        Self::UsgsAshCam,
        Self::GeoNet,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Panomax => "Panomax",
            Self::FotoWebcam => "Foto-Webcam.eu",
            Self::Digitraffic => "Fintraffic Digitraffic",
            Self::Dgt => "DGT",
            Self::Nzta => "NZTA Waka Kotahi",
            Self::Tfl => "TfL JamCams",
            Self::UsgsAshCam => "USGS AshCam",
            Self::GeoNet => "GeoNet",
        }
    }

    /// Stable identifier for commands and settings.
    pub fn code(self) -> &'static str {
        match self {
            Self::Panomax => "panomax",
            Self::FotoWebcam => "foto_webcam",
            Self::Digitraffic => "digitraffic",
            Self::Dgt => "dgt",
            Self::Nzta => "nzta",
            Self::Tfl => "tfl",
            Self::UsgsAshCam => "usgs_ashcam",
            Self::GeoNet => "geonet",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|source| source.code() == code)
    }

    /// The credit its pictures ask for, as the service words it (not translated).
    pub fn credit(self) -> &'static str {
        match self {
            Self::Panomax => "© Panomax and the camera's owner",
            Self::FotoWebcam => "© Foto-Webcam.eu and the camera's operator",
            Self::Digitraffic => "Fintraffic / digitraffic.fi, CC BY 4.0",
            Self::Dgt => "Dirección General de Tráfico (DGT)",
            Self::Nzta => "NZ Transport Agency Waka Kotahi",
            Self::Tfl => "Powered by TfL Open Data",
            Self::UsgsAshCam => "USGS Volcano Hazards Program (public domain)",
            Self::GeoNet => "GeoNet (Earth Sciences New Zealand)",
        }
    }

    /// The service's home page, for its credit.
    pub fn home(self) -> &'static str {
        match self {
            Self::Panomax => "https://www.panomax.com/",
            Self::FotoWebcam => "https://www.foto-webcam.eu/",
            Self::Digitraffic => "https://www.digitraffic.fi/en/road-traffic/",
            Self::Dgt => "https://nap.dgt.es/",
            Self::Nzta => "https://www.nzta.govt.nz/traffic-and-travel-information/",
            Self::Tfl => "https://tfl.gov.uk/info-for/open-data-users/",
            Self::UsgsAshCam => "https://volcview.wr.usgs.gov/",
            Self::GeoNet => "https://www.geonet.org.nz/volcano/cameras",
        }
    }

    /// Its list of cameras.
    fn list(self) -> &'static str {
        match self {
            Self::Panomax => "https://api.panomax.com/1.0/instances/lists",
            Self::FotoWebcam => "https://www.foto-webcam.eu/webcam/include/metadata.php",
            Self::Digitraffic => "https://tie.digitraffic.fi/api/weathercam/v1/stations",
            Self::Dgt => {
                "https://nap.dgt.es/datex2/v3/dgt/DevicePublication/camaras_datex2_v37.xml"
            }
            Self::Nzta => "https://trafficnz.info/service/traffic/rest/4/cameras/all",
            Self::Tfl => "https://api.tfl.gov.uk/Place/Type/JamCam",
            Self::UsgsAshCam => "https://volcview.wr.usgs.gov/ashcam-api/webcamApi/webcams",
            Self::GeoNet => "https://images.geonet.org.nz/volcano/cameras/all.json",
        }
    }

    /// The only hosts its pictures are fetched from.
    pub fn image_hosts(self) -> &'static [&'static str] {
        match self {
            Self::Panomax => &["live-image.panomax.com"],
            // Its partners' cameras are served by their own sites.
            Self::FotoWebcam => &[
                "www.foto-webcam.eu",
                "www.foto-webcam.net",
                "foto-webcam.ch",
                "terra-hd.com",
                "sauerland.camera",
                "www.megacam.at",
                "www.stwo.biz",
                "www.jens-oerter.de",
            ],
            Self::Digitraffic => &["weathercam.digitraffic.fi"],
            Self::Dgt => &["etraffic.dgt.es"],
            Self::Nzta => &["www.trafficnz.info"],
            Self::Tfl => &["s3-eu-west-1.amazonaws.com"],
            Self::UsgsAshCam => &["volcview.wr.usgs.gov"],
            Self::GeoNet => &["images.geonet.org.nz"],
        }
    }
}

/// One camera.
#[derive(Clone, Debug, PartialEq)]
pub struct Webcam {
    pub source: WebcamSource,
    pub id: Arc<str>,
    pub name: Arc<str>,
    pub lat: f64,
    pub lon: f64,
    /// The middle of what it sees (degrees clockwise from north), when published.
    pub heading_deg: Option<f32>,
    /// How wide it sees (degrees), when published; 360 for a full panorama.
    pub fov_deg: Option<f32>,
    /// Its current pictures, one per view (a Finnish station turns to two or three),
    /// the first shown first.
    pub views: Arc<[Arc<str>]>,
    /// Its page at the service, when it has one.
    pub page: Option<Arc<str>>,
}

/// A view at least this wide is a whole panorama.
const FULL_PANORAMA_DEG: f32 = 359.0;
/// A view at least this wide is shown as a strip to look along.
const WIDE_DEG: f32 = 150.0;

impl Webcam {
    /// A 360° panorama.
    pub fn panorama(&self) -> bool {
        self.fov_deg.is_some_and(|fov| fov >= FULL_PANORAMA_DEG)
    }

    /// Wide enough that its picture is a strip (a panorama or nearly one).
    pub fn wide(&self) -> bool {
        self.fov_deg.is_some_and(|fov| fov >= WIDE_DEG)
    }
}

/// One service's list as it was last read.
#[derive(Default)]
struct Feed {
    fetch: crate::live::Fetch<Vec<Webcam>>,
    cameras: Vec<Webcam>,
}

/// The cameras of every service, read again every few hours while the layer shows.
pub struct LiveWebcams {
    feeds: Vec<(WebcamSource, Feed)>,
    current: Arc<[Webcam]>,
}

impl Default for LiveWebcams {
    fn default() -> Self {
        Self {
            feeds: WebcamSource::ALL
                .into_iter()
                .map(|source| (source, Feed::default()))
                .collect(),
            current: Arc::from(Vec::new()),
        }
    }
}

impl LiveWebcams {
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        repaint: impl Fn() + Send + Sync + Clone + 'static,
    ) {
        let mut changed = false;
        for (source, feed) in &mut self.feeds {
            let source = *source;
            if let Some(cameras) = feed.fetch.receive(source.name()) {
                feed.cameras = cameras;
                changed = true;
            }
            feed.fetch.start_when_due(
                runtime,
                crate::live::ENABLED && enabled,
                (Some(REFRESH), RETRY),
                repaint.clone(),
                move || download(source),
            );
        }
        if changed {
            self.current = self
                .feeds
                .iter()
                .flat_map(|(_, feed)| feed.cameras.iter().cloned())
                .collect();
        }
    }

    /// Every camera read so far; the same list until a service's list changes.
    pub fn shared_snapshot(&self) -> Arc<[Webcam]> {
        Arc::clone(&self.current)
    }

    /// Cameras as if just read, for tests and screenshots.
    pub fn show_recorded(&mut self, cameras: Vec<Webcam>) {
        for (source, feed) in &mut self.feeds {
            feed.cameras = cameras
                .iter()
                .filter(|camera| camera.source == *source)
                .cloned()
                .collect();
            feed.fetch.loaded();
        }
        self.current = cameras.into();
    }

    /// How many cameras each service gave, and why a service's last read failed.
    pub fn sources(&self) -> Vec<SourceStatus> {
        self.feeds
            .iter()
            .map(|(source, feed)| SourceStatus {
                source: *source,
                cameras: feed.cameras.len(),
                error: feed.fetch.error().map(ToString::to_string),
            })
            .collect()
    }
}

/// One service's state for the Layers pane.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceStatus {
    pub source: WebcamSource,
    pub cameras: usize,
    pub error: Option<String>,
}

/// Reads one service's list and decodes it off the async workers.
async fn download(source: WebcamSource) -> Result<Vec<Webcam>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Webcams)?;
    let mut request = client.get(source.list());
    request = match source {
        WebcamSource::Digitraffic => request.header(DIGITRAFFIC_USER_HEADER, DIGITRAFFIC_USER),
        WebcamSource::Nzta => request.header(reqwest::header::ACCEPT, "application/json"),
        _ => request,
    };
    let bytes = crate::http::body(request, MAX_LIST_BYTES).await?;
    let now = now_unix();
    crate::cpu::run(crate::cpu::Service::Features, move || {
        decode::list(source, &bytes, now)
    })
    .await
}

use crate::street_photos::Picture;

/// A picked camera's current picture, fetched in the background (by default: none
/// coming).
#[derive(Default)]
pub struct WebcamPick {
    arrived: Arc<std::sync::Mutex<Arrived>>,
}

type Arrived = Option<Result<Picture, crate::Error>>;

impl WebcamPick {
    /// Starts fetching view `view` of `camera`; `repaint` is called when it is done,
    /// either way.
    pub fn start(
        runtime: &crate::runtime::ServiceRuntime,
        camera: &Webcam,
        view: usize,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let arrived: Arc<std::sync::Mutex<Arrived>> = Arc::default();
        let slot = Arc::clone(&arrived);
        let address = camera.views.get(view).cloned();
        let source = camera.source;
        runtime.spawn(async move {
            let result = match address {
                Some(address) => fetch_picture(source, &address).await,
                None => Err(crate::Error::msg("the camera has no such view")),
            };
            if let Err(error) = &result {
                crate::log_line!("A webcam picture did not load: {error}");
            }
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(result);
            }
            repaint();
        });
        Self { arrived }
    }

    /// The picture once it has arrived, handed over once.
    pub fn take(&self) -> Option<Result<Picture, crate::Error>> {
        self.arrived.lock().ok()?.take()
    }
}

/// Whether `address` is an HTTPS address on one of `source`'s image hosts.
fn allowed_picture(source: WebcamSource, address: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(address) else {
        return false;
    };
    url.scheme() == "https"
        && url.port().is_none()
        && url
            .host_str()
            .is_some_and(|host| source.image_hosts().contains(&host))
}

async fn fetch_picture(source: WebcamSource, address: &str) -> Result<Picture, crate::Error> {
    if !allowed_picture(source, address) {
        return Err(crate::Error::msg(format!(
            "a {} picture outside its image hosts was refused",
            source.name()
        )));
    }
    let client = crate::http::client(crate::http::Policy::Webcams)?;
    let bytes = crate::http::body(client.get(address), MAX_PICTURE_BYTES).await?;
    crate::cpu::run(crate::cpu::Service::Files, move || picture(&bytes)).await
}

/// A JPEG (or PNG, WebP) as RGBA pixels, scaled down to [`MAX_PICTURE_SIDE`].
fn picture(bytes: &[u8]) -> Result<Picture, crate::Error> {
    let mut image = crate::bounded::image(bytes, crate::bounded::ImageLimit::WORLD)?;
    if image.width().max(image.height()) > MAX_PICTURE_SIDE {
        image = image.resize(
            MAX_PICTURE_SIDE,
            MAX_PICTURE_SIDE,
            image::imageops::FilterType::Triangle,
        );
    }
    let rgba = image.to_rgba8();
    Ok(Picture {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
}
