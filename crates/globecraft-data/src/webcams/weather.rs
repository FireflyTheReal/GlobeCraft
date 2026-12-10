//! Weather services' cameras: ARSO's (Slovenia), several per station, each looking
//! one way; MET Norway's station cameras; and AviationWX.org's airfield cameras.
use super::americas::compass;
use super::archive::Frame;
use super::decode::{Fields, camera, number, place};
use super::records::{records, text};
use super::{Webcam, WebcamSource};

/// ARSO's `observationAms_si_latest.xml`: a `<metData>` per station with
/// `domain_meteosiId` (`PTUJ_`), `domain_longTitle`, `domain_lat`, `domain_lon` and a
/// `<webcam view-direction="nw">` per camera. Each camera's newest picture is at
/// `{base}{id}dir/siwc_{id}{direction}.jpg`, 640 × 480, every 10 minutes.
pub(super) fn arso(bytes: &[u8]) -> Result<Vec<Webcam>, crate::Error> {
    const BASE: &str = "https://meteo.arso.gov.si/uploads/probase/www/observ/webcam/";
    let mut cameras = Vec::new();
    for station in records(bytes, "metData")? {
        let Some(id) = text(&station, "domain_meteosiId") else {
            continue;
        };
        if !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            continue;
        }
        let name = text(&station, "domain_longTitle")
            .or_else(|| text(&station, "domain_title"))
            .unwrap_or(id.trim_end_matches('_'));
        let lat = text(&station, "domain_lat").and_then(|v| v.parse().ok());
        let lon = text(&station, "domain_lon").and_then(|v| v.parse().ok());
        let Some(at) = place(lat, lon) else {
            continue;
        };
        let webcams = station.iter().filter(|child| child.name == "webcam");
        for direction in webcams.filter_map(|webcam| webcam.attribute("view-direction")) {
            if !direction.bytes().all(|b| b.is_ascii_lowercase()) {
                continue;
            }
            cameras.extend(camera(
                WebcamSource::Arso,
                Fields {
                    id: format!("{id}{direction}"),
                    name: format!("{name} ({})", direction.to_ascii_uppercase()),
                    at,
                    heading_deg: compass(direction),
                    fov_deg: None,
                    views: vec![format!("{BASE}{id}dir/siwc_{id}{direction}.jpg")],
                    page: Some("https://meteo.arso.gov.si/met/sl/app/webmet/".to_owned()),
                    interval_secs: Some(600),
                    stream: None,
                },
            ));
        }
    }
    Ok(cameras)
}

