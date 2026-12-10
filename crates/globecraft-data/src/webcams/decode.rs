//! Each service's list of cameras, as [`Webcam`]s. A camera without a valid place, a
//! usable id or a picture is left out; a camera its service marks offline too.
use super::{Webcam, WebcamSource, allowed_picture};
use globecraft_core::coordinates::validate_coordinates;
use serde_json::Value;
use std::sync::Arc;

/// A volcano camera whose newest picture is older than this is left out (USGS keeps
/// cameras that stopped years ago in its list).
const MAX_PICTURE_AGE_SECS: f64 = 30.0 * 24.0 * 60.0 * 60.0;
/// A river camera without a picture this long is left out (seconds).
const MAX_RIVER_PICTURE_AGE_SECS: f64 = 24.0 * 60.0 * 60.0;
/// Where a Lithuanian camera's newest picture is served, by id.
const LITHUANIA_PICTURES: &str =
    "https://eismoinfo.lt/eismoinfo-backend/image-provider/camera/last?id=";
/// The size of a Panomax panorama the card and the large view show (7889 × 800 for a
/// typical camera; `recent_full` is 20195 wide).
const PANOMAX_SIZE: &str = "default";
/// The width of a Foto-Webcam.eu picture shown (it has 400, 720, 816, 1200 and 1920).
const FOTO_WEBCAM_WIDTH: u32 = 1200;
/// Where an NZTA camera's picture path (`/camera/714.jpg`) is served.
const NZTA_PICTURES: &str = "https://www.trafficnz.info";
/// Where GeoNet's picture paths (`latest/ngauruhoe.jpg`) are served.
const GEONET_PICTURES: &str = "https://images.geonet.org.nz/volcano/cameras/";

