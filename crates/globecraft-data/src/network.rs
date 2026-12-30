//! The network policy: every built-in service, the hosts it uses, the user agent
//! sent to it and the request limit applied to it (roadmap 10.6).
//!
//! The table is deliberately data-owned: the desktop only formats it. Tile sources
//! keep their hosts in `tiles/sources.json`; [`tile_services`] reads those entries so
//! a new source cannot silently miss the Settings page. User-added layers and the
//! assistant provider are dynamic, so the app lists their hosts from the saved
//! addresses instead of pretending they are built in.

use crate::tiles::{Prefetch, Provider};
use globecraft_core::language::Lang;
use std::sync::atomic::{AtomicBool, Ordering};

/// Settings › Work offline: while set, every HTTP client refuses before connecting, so
/// tiles and data come only from the disk caches.
static OFFLINE: AtomicBool = AtomicBool::new(false);
pub fn set_offline(offline: bool) {
    OFFLINE.store(offline, Ordering::Relaxed);
}
pub fn offline() -> bool {
    OFFLINE.load(Ordering::Relaxed)
}

/// The public user agents. Keeping them here means the table and the HTTP clients
/// cannot drift apart.
/// `GlobeCraft/<version> (<purpose>)`: every agent names the running version.
macro_rules! user_agent {
    ($purpose:literal) => {
        concat!(
            "GlobeCraft/",
            env!("CARGO_PKG_VERSION"),
            " (",
            $purpose,
            ")"
        )
    };
}
pub const TILE_USER_AGENT: &str =
    user_agent!("educational 3D globe viewer; +https://github.com/FireflyTheReal/GlobeCraft");
pub(crate) const BOUNDARY_USER_AGENT: &str = user_agent!("map boundary overlay");
pub(crate) const WAYBACK_USER_AGENT: &str = user_agent!("wayback release list");
/// Nominatim's usage policy asks for an identifying agent with a contact.
pub(crate) const SEARCH_USER_AGENT: &str = TILE_USER_AGENT;
pub(crate) const SUGGEST_USER_AGENT: &str = user_agent!("search suggestions");
pub(crate) const CLOUD_USER_AGENT: &str = user_agent!("attribution: Matt Eason, EUMETSAT");
pub(crate) const RADAR_USER_AGENT: &str = user_agent!("radar viewer");
pub(crate) const TRAFFIC_USER_AGENT: &str = user_agent!("traffic; TomTom");
pub(crate) const AIRCRAFT_USER_AGENT: &str =
    user_agent!("live aircraft viewer; OpenSky / ADSB.lol");
pub(crate) const VESSELS_USER_AGENT: &str = user_agent!("live vessel viewer; Digitraffic");
/// Open Waters asks every request to name the app, its version and a URL.
pub(crate) const OPEN_WATERS_USER_AGENT: &str = user_agent!(
    "live vessel viewer; Open Waters AIS; +https://github.com/FireflyTheReal/GlobeCraft"
);
pub(crate) const AURORA_USER_AGENT: &str = user_agent!("aurora forecast; NOAA SWPC");
pub(crate) const CYCLONES_USER_AGENT: &str = user_agent!("tropical cyclones; GDACS");
pub(crate) const LIGHTNING_USER_AGENT: &str = user_agent!("lightning; NOAA GOES GLM");
pub(crate) const AIR_QUALITY_USER_AGENT: &str = user_agent!("air quality; OpenAQ");
pub(crate) const POINT_CLOUDS_USER_AGENT: &str = user_agent!("point clouds; IGN LiDAR HD");
pub(crate) const BUILDING_MODELS_USER_AGENT: &str =
    user_agent!("3D buildings; 3D BAG, basemap.de, swisstopo, PLATEAU, Maa- ja Ruumiamet");
pub(crate) const SATELLITES_USER_AGENT: &str = user_agent!("satellite orbits; CelesTrak");
pub(crate) const WIND_USER_AGENT: &str = user_agent!("wind; NOAA GFS");
pub(crate) const WEBCAMS_USER_AGENT: &str = user_agent!("live webcams");
pub(crate) const STREET_PHOTOS_USER_AGENT: &str =
    user_agent!("street-level photos; +https://github.com/FireflyTheReal/GlobeCraft");
pub const USER_DATA_USER_AGENT: &str =
    user_agent!("3D globe; user-added layer; +https://github.com/FireflyTheReal/GlobeCraft");
