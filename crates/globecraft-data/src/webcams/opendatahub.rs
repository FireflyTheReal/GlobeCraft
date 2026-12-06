//! South Tyrol's Open Data Hub (NOI Techpark): its `WebcamInfo` list gathers the
//! cameras of the Dolomiti Superski areas, the A22 Brenner motorway and the region's
//! tourism offices. Most of its 2,000 entries link a viewer page rather than a
//! picture, and many carry no licence; only cameras released as CC0 with a picture
//! on a known host are shown. Panomax and Foto-Webcam.eu cameras are left to their
//! own services, which list them with their view; Feratel's are left out (licensed
//! by Feratel, not by the hub).
use super::decode::{Fields, camera, number, place};
use super::{Webcam, WebcamSource};
use serde_json::Value;

/// The only licence a camera is shown under.
const SHOWN_LICENCE: &str = "CC0";
/// Picture hosts left out: Panomax and Foto-Webcam.eu cameras belong to services of
/// their own here; Feratel's pictures are licensed by Feratel itself, and the Open
/// Data Hub's licence does not reach its records' `Webcamurl` (its licensing docs).
const LEFT_OUT: [&str; 3] = ["panomax.com", "foto-webcam.", "feratel.com"];

/// The `WebcamInfo` answer: `Items[]` with `Id`, `Shortname`, `Webcamname.{en,de,it}`,
/// `GpsPoints.position.{Latitude,Longitude}`, `Webcamurl` (a picture or a viewer),
/// `Streamurl` (a viewer page) and `LicenseInfo.License`.
pub(super) fn cameras(json: &Value) -> Vec<Webcam> {
    let items = json["Items"].as_array().into_iter().flatten();
    items
        .filter(|item| item["Active"] != false && item["LicenseInfo"]["License"] == SHOWN_LICENCE)
        .filter_map(|item| {
            let picture = item["Webcamurl"].as_str()?;
            if !is_picture(picture) {
                return None;
            }
            let position = &item["GpsPoints"]["position"];
            let name = ["en", "de", "it"]
                .iter()
                .find_map(|language| item["Webcamname"][language].as_str())
                .or_else(|| item["Shortname"].as_str())
                .unwrap_or_default();
            camera(
                WebcamSource::OpenDataHub,
                Fields {
                    id: item["Id"].as_str()?.to_owned(),
                    name: name.to_owned(),
                    at: place(
                        number(&position["Latitude"]),
                        number(&position["Longitude"]),
                    )?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![picture.to_owned()],
                    page: item["Streamurl"].as_str().map(str::to_owned),
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// Whether `address` is a still picture not served by one of GlobeCraft's other
/// webcam services.
fn is_picture(address: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(address) else {
        return false;
    };
    let path = url.path().to_ascii_lowercase();
    let host = url.host_str().unwrap_or_default();
    [".jpg", ".jpeg", ".png"]
        .iter()
        .any(|ending| path.ends_with(ending))
        && !LEFT_OUT.iter().any(|left| host.contains(left))
}
