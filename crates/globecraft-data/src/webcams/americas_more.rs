//! More North American road cameras (research rounds 8 to 10): Iowa's and Illinois'
//! ArcGIS layers, North Dakota's travel map, MoDOT's live video, and the cities of
//! Austin, Seattle, Vancouver and Ottawa.
use super::americas::{compass, secure};
use super::decode::{Fields, camera, number, place, text_or_number};
use super::{Webcam, WebcamSource};
use serde_json::Value;

/// Illinois' layer answers at most this many cameras at a time.
pub(super) const ILLINOIS_PAGE_SIZE: usize = 1000;
/// Pages of Illinois' layer read at most (3,815 cameras in December 2026).
pub(super) const ILLINOIS_MAX_PAGES: usize = 10;
/// Where Seattle names its own cameras' pictures by file name.
const SEATTLE_PICTURES: &str = "https://www.seattle.gov/trafficcams/images/";
/// Ottawa's open-data picture of a camera by its number (`c`); the user's certificate
/// is added when the picture is fetched (see `ottawa_picture`). Its optional `id`, a
/// user id, is left out; one id may ask for a camera once a minute.
const OTTAWA_PICTURES: &str = "https://traffic.ottawa.ca/opendata/camera";
/// Vancouver camera pages read at once, and the largest read.
const VANCOUVER_PARALLEL_PAGES: usize = 4;
const VANCOUVER_MAX_PAGE_BYTES: u64 = 256 * 1024;
/// Ottawa numbers the province's (MTO) cameras on its map from here on; its open
/// data serves only the city's.
const OTTAWA_FIRST_PROVINCIAL_NUMBER: u64 = 2000;

/// Iowa DOT's `Traffic_Cameras_View` layer as GeoJSON: `properties` with `COMMON_ID`,
/// `Desc_`, `latitude`, `longitude`, `ImageURL` and, for about half, `VideoURL` (HLS
/// in fragmented MP4).
pub(super) fn iowa(json: &Value) -> Vec<Webcam> {
    let features = json["features"].as_array().into_iter().flatten();
    features
        .filter_map(|feature| {
            let p = &feature["properties"];
            let id = p["COMMON_ID"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| text_or_number(&p["device_id"]))?;
            camera(
                WebcamSource::IowaDot,
                Fields {
                    id,
                    name: p["Desc_"].as_str().unwrap_or_default().to_owned(),
                    at: place(number(&p["latitude"]), number(&p["longitude"]))?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![p["ImageURL"].as_str()?.to_owned()],
                    page: None,
                    interval_secs: None,
                    stream: p["VideoURL"].as_str().map(str::to_owned),
                },
            )
        })
        .collect()
}