pub const ASSISTANT_USER_AGENT: &str = user_agent!("AI assistant");

/// The host of Esri Wayback's tile service; its release list lives on S3.
pub(crate) const WAYBACK_TILE_HOST: &str = "wayback.maptiles.arcgis.com";

/// How often, or how many at once, a service is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestLimit {
    /// At most this many requests in flight.
    Parallel(u8),
    /// At most one request every this many seconds.
    Every(u64),
    /// Only when the user asks, or when the layer becomes visible.
    OnDemand,
    /// Once per application session.
    Once,
    /// Set by the user, for example a live feed's reload interval.
    UserControlled,
}

/// Where the Settings page groups a service.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Category {
    #[default]
    Basemap,
    MapData,
    Search,
    Live,
    Updates,
    UserData,
    Assistant,
}
impl Category {
    pub const ALL: [Self; 7] = [
        Self::Basemap,
        Self::MapData,
        Self::Search,
        Self::Live,
        Self::Updates,
        Self::UserData,
        Self::Assistant,
    ];
    pub fn label_id(self) -> &'static str {
        match self {
            Self::Basemap => "settings-network-group-basemaps",
            Self::MapData => "settings-network-group-map-data",
            Self::Search => "settings-network-group-search",
            Self::Live => "settings-network-group-live",
            Self::Updates => "settings-network-group-updates",
            Self::UserData => "settings-network-group-user",
            Self::Assistant => "settings-network-group-assistant",
        }
    }
}

/// One built-in service that is not a tile source.
#[derive(Clone, Copy, Debug)]
pub struct Service {
    /// Stable identifier for tests and documentation.
    pub id: &'static str,
    /// English product name, or the fallback when `name_key` is set.
    pub name: &'static str,
    /// Fluent id for names that are prose rather than a product name.
    pub name_key: Option<&'static str>,
    pub category: Category,
    pub hosts: &'static [&'static str],
    /// `None` when the transport sets its own user agent (the updater crate).
    pub user_agent: Option<&'static str>,
    pub limit: RequestLimit,
}
impl Service {
    pub fn name(&self, lang: Lang) -> &'static str {
        self.name_key.map_or(self.name, |key| lang.text(key))
    }
}

