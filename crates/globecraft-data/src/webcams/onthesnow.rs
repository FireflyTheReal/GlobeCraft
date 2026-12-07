//! OnTheSnow's ski-resort webcams through Mountain News' Partner API, with a key its
//! sales team licenses. The webcams carry no place, so the resorts' profiles are read
//! too and the two joined by resort id. Each picture's address names when it was
//! taken, so a camera's newest one is asked for again when it is shown. Read from
//! the API's published OpenAPI description; not tried with a key.
use super::decode::{Fields, camera, number, place, text_or_number};
use super::{Webcam, WebcamSource};
use serde_json::Value;
use std::collections::HashMap;

/// The Partner API.
pub(super) const API: &str = "https://partner-api.onthesnow.com";
/// The header its key goes in.
pub(super) const KEY_HEADER: &str = "x-api-key";
/// The largest answer read: every resort's profile.
const MAX_ANSWER_BYTES: u64 = 64 * 1024 * 1024;

/// Every resort's webcams, each at its resort.
pub(super) async fn cameras(key: &str) -> Result<Vec<Webcam>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Webcams)?;
    let read = |path: &str| {
        crate::http::body(
            client.get(format!("{API}{path}")).header(KEY_HEADER, key),
            MAX_ANSWER_BYTES,
        )
    };
    let profiles = read("/resorts/profile").await?;
    let webcams = read("/resorts/webcams").await?;
    let cameras = crate::cpu::run(crate::cpu::Service::Features, move || {
        let profiles: Value = serde_json::from_slice(&profiles)?;
        let webcams: Value = serde_json::from_slice(&webcams)?;
        Ok::<_, crate::Error>(joined(&resorts(&profiles), &webcams))
    })
    .await?;
    if cameras.is_empty() {
        return Err(crate::Error::msg("OnTheSnow listed no webcams"));
    }
    Ok(cameras)
}

/// A resort's name and place.
struct Resort {
    name: String,
    at: (f64, f64),
}

/// `/resorts/profile`: `[{id, resortName, location: {latitude, longitude}}]`, by id.
fn resorts(profiles: &Value) -> HashMap<String, Resort> {
    profiles
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|profile| {
            let location = &profile["location"];
            Some((
                text_or_number(&profile["id"])?,
                Resort {
                    name: profile["resortName"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    at: place(
                        number(&location["latitude"]),
                        number(&location["longitude"]),
                    )?,
                },
            ))
        })
        .collect()
}

/// `/resorts/webcams`: `[{webcamId, resort, webcamName, webcamIframeUrl, image: {thumb,
/// mid, large, xlarge}}]`, each placed at its resort.
fn joined(resorts: &HashMap<String, Resort>, webcams: &Value) -> Vec<Webcam> {
    webcams
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|cam| {
            let resort_id = text_or_number(&cam["resort"])?;
            let resort = resorts.get(&resort_id)?;
            let webcam_id = text_or_number(&cam["webcamId"])?;
            let title = cam["webcamName"].as_str().unwrap_or_default();
            camera(
                WebcamSource::OnTheSnow,
                Fields {
                    id: format!("{resort_id}-{webcam_id}"),
                    name: if title.is_empty() {
                        resort.name.clone()
                    } else {
                        format!("{} · {title}", resort.name)
                    },
                    at: resort.at,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![picture(cam)?],
                    page: cam["webcamIframeUrl"].as_str().map(str::to_owned),
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// A webcam's largest picture.
fn picture(cam: &Value) -> Option<String> {
    let image = &cam["image"];
    ["xlarge", "large", "mid", "thumb"]
        .into_iter()
        .find_map(|size| image[size].as_str().map(str::to_owned))
}

/// A camera's newest picture, asked for again with the user's key: its resort's
/// webcams (`/resort/{resort}/webcams`), this one's picture.
pub(super) async fn newest(camera_id: &str, key: &str) -> Result<String, crate::Error> {
    let (resort, webcam) = camera_id
        .split_once('-')
        .ok_or_else(|| crate::Error::msg("an OnTheSnow camera id without its resort"))?;
    let client = crate::http::client(crate::http::Policy::Webcams)?;
    let bytes = crate::http::body(
        client
            .get(format!("{API}/resort/{resort}/webcams"))
            .header(KEY_HEADER, key),
        MAX_ANSWER_BYTES,
    )
    .await?;
    let json: Value = serde_json::from_slice(&bytes)?;
    newest_in(&json, webcam)
        .ok_or_else(|| crate::Error::msg("OnTheSnow no longer lists the webcam"))
}

fn newest_in(webcams: &Value, webcam: &str) -> Option<String> {
    webcams
        .as_array()?
        .iter()
        .find(|cam| text_or_number(&cam["webcamId"]).as_deref() == Some(webcam))
        .and_then(picture)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn webcams_are_placed_at_their_resorts() {
        let resorts = resorts(&json!([
            {"id": 482, "resortName": "Vail", "location": {"latitude": 39.6061, "longitude": -106.355}},
            {"id": 9, "resortName": "No place", "location": {}}]));
        let webcams = json!([
            {"webcamId": 25680, "resort": 482, "webcamName": "Mid-Vail",
             "webcamIframeUrl": "https://www.onthesnow.com/colorado/vail/webcams",
             "image": {"thumb": "https://ots-webcams.s3.amazonaws.com/482/25680/2026-12-07_1734/th.jpg",
                       "large": "https://ots-webcams.s3.amazonaws.com/482/25680/2026-12-07_1734/la.jpg"}},
            {"webcamId": 1, "resort": 9, "image": {"large": "https://ots-webcams.s3.amazonaws.com/9/1/la.jpg"}}]);
        let cams = joined(&resorts, &webcams);
        assert_eq!(cams.len(), 1);
        assert_eq!(&*cams[0].id, "482-25680");
        assert_eq!(&*cams[0].name, "Vail · Mid-Vail");
        assert!(cams[0].views[0].ends_with("/la.jpg"));
        assert_eq!(
            newest_in(&webcams, "25680").as_deref(),
            Some("https://ots-webcams.s3.amazonaws.com/482/25680/2026-12-07_1734/la.jpg")
        );
    }
}