/// One page of IDOT's `TrafficCamerasTM_Public` layer (Esri JSON): `features[]` with
/// `attributes` `OBJECTID`, `CameraLocation`, `CameraDirection` (`N` … `NW`, `NONE`),
/// `SnapShot`, `ImgPath` (its page) and `TooOld`, and `x`, `y` in degrees. Cameras
/// shared with Iowa's layer have their pictures elsewhere and are left out by the
/// image hosts.
pub(super) fn illinois(json: &Value) -> Vec<Webcam> {
    let features = json["features"].as_array().into_iter().flatten();
    features
        .filter_map(|feature| {
            let a = &feature["attributes"];
            if a["TooOld"].as_str() == Some("true") {
                return None;
            }
            camera(
                WebcamSource::Illinois,
                Fields {
                    id: text_or_number(&a["OBJECTID"])?,
                    name: a["CameraLocation"].as_str().unwrap_or_default().to_owned(),
                    at: place(number(&a["y"]), number(&a["x"]))?,
                    heading_deg: a["CameraDirection"].as_str().and_then(compass),
                    fov_deg: None,
                    views: vec![a["SnapShot"].as_str()?.to_owned()],
                    page: a["ImgPath"].as_str().map(str::to_owned),
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// Whether an Illinois page said more cameras follow it.
pub(super) fn illinois_more(json: &Value) -> bool {
    json["exceededTransferLimit"] == true
}

/// North Dakota's travel map: `features[]`, each a site whose `Cameras[]` (one per way
/// it looks, and the pavement) have `Description` ("Ray - West (US 2 MP 51.3) -
/// NDDOT"), `FullPath` and `Direction`.
pub(super) fn north_dakota(json: &Value) -> Vec<Webcam> {
    let features = json["features"].as_array().into_iter().flatten();
    features
        .filter_map(|feature| {
            let p = &feature["properties"];
            let cams: Vec<&Value> = p["Cameras"].as_array().into_iter().flatten().collect();
            let views = cams
                .iter()
                .filter_map(|cam| cam["FullPath"].as_str().map(str::to_owned))
                .collect();
            let first = cams.first()?;
            let coordinates = &feature["geometry"]["coordinates"];
            camera(
                WebcamSource::NorthDakota,
                Fields {
                    id: text_or_number(&p["ObjectID"])?,
                    name: north_dakota_name(first["Description"].as_str().unwrap_or_default()),
                    at: place(number(&coordinates[1]), number(&coordinates[0]))?,
                    // The way the first view looks; a site with several shows them in turn.
                    heading_deg: first["Direction"].as_str().and_then(compass),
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

/// "Ray - West (US 2 MP 51.3) - NDDOT" as "Ray (US 2 MP 51.3)": the site, without the
/// way one of its views looks.
fn north_dakota_name(description: &str) -> String {
    let mut parts = description.split(" - ");
    let site = parts.next().unwrap_or_default().trim();
    match parts
        .next()
        .and_then(|view| view.find('(').map(|at| &view[at..]))
    {
        Some(road) => format!("{site} {}", road.trim()),
        None => site.to_owned(),
    }
}

/// MoDOT's traveler map: `[{location, x, y, html, err}]`, `html` its live video (HLS),
/// from which a still is taken. Streams behind its own map's API are left out by the
/// stream hosts.
pub(super) fn modot(json: &Value) -> Vec<Webcam> {
    let cameras = json.as_array().into_iter().flatten();
    cameras
        .filter(|cam| cam["err"] != true)
        .filter_map(|cam| {
            let stream = cam["html"].as_str()?;
            // `…/rtplive/{camera}/playlist.m3u8`.
            let id = stream.rsplit('/').nth(1)?.to_owned();
            camera(
                WebcamSource::MoDot,
                Fields {
                    id,
                    name: cam["location"].as_str().unwrap_or_default().to_owned(),
                    at: place(number(&cam["y"]), number(&cam["x"]))?,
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

/// Austin's Socrata dataset `b4k4-adkb`: `[{camera_id, location_name, camera_status,
/// screenshot_address, location: {coordinates: [lon, lat]}}]`; cameras turned on only.
pub(super) fn austin(json: &Value) -> Vec<Webcam> {
    let cameras = json.as_array().into_iter().flatten();
    cameras
        .filter(|cam| cam["camera_status"].as_str() == Some("TURNED_ON"))
        .filter_map(|cam| {
            let coordinates = &cam["location"]["coordinates"];
            camera(
                WebcamSource::Austin,
                Fields {
                    id: text_or_number(&cam["camera_id"])?,
                    name: cam["location_name"].as_str().unwrap_or_default().to_owned(),
                    at: place(number(&coordinates[1]), number(&coordinates[0]))?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![secure(cam["screenshot_address"].as_str()?)],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// Seattle's traveler map: `{Features: [{PointCoordinate: [lat, lon], Cameras: [{Id,
/// Description, ImageUrl, Type}]}]}`; the city's own cameras (`sdot`), WSDOT's being
/// its own service.
pub(super) fn seattle(json: &Value) -> Vec<Webcam> {
    let features = json["Features"].as_array().into_iter().flatten();
    features
        .flat_map(|feature| {
            let at = place(
                number(&feature["PointCoordinate"][0]),
                number(&feature["PointCoordinate"][1]),
            );
            let cams = feature["Cameras"].as_array().into_iter().flatten();
            cams.filter(|cam| cam["Type"].as_str() == Some("sdot"))
                .filter_map(move |cam| {
                    let file = cam["ImageUrl"].as_str()?;
                    if file.contains(['/', '\\', '?', '#']) || file.contains("..") {
                        return None;
                    }
                    camera(
                        WebcamSource::Seattle,
                        Fields {
                            id: cam["Id"].as_str()?.to_owned(),
                            name: cam["Description"].as_str().unwrap_or_default().to_owned(),
                            at: at?,
                            heading_deg: None,
                            fov_deg: None,
                            views: vec![format!("{SEATTLE_PICTURES}{file}")],
                            page: None,
                            interval_secs: None,
                            stream: None,
                        },
                    )
                })
        })
        .collect()
}

/// Vancouver's open dataset `web-cam-url-links`: `[{mapid, name, url, geo_point_2d:
/// {lat, lon}}]`, `url` a page with the intersection's pictures, which become its
/// views (see `vancouver_views`).
pub(super) fn vancouver(json: &Value) -> Vec<Webcam> {
    let cameras = json.as_array().into_iter().flatten();
    cameras
        .filter_map(|cam| {
            let page = cam["url"].as_str()?;
            camera(
                WebcamSource::Vancouver,
                Fields {
                    id: cam["mapid"].as_str()?.to_owned(),
                    name: cam["name"].as_str().unwrap_or_default().to_owned(),
                    at: place(
                        number(&cam["geo_point_2d"]["lat"]),
                        number(&cam["geo_point_2d"]["lon"]),
                    )?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![page.to_owned()],
                    page: Some(page.to_owned()),
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// The camera pictures on a Vancouver camera page (`<img src="cameraimages/….jpg">`),
/// one for each way the intersection's cameras look, as addresses.
pub(super) fn vancouver_pictures(page: &str, html: &str) -> Vec<String> {
    let Ok(base) = reqwest::Url::parse(page) else {
        return Vec::new();
    };
    html.split("src=\"")
        .skip(1)
        .filter_map(|rest| {
            let source = &rest[..rest.find('"')?];
            source
                .starts_with("cameraimages/")
                .then(|| base.join(source).ok().map(String::from))
                .flatten()
        })
        .collect()
}

/// The first camera picture on a Vancouver camera page.
pub(super) fn vancouver_picture(page: &str, html: &str) -> Option<String> {
    vancouver_pictures(page, html).into_iter().next()
}

/// Vancouver's cameras with their pages' pictures as their views, the pages read a
/// few at a time; a camera whose page did not answer keeps its page, read again when
/// it is shown.
pub(super) async fn vancouver_views(cameras: Vec<Webcam>) -> Vec<Webcam> {
    let Ok(client) = crate::http::client(crate::http::Policy::Webcams) else {
        return cameras;
    };
    let mut pending = cameras.into_iter().enumerate();
    let mut pages = tokio::task::JoinSet::new();
    let mut done = Vec::new();
    loop {
        while pages.len() < VANCOUVER_PARALLEL_PAGES {
            let Some((index, cam)) = pending.next() else {
                break;
            };
            let request = client.get(&*cam.views[0]);
            pages.spawn(async move {
                let html = crate::http::body(request, VANCOUVER_MAX_PAGE_BYTES).await;
                (index, cam, html)
            });
        }
        let Some(Ok((index, mut cam, html))) = pages.join_next().await else {
            break;
        };
        if let Ok(html) = html {
            let page = cam.views[0].to_string();
            let views: Vec<std::sync::Arc<str>> =
                vancouver_pictures(&page, &String::from_utf8_lossy(&html))
                    .into_iter()
                    .filter(|view| super::allowed_picture(WebcamSource::Vancouver, view))
                    .map(std::sync::Arc::from)
                    .collect();
            if !views.is_empty() {
                cam.views = views.into();
            }
        }
        done.push((index, cam));
    }
    done.sort_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, cam)| cam).collect()
}

/// Ottawa's camera list: `{cameras: [{id, camera_number, name, latitude, longitude}]}`;
/// the city's cameras, numbered below 2000 (its open data serves no others).
pub(super) fn ottawa(json: &Value) -> Vec<Webcam> {
    let cameras = json["cameras"].as_array().into_iter().flatten();
    cameras
        .filter_map(|cam| {
            let number_on_map = cam["camera_number"].as_u64()?;
            if number_on_map >= OTTAWA_FIRST_PROVINCIAL_NUMBER {
                return None;
            }
            let id = cam["id"].as_u64()?;
            camera(
                WebcamSource::Ottawa,
                Fields {
                    id: id.to_string(),
                    name: cam["name"].as_str().unwrap_or_default().to_owned(),
                    at: place(number(&cam["latitude"]), number(&cam["longitude"]))?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![format!("{OTTAWA_PICTURES}?c={number_on_map}")],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// An Ottawa picture's address with the user's certificate, which is not kept with
/// the camera.
pub(super) fn ottawa_picture(view: &str, certificate: &str) -> Option<String> {
    let mut url = reqwest::Url::parse(view).ok()?;
    url.query_pairs_mut()
        .append_pair("certificate", certificate);
    Some(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn iowa_and_illinois_layers() {
        let iowa = iowa(&json!({"features": [{"properties": {
            "device_id": 59670702, "COMMON_ID": "ICTV19", "Desc_": "IC - I-80 @ MM 249",
            "latitude": 41.671944, "longitude": -91.445001,
            "ImageURL": "https://atmsqf.iowadot.gov/SNAPSHOTS/PUBLIC/Metro/ictv19hd.jpeg",
            "VideoURL": "https://video.iowadot.gov/hls/cedarrapids/ictv19lb/playlist.m3u8"}}]}));
        assert_eq!(&*iowa[0].id, "ICTV19");
        assert!(iowa[0].stream.is_some());
        let page = json!({"exceededTransferLimit": true, "features": [
            {"attributes": {"OBJECTID": 1, "CameraLocation": "IL 40 at McClure Ave.",
             "CameraDirection": "E", "y": 40.71775, "x": -89.5938, "TooOld": "false",
             "ImgPath": "https://travelmidwest.com/showCamera?id=IL-IDOTD4-4033&direction=E",
             "SnapShot": "https://cctv.travelmidwest.com/snapshots/IL-IDOTD4_4033_E.jpg"}},
            {"attributes": {"OBJECTID": 2, "y": 41.0, "x": -88.0, "TooOld": "true",
             "SnapShot": "https://cctv.travelmidwest.com/snapshots/old.jpg"}},
            {"attributes": {"OBJECTID": 3, "y": 41.6, "x": -90.5, "TooOld": "false",
             "SnapShot": "https://atmsqf.iowadot.gov/SNAPSHOTS/x.jpeg"}}]});
        let illinois_cams = illinois(&page);
        assert_eq!(illinois_cams.len(), 1);
        assert_eq!(illinois_cams[0].heading_deg, Some(90.0));
        assert!(illinois_more(&page));
    }

    #[test]
    fn north_dakota_sites_have_a_view_each_way() {
        let cams = north_dakota(
            &json!({"features": [{"geometry": {"coordinates": [-103.21688, 48.34177]},
            "properties": {"ObjectID": 1, "Cameras": [
                {"Description": "Ray - West (US 2 MP 51.3) - NDDOT", "Direction": "West",
                 "FullPath": "https://www.dot.nd.gov/travel-info/cameras/US2RP51Raywest.jpg"},
                {"Description": "Ray - North (US 2 MP 51.3) - NDDOT", "Direction": "North",
                 "FullPath": "https://www.dot.nd.gov/travel-info/cameras/US2RP51Raycenter.jpg"}]}}]}),
        );
        assert_eq!(&*cams[0].name, "Ray (US 2 MP 51.3)");
        assert_eq!(cams[0].views.len(), 2);
        assert_eq!(cams[0].heading_deg, Some(270.0));
    }

    #[test]
    fn modot_streams_on_its_video_hosts_only() {
        let cams = modot(&json!([
            {"location": "141 AT ASTRA WAY", "x": -90.4046, "y": 38.4438,
             "html": "https://sfs03-traveler.modot.mo.gov/rtplive/MODOT_CAM_210/playlist.m3u8"},
            {"location": "Springfield", "x": -93.3, "y": 37.2,
             "html": "https://S2.ozarkstrafficoneview.com/rtplive/CAM1045/playlist.m3u8"},
            {"location": "map", "x": -92.0, "y": 38.0,
             "html": "https://traveler.modot.org/tisvc/api/Tms/CameraStream/M029NBC-07-LQ"}]));
        assert_eq!(cams.len(), 2);
        assert_eq!(&*cams[0].id, "MODOT_CAM_210");
        assert_eq!(cams[0].stream.as_deref(), Some(&*cams[0].views[0]));
    }

    #[test]
    fn city_cameras() {
        let austin_cams = austin(&json!([
            {"camera_id": "229", "location_name": " BEN WHITE / LAMAR", "camera_status": "TURNED_ON",
             "screenshot_address": "https://cctv.austinmobility.io/image/229.jpg",
             "location": {"type": "Point", "coordinates": [-97.796661, 30.233683]}},
            {"camera_id": "230", "camera_status": "VOID",
             "screenshot_address": "https://cctv.austinmobility.io/image/230.jpg",
             "location": {"coordinates": [-97.7, 30.2]}}]));
        assert_eq!(austin_cams.len(), 1);
        let seattle_cams = seattle(
            &json!({"Features": [{"PointCoordinate": [47.56, -122.38], "Cameras": [
            {"Id": "CMR-0038", "Description": "42nd Ave SW & SW Alaska St", "ImageUrl": "42_SW_Alaska.jpg", "Type": "sdot"},
            {"Id": "SR99Raye", "ImageUrl": "099vc03415.jpg", "Type": "wsdot"},
            {"Id": "CMR-9", "ImageUrl": "../x.jpg", "Type": "sdot"}]}]}),
        );
        assert_eq!(seattle_cams.len(), 1);
        assert_eq!(
            &*seattle_cams[0].views[0],
            "https://www.seattle.gov/trafficcams/images/42_SW_Alaska.jpg"
        );
        let vancouver_cams = vancouver(
            &json!([{"mapid": "TCM004", "name": "Rupert St and Grandview Hwy",
            "url": "https://trafficcams.vancouver.ca/grandview4.htm",
            "geo_point_2d": {"lon": -123.0337, "lat": 49.2581}}]),
        );
        assert_eq!(vancouver_cams.len(), 1);
        assert_eq!(
            vancouver_pictures(
                "https://trafficcams.vancouver.ca/grandview4.htm",
                r#"<img src="cameraimages/A.jpg" /><img src="cameraimages/B.jpg" /><img src="../x.jpg" />"#
            )
            .len(),
            2
        );
        assert_eq!(
            vancouver_picture(
                "https://trafficcams.vancouver.ca/grandview4.htm",
                r#"<img src="https://vancouver.ca/emblem.png" /><img src="cameraimages/GrandviewRupertnorth.jpg" alt="N" />"#
            )
            .as_deref(),
            Some("https://trafficcams.vancouver.ca/cameraimages/GrandviewRupertnorth.jpg")
        );
        let ottawa_cams = ottawa(&json!({"cameras": [
            {"id": 33, "camera_number": 49, "name": "Booth & Wellington", "latitude": 45.416354, "longitude": -75.714726},
            {"id": 900, "camera_number": 2101, "name": "MTO", "latitude": 45.3, "longitude": -75.8}]}));
        assert_eq!(ottawa_cams.len(), 1);
        assert_eq!(
            ottawa_picture(&ottawa_cams[0].views[0], "abc").as_deref(),
            Some("https://traffic.ottawa.ca/opendata/camera?c=49&certificate=abc")
        );
    }
}