/// The built-in services other than tile sources. Tile hosts live in
/// `tiles/sources.json` and are exposed by [`tile_services`].
pub static SERVICES: &[Service] = &[
    Service {
        id: "wayback-config",
        name: "Esri Wayback release list",
        name_key: Some("settings-network-service-wayback"),
        category: Category::MapData,
        hosts: &["s3-us-west-2.amazonaws.com"],
        user_agent: Some(WAYBACK_USER_AGENT),
        limit: RequestLimit::Once,
    },
    Service {
        id: "map-data",
        name: "GlobeCraft map data",
        name_key: Some("settings-network-service-map-data"),
        category: Category::MapData,
        hosts: &[
            "github.com",
            "objects.githubusercontent.com",
            "release-assets.githubusercontent.com",
        ],
        user_agent: Some(BOUNDARY_USER_AGENT),
        limit: RequestLimit::OnDemand,
    },
    Service {
        id: "etopo-global-heights",
        name: "NOAA ETOPO 2022 global heights (ERDDAP)",
        name_key: None,
        category: Category::MapData,
        hosts: &["oceanwatch.pifsc.noaa.gov"],
        user_agent: Some(TILE_USER_AGENT),
        // About 37 MB, kept on disk: asked once, again 10 min after a failure.
        limit: RequestLimit::Every(600),
    },
    Service {
        id: "small-bodies",
        name: "NASA/JPL Small-Body Database",
        name_key: None,
        category: Category::Live,
        // The comets near the Sun and the asteroids passing the Earth, while the solar
        // system or the night sky is shown.
        hosts: &["ssd-api.jpl.nasa.gov"],
        user_agent: Some(TILE_USER_AGENT),
        limit: RequestLimit::Every(6 * 3_600),
    },
    Service {
        id: "sun-pictures",
        name: "NASA Solar Dynamics Observatory",
        name_key: None,
        category: Category::Live,
        // The newest picture in the light chosen, while the Sun is shown.
        hosts: &["sdo.gsfc.nasa.gov"],
        user_agent: Some(TILE_USER_AGENT),
        limit: RequestLimit::Every(15 * 60),
    },
    Service {
        id: "planetary-maps",
        name: "Esri planetary services (Mars)",
        name_key: None,
        category: Category::MapData,
        // Mars's fine imagery and its heights (`tiles/worlds.rs`), while Mars is shown.
        hosts: &["astro.arcgis.com"],
        user_agent: Some(TILE_USER_AGENT),
        limit: RequestLimit::OnDemand,
    },
    Service {
        id: "overture-buildings",
        name: "Overture Maps buildings",
        name_key: None,
        category: Category::MapData,
        hosts: &["overturemaps-extras-us-west-2.s3.us-west-2.amazonaws.com"],
        user_agent: Some(BOUNDARY_USER_AGENT),
        limit: RequestLimit::OnDemand,
    },
    Service {
        id: "panoramax",
        name: "Panoramax",
        name_key: None,
        category: Category::MapData,
        // The photos themselves come from the instance that holds each one.
        hosts: &["api.panoramax.xyz"],
        user_agent: Some(STREET_PHOTOS_USER_AGENT),
        limit: RequestLimit::OnDemand,
    },
    Service {
        id: "commons",
        name: "Wikimedia Commons",
        name_key: None,
        category: Category::MapData,
        hosts: &["commons.wikimedia.org", "upload.wikimedia.org"],
        user_agent: Some(STREET_PHOTOS_USER_AGENT),
        limit: RequestLimit::OnDemand,
    },
    Service {
        id: "mapillary",
        name: "Mapillary",
        name_key: None,
        category: Category::MapData,
        // The photos themselves come from Meta's image servers.
        hosts: &["tiles.mapillary.com", "graph.mapillary.com"],
        user_agent: Some(STREET_PHOTOS_USER_AGENT),
        limit: RequestLimit::OnDemand,
    },
    Service {
        id: "nominatim",
        name: "OpenStreetMap Nominatim",
        name_key: None,
        category: Category::Search,
        hosts: &["nominatim.openstreetmap.org"],
        user_agent: Some(SEARCH_USER_AGENT),
        limit: RequestLimit::OnDemand,
    },
    Service {
        id: "wikipedia",
        name: "Wikipedia",
        name_key: None,
        category: Category::Search,
        // One host for each language of the interface.
        hosts: &[
            "de.wikipedia.org",
            "en.wikipedia.org",
            "es.wikipedia.org",
            "fr.wikipedia.org",
            "ja.wikipedia.org",
            "pt.wikipedia.org",
        ],
        user_agent: Some(SEARCH_USER_AGENT),
        limit: RequestLimit::OnDemand,
    },
    Service {
        id: "photon",
        name: "Photon (Komoot)",
        name_key: None,
        category: Category::Search,
        hosts: &["photon.komoot.io"],
        user_agent: Some(SUGGEST_USER_AGENT),
        limit: RequestLimit::OnDemand,
    },
    Service {
        id: "opensky",
        name: "OpenSky Network",
        name_key: None,
        category: Category::Live,
        hosts: &["opensky-network.org"],
        user_agent: Some(AIRCRAFT_USER_AGENT),
        limit: RequestLimit::Every(17 * 60),
    },
    Service {
        id: "adsb-lol",
        name: "ADSB.lol",
        name_key: None,
        category: Category::Live,
        hosts: &[
            "api.adsb.lol",
            "globe.adsb.lol",
            "vrs-standing-data.adsb.lol",
        ],
        user_agent: Some(AIRCRAFT_USER_AGENT),
        limit: RequestLimit::Every(10),
    },
    Service {
        id: "eumetsat-data-store",
        name: "EUMETSAT Data Store (MTG lightning)",
        name_key: None,
        category: Category::Live,
        hosts: &["api.eumetsat.int"],
        user_agent: Some(LIGHTNING_USER_AGENT),
        limit: RequestLimit::Every(150),
    },
    Service {
        id: "openwaters-ais",
        name: "Open Waters AIS",
        name_key: None,
        category: Category::Live,
        hosts: &["ais.openwaters.io"],
        user_agent: Some(OPEN_WATERS_USER_AGENT),
        // Tiles of the world every 2 min and of the view every 30 s, 400 a minute at most
        // (600 allowed).
        limit: RequestLimit::Parallel(16),
    },
    Service {
        id: "digitraffic",
        name: "Digitraffic AIS",
        name_key: None,
        category: Category::Live,
        hosts: &["meri.digitraffic.fi"],
        user_agent: Some(VESSELS_USER_AGENT),
        limit: RequestLimit::Every(120),
    },
    Service {
        id: "noaa-swpc",
        name: "NOAA SWPC",
        name_key: None,
        category: Category::Live,
        hosts: &["services.swpc.noaa.gov"],
        user_agent: Some(AURORA_USER_AGENT),
        limit: RequestLimit::Every(10 * 60),
    },
    Service {
        id: "gdacs-cyclones",
        name: "GDACS tropical cyclones",
        name_key: None,
        category: Category::Live,
        hosts: &["www.gdacs.org"],
        user_agent: Some(CYCLONES_USER_AGENT),
        limit: RequestLimit::Every(30 * 60),
    },
    Service {
        id: "noaa-glm",
        name: "NOAA GOES lightning (GLM)",
        name_key: None,
        category: Category::Live,
        hosts: &[
            "noaa-goes19.s3.amazonaws.com",
            "noaa-goes18.s3.amazonaws.com",
        ],
        user_agent: Some(LIGHTNING_USER_AGENT),
        limit: RequestLimit::Every(20),
    },
    Service {
        id: "openaq",
        name: "OpenAQ air quality",
        name_key: None,
        category: Category::Live,
        hosts: &["api.openaq.org"],
        user_agent: Some(AIR_QUALITY_USER_AGENT),
        limit: RequestLimit::Every(30 * 60),
    },
    Service {
        id: "ign-lidar-hd",
        name: "IGN LiDAR HD point clouds",
        name_key: None,
        category: Category::Live,
        hosts: &["data.geopf.fr"],
        user_agent: Some(POINT_CLOUDS_USER_AGENT),
        limit: RequestLimit::OnDemand,
    },
    Service {
        id: "building-models",
        name: "3D building models (3D BAG, basemap.de, swisstopo, PLATEAU, Maa- ja Ruumiamet)",
        name_key: None,
        category: Category::MapData,
        hosts: &[
            "data.3dbag.nl",
            "sgx.geodatenzentrum.de",
            "3d.geo.admin.ch",
            "api.plateauview.mlit.go.jp",
            "assets.cms.plateau.reearth.io",
            "tiles.arcgis.com",
        ],
        user_agent: Some(BUILDING_MODELS_USER_AGENT),
        limit: RequestLimit::OnDemand,
    },
    Service {
        id: "noaa-gfs",
        name: "NOAA GFS",
        name_key: None,
        category: Category::Live,
        hosts: &["noaa-gfs-bdp-pds.s3.amazonaws.com"],
        user_agent: Some(WIND_USER_AGENT),
        limit: RequestLimit::OnDemand,
    },
    Service {
        id: "webcams",
        name: "Live webcams",
        name_key: Some("settings-network-service-webcams"),
        category: Category::Live,
        // Each service's camera list, read every six hours, and its picture hosts,
        // asked only for the camera the user picks.
        hosts: &[
            "api.panomax.com",
            "live-image.panomax.com",
            "www.foto-webcam.eu",
            // Foto-Webcam.eu's partners, whose cameras it lists.
            "www.foto-webcam.net",
            "foto-webcam.ch",
            "terra-hd.com",
            "sauerland.camera",
            "www.megacam.at",
            "www.stwo.biz",
            "www.jens-oerter.de",
            "tie.digitraffic.fi",
            "weathercam.digitraffic.fi",
            "nap.dgt.es",
            "etraffic.dgt.es",
            "trafficnz.info",
            "www.trafficnz.info",
            "api.tfl.gov.uk",
            "s3-eu-west-1.amazonaws.com",
            "volcview.wr.usgs.gov",
            "images.geonet.org.nz",
            "api.waterdata.usgs.gov",
            "usgs-nims-images.s3.amazonaws.com",
            "eismoinfo.lt",
            "cwwp2.dot.ca.gov",
            "511.vdot.virginia.gov",
            "snapshot.vdotcameras.com",
            "tmc.deldot.gov",
            "video.deldot.gov",
            // Live video, played in the app for the picked camera only.
            "*.vdotcameras.com",
            "wzmedia.dot.ca.gov",
            // Panomax's archive is spread over `panodata{N}.panomax.com`.
            "*.panomax.com",
            // South Tyrol's Open Data Hub list and the hosts of its cameras' pictures.
            "tourism.api.opendatahub.com",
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
            // Round 5 and 6 services: lists, then pictures and live video.
            "chart.maryland.gov",
            "*.sha.maryland.gov",
            "webcams.nyctmc.org",
            "gis.toronto.ca",
            "opendata.toronto.ca",
            "data.calgary.ca",
            "trafficcam.calgary.ca",
            "catalogue.data.gov.bc.ca",
            "www.drivebc.ca",
            "static.data.gov.hk",
            "tdcctv.data.one.gov.hk",
            "api.data.gov.sg",
            "images.data.gov.sg",
            "meteo.arso.gov.si",
            "obs-view.met.no",
            // With the user's key only.
            "wsdot.wa.gov",
            "*.wsdot.wa.gov",
            "publicapi.ohgo.com",
            "*.ohgo.com",
            "*.dot.state.oh.us",
            "api.odot.state.or.us",
            "tripcheck.com",
            "*.tripcheck.com",
            "api.transport.nsw.gov.au",
            "webcams.transport.nsw.gov.au",
            "api.qldtraffic.qld.gov.au",
            "qldtraffic.qld.gov.au",
            "*.qldtraffic.qld.gov.au",
            "openapi.its.go.kr:9443",
            "*.its.go.kr",
            "*.ktict.co.kr",
            "511on.ca",
            "511.alberta.ca",
            "511yukon.ca",
            "511.gnb.ca",
            "511nl.ca",
            "511ga.org",
            "az511.gov",
            "www.nvroads.com",
            "udottraffic.utah.gov",
            "511wi.gov",
            "511.idaho.gov",
            "511la.org",
            "511pa.com",
            "fl511.com",
            "ctroads.org",
            "newengland511.org",
            "511.alaska.gov",
            // Round 7: AviationWX, Vegagerðin; CARS, Iteris and TxDOT when turned on;
            // Trafikverket and two more "511" sites with the user's key.
            "api.aviationwx.org",
            "gagnaveita.vegagerdin.is",
            "www.vegagerdin.is",
            "api-511x-co.carsprogram.org",
            "api-511x-mn.carsprogram.org",
            "api-511x-nysdot.carsprogram.org",
            "cocam.carsprogram.org",
            "*.cotrip.org",
            "public.carsprogram.org",
            "video.dot.state.mn.us",
            "*.nysdot.skyvdn.com",
            "sd.cdn.iteris-atis.com",
            "mt.cdn.iteris-atis.com",
            "sc.cdn.iteris-atis.com",
            "scdotsnap.us-east-1.skyvdn.com",
            "*.us-east-1.skyvdn.com",
            "its.txdot.gov",
            "api.trafikinfo.trafikverket.se",
            "www.manitoba511.ca",
            "hotline.gov.sk.ca",
            "511.novascotia.ca",
            "www.i-traffic.co.za",
            "weathercams.faa.gov",
            "*.faa.gov",
            "datex-server-get-v3-1.atlas.vegvesen.no",
            "kamera.atlas.vegvesen.no",
            "*.vegvesen.no",
            // Rounds 8 to 10: Iowa, Illinois, Austin, Vancouver, NOAA's buoys and
            // observatories, JMA's volcano cameras; North Dakota, MoDOT, Seattle and
            // Montenegro when turned on; Ottawa, the NPS and DriveNC with the user's key.
            "services.arcgis.com",
            "atmsqf.iowadot.gov",
            "video.iowadot.gov",
            "services2.arcgis.com",
            "cctv.travelmidwest.com",
            "www.lakecountypassage.com",
            "travelfiles.dot.nd.gov",
            "www.dot.nd.gov",
            "traveler.modot.org",
            "*.modot.mo.gov",
            "*.ozarkstrafficoneview.com",
            "data.austintexas.gov",
            "cctv.austinmobility.io",
            "web.seattle.gov",
            "www.seattle.gov",
            "opendata.vancouver.ca",
            "trafficcams.vancouver.ca",
            "traffic.ottawa.ca",
            "developer.nps.gov",
            "www.nps.gov",
            "www.ndbc.noaa.gov",
            "www.data.jma.go.jp",
            "gml.noaa.gov",
            "ipcamlive.com",
            "*.ipcamlive.com",
            "www.drivenc.gov",
            // Round 11: USAP and AMRDC; BAS and AAD when turned on.
            "www.usap.gov",
            "amrdc.ssec.wisc.edu",
            "files.bas.ac.uk",
            "www.antarctica.gov.au",
            "images.antarctica.gov.au",
            // Kentucky and NMRoads when turned on; OnTheSnow with the user's key.
            "www.trimarc.org",
            "servicev5.nmroads.com",
            "partner-api.onthesnow.com",
            "ots-webcams.s3.amazonaws.com",
            // Roundshot, when turned on: camera pages and pictures (`storage{N}`).
            "*.roundshot.com",
            // With the user's key only.
            "api.windy.com",
            "imgproxy.windy.com",
        ],
        user_agent: Some(WEBCAMS_USER_AGENT),
        limit: RequestLimit::Every(6 * 60 * 60),
    },
    Service {
        id: "celestrak",
        name: "CelesTrak",
        name_key: None,
        category: Category::Live,
        hosts: &["celestrak.org"],
        user_agent: Some(SATELLITES_USER_AGENT),
        limit: RequestLimit::Every(6 * 60 * 60),
    },
    Service {
        id: "rainviewer",
        name: "RainViewer",
        name_key: None,
        category: Category::Live,
        hosts: &["api.rainviewer.com", "tilecache.rainviewer.com"],
        user_agent: Some(RADAR_USER_AGENT),
        limit: RequestLimit::Every(10 * 60),
    },
    Service {
        id: "clouds",
        name: "Live Cloud Maps (Matt Eason, EUMETSAT)",
        name_key: Some("settings-network-service-clouds"),
        category: Category::Live,
        hosts: &["clouds.matteason.co.uk"],
        user_agent: Some(CLOUD_USER_AGENT),
        limit: RequestLimit::Every(3 * 60 * 60),
    },
    Service {
        id: "tomtom",
        name: "TomTom Traffic",
        name_key: None,
        category: Category::Live,
        hosts: &["api.tomtom.com"],
        user_agent: Some(TRAFFIC_USER_AGENT),
        limit: RequestLimit::Every(120),
    },
    Service {
        id: "updates",
        name: "GlobeCraft updates",
        name_key: Some("settings-network-service-updates"),
        category: Category::Updates,
        hosts: &[
            "api.github.com",
            "github.com",
            "objects.githubusercontent.com",
            "release-assets.githubusercontent.com",
        ],
        user_agent: None,
        limit: RequestLimit::Once,
    },
];

