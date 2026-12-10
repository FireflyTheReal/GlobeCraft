//! Two more US states' camera maps, read from the feeds their own maps use (no
//! published terms, so off until the user turns them on): Kentucky's GoKY layer and
//! New Mexico's NMRoads.
use super::americas::compass;
use super::decode::{Fields, camera, number, place, text_or_number};
use super::{Webcam, WebcamSource};
use serde_json::Value;

/// Where NMRoads serves a camera's newest picture by its name (its list's
/// `snapshotFile` addresses are plain HTTP).
const NMROADS_PICTURES: &str = "https://servicev5.nmroads.com/RealMapWAR/GetCameraImage";

/// GoKY's `trafficCamerasCur_Prd` layer (Esri JSON): `features[].attributes` with
/// `OBJECTID`, `name` (`CCTV05161`), `description`, `direction` (`North`, …,
/// `North-South`), `snapshot`, `latitude`, `longitude` and `status`; cameras online
/// only. The few still on plain HTTP are left out by the image hosts.
pub(super) fn kentucky(json: &Value) -> Vec<Webcam> {
    let features = json["features"].as_array().into_iter().flatten();
    features
        .filter_map(|feature| {
            let a = &feature["attributes"];
            if a["status"].as_str() != Some("Online") {
                return None;
            }
            camera(
                WebcamSource::Kentucky,
                Fields {
                    id: a["name"]
                        .as_str()
                        .map(str::to_owned)
                        .or_else(|| text_or_number(&a["OBJECTID"]))?,
                    name: a["description"].as_str().unwrap_or_default().to_owned(),
                    at: place(number(&a["latitude"]), number(&a["longitude"]))?,
                    heading_deg: a["direction"].as_str().and_then(compass),
                    fov_deg: None,
                    views: vec![a["snapshot"].as_str()?.to_owned()],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// NMRoads' `GetCameraInfo`: `{cameraInfo: [{name, title, lat, lon, enabled}]}`; each
/// camera's picture asked for by its name.
pub(super) fn nmroads(json: &Value) -> Vec<Webcam> {
    let cameras = json["cameraInfo"].as_array().into_iter().flatten();
    cameras
        .filter(|cam| cam["enabled"] != false)
        .filter_map(|cam| {
            let name = cam["name"].as_str()?;
            let mut picture = reqwest::Url::parse(NMROADS_PICTURES).ok()?;
            picture.query_pairs_mut().append_pair("cameraName", name);
            camera(
                WebcamSource::NmRoads,
                Fields {
                    // `I-25@La_Bajada_Lower`: its id, with the `@` made safe.
                    id: name.replace('@', "-at-"),
                    name: cam["title"].as_str().unwrap_or(name).to_owned(),
                    at: place(number(&cam["lat"]), number(&cam["lon"]))?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![picture.into()],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn kentucky_cameras_online_on_https() {
        let cams = kentucky(&json!({"features": [
            {"attributes": {"OBJECTID": 611325, "name": "CCTV05161", "status": "Online",
             "description": "I-71 at Old Brownsboro Rd", "direction": "North",
             "snapshot": "https://www.trimarc.org/images/milestone/CCTV_05_71_0103.jpg",
             "latitude": 38.320179, "longitude": -85.561249}},
            {"attributes": {"OBJECTID": 611316, "status": "Online", "latitude": 38.3, "longitude": -85.7,
             "snapshot": "http://pws.trafficwise.org/pullover/172_65_56_11.jpg"}},
            {"attributes": {"OBJECTID": 7, "name": "CCTV1", "status": "Offline", "latitude": 38.0, "longitude": -85.0,
             "snapshot": "https://www.trimarc.org/images/milestone/x.jpg"}}]}));
        assert_eq!(cams.len(), 1);
        assert_eq!(&*cams[0].id, "CCTV05161");
        assert_eq!(cams[0].heading_deg, Some(0.0));
    }

    #[test]
    fn nmroads_pictures_by_name_over_https() {
        let cams = nmroads(&json!({"cameraInfo": [
            {"name": "I-25@La_Bajada_Lower", "title": "I-25 @ Lower La Bajada", "lat": 35.506001,
             "lon": -106.244, "enabled": true,
             "snapshotFile": "http://ss.nmroads.com/snapshots/i25_lowerlabajada.jpg"},
            {"name": "off", "lat": 35.0, "lon": -106.0, "enabled": false}]}));
        assert_eq!(cams.len(), 1);
        assert_eq!(&*cams[0].id, "I-25-at-La_Bajada_Lower");
        assert_eq!(
            &*cams[0].views[0],
            "https://servicev5.nmroads.com/RealMapWAR/GetCameraImage?cameraName=I-25%40La_Bajada_Lower"
        );
    }
}