/// The cameras in `bytes`, `source`'s list as it serves it; `now` (Unix seconds) to
/// leave out cameras that stopped.
pub(super) fn list(
    source: WebcamSource,
    bytes: &[u8],
    now: f64,
) -> Result<Vec<Webcam>, crate::Error> {
    let cameras = if source == WebcamSource::Dgt {
        dgt(bytes)?
    } else if source == WebcamSource::HongKong {
        super::asia_pacific::hong_kong(bytes)?
    } else if source == WebcamSource::Arso {
        super::weather::arso(bytes)?
    } else if source == WebcamSource::MetNorway {
        super::weather::met_norway(bytes)
    } else if source == WebcamSource::Vegvesen {
        super::keyed_more::vegvesen(bytes)?
    } else if source == WebcamSource::DriveBc {
        super::americas::drivebc(bytes)?
    } else if source == WebcamSource::NdbcBuoys {
        super::science::ndbc(bytes, now)?
    } else if source == WebcamSource::JmaVolcano {
        super::science::jma(bytes)
    } else {
        let json: Value = serde_json::from_slice(bytes)?;
        match source {
            WebcamSource::Panomax => panomax(&json),
            WebcamSource::FotoWebcam => foto_webcam(&json),
            WebcamSource::Digitraffic => digitraffic(&json),
            WebcamSource::Nzta => nzta(&json),
            WebcamSource::Tfl => tfl(&json),
            WebcamSource::UsgsAshCam => usgs_ashcam(&json, now),
            WebcamSource::GeoNet => geonet(&json),
            WebcamSource::UsgsRivers => usgs_rivers(&json, now),
            WebcamSource::Caltrans => caltrans(&json),
            WebcamSource::Vdot => vdot(&json),
            WebcamSource::Deldot => deldot(&json),
            WebcamSource::Lithuania => lithuania(&json),
            WebcamSource::OpenDataHub => super::opendatahub::cameras(&json),
            WebcamSource::Roundshot => {
                super::roundshot::webcams(&super::roundshot::page_entries(&json))
            }
            WebcamSource::Maryland => super::americas::maryland(&json),
            WebcamSource::NycDot => super::americas::nyc_dot(&json),
            WebcamSource::Toronto => super::americas::toronto(&json),
            WebcamSource::Calgary => super::americas::calgary(&json),
            WebcamSource::Wsdot => super::americas::wsdot(&json),
            WebcamSource::Ohgo => super::americas::ohgo(&json),
            WebcamSource::TripCheck => super::americas::tripcheck(&json),
            WebcamSource::Singapore => super::asia_pacific::singapore(&json),
            WebcamSource::Nsw => super::asia_pacific::nsw(&json),
            WebcamSource::Qld => super::asia_pacific::qld(&json),
            WebcamSource::KoreaIts => super::asia_pacific::korea(&json),
            WebcamSource::Ibi(site) => super::ibi::cameras(site, &json),
            WebcamSource::Cars(state) => super::cars::cameras(state, &json),
            WebcamSource::Iteris(state) => super::iteris::cameras(state, &json),
            WebcamSource::TxDot => super::texas::cameras(&json),
            WebcamSource::AviationWx => super::weather::aviationwx(&json),
            WebcamSource::Vegagerdin => super::nordic::vegagerdin(&json),
            WebcamSource::Trafikverket => super::nordic::trafikverket(&json),
            WebcamSource::Faa => super::keyed_more::faa(&json),
            WebcamSource::Windy => super::windy::cameras(&json),
            WebcamSource::IowaDot => super::americas_more::iowa(&json),
            WebcamSource::Illinois => super::americas_more::illinois(&json),
            WebcamSource::NorthDakota => super::americas_more::north_dakota(&json),
            WebcamSource::MoDot => super::americas_more::modot(&json),
            WebcamSource::Austin => super::americas_more::austin(&json),
            WebcamSource::Seattle => super::americas_more::seattle(&json),
            WebcamSource::Vancouver => super::americas_more::vancouver(&json),
            WebcamSource::Ottawa => super::americas_more::ottawa(&json),
            WebcamSource::Nps => super::keyed_more::nps(&json),
            WebcamSource::Kentucky => super::us_maps::kentucky(&json),
            WebcamSource::NmRoads => super::us_maps::nmroads(&json),
            // Read by `onthesnow::cameras`, joined with its resorts.
            WebcamSource::OnTheSnow => Vec::new(),
            WebcamSource::NoaaGml | WebcamSource::Montenegro => {
                super::science::fixed(source).unwrap_or_default()
            }
            WebcamSource::Usap | WebcamSource::Bas | WebcamSource::Aad | WebcamSource::Amrdc => {
                super::polar::cameras(source).unwrap_or_default()
            }
            WebcamSource::Dgt
            | WebcamSource::HongKong
            | WebcamSource::Arso
            | WebcamSource::MetNorway
            | WebcamSource::DriveBc
            | WebcamSource::Vegvesen
            | WebcamSource::NdbcBuoys
            | WebcamSource::JmaVolcano => unreachable!("read as XML, HTML, KML or CSV above"),
        }
    };
    if cameras.is_empty() {
        return Err(crate::Error::msg(format!(
            "{} listed no cameras",
            source.name()
        )));
    }
    Ok(cameras)
}

/// An id that can go into an address as it is.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && !id.contains("..")
}

/// A JSON string, or a whole number written as one.
pub(super) fn text_or_number(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => number.as_u64().map(|n| n.to_string()),
        _ => None,
    }
}

pub(super) fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse().ok())
        .filter(|n| n.is_finite())
}

/// A bearing in degrees from north, turned into 0 to 360.
fn bearing(degrees: Option<f64>) -> Option<f32> {
    degrees
        .filter(|degrees| degrees.is_finite())
        .map(|degrees| degrees.rem_euclid(360.0) as f32)
}

/// A field of view in degrees, when it is one.
fn field_of_view(degrees: Option<f64>) -> Option<f32> {
    degrees
        .filter(|degrees| degrees.is_finite() && *degrees > 0.0 && *degrees <= 360.0)
        .map(|degrees| degrees as f32)
}

/// A compass word (`North`, `NE`, `Southbound`…) as a bearing.
fn compass(word: &str) -> Option<f32> {
    let word = word.trim().to_ascii_lowercase();
    let word = word.strip_suffix("bound").unwrap_or(&word);
    Some(match word {
        "n" | "north" => 0.0,
        "ne" | "north east" | "north-east" | "northeast" => 45.0,
        "e" | "east" => 90.0,
        "se" | "south east" | "south-east" | "southeast" => 135.0,
        "s" | "south" => 180.0,
        "sw" | "south west" | "south-west" | "southwest" => 225.0,
        "w" | "west" => 270.0,
        "nw" | "north west" | "north-west" | "northwest" => 315.0,
        _ => return None,
    })
}