/// One tile source, as shown in the Settings page.
#[derive(Clone, Copy, Debug)]
pub struct TileService {
    pub provider: Provider,
    /// `None` only if a future access kind has no host.
    pub host: Option<&'static str>,
    pub user_agent: &'static str,
    pub limit: RequestLimit,
    /// When other sources share the host: the downloads from all of them at once.
    pub host_limit: Option<u8>,
    /// The source's prefetch policy: on-demand sources request only visible tiles.
    pub on_demand: bool,
}
impl TileService {
    pub fn name(&self, lang: Lang) -> &'static str {
        self.provider.name(lang)
    }
}

/// Every built-in tile source that downloads, in listing order.
pub fn tile_services() -> impl Iterator<Item = TileService> {
    // A plain source makes its tiles: it reaches no server.
    Provider::all()
        .filter(|provider| provider.source().plain_colour().is_none())
        .map(|provider| {
            let source = provider.source();
            TileService {
                provider,
                host: source.host(),
                user_agent: TILE_USER_AGENT,
                limit: RequestLimit::Parallel(source.max_parallel),
                host_limit: provider
                    .shares_host()
                    .then(|| u8::try_from(provider.host_limit()).unwrap_or(u8::MAX)),
                on_demand: source.prefetch == Prefetch::OnDemand,
            }
        })
}

