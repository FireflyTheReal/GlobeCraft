//! The webcam services: names, credits, lists, picture hosts and how often their
//! pictures change.
pub use super::cars::CarsState;
pub use super::ibi::Ibi511;
pub use super::iteris::IterisState;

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
    /// Maryland CHART's cameras: live video only, a still taken from it.
    Maryland,
    /// New York City DOT's cameras.
    NycDot,
    /// Toronto's RESCU traffic cameras (Open Government Licence – Toronto).
    Toronto,
    /// Calgary's traffic cameras (Open Government Licence – City of Calgary).
    Calgary,
    /// DriveBC's highway cameras (British Columbia), each with the way it looks.
    DriveBc,
    /// Hong Kong Transport Department's traffic snapshots.
    HongKong,
    /// Singapore LTA's traffic images (the checkpoints and Sentosa since June 2026).
    Singapore,
    /// The Slovenian Environment Agency's weather cameras, one for each way a station looks.
    Arso,
    /// MET Norway's station cameras (Svalbard, Jan Mayen, the coast and mountains).
    MetNorway,
    /// Washington State DOT's cameras, with the user's access code.
    Wsdot,
    /// Ohio DOT's OHGO cameras, with the user's key.
    Ohgo,
    /// Oregon DOT's TripCheck cameras, with the user's key.
    TripCheck,
    /// Transport for NSW's Live Traffic cameras, with the user's key.
    Nsw,
    /// Queensland's QLDTraffic road and flood cameras, with the user's key.
    Qld,
    /// Korea's national ITS cameras (expressways and national roads): live video, with the user's key.
    KoreaIts,
    /// A "511" site on IBI's platform, with the user's key for it.
    Ibi(Ibi511),
    /// A state's map on Castle Rock's CARS "511x" platform (off by default).
    Cars(CarsState),
    /// A state's map on Iteris' platform (off by default).
    Iteris(IterisState),
    /// TxDOT's ITS website district lists (off by default).
    TxDot,
    /// AviationWX.org's airfield cameras, each with its heading.
    AviationWx,
    /// Iceland's road administration (Vegagerðin).
    Vegagerdin,
    /// Sweden's Trafikverket, with the user's key; each camera's direction in degrees.
    Trafikverket,
    /// The FAA's weather cameras (a token from its program office): bearing and field
    /// of view for every camera.
    Faa,
    /// Statens vegvesen's DATEX II cameras (a user name and password by email).
    Vegvesen,
    /// Iowa DOT's cameras (CC BY 4.0), about half with live video.
    IowaDot,
    /// Illinois DOT's Gateway cameras, with the regional partners' (CC BY-SA 2.0).
    Illinois,
    /// North Dakota DOT's travel map cameras, each way a site looks (off by default).
    NorthDakota,
    /// MoDOT's traveler map: live video only, a still taken from it (off by default).
    MoDot,
    /// The City of Austin's traffic cameras (public domain).
    Austin,
    /// Seattle DOT's own cameras on its traveler map (off by default).
    Seattle,
    /// The City of Vancouver's traffic cameras (Open Government Licence – Vancouver).
    Vancouver,
    /// The City of Ottawa's traffic cameras, with the user's open-data certificate.
    Ottawa,
    /// The National Park Service's webcams, with the user's key.
    Nps,
    /// NOAA NDBC's BuoyCAMs: six cameras around each buoy, joined in a strip.
    NdbcBuoys,
    /// The Japan Meteorological Agency's volcano cameras, each at the volcano it watches.
    JmaVolcano,
    /// NOAA GML's baseline observatories (Mauna Loa, the South Pole, Utqiaġvik).
    NoaaGml,
    /// Montenegro's motorway and Sozina tunnel cameras on IPCamLive (off by default).
    Montenegro,
    /// Kentucky's GoKY map cameras (off by default).
    Kentucky,
    /// New Mexico's NMRoads map cameras (off by default).
    NmRoads,
    /// OnTheSnow's ski-resort webcams, with a Partner API key licensed by Mountain News.
    OnTheSnow,
    /// The US Antarctic Program's cameras at McMurdo, the South Pole and Palmer.
    Usap,
    /// The British Antarctic Survey's station cameras (personal use; off by default).
    Bas,
    /// The Australian Antarctic Division's station cameras (personal use; off by default).
    Aad,
    /// AMRDC's weather-station cameras around McMurdo.
    Amrdc,
    /// Windy's worldwide catalogue, with the user's key (Settings › Keys).
    Windy,
}

