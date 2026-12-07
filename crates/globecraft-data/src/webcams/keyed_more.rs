//! Services whose key is had by email or request: the FAA's WeatherCams (a token from
//! its program office) and Statens vegvesen's DATEX II node (a user name and password
//! from datex@vegvesen.no), and the National Park Service's webcams (a key from its
//! developer site). Their answers are read from the services' documentation and their
//! own web apps; none has been read here with credentials.
use super::decode::{Fields, camera, number, place, text_or_number};
use super::records::deep_records;
use super::{Webcam, WebcamSource};
use serde_json::Value;

/// The FAA's `api/redistributable/sites`: `{success, payload: [{siteId, siteName,
/// latitude, longitude, siteInMaintenance, cameras: [{cameraId, cameraDirection,
/// cameraBearing, mapWedgeAngle, cameraInMaintenance, cameraOff, currentImages:
/// [{imageUri, imageDatetime}]}]}]}` (the field names its web app reads). Each camera
/// looks its `cameraBearing` and sees its `mapWedgeAngle`.
pub(super) fn faa(json: &Value) -> Vec<Webcam> {
    let sites = json["payload"]
        .as_array()
        .or_else(|| json.as_array())
        .into_iter()
        .flatten();
    sites
        .filter(|site| site["siteInMaintenance"] != true)
        .flat_map(|site| {
            let cameras = site["cameras"].as_array().cloned().unwrap_or_default();
            cameras.into_iter().filter_map(move |cam| {
                if cam["cameraInMaintenance"] == true || cam["cameraOff"] == true {
                    return None;
                }
                let images = cam["currentImages"].as_array();
                // Oldest first, as the web app sorts them: the newest is last.
                let image = images
                    .and_then(|images| {
                        images
                            .iter()
                            .max_by_key(|i| i["imageDatetime"].as_str().map(str::to_owned))
                    })
                    .and_then(|newest| newest["imageUri"].as_str())
                    .or_else(|| cam["imageUri"].as_str())?;
                let site_name = site["siteName"].as_str().unwrap_or_default();
                let direction = cam["cameraDirection"].as_str().unwrap_or_default();
                camera(
                    WebcamSource::Faa,
                    Fields {
                        id: text_or_number(&cam["cameraId"])?,
                        name: if direction.is_empty() {
                            site_name.to_owned()
                        } else {
                            format!("{site_name} ({direction})")
                        },
                        at: place(number(&site["latitude"]), number(&site["longitude"]))?,
                        heading_deg: number(&cam["cameraBearing"])
                            .filter(|b| (0.0..=360.0).contains(b))
                            .map(|b| b as f32),
                        fov_deg: number(&cam["mapWedgeAngle"])
                            .filter(|w| *w > 0.0 && *w <= 360.0)
                            .map(|w| w as f32),
                        views: vec![image.to_owned()],
                        page: text_or_number(&site["siteId"]).map(|id| {
                            format!("https://weathercams.faa.gov/cameras/state/all/site/{id}")
                        }),
                        interval_secs: Some(600),
                        stream: None,
                    },
                )
            })
        })
        .collect()
}

