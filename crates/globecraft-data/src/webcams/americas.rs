//! North American road cameras: Maryland CHART, NYC DOT, Toronto, Calgary and
//! DriveBC (keyless), and WSDOT, OHGO (Ohio) and Oregon TripCheck (a free key each).
use super::decode::{Fields, camera, number, place, text_or_number};
use super::{Webcam, WebcamSource};
use serde_json::Value;

/// A compass point's bearing: `N`, `NE` … in English, as several lists write it.
pub(super) fn compass(point: &str) -> Option<f32> {
    let bearing = match point.trim().to_ascii_uppercase().as_str() {
        "N" | "NORTH" | "NB" | "NORTHBOUND" => 0.0,
        "NE" | "NORTHEAST" => 45.0,
        "E" | "EAST" | "EB" | "EASTBOUND" => 90.0,
        "SE" | "SOUTHEAST" => 135.0,
        "S" | "SOUTH" | "SB" | "SOUTHBOUND" => 180.0,
        "SW" | "SOUTHWEST" => 225.0,
        "W" | "WEST" | "WB" | "WESTBOUND" => 270.0,
        "NW" | "NORTHWEST" => 315.0,
        _ => return None,
    };
    Some(bearing)
}

/// `http://` turned into `https://`: several lists still write their hosts' pictures
/// with the old scheme though the hosts answer both.
pub(super) fn secure(address: &str) -> String {
    match address.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}"),
        None => address.to_owned(),
    }
}

/// Maryland CHART's `GetCamerasJson`: `[{id, name, description, lat, lon, cctvIp,
/// opStatus, publicVideoURL}]`. Its cameras are live video only (Wowza HLS at
/// `https://{cctvIp}/rtplive/{id}/playlist.m3u8`), so a still is taken from it.
pub(super) fn maryland(json: &Value) -> Vec<Webcam> {
    let cameras = json.as_array().into_iter().flatten();
    cameras
        .filter(|cam| cam["opStatus"] != "COMM_FAILURE")
        .filter_map(|cam| {
            let id = cam["id"].as_str()?;
            let host = cam["cctvIp"].as_str()?;
            if !id.bytes().all(|b| b.is_ascii_hexdigit()) || host.contains('/') {
                return None;
            }
            let stream = format!("https://{host}/rtplive/{id}/playlist.m3u8");
            camera(
                WebcamSource::Maryland,
                Fields {
                    id: id.to_owned(),
                    name: cam["description"]
                        .as_str()
                        .or_else(|| cam["name"].as_str())
                        .unwrap_or_default()
                        .to_owned(),
                    at: place(number(&cam["lat"]), number(&cam["lon"]))?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![stream.clone()],
                    page: cam["publicVideoURL"].as_str().map(str::to_owned),
                    interval_secs: None,
                    stream: Some(stream),
                },
            )
        })
        .collect()
}