/// MET Norway's camera page (`obs-view.met.no/obswebcam/`, "for free use outside
/// MET's firewall"): each camera as `Site:webcam_{site}`, `Lokasjon:{place} (mot
/// {direction})` and `Posisjon:{lat} {lon}`, its newest picture at
/// `last/site1_webcam_{site}.jpg`. It has no machine-readable list.
pub(super) fn met_norway(bytes: &[u8]) -> Vec<Webcam> {
    const BASE: &str = "https://obs-view.met.no/obswebcam/last/site1_webcam_";
    let page = String::from_utf8_lossy(bytes);
    let text = html_text(&page);
    text.split("Site:webcam_")
        .skip(1)
        .filter_map(|block| {
            let site: String = block
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let location = after(block, "Lokasjon:")?;
            let location = location.split("Camera:").next()?.trim();
            let (name, direction) = match location.split_once("(mot ") {
                Some((name, rest)) => (name.trim(), rest.trim_end_matches(')').trim()),
                None => (location, ""),
            };
            let mut position = after(block, "Posisjon:")?.split_whitespace();
            let lat = position.next()?.parse().ok();
            let lon = position.next()?.parse().ok();
            camera(
                WebcamSource::MetNorway,
                Fields {
                    id: site.clone(),
                    name: name.to_owned(),
                    at: place(lat, lon)?,
                    heading_deg: norwegian_compass(direction),
                    fov_deg: None,
                    views: vec![format!("{BASE}{site}.jpg")],
                    page: Some("https://obs-view.met.no/obswebcam/".to_owned()),
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// AviationWX.org's site: its API answers relative history addresses on it.
const AVIATIONWX: &str = "https://api.aviationwx.org";
/// The picture size shown (its own sizes: 360, 720, 1080 and the original).
const AVIATIONWX_SIZE: &str = "size=1080";

/// AviationWX.org's `v1/weathercam/bulk`: `airports[]` with `id`, `name`, `lat`, `lon`
/// and `webcams[]` (`index`, `name`, `image_url`, `refresh_seconds`,
/// `approximate_heading`, `operator`). Cameras it relays from other operators (WSDOT)
/// are left to their own services.
pub(super) fn aviationwx(json: &serde_json::Value) -> Vec<Webcam> {
    let airports = json["airports"].as_array().into_iter().flatten();
    airports
        .flat_map(|airport| {
            let webcams = airport["webcams"].as_array().cloned().unwrap_or_default();
            webcams.into_iter().filter_map(move |webcam| {
                if webcam["operator"] != "aviationwx" {
                    return None;
                }
                let image = webcam["image_url"].as_str()?;
                camera(
                    WebcamSource::AviationWx,
                    Fields {
                        id: format!(
                            "{}-{}",
                            airport["id"].as_str()?,
                            number(&webcam["index"])? as u32
                        ),
                        name: webcam["name"]
                            .as_str()
                            .or_else(|| airport["name"].as_str())
                            .unwrap_or_default()
                            .to_owned(),
                        at: place(number(&airport["lat"]), number(&airport["lon"]))?,
                        heading_deg: number(&webcam["approximate_heading"])
                            .filter(|h| (0.0..=360.0).contains(h))
                            .map(|h| h as f32),
                        fov_deg: None,
                        views: vec![format!("{image}?{AVIATIONWX_SIZE}")],
                        page: airport["url"].as_str().map(str::to_owned),
                        interval_secs: number(&webcam["refresh_seconds"]).map(|s| s as u32),
                        stream: None,
                    },
                )
            })
        })
        .collect()
}

/// A camera's history list: its view without `/image?size=…`, with `/history`.
pub(super) fn aviationwx_history(view: &str) -> Option<String> {
    view.split_once("/image?")
        .map(|(camera, _)| format!("{camera}/history"))
}

/// AviationWX's history answer: `frames[]` with `timestamp` and a relative `url`,
/// newest first; given oldest first.
pub(super) fn aviationwx_frames(history: &serde_json::Value) -> Vec<Frame> {
    let frames = history["frames"].as_array().into_iter().flatten();
    let mut frames: Vec<Frame> = frames
        .filter_map(|frame| {
            let at = chrono::DateTime::from_timestamp(frame["timestamp"].as_i64()?, 0)?;
            let url = frame["url"].as_str()?;
            url.starts_with("/v1/").then(|| Frame {
                label: at.format(DATE_CLOCK_UTC).to_string().into(),
                address: format!("{AVIATIONWX}{url}&{AVIATIONWX_SIZE}").into(),
            })
        })
        .collect();
    frames.sort_by(|a, b| a.label.cmp(&b.label));
    frames
}

/// How AviationWX frame times are labelled.
const DATE_CLOCK_UTC: &str = "%Y-%m-%d %H:%M UTC";

fn after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    text.find(marker).map(|at| &text[at + marker.len()..])
}

/// A page's text: tags dropped, the entities it uses for Norwegian letters decoded.
fn html_text(page: &str) -> String {
    let mut text = String::with_capacity(page.len());
    let mut in_tag = false;
    for c in page.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                text.push(' ');
            }
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    [
        ("&oslash;", "ø"),
        ("&Oslash;", "Ø"),
        ("&aring;", "å"),
        ("&Aring;", "Å"),
        ("&aelig;", "æ"),
        ("&AElig;", "Æ"),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(text, |text, (entity, letter)| text.replace(entity, letter))
}

/// "nord", "sørvest" … as a bearing.
fn norwegian_compass(direction: &str) -> Option<f32> {
    let bearing = match direction.trim() {
        "nord" => 0.0,
        "nordøst" => 45.0,
        "øst" => 90.0,
        "sørøst" => 135.0,
        "sør" => 180.0,
        "sørvest" => 225.0,
        "vest" => 270.0,
        "nordvest" => 315.0,
        _ => return None,
    };
    Some(bearing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arso_gives_a_camera_for_each_way_a_station_looks() {
        let cameras = arso(
            br#"<data><metData><domain_title>PTUJ</domain_title><domain_longTitle>Ptuj</domain_longTitle>
                <domain_meteosiId>PTUJ_</domain_meteosiId><domain_lat>46.4197</domain_lat>
                <domain_lon>15.8492</domain_lon>
                <webcam view-direction="nw">PTUJ_dir/siwc_20261206-0850_PTUJ_nw.jpg</webcam>
                <webcam view-direction="s">PTUJ_dir/siwc_20261206-0850_PTUJ_s.jpg</webcam></metData>
                <metData><domain_meteosiId>NOCAM_</domain_meteosiId><domain_lat>46</domain_lat>
                <domain_lon>15</domain_lon></metData></data>"#,
        )
        .unwrap();
        assert_eq!(cameras.len(), 2);
        assert_eq!(&*cameras[0].name, "Ptuj (NW)");
        assert_eq!(cameras[0].heading_deg, Some(315.0));
        assert_eq!(
            &*cameras[1].views[0],
            "https://meteo.arso.gov.si/uploads/probase/www/observ/webcam/PTUJ_dir/siwc_PTUJ_s.jpg"
        );
    }

    #[test]
    fn aviationwx_cameras_and_their_history() {
        let bulk: serde_json::Value = serde_json::from_str(
            r#"{"airports":[{"id":"02id","name":"Morgan Ranch Airport","lat":44.55117,"lon":-115.30583,
              "url":"https://02id.aviationwx.org/","webcams":[
              {"index":0,"name":"02ID - North","image_url":"https://api.aviationwx.org/v1/airports/02id/webcams/0/image",
               "refresh_seconds":60,"approximate_heading":0,"operator":"aviationwx"},
              {"index":1,"name":"Relayed","image_url":"https://api.aviationwx.org/v1/airports/02id/webcams/1/image",
               "approximate_heading":90,"operator":"wsdot"}]}]}"#,
        )
        .unwrap();
        let found = aviationwx(&bulk);
        assert_eq!(found.len(), 1);
        assert_eq!(&*found[0].id, "02id-0");
        assert_eq!(found[0].heading_deg, Some(0.0));
        let view = &*found[0].views[0];
        assert_eq!(
            aviationwx_history(view).as_deref(),
            Some("https://api.aviationwx.org/v1/airports/02id/webcams/0/history")
        );
        let history: serde_json::Value = serde_json::from_str(
            r#"{"frames":[{"timestamp":1796566560,"url":"/v1/airports/02id/webcams/0/history?ts=1796566560"},
              {"timestamp":1796566260,"url":"/v1/airports/02id/webcams/0/history?ts=1796566260"}]}"#,
        )
        .unwrap();
        let frames = aviationwx_frames(&history);
        assert_eq!(&*frames[0].label, "2026-12-06 14:11 UTC");
        assert_eq!(
            &*frames[1].address,
            "https://api.aviationwx.org/v1/airports/02id/webcams/0/history?ts=1796566560&size=1080"
        );
    }

    #[test]
    fn met_norway_reads_its_camera_page() {
        let cameras = met_norway(
            "<tr><td>[OK] Site:webcam_bjornoya1 [MET OBS]</td><td>Lokasjon:Bj&oslash;rn&oslash;ya (mot &oslash;st)</td>\
             <td>Camera:campbell</td><td>Posisjon:74.50384 18.996419</td></tr>\
             <tr><td>Site:webcam_janmayen1</td><td>Lokasjon:Jan Mayen</td><td>Camera:campbell</td>\
             <td>Posisjon:70.922686 -8.715629</td></tr>"
                .as_bytes(),
        );
        assert_eq!(cameras.len(), 2);
        assert_eq!(&*cameras[0].name, "Bjørnøya");
        assert_eq!(cameras[0].heading_deg, Some(90.0));
        assert_eq!(
            &*cameras[0].views[0],
            "https://obs-view.met.no/obswebcam/last/site1_webcam_bjornoya1.jpg"
        );
        assert_eq!(cameras[1].heading_deg, None);
    }
}