/// Statens vegvesen's DATEX II 3.1 CCTV site table (`GetCCTVSiteTable`): a
/// `cctvCameraMetadataRecord` per camera with its `id`, a name in `value`, its place in
/// `latitude`/`longitude` and its still picture in `urlLinkAddress`; without one, the
/// picture is `kamera.atlas.vegvesen.no/api/images/{id}`.
pub(super) fn vegvesen(bytes: &[u8]) -> Result<Vec<Webcam>, crate::Error> {
    const IMAGES: &str = "https://kamera.atlas.vegvesen.no/api/images/";
    Ok(deep_records(bytes, "cctvCameraMetadataRecord")?
        .iter()
        .filter_map(|record| {
            let id = record
                .attributes
                .iter()
                .find(|(key, _)| key == "id")
                .map(|(_, value)| value.as_str())
                .or_else(|| record.first("cctvCameraIdentification"))?;
            if !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return None;
            }
            let lat = record.first("latitude").and_then(|v| v.parse().ok());
            let lon = record.first("longitude").and_then(|v| v.parse().ok());
            let picture = record
                .texts
                .iter()
                .find(|(name, text)| name == "urlLinkAddress" && text.starts_with("https://"))
                .map(|(_, text)| text.clone())
                .unwrap_or_else(|| format!("{IMAGES}{id}"));
            camera(
                WebcamSource::Vegvesen,
                Fields {
                    id: id.to_owned(),
                    name: record.first("value").unwrap_or(id).to_owned(),
                    at: place(lat, lon)?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![picture],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect())
}

/// The National Park Service's `webcams`: `{data: [{id, title, url, status, isStreaming,
/// latitude, longitude, images: [{url}], relatedParks: [{fullName}]}]}`. Its pictures
/// are the ones each webcam's page shows beside its live view; cameras not marked
/// active are left out.
pub(super) fn nps(json: &Value) -> Vec<Webcam> {
    let cameras = json["data"].as_array().into_iter().flatten();
    cameras
        .filter(|cam| cam["status"].as_str() == Some("Active"))
        .filter_map(|cam| {
            let park = cam["relatedParks"][0]["fullName"].as_str();
            let title = cam["title"].as_str().unwrap_or_default();
            camera(
                WebcamSource::Nps,
                Fields {
                    id: cam["id"].as_str()?.to_owned(),
                    name: match park {
                        Some(park) if !title.is_empty() => format!("{title} ({park})"),
                        _ => title.to_owned(),
                    },
                    at: place(number(&cam["latitude"]), number(&cam["longitude"]))?,
                    heading_deg: None,
                    fov_deg: None,
                    views: cam["images"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|image| image["url"].as_str().map(str::to_owned))
                        .collect(),
                    page: cam["url"].as_str().map(str::to_owned),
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

    #[test]
    fn faa_cameras_look_their_bearing_and_see_their_wedge() {
        let json: Value = serde_json::from_str(
            r#"{"success":true,"payload":[{"siteId":220,"siteName":"Anaktuvuk Pass","latitude":68.13,"longitude":-151.74,
              "cameras":[{"cameraId":10345,"cameraDirection":"North","cameraBearing":5,"mapWedgeAngle":60,
                "currentImages":[{"imageUri":"https://images.wcams-static.faa.gov/webimages/220/10345/old.jpg","imageDatetime":"2026-12-06T14:00:00Z"},
                                 {"imageUri":"https://images.wcams-static.faa.gov/webimages/220/10345/new.jpg","imageDatetime":"2026-12-06T14:10:00Z"}]},
                {"cameraId":10346,"cameraOff":true,"currentImages":[{"imageUri":"https://images.wcams-static.faa.gov/x.jpg"}]}]}]}"#,
        )
        .unwrap();
        let found = faa(&json);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].heading_deg, found[0].fov_deg),
            (Some(5.0), Some(60.0))
        );
        assert!(found[0].views[0].ends_with("new.jpg"));
    }

    #[test]
    fn vegvesen_reads_its_datex_site_table() {
        let found = vegvesen(
            br#"<payload><cctvCameraList><cctvCameraMetadataRecord id="0329001_1" version="1">
                <cctvCameraIdentification>0329001_1</cctvCameraIdentification>
                <cctvCameraSiteLocalDescription><values><value lang="no">E6 Dovrefjell</value></values></cctvCameraSiteLocalDescription>
                <cctvCameraLocation><pointByCoordinates><pointCoordinates><latitude>62.3</latitude><longitude>9.6</longitude></pointCoordinates></pointByCoordinates></cctvCameraLocation>
                </cctvCameraMetadataRecord></cctvCameraList></payload>"#,
        )
        .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(&*found[0].name, "E6 Dovrefjell");
        assert_eq!(
            &*found[0].views[0],
            "https://kamera.atlas.vegvesen.no/api/images/0329001_1"
        );
    }

    #[test]
    fn nps_active_webcams_with_a_picture() {
        let cams = nps(&serde_json::json!({"data": [
            {"id": "6FD2A6E1-0D56-4B4E-8E47-6A3E2B9F7C11", "title": "Old Faithful",
             "url": "https://www.nps.gov/yell/learn/photosmultimedia/webcams.htm",
             "status": "Active", "latitude": 44.4605, "longitude": -110.8281,
             "images": [{"url": "https://www.nps.gov/common/uploads/cropped_image/oldfaithful.jpg"}],
             "relatedParks": [{"fullName": "Yellowstone National Park"}]},
            {"id": "2", "status": "Inactive", "latitude": 40.0, "longitude": -105.0,
             "images": [{"url": "https://www.nps.gov/x.jpg"}]}]}));
        assert_eq!(cams.len(), 1);
        assert_eq!(&*cams[0].name, "Old Faithful (Yellowstone National Park)");
    }
}