/// The authority of an HTTP(S) address, with a port when one is given, or `None`
/// for anything that is not an absolute lower-case HTTP(S) URL. This is display
/// logic, not URL validation: layer loading applies its own checks.
pub fn host_of_url(url: &str) -> Option<&str> {
    let url = url.trim();
    let scheme_len = if url.len() >= 8
        && url
            .get(..8)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://"))
    {
        8
    } else if url.len() >= 7
        && url
            .get(..7)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("http://"))
    {
        7
    } else {
        return None;
    };
    let rest = &url[scheme_len..];
    // `\` ends the host too, as in the HTTP client (`globecraft_core::web_address::host`).
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let host = authority.rsplit('@').next().unwrap_or(authority);
    (!host.is_empty() && !host.starts_with(':') && !host.contains(char::is_whitespace))
        .then_some(host)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn services_have_unique_ids_hosts_and_globe_craft_agents() {
        let mut ids = HashSet::new();
        for service in SERVICES {
            assert!(ids.insert(service.id), "duplicate id {}", service.id);
            assert!(!service.name.is_empty(), "{}", service.id);
            assert!(!service.hosts.is_empty(), "{}", service.id);
            for host in service.hosts {
                assert!(valid_host(host), "{}: {host}", service.id);
            }
            if let Some(agent) = service.user_agent {
                assert!(agent.starts_with("GlobeCraft/"), "{}: {agent}", service.id);
                assert!(!agent.contains(['\r', '\n']), "{}", service.id);
            }
        }
    }

    #[test]
    fn every_settings_group_has_something_to_list() {
        for category in Category::ALL {
            match category {
                Category::Basemap => assert!(tile_services().next().is_some()),
                Category::UserData | Category::Assistant => {}
                _ => assert!(
                    SERVICES.iter().any(|service| service.category == category),
                    "{category:?} has no service"
                ),
            }
        }
    }

    #[test]
    fn every_tile_source_has_a_host_and_its_parallel_limit() {
        let sources: Vec<_> = tile_services().collect();
        let downloaded =
            Provider::all().filter(|provider| provider.source().plain_colour().is_none());
        assert_eq!(sources.len(), downloaded.count());
        for service in sources {
            assert!(
                service.host.is_some(),
                "{} has no host",
                service.provider.code()
            );
            assert_eq!(
                service.limit,
                RequestLimit::Parallel(service.provider.source().max_parallel)
            );
            assert!(service.user_agent.starts_with("GlobeCraft/"));
        }
    }

    #[test]
    fn host_extraction_keeps_ports_and_drops_paths_queries_and_credentials() {
        assert_eq!(
            host_of_url("https://tiles.example.org/{z}/{x}/{y}.png"),
            Some("tiles.example.org")
        );
        assert_eq!(
            host_of_url("https://user:pass@example.org:8443/wms?x=1"),
            Some("example.org:8443")
        );
        assert_eq!(
            host_of_url("http://localhost:11434/v1"),
            Some("localhost:11434")
        );
        assert_eq!(host_of_url("https://[::1]:8080/v1"), Some("[::1]:8080"));
        assert_eq!(host_of_url("https://example.org?x=1"), Some("example.org"));
        assert_eq!(host_of_url("HTTPS://EXAMPLE.ORG/a"), Some("EXAMPLE.ORG"));
        assert_eq!(host_of_url("https://example .org/a"), None);
        assert_eq!(host_of_url("file:///tmp/a.geojson"), None);
        assert_eq!(host_of_url("https://"), None);
        assert_eq!(host_of_url("example.org/a"), None);
        assert_eq!(
            host_of_url("https://evil.example\\@api.tomtom.com/a"),
            Some("evil.example")
        );
    }

    #[test]
    fn table_hosts_match_the_addresses_the_services_use() {
        let wayback = SERVICES
            .iter()
            .find(|service| service.id == "wayback-config")
            .unwrap();
        assert_eq!(
            host_of_url(crate::wayback::WAYBACK_CONFIG_URL),
            Some(wayback.hosts[0])
        );
        let map_data = SERVICES
            .iter()
            .find(|service| service.id == "map-data")
            .unwrap();
        assert!(map_data.hosts.contains(&"github.com"));
        assert_eq!(
            host_of_url(crate::map_data::MANIFEST_URL),
            Some(map_data.hosts[0])
        );
        assert_eq!(
            host_of_url(crate::updater::RELEASES_URL),
            Some("github.com")
        );
        let heights = SERVICES
            .iter()
            .find(|service| service.id == "etopo-global-heights")
            .unwrap();
        assert_eq!(
            host_of_url(crate::tiles::global_heights::URL),
            Some(heights.hosts[0])
        );
    }

    fn valid_host(host: &str) -> bool {
        !host.is_empty()
            && !host.contains(['/', '?', '#', ' ', '\t', '\r', '\n'])
            && !host.contains("://")
    }
}