impl WebcamSource {
    pub const ALL: [Self; 85] = [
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
        Self::Maryland,
        Self::NycDot,
        Self::Toronto,
        Self::Calgary,
        Self::DriveBc,
        Self::HongKong,
        Self::Singapore,
        Self::Arso,
        Self::MetNorway,
        Self::Wsdot,
        Self::Ohgo,
        Self::TripCheck,
        Self::Nsw,
        Self::Qld,
        Self::KoreaIts,
        Self::Ibi(Ibi511::Ontario),
        Self::Ibi(Ibi511::Alberta),
        Self::Ibi(Ibi511::Yukon),
        Self::Ibi(Ibi511::NewBrunswick),
        Self::Ibi(Ibi511::Newfoundland),
        Self::Ibi(Ibi511::Georgia),
        Self::Ibi(Ibi511::Arizona),
        Self::Ibi(Ibi511::Nevada),
        Self::Ibi(Ibi511::Utah),
        Self::Ibi(Ibi511::Wisconsin),
        Self::Ibi(Ibi511::Idaho),
        Self::Ibi(Ibi511::Louisiana),
        Self::Ibi(Ibi511::Pennsylvania),
        Self::Ibi(Ibi511::Florida),
        Self::Ibi(Ibi511::Connecticut),
        Self::Ibi(Ibi511::NewEngland),
        Self::Ibi(Ibi511::Alaska),
        Self::Ibi(Ibi511::Manitoba),
        Self::Ibi(Ibi511::Saskatchewan),
        Self::Ibi(Ibi511::NovaScotia),
        Self::Ibi(Ibi511::SouthAfrica),
        Self::Ibi(Ibi511::NorthCarolina),
        Self::Cars(CarsState::Colorado),
        Self::Cars(CarsState::Minnesota),
        Self::Cars(CarsState::NewYork),
        Self::Iteris(IterisState::SouthDakota),
        Self::Iteris(IterisState::Montana),
        Self::Iteris(IterisState::SouthCarolina),
        Self::TxDot,
        Self::AviationWx,
        Self::Vegagerdin,
        Self::Trafikverket,
        Self::Faa,
        Self::Vegvesen,
        Self::IowaDot,
        Self::Illinois,
        Self::NorthDakota,
        Self::MoDot,
        Self::Austin,
        Self::Seattle,
        Self::Vancouver,
        Self::Ottawa,
        Self::Nps,
        Self::NdbcBuoys,
        Self::JmaVolcano,
        Self::NoaaGml,
        Self::Montenegro,
        Self::Kentucky,
        Self::NmRoads,
        Self::OnTheSnow,
        Self::Usap,
        Self::Bas,
        Self::Aad,
        Self::Amrdc,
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
            Self::Maryland => "Maryland CHART",
            Self::NycDot => "NYC DOT",
            Self::Toronto => "Toronto (RESCU)",
            Self::Calgary => "Calgary",
            Self::DriveBc => "DriveBC (British Columbia)",
            Self::HongKong => "Hong Kong Transport Department",
            Self::Singapore => "Singapore LTA",
            Self::Arso => "ARSO (Slovenia)",
            Self::MetNorway => "MET Norway",
            Self::Wsdot => "WSDOT (Washington)",
            Self::Ohgo => "OHGO (Ohio)",
            Self::TripCheck => "TripCheck (Oregon)",
            Self::Nsw => "Live Traffic NSW",
            Self::Qld => "QLDTraffic (Queensland)",
            Self::KoreaIts => "Korea ITS",
            Self::Ibi(site) => site.site().name,
            Self::TxDot => "TxDOT (Texas)",
            Self::AviationWx => "AviationWX.org (airfields)",
            Self::Vegagerdin => "Vegagerðin (Iceland)",
            Self::Trafikverket => "Trafikverket (Sweden)",
            Self::Faa => "FAA WeatherCams",
            Self::Vegvesen => "Statens vegvesen (Norway)",
            Self::Cars(site) => site.site().name,
            Self::Iteris(site) => site.site().name,
            Self::IowaDot => "Iowa DOT",
            Self::Illinois => "Illinois DOT (Gateway)",
            Self::NorthDakota => "NDDOT (North Dakota)",
            Self::MoDot => "MoDOT (Missouri)",
            Self::Austin => "Austin Transportation",
            Self::Seattle => "Seattle DOT",
            Self::Vancouver => "City of Vancouver",
            Self::Ottawa => "City of Ottawa",
            Self::Nps => "National Park Service",
            Self::NdbcBuoys => "NOAA NDBC BuoyCAM",
            Self::JmaVolcano => "JMA volcano cameras (Japan)",
            Self::NoaaGml => "NOAA GML observatories",
            Self::Montenegro => "Montenegro (Monteput, IPCamLive)",
            Self::Kentucky => "GoKY (Kentucky)",
            Self::NmRoads => "NMRoads (New Mexico)",
            Self::OnTheSnow => "OnTheSnow ski resorts",
            Self::Usap => "US Antarctic Program",
            Self::Bas => "British Antarctic Survey",
            Self::Aad => "Australian Antarctic Division",
            Self::Amrdc => "AMRDC weather stations (McMurdo)",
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
            Self::Maryland => "maryland",
            Self::NycDot => "nycdot",
            Self::Toronto => "toronto",
            Self::Calgary => "calgary",
            Self::DriveBc => "drivebc",
            Self::HongKong => "hongkong",
            Self::Singapore => "singapore",
            Self::Arso => "arso",
            Self::MetNorway => "metnorway",
            Self::Wsdot => "wsdot",
            Self::Ohgo => "ohgo",
            Self::TripCheck => "tripcheck",
            Self::Nsw => "nsw",
            Self::Qld => "qld",
            Self::KoreaIts => "korea_its",
            Self::Ibi(site) => site.site().code,
            Self::TxDot => "txdot",
            Self::AviationWx => "aviationwx",
            Self::Vegagerdin => "vegagerdin",
            Self::Trafikverket => "trafikverket",
            Self::Faa => "faa",
            Self::Vegvesen => "vegvesen",
            Self::Cars(site) => site.site().code,
            Self::Iteris(site) => site.site().code,
            Self::IowaDot => "iowa_dot",
            Self::Illinois => "illinois",
            Self::NorthDakota => "nddot",
            Self::MoDot => "modot",
            Self::Austin => "austin",
            Self::Seattle => "seattle",
            Self::Vancouver => "vancouver",
            Self::Ottawa => "ottawa",
            Self::Nps => "nps",
            Self::NdbcBuoys => "ndbc",
            Self::JmaVolcano => "jma_volcano",
            Self::NoaaGml => "noaa_gml",
            Self::Montenegro => "montenegro",
            Self::Kentucky => "kentucky",
            Self::NmRoads => "nmroads",
            Self::OnTheSnow => "onthesnow",
            Self::Usap => "usap",
            Self::Bas => "bas",
            Self::Aad => "aad",
            Self::Amrdc => "amrdc",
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
        // CARS, Iteris, TxDOT, North Dakota, MoDOT, Seattle, Kentucky and NMRoads
        // lists are their maps'
        // own feeds, and Montenegro's cameras are shown for viewing, without published
        // terms.
        !matches!(
            self,
            Self::Lithuania
                | Self::Roundshot
                | Self::Cars(_)
                | Self::Iteris(_)
                | Self::TxDot
                | Self::NorthDakota
                | Self::MoDot
                | Self::Seattle
                | Self::Montenegro
                | Self::Kentucky
                | Self::NmRoads
                | Self::Bas
                | Self::Aad
        )
    }