/// The place, when it is a valid one other than 0, 0 (where lists put cameras whose
/// place they do not know).
pub(super) fn place(lat: Option<f64>, lon: Option<f64>) -> Option<(f64, f64)> {
    let (lat, lon) = validate_coordinates(lat?, lon?).ok()?;
    (lat != 0.0 || lon != 0.0).then_some((lat, lon))
}

pub(super) struct Fields {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) at: (f64, f64),
    pub(super) heading_deg: Option<f32>,
    pub(super) fov_deg: Option<f32>,
    pub(super) views: Vec<String>,
    pub(super) page: Option<String>,
    /// Seconds between its pictures, when the list says.
    pub(super) interval_secs: Option<u32>,
    /// Its live video (HLS), when it has one.
    pub(super) stream: Option<String>,
}

/// A camera from its fields, when it has a picture on its service's hosts.
pub(super) fn camera(source: WebcamSource, fields: Fields) -> Option<Webcam> {
    if !valid_id(&fields.id) {
        return None;
    }
    let views: Arc<[Arc<str>]> = fields
        .views
        .into_iter()
        .filter(|view| allowed_picture(source, view))
        .map(Arc::from)
        .collect();
    if views.is_empty() {
        return None;
    }
    let name = fields.name.trim();
    Some(Webcam {
        source,
        id: fields.id.as_str().into(),
        name: if name.is_empty() { &fields.id } else { name }.into(),
        lat: fields.at.0,
        lon: fields.at.1,
        heading_deg: fields.heading_deg,
        fov_deg: fields.fov_deg,
        views,
        page: fields
            .page
            .filter(|page| page.starts_with("https://"))
            .map(Arc::from),
        interval_secs: fields.interval_secs,
        stream: fields
            .stream
            // Pinned to the service's stream hosts (Korea's addresses do not all end
            // in `.m3u8`).
            .filter(|stream| super::on_hosts(source.stream_hosts(), stream))
            .map(Arc::from),
    })
}

/// Panomax's `instances/lists`: `instances[]` with `name`, `publicUrl` and `cam`
/// (`id`, `latitude`, `longitude`, `zeroDirection`, `viewAngle`). The peaks a camera
/// lists lie on both sides of its zero direction, so that is taken as the middle of
/// its view.
fn panomax(json: &Value) -> Vec<Webcam> {
    let instances = json["instances"].as_array().into_iter().flatten();
    instances
        .filter_map(|instance| {
            let cam = &instance["cam"];
            let id = text_or_number(&cam["id"])?;
            camera(
                WebcamSource::Panomax,
                Fields {
                    views: vec![format!(
                        "https://live-image.panomax.com/cams/{id}/recent_{PANOMAX_SIZE}.jpg"
                    )],
                    name: instance["name"].as_str().unwrap_or_default().to_owned(),
                    at: place(number(&cam["latitude"]), number(&cam["longitude"]))?,
                    heading_deg: bearing(number(&cam["zeroDirection"])),
                    fov_deg: field_of_view(number(&cam["viewAngle"])),
                    page: instance["publicUrl"].as_str().map(str::to_owned),
                    interval_secs: None,
                    stream: None,
                    id,
                },
            )
        })
        .collect()
}

