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
    base64(json["snippet"].as_str()?)
}

/// Standard base64 (with or without padding).
fn base64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let digits: Vec<u8> = text
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
        .collect();
    let mut bytes = Vec::with_capacity(digits.len() * 3 / 4);
    for chunk in digits.chunks(4) {
        let mut bits = 0u32;
        for (index, digit) in chunk.iter().enumerate() {
            bits |= value(*digit)? << (18 - 6 * index);
        }
        let whole = [(bits >> 16) as u8, (bits >> 8) as u8, bits as u8];
        // 2 digits hold 1 byte, 3 hold 2, 4 hold 3.
        bytes.extend_from_slice(&whole[..chunk.len().saturating_sub(1)]);
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decodes_with_and_without_padding() {
        assert_eq!(base64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64("aGVsbG8").unwrap(), b"hello");
        assert_eq!(base64("/9j/4A==").unwrap(), [0xFF, 0xD8, 0xFF, 0xE0]);
        assert!(base64("not base64!").is_none());
    }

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
