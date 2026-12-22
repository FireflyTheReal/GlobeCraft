//! TxDOT's road cameras, from the district pages of its ITS website
//! (`its.txdot.gov/its/DistrictIts/…`): a list per district, and each camera's
//! snapshot as base64 JPEG inside JSON. It is the website's own backend, with no
//! published API or terms, so the service waits to be turned on.
use super::decode::{Fields, camera, number, place};
use super::{Webcam, WebcamSource};
use serde_json::Value;

/// TxDOT's districts, each with its own list.
pub(super) const DISTRICTS: [&str; 25] = [
    "ABL", "AMA", "ATL", "AUS", "BMT", "BWD", "BRY", "CHS", "CRP", "DAL", "ELP", "FTW", "HOU",
    "LRD", "LBB", "LFK", "ODA", "PAR", "PHR", "SJT", "SAT", "TYL", "WAC", "WFS", "YKM",
];

const LIST: &str = "https://its.txdot.gov/its/DistrictIts/GetCctvStatusListByDistrict";
const SNAPSHOT: &str = "https://its.txdot.gov/its/DistrictIts/GetCctvSnapshotByIcdId";

/// A district's list.
pub(super) fn list(district: &str) -> String {
    format!("{LIST}?districtCode={district}")
}

/// A district's `roadwayCctvStatuses`: `{roadway: [{icd_Id, name, latitude, longitude,
/// netId, hasSnapshot, statusDescription}]}`. The camera's view is its snapshot query.
pub(super) fn cameras(json: &Value) -> Vec<Webcam> {
    let roadways = json["roadwayCctvStatuses"]
        .as_object()
        .into_iter()
        .flatten();
    roadways
        .flat_map(|(_, cameras)| cameras.as_array().cloned().unwrap_or_default())
        .filter(|cam| cam["hasSnapshot"] == true && cam["statusDescription"] == "Device Online")
        .filter_map(|cam| {
            let id = cam["icd_Id"].as_str()?;
            let district = cam["netId"].as_str()?;
            if !district.bytes().all(|b| b.is_ascii_uppercase()) {
                return None;
            }
            let snapshot = reqwest::Url::parse_with_params(
                SNAPSHOT,
                [("icdId", id), ("districtCode", district)],
            )
            .ok()?;
            camera(
                WebcamSource::TxDot,
                Fields {
                    id: format!("{district}-{id}")
                        .replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "_"),
                    name: cam["name"].as_str().unwrap_or(id).to_owned(),
                    at: place(number(&cam["latitude"]), number(&cam["longitude"]))?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![snapshot.to_string()],
                    page: Some(format!(
                        "https://its.txdot.gov/its/District/{district}/cameras"
                    )),
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// The JPEG inside a snapshot answer (`{icd_Id, snippet: base64, timestampFormatted}`).
pub(super) fn snapshot(json: &Value) -> Option<Vec<u8>> {
    crate::base64::decode(json["snippet"].as_str()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn online_cameras_with_snapshots_are_listed() {
        let json: Value = serde_json::from_str(
            r#"{"roadwayCctvStatuses":{"FM-734":[
              {"icd_Id":"FM-734 @ US-290 EB","name":"FM-734 @ US-290 EB","latitude":30.34396,"longitude":-97.57988,
               "netId":"AUS","hasSnapshot":true,"statusDescription":"Device Online"},
              {"icd_Id":"FM-734 @ X","name":"Off","latitude":30.3,"longitude":-97.5,
               "netId":"AUS","hasSnapshot":true,"statusDescription":"Device Offline"}]}}"#,
        )
        .unwrap();
        let found = cameras(&json);
        assert_eq!(found.len(), 1);
        assert_eq!(
            &*found[0].views[0],
            "https://its.txdot.gov/its/DistrictIts/GetCctvSnapshotByIcdId?icdId=FM-734+%40+US-290+EB&districtCode=AUS"
        );
    }
}
