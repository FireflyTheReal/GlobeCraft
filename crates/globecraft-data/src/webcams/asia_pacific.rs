//! Asia-Pacific road cameras: Hong Kong's Transport Department and Singapore's LTA
//! (keyless), and NSW Live Traffic, QLDTraffic and Korea's ITS (a free key each).
use super::americas::{compass, secure};
use super::decode::{Fields, camera, number, place, text_or_number};
use super::records::{records, text};
use super::{Webcam, WebcamSource};
use serde_json::Value;

/// Korea's ITS camera types asked for: 4 is HLS over HTTPS.
pub(super) const KOREA_HLS_TYPE: &str = "4";
/// The bounds asked of Korea's ITS (west, east, south, north): the whole country.
pub(super) const KOREA_BOUNDS: [&str; 4] = ["124.5", "131.0", "33.0", "38.7"];
/// Korea's ITS road kinds: expressways, then national roads.
pub(super) const KOREA_ROAD_KINDS: [&str; 2] = ["ex", "its"];

/// Hong Kong's `Traffic_Camera_Locations_En.xml`: `<image>` records with `key`,
/// `region`, `district`, `description`, `latitude`, `longitude`, `url`.
pub(super) fn hong_kong(bytes: &[u8]) -> Result<Vec<Webcam>, crate::Error> {
    Ok(records(bytes, "image")?
        .iter()
        .filter_map(|image| {
            let lat = text(image, "latitude")?.parse().ok();
            let lon = text(image, "longitude")?.parse().ok();
            camera(
                WebcamSource::HongKong,
                Fields {
                    id: text(image, "key")?.to_owned(),
                    name: text(image, "description").unwrap_or_default().to_owned(),
                    at: place(lat, lon)?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![text(image, "url")?.to_owned()],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect())
}

/// Singapore's `transport/traffic-images`: `items[0].cameras[]` with `camera_id`,
/// `image` and `location.{latitude, longitude}`. Each picture has an address of its
/// own, so the newest is asked for again when shown (see `picture`).
pub(super) fn singapore(json: &Value) -> Vec<Webcam> {
    let cameras = json["items"][0]["cameras"].as_array().into_iter().flatten();
    cameras
        .filter_map(|cam| {
            let id = text_or_number(&cam["camera_id"])?;
            camera(
                WebcamSource::Singapore,
                Fields {
                    name: format!("LTA camera {id}"),
                    id,
                    at: place(
                        number(&cam["location"]["latitude"]),
                        number(&cam["location"]["longitude"]),
                    )?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![cam["image"].as_str()?.to_owned()],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// The newest picture of Singapore camera `id` in a fresh `traffic-images` answer.
pub(super) fn singapore_newest(json: &Value, id: &str) -> Option<String> {
    let cameras = json["items"][0]["cameras"].as_array()?;
    cameras
        .iter()
        .find(|cam| text_or_number(&cam["camera_id"]).as_deref() == Some(id))?["image"]
        .as_str()
        .map(str::to_owned)
}

/// NSW Live Traffic's `v1/live/cameras` (GeoJSON): features with `id` and
/// `properties.{title, view, direction, href}`.
pub(super) fn nsw(json: &Value) -> Vec<Webcam> {
    let features = json["features"].as_array().into_iter().flatten();
    features
        .filter_map(|feature| {
            let p = &feature["properties"];
            let point = &feature["geometry"]["coordinates"];
            let title = p["title"].as_str().unwrap_or_default();
            let view = p["view"].as_str().unwrap_or_default();
            camera(
                WebcamSource::Nsw,
                Fields {
                    id: text_or_number(&feature["id"])
                        .or_else(|| text_or_number(&p["id"]))?
                        .replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "_"),
                    name: if view.is_empty() {
                        title.to_owned()
                    } else {
                        format!("{title} ({view})")
                    },
                    at: place(number(&point[1]), number(&point[0]))?,
                    heading_deg: p["direction"].as_str().and_then(compass),
                    fov_deg: None,
                    views: vec![secure(p["href"].as_str()?)],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// QLDTraffic's `v1/webcams` and `v1/floodcams` (GeoJSON): `properties.{id,
/// description, direction, image_url}`.
pub(super) fn qld(json: &Value) -> Vec<Webcam> {
    let features = json["features"].as_array().into_iter().flatten();
    features
        .filter_map(|feature| {
            let p = &feature["properties"];
            let point = &feature["geometry"]["coordinates"];
            let id = text_or_number(&p["id"]).or_else(|| text_or_number(&feature["id"]))?;
            camera(
                WebcamSource::Qld,
                Fields {
                    id,
                    name: p["description"].as_str().unwrap_or_default().to_owned(),
                    at: place(number(&point[1]), number(&point[0]))?,
                    heading_deg: p["direction"].as_str().and_then(compass),
                    fov_deg: None,
                    views: vec![secure(p["image_url"].as_str()?)],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// Korea ITS's `cctvInfo`: `response.data[]` with `cctvname`, `coordx` (longitude),
/// `coordy` (latitude) and `cctvurl`, live video (HLS); a still is taken from it.
pub(super) fn korea(json: &Value) -> Vec<Webcam> {
    let cameras = json["response"]["data"].as_array().into_iter().flatten();
    cameras
        .filter_map(|cam| {
            let stream = cam["cctvurl"].as_str()?;
            let name = cam["cctvname"].as_str().unwrap_or_default();
            let at = place(number(&cam["coordy"]), number(&cam["coordx"]))?;
            // No id in the list: the place stands for it.
            let id = format!("{:.5}_{:.5}", at.0, at.1);
            camera(
                WebcamSource::KoreaIts,
                Fields {
                    id,
                    name: name.to_owned(),
                    at,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![stream.to_owned()],
                    page: None,
                    interval_secs: None,
                    stream: Some(stream.to_owned()),
                },
            )
        })
        .collect()
}
