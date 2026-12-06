//! The webcam services: names, credits, lists, picture hosts and how often their
//! pictures change.

/// Who publishes a camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WebcamSource {
    /// Panomax 360° and wide panoramas (Alps and beyond).
    Panomax,
    /// Foto-Webcam.eu, high-resolution Alpine cameras, and its partners'.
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
    /// USGS river cameras at stream gauges (HIVIS / NIMS).
    UsgsRivers,
    /// Caltrans' highway cameras (California, twelve district lists).
    Caltrans,
    /// Virginia DOT's 511 cameras.
    Vdot,
    /// Delaware DOT's cameras: live video only, a still taken from it.
    Deldot,
    /// Lithuania's road cameras (Via Lietuva, eismoinfo.lt): its website's own list,
    /// not an open-data release, so off until the user turns it on.
    Lithuania,
    /// South Tyrol's Open Data Hub: Dolomites ski areas, the A22 motorway and tourism
    /// offices' cameras released as CC0.
    OpenDataHub,
    /// Roundshot 360° livecams, found by following each camera's list of others; off
    /// until the user turns it on (Roundshot shares its pictures through partners).
    Roundshot,
    /// Windy's worldwide catalogue, with the user's key (Settings › Keys).
    Windy,
}

impl WebcamSource {
    pub const ALL: [Self; 16] = [
        Self::Panomax,
        Self::FotoWebcam,
        Self::Digitraffic,
        Self::Dgt,
        Self::Nzta,
        Self::Tfl,
        Self::UsgsAshCam,
        Self::GeoNet,
        Self::UsgsRivers,
        Self::Caltrans,
        Self::Vdot,
        Self::Deldot,
        Self::Lithuania,
        Self::OpenDataHub,
        Self::Roundshot,
        Self::Windy,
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
            Self::UsgsRivers => "USGS river cameras",
            Self::Caltrans => "Caltrans",
            Self::Vdot => "Virginia 511 (VDOT)",
            Self::Deldot => "DelDOT (Delaware)",
            Self::Lithuania => "Via Lietuva (eismoinfo.lt)",
            Self::OpenDataHub => "Open Data Hub (South Tyrol)",
            Self::Roundshot => "Roundshot",
            Self::Windy => "Windy Webcams",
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
            Self::UsgsRivers => "usgs_rivers",
            Self::Caltrans => "caltrans",
            Self::Vdot => "vdot",
            Self::Deldot => "deldot",
            Self::Lithuania => "lithuania",
            Self::OpenDataHub => "opendatahub",
            Self::Roundshot => "roundshot",
            Self::Windy => "windy",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|source| source.code() == code)
    }

    /// Shown unless the user turns it off: the services whose list is published for
    /// reuse. Lithuania's list is its website's and Roundshot shares its pictures
    /// through partners, so they wait to be turned on.
    pub fn default_on(self) -> bool {
        !matches!(self, Self::Lithuania | Self::Roundshot)
    }

    /// The user's key it needs, when it needs one.
    pub fn key(self) -> Option<&'static str> {
        (self == Self::Windy).then_some(crate::keys::WINDY)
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
            Self::UsgsRivers => "USGS HIVIS (public domain)",
            Self::Caltrans => "Caltrans",
            Self::Vdot => "Virginia Department of Transportation (511 Virginia)",
            Self::Deldot => "Delaware Department of Transportation (DelDOT)",
            Self::Lithuania => "Via Lietuva, eismoinfo.lt",
            Self::OpenDataHub => {
                "Open Data Hub (NOI Techpark), CC0; pictures by each camera's operator"
            }
            Self::Roundshot => "© Roundshot / Seitz Phototechnik and the camera's owner",
            Self::Windy => "Webcams provided by windy.com",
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
            Self::UsgsRivers => "https://apps.usgs.gov/hivis/",
            Self::Caltrans => "https://cwwp2.dot.ca.gov/documentation/cctv/cctv.htm",
            Self::Vdot => "https://511.vdot.virginia.gov/",
            Self::Deldot => "https://deldot.gov/map/",
            Self::Lithuania => "https://eismoinfo.lt/",
            Self::OpenDataHub => "https://opendatahub.com/",
            Self::Roundshot => "https://www.roundshot.com/en/livecam-references.html/102",
            Self::Windy => "https://www.windy.com/webcams",
        }
    }

    /// Its list of cameras (Windy's is asked for by the view, see `windy`).
    pub(super) fn list(self) -> &'static str {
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
            Self::UsgsRivers => "https://api.waterdata.usgs.gov/nims/v0/cameras?enabled=true",
            // District 1's; `CALTRANS_DISTRICTS` are read alike.
            Self::Caltrans => "https://cwwp2.dot.ca.gov/data/d1/cctv/cctvStatusD01.json",
            Self::Vdot => "https://511.vdot.virginia.gov/services/511/map/layers/map/cams",
            Self::Deldot => "https://tmc.deldot.gov/json/videocamera.json",
            Self::Lithuania => {
                "https://eismoinfo.lt/eismoinfo-backend/layer-static-features/VKR?lks=false"
            }
            // Only the fields read, which shrinks it from 13 MB to under 1 MB.
            Self::OpenDataHub => {
                "https://tourism.api.opendatahub.com/v1/WebcamInfo?pagesize=5000&active=true&removenullvalues=true&fields=Id,Active,Shortname,Webcamname,GpsPoints,Webcamurl,Streamurl,LicenseInfo"
            }
            // The first camera page of the crawl (see `roundshot`).
            Self::Roundshot => "https://zermatt.roundshot.com/glacierparadise/settings.json",
            Self::Windy => "https://api.windy.com/webcams/api/v3/webcams",
        }
    }

    /// The only hosts its pictures are fetched from. `*.example.com` stands for any
    /// host under that domain (Panomax spreads its archive over `panodata{N}`).
    pub fn image_hosts(self) -> &'static [&'static str] {
        match self {
            Self::Panomax => &["live-image.panomax.com", "*.panomax.com"],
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
            Self::UsgsRivers => &["usgs-nims-images.s3.amazonaws.com"],
            Self::Caltrans => &["cwwp2.dot.ca.gov"],
            Self::Vdot => &["snapshot.vdotcameras.com"],
            // Its stream, a still taken from it (see `stream_hosts`).
            Self::Deldot => &["video.deldot.gov"],
            Self::Lithuania => &["eismoinfo.lt"],
            // The hosts its CC0 cameras' pictures were on (5 Dec 2026); a camera that
            // moves elsewhere is left out until it is added here.
            Self::OpenDataHub => &[
                "wtvthmb.feratel.com",
                "wtvpict.feratel.com",
                "www.autobrennero.it",
                "vrealcam.com",
                "4k.realcam.it",
                "www.realcam4k.it",
                "webcams.kronplatz.com",
                "valfiorentinadolomiti.it",
                "valfiorentinalive.it",
                "www.gitschberg-jochtal.com",
                "jochgrimm.com",
                "oclini.com",
                "webcam.faloriacristallo.it",
                "livepanorama.it",
                "*.it-wms.com",
                "dreizinnen.panocloud.webcam",
                "api.scenaridigitali.com",
                "sslsites.de",
                "www.sockerhof.it",
                "www.palafavera.com",
                "www.montagnaitalia.it",
            ],
            // Camera pages on the operators' subdomains, pictures on `storage{N}`.
            Self::Roundshot => &["*.roundshot.com"],
            Self::Windy => &["imgproxy.windy.com"],
        }
    }

    /// The only hosts its live video (HLS playlists and segments) is fetched from.
    pub fn stream_hosts(self) -> &'static [&'static str] {
        match self {
            // `media-sfs{N}.vdotcameras.com`.
            Self::Vdot => &["*.vdotcameras.com"],
            Self::Caltrans => &["wzmedia.dot.ca.gov"],
            Self::Deldot => &["video.deldot.gov"],
            _ => &[],
        }
    }

    /// About how often a camera takes a new picture: a picture shown is fetched again
    /// after this (seconds).
    pub fn refresh_secs(self) -> u64 {
        match self {
            Self::Tfl | Self::Nzta | Self::Vdot | Self::Deldot => 120,
            Self::Dgt | Self::Lithuania => 300,
            Self::UsgsRivers => 900,
            _ => 600,
        }
    }
}

/// Caltrans' districts, each with its own list.
pub(super) const CALTRANS_DISTRICTS: std::ops::RangeInclusive<u8> = 1..=12;

/// District `district`'s Caltrans list.
pub(super) fn caltrans_list(district: u8) -> String {
    format!("https://cwwp2.dot.ca.gov/data/d{district}/cctv/cctvStatusD{district:02}.json")
}