/// Foto-Webcam.eu's `metadata.php`: `cams[]` with `id`, `title`, `latitude`,
/// `longitude`, `direction`, `sector` (its view's width), `offline`, `hidden`, `link`.
fn foto_webcam(json: &Value) -> Vec<Webcam> {
    let cams = json["cams"].as_array().into_iter().flatten();
    cams.filter(|cam| cam["offline"] != true && cam["hidden"] != true)
        .filter_map(|cam| {
            let id = cam["id"].as_str()?.to_owned();
            // A partner's camera (`partner`) is served by its own site, with the same
            // sizes: its `imgurl` is the 400-pixel picture.
            let view = cam["imgurl"]
                .as_str()
                .and_then(|small| small.strip_suffix("/400.jpg"))
                .map_or_else(
                    || {
                        format!(
                            "https://www.foto-webcam.eu/webcam/{id}/current/{FOTO_WEBCAM_WIDTH}.jpg"
                        )
                    },
                    |base| format!("{base}/{FOTO_WEBCAM_WIDTH}.jpg"),
                );
            camera(
                WebcamSource::FotoWebcam,
                Fields {
                    views: vec![view],
                    name: cam["title"]
                        .as_str()
                        .or_else(|| cam["name"].as_str())
                        .unwrap_or_default()
                        .to_owned(),
                    at: place(number(&cam["latitude"]), number(&cam["longitude"]))?,
                    heading_deg: bearing(number(&cam["direction"])),
                    fov_deg: field_of_view(number(&cam["sector"])),
                    page: cam["link"].as_str().map(str::to_owned),
                    interval_secs: number(&cam["captureInterval"])
                        .filter(|secs| (60.0..=86_400.0).contains(secs))
                        .map(|secs| secs as u32),
                    stream: None,
                    id,
                },
            )
        })
        .collect()
}