    /// The user's key it needs, when it needs one.
    pub fn key(self) -> Option<&'static str> {
        use crate::keys;
        match self {
            Self::Windy => Some(keys::WINDY),
            Self::Wsdot => Some(keys::WSDOT),
            Self::Ohgo => Some(keys::OHGO),
            Self::TripCheck => Some(keys::TRIPCHECK),
            Self::Nsw => Some(keys::NSW),
            Self::Qld => Some(keys::QLD),
            Self::KoreaIts => Some(keys::KOREA_ITS),
            Self::Ibi(site) => Some(site.site().key),
            Self::Trafikverket => Some(keys::TRAFIKVERKET),
            Self::Faa => Some(keys::FAA),
            Self::Vegvesen => Some(keys::VEGVESEN),
            Self::Ottawa => Some(keys::OTTAWA),
            Self::Nps => Some(keys::NPS),
            Self::OnTheSnow => Some(keys::ONTHESNOW),
            _ => None,
        }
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
            Self::Maryland => "Maryland DOT State Highway Administration, CHART",
            Self::NycDot => "New York City Department of Transportation",
            Self::Toronto => {
                "Contains information licensed under the Open Government Licence – Toronto"
            }
            Self::Calgary => {
                "Contains information licensed under the Open Government Licence – City of Calgary"
            }
            Self::DriveBc => {
                "DriveBC, BC Ministry of Transportation and Transit (Open Government Licence – British Columbia)"
            }
            Self::HongKong => "Transport Department, HKSAR Government (DATA.GOV.HK)",
            Self::Singapore => "LTA traffic images via data.gov.sg (Singapore Open Data Licence)",
            Self::Arso => "Vir: ARSO (Slovenian Environment Agency)",
            Self::MetNorway => "MET Norway (Meteorologisk institutt)",
            Self::Wsdot => "Washington State Department of Transportation",
            Self::Ohgo => "Ohio Department of Transportation, OHGO",
            Self::TripCheck => "Oregon Department of Transportation, TripCheck",
            Self::Nsw => "Transport for NSW, Live Traffic NSW (CC BY)",
            Self::Qld => {
                "QLDTraffic, Queensland Department of Transport and Main Roads (CC BY 4.0)"
            }
            Self::KoreaIts => "National Transport Information Center (ITS Korea)",
            Self::Ibi(site) => site.site().credit,
            Self::TxDot => "Texas Department of Transportation (ITS website)",
            Self::AviationWx => "Weather data from AviationWX.org",
            Self::Vegagerdin => "Vegagerðin (Icelandic Road and Coastal Administration)",
            Self::Trafikverket => "Trafikverket (Swedish Transport Administration)",
            Self::Faa => "FAA Weather Camera Program",
            Self::Vegvesen => "Statens vegvesen (NLOD)",
            Self::Cars(site) => site.site().credit,
            Self::Iteris(site) => site.site().credit,
            Self::IowaDot => "Iowa Department of Transportation (CC BY 4.0)",
            Self::Illinois => "Illinois Department of Transportation (CC BY-SA 2.0)",
            Self::NorthDakota => "North Dakota Department of Transportation",
            Self::MoDot => "Missouri Department of Transportation",
            Self::Austin => "City of Austin Transportation and Public Works (public domain)",
            Self::Seattle => "Seattle Department of Transportation",
            Self::Vancouver => {
                "Contains information licensed under the Open Government Licence – Vancouver"
            }
            Self::Ottawa => {
                "Contains information licensed under the Open Government Licence – City of Ottawa"
            }
            Self::Nps => "National Park Service",
            Self::NdbcBuoys => "NOAA National Data Buoy Center (public domain)",
            Self::JmaVolcano => "Source: Japan Meteorological Agency website",
            Self::NoaaGml => "NOAA Global Monitoring Laboratory (public domain)",
            Self::Montenegro => "Monteput / Government of Montenegro, via IPCamLive",
            Self::Kentucky => "Kentucky Transportation Cabinet, GoKY (TRIMARC)",
            Self::NmRoads => "New Mexico Department of Transportation, NMRoads",
            Self::OnTheSnow => "OnTheSnow (Mountain News)",
            Self::Usap => "U.S. Antarctic Program, National Science Foundation",
            Self::Bas => "© British Antarctic Survey (UKRI); research and personal use",
            Self::Aad => {
                "© Commonwealth of Australia (Australian Antarctic Division); personal use"
            }
            Self::Amrdc => {
                "Antarctic Meteorological Research and Data Center, University of Wisconsin–Madison (NSF); NIWC"
            }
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
            Self::Maryland => "https://chart.maryland.gov/",
            Self::NycDot => "https://webcams.nyctmc.org/",
            Self::Toronto => "https://open.toronto.ca/dataset/traffic-cameras/",
            Self::Calgary => {
                "https://data.calgary.ca/Transportation-Transit/Traffic-Camera-Locations/k7p9-kppz"
            }
            Self::DriveBc => "https://www.drivebc.ca/",
            Self::HongKong => {
                "https://data.gov.hk/en-data/dataset/hk-td-tis_2-traffic-snapshot-images"
            }
            Self::Singapore => "https://data.gov.sg/",
            Self::Arso => "https://meteo.arso.gov.si/",
            Self::MetNorway => "https://obs-view.met.no/obswebcam/",
            Self::Wsdot => "https://wsdot.wa.gov/traffic/api/",
            Self::Ohgo => "https://publicapi.ohgo.com/",
            Self::TripCheck => "https://tripcheck.com/Pages/API",
            Self::Nsw => "https://opendata.transport.nsw.gov.au/",
            Self::Qld => "https://qldtraffic.qld.gov.au/",
            Self::KoreaIts => "https://www.its.go.kr/opendata/",
            Self::Ibi(site) => site.site().home,
            Self::TxDot => "https://its.txdot.gov/",
            Self::AviationWx => "https://aviationwx.org/",
            Self::Vegagerdin => "https://www.vegagerdin.is/",
            Self::Trafikverket => "https://data.trafikverket.se/",
            Self::Faa => "https://weathercams.faa.gov/",
            Self::Vegvesen => {
                "https://www.vegvesen.no/en/fag/technology/open-data/a-selection-of-open-data/what-is-datex/"
            }
            Self::Cars(site) => site.site().home,
            Self::Iteris(site) => site.site().home,
            Self::IowaDot => "https://www.511ia.org/",
            Self::Illinois => "https://www.gettingaroundillinois.com/",
            Self::NorthDakota => "https://travel.dot.nd.gov/",
            Self::MoDot => "https://traveler.modot.org/",
            Self::Austin => "https://data.austintexas.gov/d/b4k4-adkb",
            Self::Seattle => "https://web.seattle.gov/Travelers/",
            Self::Vancouver => "https://opendata.vancouver.ca/explore/dataset/web-cam-url-links/",
            Self::Ottawa => {
                "https://traffic.ottawa.ca/en/traffic-map-data-lists-and-resources/about-the-data"
            }
            Self::Nps => "https://www.nps.gov/subjects/developer/",
            Self::NdbcBuoys => "https://www.ndbc.noaa.gov/buoycams.shtml",
            Self::JmaVolcano => "https://www.data.jma.go.jp/vois/data/obs/volcam/volcam.php",
            Self::NoaaGml => "https://gml.noaa.gov/obop/",
            Self::Montenegro => "https://www.ipcamlive.com/",
            Self::Kentucky => "https://goky.ky.gov/",
            Self::NmRoads => "https://nmroads.com/",
            Self::OnTheSnow => "https://www.onthesnow.com/",
            Self::Usap => "https://www.usap.gov/videoclipsandmaps/",
            Self::Bas => "https://files.bas.ac.uk/webcams/pub/",
            Self::Aad => "https://www.antarctica.gov.au/antarctic-operations/webcams/",
            Self::Amrdc => {
                "https://amrdc.ssec.wisc.edu/real-time-data/surface/niwc-aws-webcam-images"
            }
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
            Self::Maryland => "https://chart.maryland.gov/DataFeeds/GetCamerasJson",
            Self::NycDot => "https://webcams.nyctmc.org/api/cameras/",
            Self::Toronto => {
                "https://gis.toronto.ca/arcgis/rest/services/cot_geospatial2/MapServer/3/query?where=1%3D1&outFields=REC_ID,MAINROAD,CROSSROAD,IMAGEURL,LATITUDE,LONGITUDE&f=geojson"
            }
            Self::Calgary => "https://data.calgary.ca/resource/k7p9-kppz.json",
            Self::DriveBc => {
                "https://catalogue.data.gov.bc.ca/dataset/6b39a910-6c77-476f-ac96-7b4f18849b1c/resource/a9d52d85-8402-4ce7-b2ac-a2779837c48a/download/webcams.csv"
            }
            Self::HongKong => {
                "https://static.data.gov.hk/td/traffic-snapshot-images/code/Traffic_Camera_Locations_En.xml"
            }
            Self::Singapore => "https://api.data.gov.sg/v1/transport/traffic-images",
            Self::Arso => {
                "https://meteo.arso.gov.si/uploads/probase/www/observ/surface/text/sl/observationAms_si_latest.xml"
            }
            Self::MetNorway => "https://obs-view.met.no/obswebcam/",
            Self::Wsdot => {
                "https://wsdot.wa.gov/Traffic/api/HighwayCameras/HighwayCamerasREST.svc/GetCamerasAsJson"
            }
            Self::Ohgo => "https://publicapi.ohgo.com/api/v1/cameras?page-all=true",
            Self::TripCheck => "https://api.odot.state.or.us/tripcheck/Cctv/Inventory",
            Self::Nsw => "https://api.transport.nsw.gov.au/v1/live/cameras",
            Self::Qld => "https://api.qldtraffic.qld.gov.au/v1/webcams",
            Self::KoreaIts => "https://openapi.its.go.kr:9443/cctvInfo",
            Self::Ibi(site) => site.site().list,
            Self::TxDot => {
                "https://its.txdot.gov/its/DistrictIts/GetCctvStatusListByDistrict?districtCode=AUS"
            }
            Self::AviationWx => "https://api.aviationwx.org/v1/weathercam/bulk",
            Self::Vegagerdin => {
                "https://gagnaveita.vegagerdin.is/geoserver/gis/ows?service=WFS&version=1.0.0&request=GetFeature&typeName=gis:vefmyndavel_2024_1&outputFormat=application/json&srsName=EPSG:4326"
            }
            Self::Trafikverket => "https://api.trafikinfo.trafikverket.se/v2/data.json",
            Self::Faa => "https://weathercams.faa.gov/api/redistributable/sites",
            Self::Vegvesen => {
                "https://datex-server-get-v3-1.atlas.vegvesen.no/datexapi/GetCCTVSiteTable/pullsnapshotdata"
            }
            Self::Cars(site) => site.site().list,
            Self::Iteris(site) => site.site().list,
            Self::IowaDot => {
                "https://services.arcgis.com/8lRhdTsQyJpO52F1/arcgis/rest/services/Traffic_Cameras_View/FeatureServer/0/query?where=1%3D1&outFields=COMMON_ID,device_id,Desc_,latitude,longitude,ImageURL,VideoURL&f=geojson"
            }
            // Read page by page (see `americas_more::ILLINOIS_PAGE_SIZE`).
            Self::Illinois => {
                "https://services2.arcgis.com/aIrBD8yn1TDTEXoz/arcgis/rest/services/TrafficCamerasTM_Public/FeatureServer/0/query?where=1%3D1&outFields=OBJECTID,CameraLocation,CameraDirection,SnapShot,ImgPath,TooOld,x,y&returnGeometry=false&f=json"
            }
            Self::NorthDakota => "https://travelfiles.dot.nd.gov/geojson_nc/cameras.json",
            Self::MoDot => "https://traveler.modot.org/timconfig/feed/desktop/StreamingCams2.json",
            Self::Austin => {
                "https://data.austintexas.gov/resource/b4k4-adkb.json?camera_status=TURNED_ON&$limit=5000"
            }
            Self::Seattle => "https://web.seattle.gov/Travelers/api/Map/Data?zoomId=13&type=2",
            Self::Vancouver => {
                "https://opendata.vancouver.ca/api/explore/v2.1/catalog/datasets/web-cam-url-links/exports/json"
            }
            Self::Ottawa => "https://traffic.ottawa.ca/map/service/camera",
            Self::Nps => "https://developer.nps.gov/api/v1/webcams?limit=1000",
            Self::NdbcBuoys => "https://www.ndbc.noaa.gov/kml/buoycams_as_kml.php",
            Self::JmaVolcano => "https://www.data.jma.go.jp/vois/data/obs/volcam/volcam.php",
            // Listed by GlobeCraft itself (see `science::fixed`): their pages.
            Self::NoaaGml => "https://gml.noaa.gov/obop/mlo/livecam/livecam.html",
            Self::Montenegro => "https://ipcamlive.com/player/snapshot.php?alias=sozina",
            Self::Kentucky => {
                "https://services2.arcgis.com/CcI36Pduqd0OR4W9/ArcGIS/rest/services/trafficCamerasCur_Prd/FeatureServer/0/query?where=1%3D1&outFields=OBJECTID,name,description,direction,snapshot,status,latitude,longitude&returnGeometry=false&f=json"
            }
            Self::NmRoads => "https://servicev5.nmroads.com/RealMapWAR/GetCameraInfo",
            // Its resorts' profiles, then their webcams (see `onthesnow`).
            Self::OnTheSnow => "https://partner-api.onthesnow.com/resorts/webcams",
            // Listed by GlobeCraft itself (see `polar`): their pages.
            Self::Usap => "https://www.usap.gov/videoclipsandmaps/mcmwebcam.cfm",
            Self::Bas => "https://files.bas.ac.uk/webcams/pub/",
            Self::Aad => "https://www.antarctica.gov.au/antarctic-operations/webcams/",
            Self::Amrdc => {
                "https://amrdc.ssec.wisc.edu/real-time-data/surface/niwc-aws-webcam-images"
            }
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
            Self::Maryland => &["*.sha.maryland.gov"],
            Self::NycDot => &["webcams.nyctmc.org"],
            Self::Toronto => &["opendata.toronto.ca"],
            Self::Calgary => &["trafficcam.calgary.ca"],
            Self::DriveBc => &["www.drivebc.ca"],
            Self::HongKong => &["tdcctv.data.one.gov.hk"],
            Self::Singapore => &["images.data.gov.sg"],
            Self::Arso => &["meteo.arso.gov.si"],
            Self::MetNorway => &["obs-view.met.no"],
            Self::Wsdot => &["*.wsdot.wa.gov"],
            Self::Ohgo => &["*.dot.state.oh.us", "*.ohgo.com"],
            Self::TripCheck => &["tripcheck.com", "*.tripcheck.com"],
            Self::Nsw => &["webcams.transport.nsw.gov.au"],
            Self::Qld => &["qldtraffic.qld.gov.au", "*.qldtraffic.qld.gov.au"],
            Self::KoreaIts => &["*.ktict.co.kr", "*.its.go.kr"],
            Self::Ibi(site) => site.site().hosts,
            Self::TxDot => &["its.txdot.gov"],
            Self::AviationWx => &["api.aviationwx.org"],
            Self::Vegagerdin => &["www.vegagerdin.is"],
            Self::Trafikverket => &["api.trafikinfo.trafikverket.se"],
            Self::Faa => &["*.faa.gov"],
            Self::Vegvesen => &["kamera.atlas.vegvesen.no", "*.vegvesen.no"],
            Self::Cars(site) => site.site().image_hosts,
            Self::Iteris(site) => site.site().image_hosts,
            Self::IowaDot => &["atmsqf.iowadot.gov"],
            Self::Illinois => &["cctv.travelmidwest.com", "www.lakecountypassage.com"],
            Self::NorthDakota => &["www.dot.nd.gov"],
            // Its stream, a still taken from it (see `stream_hosts`).
            Self::MoDot => &["*.modot.mo.gov", "*.ozarkstrafficoneview.com"],
            Self::Austin => &["cctv.austinmobility.io"],
            Self::Seattle => &["www.seattle.gov"],
            // Its camera pages, and the pictures on them.
            Self::Vancouver => &["trafficcams.vancouver.ca"],
            Self::Ottawa => &["traffic.ottawa.ca"],
            Self::Nps => &["www.nps.gov"],
            Self::NdbcBuoys => &["www.ndbc.noaa.gov"],
            // Its camera pages, and the pictures they list.
            Self::JmaVolcano => &["www.data.jma.go.jp"],
            Self::NoaaGml => &["gml.noaa.gov"],
            // Its snapshot endpoint answers with the camera's server (`s{N}`).
            Self::Montenegro => &["ipcamlive.com", "*.ipcamlive.com"],
            Self::Kentucky => &["www.trimarc.org"],
            Self::NmRoads => &["servicev5.nmroads.com"],
            Self::OnTheSnow => &["ots-webcams.s3.amazonaws.com"],
            // Its current-picture answers, and the pictures they name.
            Self::Usap => &["www.usap.gov"],
            Self::Bas => &["files.bas.ac.uk"],
            // Its station pages, and the pictures they name.
            Self::Aad => &["www.antarctica.gov.au", "images.antarctica.gov.au"],
            Self::Amrdc => &["amrdc.ssec.wisc.edu"],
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
            Self::Maryland => &["*.sha.maryland.gov"],
            Self::KoreaIts => &["*.ktict.co.kr", "*.its.go.kr"],
            Self::Cars(site) => site.site().stream_hosts,
            Self::Iteris(site) => site.site().stream_hosts,
            // HLS in fragmented MP4.
            Self::IowaDot => &["video.iowadot.gov"],
            Self::MoDot => &["*.modot.mo.gov", "*.ozarkstrafficoneview.com"],
            _ => &[],
        }
    }

    /// About how often a camera takes a new picture: a picture shown is fetched again
    /// after this (seconds).
    pub fn refresh_secs(self) -> u64 {
        match self {
            Self::Tfl | Self::Nzta | Self::Vdot | Self::Deldot => 120,
            Self::Maryland
            | Self::NycDot
            | Self::Toronto
            | Self::Calgary
            | Self::HongKong
            | Self::Singapore
            | Self::Wsdot
            | Self::Ohgo
            | Self::Nsw
            | Self::Qld
            | Self::KoreaIts
            | Self::Ibi(_)
            | Self::Cars(_)
            | Self::Iteris(_)
            | Self::IowaDot
            | Self::Illinois
            | Self::MoDot
            | Self::Austin
            | Self::Seattle
            | Self::Ottawa
            | Self::JmaVolcano
            | Self::Montenegro
            | Self::Kentucky
            | Self::NmRoads => 120,
            Self::OnTheSnow => 900,
            Self::Usap => 60,
            Self::Bas | Self::Aad | Self::Amrdc => 600,
            Self::AviationWx => 60,
            // "Updated approximately every 5 minutes".
            Self::Vancouver | Self::NorthDakota => 300,
            Self::NoaaGml => 900,
            Self::NdbcBuoys | Self::Nps => 3600,
            Self::TxDot | Self::Trafikverket | Self::Vegvesen => 300,
            Self::TripCheck => 300,
            Self::DriveBc => 900,
            Self::Dgt | Self::Lithuania => 300,
            Self::UsgsRivers => 900,
            _ => 600,
        }
    }
}

/// QLDTraffic's flood cameras, read after its road cameras.
pub(super) const QLD_FLOOD_CAMERAS: &str = "https://api.qldtraffic.qld.gov.au/v1/floodcams";

/// Caltrans' districts, each with its own list.
pub(super) const CALTRANS_DISTRICTS: std::ops::RangeInclusive<u8> = 1..=12;

/// District `district`'s Caltrans list.
pub(super) fn caltrans_list(district: u8) -> String {
    format!("https://cwwp2.dot.ca.gov/data/d{district}/cctv/cctvStatusD{district:02}.json")
}