/// NYC DOT's `api/cameras/`: `[{id, name, latitude, longitude, area, isOnline,
/// imageUrl}]`. Its staff turn cameras about, so no heading.
pub(super) fn nyc_dot(json: &Value) -> Vec<Webcam> {
    let cameras = json.as_array().into_iter().flatten();
    cameras
        .filter(|cam| cam["isOnline"] != "false" && cam["isOnline"] != false)
        .filter_map(|cam| {
            camera(
                WebcamSource::NycDot,
                Fields {
                    id: cam["id"].as_str()?.to_owned(),
                    name: cam["name"].as_str().unwrap_or_default().to_owned(),
                    at: place(number(&cam["latitude"]), number(&cam["longitude"]))?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![cam["imageUrl"].as_str()?.to_owned()],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// Toronto's RESCU cameras (the City's ArcGIS layer as GeoJSON): `properties.{REC_ID,
/// MAINROAD, CROSSROAD, IMAGEURL}`. Its `DIRECTION1–4` name the reference pictures of
/// each way the camera can turn, not where it looks now.
pub(super) fn toronto(json: &Value) -> Vec<Webcam> {
    let features = json["features"].as_array().into_iter().flatten();
    features
        .filter_map(|feature| {
            let p = &feature["properties"];
            let name = match (p["MAINROAD"].as_str(), p["CROSSROAD"].as_str()) {
                (Some(main), Some(cross)) => format!("{main} at {cross}"),
                (Some(main), None) => main.to_owned(),
                _ => String::new(),
            };
            camera(
                WebcamSource::Toronto,
                Fields {
                    id: text_or_number(&p["REC_ID"])?,
                    name,
                    at: place(number(&p["LATITUDE"]), number(&p["LONGITUDE"]))?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![secure(p["IMAGEURL"].as_str()?)],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// Calgary's Socrata dataset `k7p9-kppz`: `[{camera_url: {url, description},
/// camera_location, point: {coordinates: [lon, lat]}}]`. Its `quadrant` is the
/// address grid's, not a direction.
pub(super) fn calgary(json: &Value) -> Vec<Webcam> {
    let rows = json.as_array().into_iter().flatten();
    rows.filter_map(|row| {
        let url = row["camera_url"]["url"].as_str()?;
        // `…/loc12.jpg`: the file's name is the camera.
        let id = url.rsplit('/').next()?.trim_end_matches(".jpg");
        let point = &row["point"]["coordinates"];
        camera(
            WebcamSource::Calgary,
            Fields {
                id: id.to_owned(),
                name: row["camera_location"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                at: place(number(&point[1]), number(&point[0]))?,
                heading_deg: None,
                fov_deg: None,
                views: vec![secure(url)],
                page: None,
                interval_secs: None,
                stream: None,
            },
        )
    })
    .collect()
}

/// DriveBC's open-data list (DataBC `webcams.csv`, Open Government Licence – British
/// Columbia): `id, cam_group, camName, links_camDetailsPage, links_imageURL, …,
/// caption, credit, region_name, orientation, latitude, longitude, elevation`.
pub(super) fn drivebc(bytes: &[u8]) -> Result<Vec<Webcam>, crate::Error> {
    let text = String::from_utf8_lossy(bytes);
    let mut rows = csv_rows(text.trim_start_matches('\u{feff}'));
    let header = rows
        .next()
        .ok_or_else(|| crate::Error::msg("DriveBC's list is empty"))?;
    let column = |name: &str| header.iter().position(|field| field == name);
    let (Some(id), Some(name), Some(image), Some(page), Some(orientation), Some(lat), Some(lon)) = (
        column("id"),
        column("camName"),
        column("links_imageURL"),
        column("links_camDetailsPage"),
        column("orientation"),
        column("latitude"),
        column("longitude"),
    ) else {
        return Err(crate::Error::msg("DriveBC's list lacks a column it had"));
    };
    Ok(rows
        .filter_map(|row| {
            let field = |index: usize| row.get(index).map(String::as_str).unwrap_or_default();
            let at = place(field(lat).parse().ok(), field(lon).parse().ok())?;
            camera(
                WebcamSource::DriveBc,
                Fields {
                    id: field(id).to_owned(),
                    name: field(name).to_owned(),
                    at,
                    heading_deg: compass(field(orientation)),
                    fov_deg: None,
                    views: vec![field(image).to_owned()],
                    page: Some(field(page).to_owned()),
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect())
}

/// Comma-separated rows, with quoted fields (`""` for a quote inside).
fn csv_rows(text: &str) -> impl Iterator<Item = Vec<String>> + '_ {
    let mut chars = text.chars().peekable();
    std::iter::from_fn(move || {
        chars.peek()?;
        let mut row = Vec::new();
        let mut field = String::new();
        let mut quoted = false;
        while let Some(c) = chars.next() {
            match c {
                '"' if quoted && chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = !quoted,
                ',' if !quoted => row.push(std::mem::take(&mut field)),
                '\r' if !quoted => {}
                '\n' if !quoted => break,
                _ => field.push(c),
            }
        }
        row.push(field);
        Some(row)
    })
}

/// WSDOT's Traveler Information API (`GetCamerasAsJson`): `[{CameraID, Title,
/// ImageURL, IsActive, DisplayLatitude, DisplayLongitude, CameraLocation: {Latitude,
/// Longitude, Description}}]`.
pub(super) fn wsdot(json: &Value) -> Vec<Webcam> {
    let cameras = json.as_array().into_iter().flatten();
    cameras
        .filter(|cam| cam["IsActive"] != false)
        .filter_map(|cam| {
            let location = &cam["CameraLocation"];
            let at = place(
                number(&cam["DisplayLatitude"]),
                number(&cam["DisplayLongitude"]),
            )
            .or_else(|| {
                place(
                    number(&location["Latitude"]),
                    number(&location["Longitude"]),
                )
            })?;
            camera(
                WebcamSource::Wsdot,
                Fields {
                    id: text_or_number(&cam["CameraID"])?,
                    name: cam["Title"].as_str().unwrap_or_default().to_owned(),
                    at,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![secure(cam["ImageURL"].as_str()?)],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// OHGO's `api/v1/cameras`: `{results: [{id, location, description, latitude,
/// longitude, cameraViews: [{direction, smallUrl, largeUrl, mainRoute}]}]}`. Each
/// view is turned its own way, so each is a camera of its own.
pub(super) fn ohgo(json: &Value) -> Vec<Webcam> {
    let cameras = json["results"].as_array().into_iter().flatten();
    cameras
        .flat_map(|cam| {
            let views = cam["cameraViews"].as_array().cloned().unwrap_or_default();
            views
                .into_iter()
                .enumerate()
                .filter_map(move |(index, view)| {
                    let direction = view["direction"].as_str().unwrap_or_default();
                    let name = cam["location"]
                        .as_str()
                        .or_else(|| cam["description"].as_str())
                        .unwrap_or_default();
                    camera(
                        WebcamSource::Ohgo,
                        Fields {
                            id: format!("{}-{index}", text_or_number(&cam["id"])?),
                            name: if direction.is_empty() {
                                name.to_owned()
                            } else {
                                format!("{name} ({direction})")
                            },
                            at: place(number(&cam["latitude"]), number(&cam["longitude"]))?,
                            heading_deg: compass(direction),
                            fov_deg: None,
                            views: vec![secure(
                                view["largeUrl"]
                                    .as_str()
                                    .or_else(|| view["smallUrl"].as_str())?,
                            )],
                            page: None,
                            interval_secs: None,
                            stream: None,
                        },
                    )
                })
        })
        .collect()
}

/// TripCheck's `Cctv/Inventory`: `{CCTVInventoryRequest: [{device-id, device-name,
/// latitude, longitude, cctv-url}]}` (its other lists are named alike).
pub(super) fn tripcheck(json: &Value) -> Vec<Webcam> {
    let devices = json
        .as_object()
        .into_iter()
        .flat_map(|object| object.values())
        .filter_map(Value::as_array)
        .flatten();
    devices
        .filter_map(|device| {
            camera(
                WebcamSource::TripCheck,
                Fields {
                    id: text_or_number(&device["device-id"])?,
                    name: device["device-name"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    at: place(number(&device["latitude"]), number(&device["longitude"]))?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![secure(device["cctv-url"].as_str()?)],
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

    #[test]
    fn csv_rows_keep_quoted_commas_and_quotes() {
        let rows: Vec<Vec<String>> = csv_rows("a,b\r\n\"x, y\",\"say \"\"hi\"\"\"\n").collect();
        assert_eq!(rows[0], ["a", "b"]);
        assert_eq!(rows[1], ["x, y", "say \"hi\""]);
    }

    #[test]
    fn compass_points_and_secure_addresses() {
        assert_eq!(compass("SE"), Some(135.0));
        assert_eq!(compass("Westbound"), Some(270.0));
        assert_eq!(compass("Both Directions"), None);
        assert_eq!(secure("http://a.example/x.jpg"), "https://a.example/x.jpg");
    }
}