/// Digitraffic's weather-camera stations (GeoJSON): each station's `presets` are its
/// views; only those `inCollection` are photographed.
fn digitraffic(json: &Value) -> Vec<Webcam> {
    let features = json["features"].as_array().into_iter().flatten();
    features
        .filter_map(|feature| {
            let properties = &feature["properties"];
            let (lat, lon) = crate::json_fields::coordinates(&feature["geometry"]["coordinates"])?;
            let views = properties["presets"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|preset| preset["inCollection"] != false)
                .filter_map(|preset| preset["id"].as_str())
                .filter(|id| valid_id(id))
                .map(|id| format!("https://weathercam.digitraffic.fi/{id}.jpg"))
                .collect();
            camera(
                WebcamSource::Digitraffic,
                Fields {
                    id: properties["id"].as_str()?.to_owned(),
                    name: properties["name"].as_str().unwrap_or_default().to_owned(),
                    at: place(Some(lat), Some(lon))?,
                    heading_deg: None,
                    fov_deg: None,
                    views,
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// NZTA's REST list: `response.camera[]` with `id`, `name`, `description`,
/// `direction` (`Southbound`…), `latitude`, `longitude`, `imageUrl` (a path) and
/// `offline`.
fn nzta(json: &Value) -> Vec<Webcam> {
    let cams = json["response"]["camera"].as_array().into_iter().flatten();
    cams.filter(|cam| cam["offline"] != true)
        .filter_map(|cam| {
            let path = cam["imageUrl"].as_str()?;
            if !path.starts_with("/camera/") {
                return None;
            }
            let name = cam["name"].as_str().unwrap_or_default().trim();
            let description = cam["description"].as_str().unwrap_or_default().trim();
            camera(
                WebcamSource::Nzta,
                Fields {
                    id: text_or_number(&cam["id"])?,
                    name: if description.is_empty() {
                        name.to_owned()
                    } else {
                        format!("{name}: {description}")
                    },
                    at: place(number(&cam["latitude"]), number(&cam["longitude"]))?,
                    heading_deg: cam["direction"].as_str().and_then(compass),
                    fov_deg: None,
                    views: vec![format!("{NZTA_PICTURES}{path}")],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// TfL's JamCams: places with `id`, `commonName`, `lat`, `lon` and
/// `additionalProperties` (`available`, `imageUrl`, `view`).
fn tfl(json: &Value) -> Vec<Webcam> {
    let places = json.as_array().into_iter().flatten();
    places
        .filter_map(|place_json| {
            let property = |key: &str| {
                place_json["additionalProperties"]
                    .as_array()?
                    .iter()
                    .find(|property| property["key"] == key)?["value"]
                    .as_str()
            };
            if property("available") == Some("false") {
                return None;
            }
            let id = place_json["id"].as_str()?;
            camera(
                WebcamSource::Tfl,
                Fields {
                    id: id.strip_prefix("JamCams_").unwrap_or(id).to_owned(),
                    name: place_json["commonName"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    at: place(number(&place_json["lat"]), number(&place_json["lon"]))?,
                    heading_deg: property("view").and_then(compass),
                    fov_deg: None,
                    views: vec![property("imageUrl")?.to_owned()],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// USGS AshCam's `webcams[]`: `webcamCode`, `webcamName`, `latitude`, `longitude`,
/// `bearingDeg`, `currentImageUrl`, `lastImageTimestamp` (Unix seconds) and
/// `externalUrl`. Cameras without a picture this month are left out.
fn usgs_ashcam(json: &Value, now: f64) -> Vec<Webcam> {
    let cams = json["webcams"].as_array().into_iter().flatten();
    cams.filter(|cam| {
        number(&cam["lastImageTimestamp"]).is_some_and(|at| now - at <= MAX_PICTURE_AGE_SECS)
    })
    .filter_map(|cam| {
        let listed = place(number(&cam["latitude"]), number(&cam["longitude"]));
        // HVO publishes most of its Hawaiian cameras at 0, 0: they are shown at their
        // volcano's summit, without a heading.
        let at = listed.or_else(|| volcano_summit(cam["vnum"].as_str()?))?;
        camera(
            WebcamSource::UsgsAshCam,
            Fields {
                id: cam["webcamCode"].as_str()?.to_owned(),
                name: cam["webcamName"].as_str().unwrap_or_default().to_owned(),
                at,
                heading_deg: listed.and_then(|_| bearing(number(&cam["bearingDeg"]))),
                fov_deg: None,
                views: vec![cam["currentImageUrl"].as_str()?.to_owned()],
                page: cam["externalUrl"].as_str().map(str::to_owned),
                interval_secs: None,
                stream: None,
            },
        )
    })
    .collect()
}

/// The summit of a volcano whose cameras may be listed without a place (Smithsonian
/// Global Volcanism Program numbers and coordinates).
fn volcano_summit(vnum: &str) -> Option<(f64, f64)> {
    match vnum {
        // Kīlauea.
        "332010" => Some((19.421, -155.287)),
        // Mauna Loa.
        "332020" => Some((19.475, -155.608)),
        _ => None,
    }
}

/// GeoNet's `all.json`: one GeoJSON collection per volcano, each camera a feature
/// with `id`, `properties.title`, `properties.azimuth`,
/// `properties["latest-image-large"]` (a path). Its points are written latitude
/// first; a camera seen at two volcanoes is kept once.
fn geonet(json: &Value) -> Vec<Webcam> {
    let mut seen = std::collections::HashSet::new();
    let collections = json.as_array().into_iter().flatten();
    collections
        .flat_map(|collection| collection["features"].as_array().into_iter().flatten())
        .filter_map(|feature| {
            let id = feature["id"].as_str()?;
            if !seen.insert(id.to_owned()) {
                return None;
            }
            let properties = &feature["properties"];
            let path = properties["latest-image-large"].as_str()?;
            if !path.starts_with("latest/") || path.contains("..") {
                return None;
            }
            let point = &feature["geometry"]["coordinates"];
            camera(
                WebcamSource::GeoNet,
                Fields {
                    id: id.to_owned(),
                    name: properties["title"].as_str().unwrap_or_default().to_owned(),
                    at: place(number(&point[0]), number(&point[1]))?,
                    heading_deg: bearing(number(&properties["azimuth"])),
                    fov_deg: None,
                    views: vec![format!("{GEONET_PICTURES}{path}")],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// USGS's river cameras (NIMS `cameras`): `camId`, `camName`, `camDesc`, `lat`,
/// `lng` (as text), `newestImageDT`, `smallDir` (where its 720-pixel pictures are)
/// and `ingest.intr` (minutes between pictures). Its newest picture's name is asked
/// for when it is picked (`listFiles`); its one view is that directory. Cameras
/// without a picture today, or hidden, are left out.
fn usgs_rivers(json: &Value, now: f64) -> Vec<Webcam> {
    let cams = json.as_array().into_iter().flatten();
    cams.filter(|cam| cam["hideCam"] != true)
        .filter(|cam| {
            cam["newestImageDT"]
                .as_str()
                .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
                .is_some_and(|at| now - at.timestamp() as f64 <= MAX_RIVER_PICTURE_AGE_SECS)
        })
        .filter_map(|cam| {
            let directory = cam["smallDir"].as_str()?;
            if !directory.ends_with('/') {
                return None;
            }
            camera(
                WebcamSource::UsgsRivers,
                Fields {
                    id: cam["camId"].as_str()?.to_owned(),
                    name: cam["camDesc"]
                        .as_str()
                        .or_else(|| cam["camName"].as_str())
                        .unwrap_or_default()
                        .to_owned(),
                    at: place(number(&cam["lat"]), number(&cam["lng"]))?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![directory.to_owned()],
                    page: Some("https://apps.usgs.gov/hivis/".to_owned()),
                    interval_secs: number(&cam["ingest"]["intr"])
                        .filter(|minutes| (1.0..=1440.0).contains(minutes))
                        .map(|minutes| (minutes * 60.0) as u32),
                    stream: None,
                },
            )
        })
        .collect()
}

/// A Caltrans district list: `data[].cctv` with `location` (`locationName`,
/// `latitude`, `longitude`, `direction`), `inService`, and `imageData`
/// (`streamingVideoURL`, `static.currentImageURL`, `currentImageUpdateFrequency` in
/// minutes).
fn caltrans(json: &Value) -> Vec<Webcam> {
    let cams = json["data"].as_array().into_iter().flatten();
    cams.map(|entry| &entry["cctv"])
        .filter(|cam| cam["inService"] != "false")
        .filter_map(|cam| {
            let location = &cam["location"];
            let image = &cam["imageData"];
            let current = image["static"]["currentImageURL"].as_str()?;
            camera(
                WebcamSource::Caltrans,
                Fields {
                    id: format!(
                        "{}-{}",
                        location["district"].as_str().unwrap_or("0"),
                        cam["index"].as_str()?
                    ),
                    name: location["locationName"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    at: place(
                        number(&location["latitude"]),
                        number(&location["longitude"]),
                    )?,
                    heading_deg: location["direction"].as_str().and_then(compass),
                    fov_deg: None,
                    views: vec![current.to_owned()],
                    page: None,
                    interval_secs: number(&image["static"]["currentImageUpdateFrequency"])
                        .filter(|minutes| (1.0..=1440.0).contains(minutes))
                        .map(|minutes| (minutes * 60.0) as u32),
                    stream: image["streamingVideoURL"].as_str().map(str::to_owned),
                },
            )
        })
        .collect()
}

/// Virginia 511's camera layer (GeoJSON): `properties` with `id`, `description`,
/// `active`, `image_url` (a snapshot) and `https_url` (its live video).
fn vdot(json: &Value) -> Vec<Webcam> {
    let features = json["features"].as_array().into_iter().flatten();
    features
        .filter(|feature| feature["properties"]["active"] != false)
        .filter_map(|feature| {
            let properties = &feature["properties"];
            let (lat, lon) = crate::json_fields::coordinates(&feature["geometry"]["coordinates"])?;
            camera(
                WebcamSource::Vdot,
                Fields {
                    id: text_or_number(&properties["id"])?,
                    name: properties["description"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    at: place(Some(lat), Some(lon))?,
                    heading_deg: properties["direction"].as_str().and_then(compass),
                    fov_deg: None,
                    // `…/thumbs/{name}.flv.png` redirects to `…/{name}.png`.
                    views: vec![
                        properties["image_url"]
                            .as_str()?
                            .replacen("/thumbs/", "/", 1)
                            .replace(".flv.png", ".png"),
                    ],
                    page: None,
                    interval_secs: None,
                    stream: properties["https_url"].as_str().map(str::to_owned),
                },
            )
        })
        .collect()
}

/// DelDOT's `videocamera.json`: `videoCameras[]` with `id`, `title`, `lat`, `lon`,
/// `enabled`, `status` and `urls.m3u8s` (HTTPS HLS). It has no still pictures: the
/// stream is its view, and a still is taken from it.
fn deldot(json: &Value) -> Vec<Webcam> {
    let cameras = json["videoCameras"].as_array().into_iter().flatten();
    cameras
        .filter(|cam| cam["enabled"] == true && cam["status"] == "Active")
        .filter_map(|cam| {
            let stream = cam["urls"]["m3u8s"].as_str()?;
            // `https://video.deldot.gov:443/…`: the default port written out.
            let stream = reqwest::Url::parse(stream).ok()?.to_string();
            camera(
                WebcamSource::Deldot,
                Fields {
                    id: cam["id"].as_str()?.to_owned(),
                    name: cam["title"].as_str().unwrap_or_default().to_owned(),
                    at: place(number(&cam["lat"]), number(&cam["lon"]))?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![stream.clone()],
                    page: None,
                    interval_secs: None,
                    stream: Some(stream),
                },
            )
        })
        .collect()
}

/// eismoinfo.lt's camera layer (`layer-static-features/VKR?lks=false`): features
/// with `id`, `name` and `points[].point` as latitude, longitude.
fn lithuania(json: &Value) -> Vec<Webcam> {
    let layers = json.as_array().into_iter().flatten();
    layers
        .flat_map(|layer| layer["features"].as_array().into_iter().flatten())
        .filter_map(|feature| {
            let id = text_or_number(&feature["id"])?;
            let point = &feature["points"][0]["point"];
            camera(
                WebcamSource::Lithuania,
                Fields {
                    views: vec![format!("{LITHUANIA_PICTURES}{id}")],
                    name: feature["name"].as_str().unwrap_or_default().to_owned(),
                    at: place(number(&point[0]), number(&point[1]))?,
                    heading_deg: None,
                    fov_deg: None,
                    page: None,
                    interval_secs: None,
                    stream: None,
                    id,
                },
            )
        })
        .collect()
}

/// DGT's DATEX II v3.7 `DevicePublication`: each `device` (attribute `id`) with
/// `latitude`, `longitude`, `roadName`, `roadDestination` and `deviceUrl`.
fn dgt(bytes: &[u8]) -> Result<Vec<Webcam>, crate::Error> {
    use quick_xml::events::Event;
    #[derive(Default)]
    struct Device {
        id: String,
        lat: Option<f64>,
        lon: Option<f64>,
        road: String,
        destination: String,
        url: String,
    }
    let mut reader = quick_xml::Reader::from_reader(bytes);
    let mut buffer = Vec::new();
    let mut device: Option<Device> = None;
    // The element whose text is being read.
    let mut field: Option<String> = None;
    let mut cameras = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer)? {
            Event::Start(element) if element.local_name().as_ref() == "device" => {
                let id = element
                    .attributes()
                    .flatten()
                    .find(|attribute| attribute.key.local_name().as_ref() == "id")
                    .map(|attribute| attribute.value.trim().to_owned());
                device = id.map(|id| Device {
                    id,
                    ..Device::default()
                });
            }
            Event::Start(element) if device.is_some() => {
                field = Some(element.local_name().as_ref().to_owned());
            }
            Event::Text(text) if device.is_some() => {
                let (Some(name), Some(device)) = (&field, &mut device) else {
                    continue;
                };
                let text = text.xml10_content();
                let text = text.trim();
                match name.as_str() {
                    "latitude" => device.lat = text.parse().ok(),
                    "longitude" => device.lon = text.parse().ok(),
                    "roadName" => device.road.push_str(text),
                    "roadDestination" => device.destination.push_str(text),
                    "deviceUrl" => device.url.push_str(text),
                    _ => {}
                }
            }
            Event::End(element) if element.local_name().as_ref() == "device" => {
                if let Some(found) = device.take() {
                    let name = match (found.road.is_empty(), found.destination.is_empty()) {
                        (false, false) => format!("{} → {}", found.road, found.destination),
                        (false, true) => found.road.clone(),
                        _ => found.destination.clone(),
                    };
                    cameras.extend(place(found.lat, found.lon).and_then(|at| {
                        camera(
                            WebcamSource::Dgt,
                            Fields {
                                id: found.id,
                                name,
                                at,
                                heading_deg: None,
                                fov_deg: None,
                                views: vec![found.url],
                                page: None,
                                interval_secs: None,
                                stream: None,
                            },
                        )
                    }));
                }
                field = None;
            }
            Event::End(_) => field = None,
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    Ok(cameras)
}
