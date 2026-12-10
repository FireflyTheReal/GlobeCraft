//! Science and observatory cameras (research rounds 8 to 10): NOAA's buoy cameras,
//! the Japan Meteorological Agency's volcano cameras, NOAA's baseline observatories,
//! and Montenegro's motorway cameras on IPCamLive (the last two lists kept here, as
//! their services publish none).
use super::archive::Frame;
use super::decode::{Fields, camera, place};
use super::{Webcam, WebcamSource};

/// A buoy camera whose newest picture is older than this is left out (seconds).
const MAX_BUOY_PICTURE_AGE_SECS: i64 = 3 * 24 * 60 * 60;
/// Where NDBC serves a buoy's newest six-camera strip.
const NDBC_PICTURES: &str = "https://www.ndbc.noaa.gov/buoycam.php?station=";
/// NDBC's buoy page.
const NDBC_STATION_PAGE: &str = "https://www.ndbc.noaa.gov/station_page.php?station=";
/// A BuoyCAM strip joins six cameras looking all around.
const BUOY_FOV_DEG: f32 = 360.0;
/// How a buoy's description gives its picture's time ("picture taken at 12/07/2026
/// 1510 UTC").
const BUOY_TAKEN: &str = "picture taken at ";
const BUOY_TAKEN_FORMAT: &str = "%m/%d/%Y %H%M";
/// A JMA camera's page; its pictures are listed in it (see `jma_frames`).
const JMA_CAMERA_PAGE: &str = "https://www.data.jma.go.jp/vois/data/obs/volcam/volcam.php?VC=";
/// Where a JMA camera page's picture paths (`../camera/{dir}/{stamp}.jpg`) lead.
const JMA_PICTURES: &str = "https://www.data.jma.go.jp/vois/data/obs/camera/";
/// JMA names its pictures by Japan time.
const JMA_STAMP_FORMAT: &str = "%Y%m%d%H%M%S";
const JMA_LABEL_FORMAT: &str = "%Y-%m-%d %H:%M JST";
/// A camera page's past pictures, newest first, as the page lists them.
const JMA_PICTURE_ENTRY: &str = "file_array[";

/// NDBC's BuoyCAM stations as KML: each `Placemark` named after its station, with a
/// description naming the place and when its newest picture was taken, at a `Point`.
pub(super) fn ndbc(bytes: &[u8], now: f64) -> Result<Vec<Webcam>, crate::Error> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| crate::Error::msg("NDBC's buoy camera list is not UTF-8"))?;
    let kml: ::kml::Kml = text.parse()?;
    let mut placemarks = Vec::new();
    collect_placemarks(kml, &mut placemarks);
    Ok(placemarks
        .into_iter()
        .filter_map(|placemark| {
            let station = placemark.name?.trim().to_owned();
            let description = placemark.description.unwrap_or_default();
            if buoy_picture_age_secs(&description, now)? > MAX_BUOY_PICTURE_AGE_SECS {
                return None;
            }
            let ::kml::types::Geometry::Point(point) = placemark.geometry? else {
                return None;
            };
            let name = description
                .split(" - picture taken")
                .next()
                .unwrap_or_default();
            camera(
                WebcamSource::NdbcBuoys,
                Fields {
                    name: format!("Buoy {station} · {name}"),
                    at: place(Some(point.coord.y), Some(point.coord.x))?,
                    heading_deg: None,
                    fov_deg: Some(BUOY_FOV_DEG),
                    views: vec![format!("{NDBC_PICTURES}{station}")],
                    page: Some(format!("{NDBC_STATION_PAGE}{station}")),
                    interval_secs: None,
                    stream: None,
                    id: station,
                },
            )
        })
        .collect())
}

fn collect_placemarks(kml: ::kml::Kml, out: &mut Vec<::kml::types::Placemark>) {
    match kml {
        ::kml::Kml::KmlDocument(document) => document
            .elements
            .into_iter()
            .for_each(|element| collect_placemarks(element, out)),
        ::kml::Kml::Document { elements, .. } => elements
            .into_iter()
            .for_each(|element| collect_placemarks(element, out)),
        ::kml::Kml::Folder(folder) => folder
            .elements
            .into_iter()
            .for_each(|element| collect_placemarks(element, out)),
        ::kml::Kml::Placemark(placemark) => out.push(placemark),
        _ => {}
    }
}

/// How old a buoy's newest picture is, from its description (seconds).
fn buoy_picture_age_secs(description: &str, now: f64) -> Option<i64> {
    let after = &description[description.find(BUOY_TAKEN)? + BUOY_TAKEN.len()..];
    let stamp = after.split(" UTC").next()?.trim();
    let taken = chrono::NaiveDateTime::parse_from_str(stamp, BUOY_TAKEN_FORMAT).ok()?;
    Some(now as i64 - taken.and_utc().timestamp())
}

/// The volcanoes JMA's cameras look at: its volcano number (a camera's first three
/// digits), English name and summit, from JMA's `volcano_list.json` (December 2026).
/// A camera is put at the summit it watches, as its own place is not published.
const JMA_VOLCANOES: [(u16, &str, f64, f64); 49] = [
    (104, "Atosanupuri", 43.61, 144.439),
    (105, "Meakandake", 43.386, 144.009),
    (107, "Taisetsuzan", 43.664, 142.854),
    (108, "Tokachidake", 43.418, 142.686),
    (109, "Tarumaesan", 42.691, 141.377),
    (111, "Kuttara", 42.505, 141.144),
    (112, "Usuzan", 42.544, 140.839),
    (113, "Hokkaido-Komagatake", 42.063, 140.677),
    (114, "Esan", 41.805, 141.166),
    (202, "Iwakisan", 40.656, 140.303),
    (203, "Hakkodasan", 40.659, 140.877),
    (204, "Towada", 40.459, 140.91),
    (205, "Akita-Yakeyama", 39.964, 140.757),
    (207, "Iwatesan", 39.853, 141.001),
    (209, "Chokaisan", 39.099, 140.049),
    (210, "Kurikomayama", 38.961, 140.788),
    (212, "Zaozan", 38.144, 140.44),
    (213, "Azumayama", 37.735, 140.244),
    (214, "Adatarayama", 37.633, 140.283),
    (215, "Bandaisan", 37.601, 140.072),
    (301, "Nasudake", 37.125, 139.963),
    (302, "Nikko-Shiranesan", 36.799, 139.376),
    (305, "Kusatsu-Shiranesan", 36.644, 138.528),
    (306, "Asamayama", 36.406, 138.523),
    (307, "Niigata-Yakeyama", 36.921, 138.036),
    (309, "Midagahara", 36.571, 137.59),
    (310, "Yakedake", 36.227, 137.587),
    (311, "Norikuradake", 36.106, 137.554),
    (312, "Ontakesan", 35.893, 137.48),
    (313, "Hakusan", 36.155, 136.771),
    (314, "Fujisan", 35.361, 138.728),
    (315, "Hakoneyama", 35.233, 139.021),
    (316, "Izu-Tobu Volcanoes", 34.903, 139.095),
    (317, "Izu-Oshima", 34.724, 139.394),
    (318, "Niijima", 34.397, 139.27),
    (319, "Kozushima", 34.219, 139.153),
    (320, "Miyakejima", 34.094, 139.526),
    (321, "Hachijojima", 33.137, 139.766),
    (322, "Aogashima", 32.458, 139.759),
    (502, "Kujusan", 33.086, 131.249),
    (503, "Asosan", 32.884, 131.104),
    (504, "Unzendake", 32.761, 130.299),
    (505, "Kirishimayama", 31.934, 130.862),
    (506, "Sakurajima", 31.593, 130.657),
    (508, "Satsuma-Iojima", 30.793, 130.305),
    (509, "Kuchinoerabujima", 30.443, 130.217),
    (510, "Nakanoshima", 29.859, 129.857),
    (511, "Suwanosejima", 29.638, 129.714),
    (513, "Tsurumidake and Garandake", 33.287, 131.43),
];

/// JMA's camera index page: links `./volcam.php?VC={five digits}` named "{volcano}
/// {station}" in Japanese. Each camera's view is its page, whose newest picture is
/// read when it is shown.
pub(super) fn jma(bytes: &[u8]) -> Vec<Webcam> {
    let text = String::from_utf8_lossy(bytes);
    text.split("volcam.php?VC=")
        .skip(1)
        .filter_map(|rest| {
            let code = rest.get(..5)?;
            if !code.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let volcano: u16 = code[..3].parse().ok()?;
            let (_, english, lat, lon) = JMA_VOLCANOES
                .iter()
                .find(|(number, ..)| *number == volcano)?;
            let label = rest.split_once('>')?.1.split('<').next()?.trim();
            // "{volcano} {station}": the station, after the volcano's Japanese name.
            let station = label
                .split_once([' ', '\u{3000}'])
                .map_or(label, |(_, s)| s);
            let page = format!("{JMA_CAMERA_PAGE}{code}");
            camera(
                WebcamSource::JmaVolcano,
                Fields {
                    id: code.to_owned(),
                    name: format!("{english} · {station}"),
                    at: place(Some(*lat), Some(*lon))?,
                    heading_deg: None,
                    fov_deg: None,
                    views: vec![page.clone()],
                    page: Some(page),
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// A JMA camera page's pictures, oldest first, each labelled with its time.
pub(super) fn jma_frames(html: &str) -> Vec<Frame> {
    let mut frames: Vec<Frame> = html
        .split(JMA_PICTURE_ENTRY)
        .skip(1)
        .filter_map(|rest| {
            let path = rest.split_once("=\"")?.1.split('"').next()?;
            let relative = path.strip_prefix("../camera/")?;
            if relative.contains("..") || !relative.ends_with(".jpg") {
                return None;
            }
            let stamp = relative.rsplit('/').next()?.strip_suffix(".jpg")?;
            let label = chrono::NaiveDateTime::parse_from_str(stamp, JMA_STAMP_FORMAT)
                .ok()?
                .format(JMA_LABEL_FORMAT)
                .to_string();
            Some(Frame {
                label: label.into(),
                address: format!("{JMA_PICTURES}{relative}").into(),
            })
        })
        .collect();
    frames.reverse();
    frames
}

/// A JMA camera page's newest picture.
pub(super) fn jma_newest(html: &str) -> Option<String> {
    jma_frames(html)
        .pop()
        .map(|frame| frame.address.to_string())
}

/// A camera GlobeCraft lists itself: its id, name, place, the way it looks when its
/// service says, and its picture.
struct Fixed {
    id: &'static str,
    name: &'static str,
    at: (f64, f64),
    heading_deg: Option<f32>,
    picture: &'static str,
    page: &'static str,
}

/// NOAA GML's observatory cameras, from its observatories' pages (December 2026); the
/// Mauna Loa southwest and deck cameras have stopped.
const NOAA_GML: [Fixed; 5] = [
    Fixed {
        id: "mlo-north",
        name: "Mauna Loa Observatory, north toward Mauna Kea",
        at: (19.5362, -155.5763),
        heading_deg: Some(0.0),
        picture: "https://gml.noaa.gov/webdata/mlo/webcam/northcam.jpg",
        page: "https://gml.noaa.gov/obop/mlo/livecam/livecam.html",
    },
    Fixed {
        id: "mlo-gate",
        name: "Mauna Loa Observatory, gate",
        at: (19.5362, -155.5763),
        heading_deg: None,
        picture: "https://gml.noaa.gov/webdata/mlo/webcam/gatecam.jpg",
        page: "https://gml.noaa.gov/obop/mlo/livecam/livecam.html",
    },
    Fixed {
        id: "mlo-mk",
        name: "Mauna Kea (SMA), south toward Mauna Loa",
        at: (19.8243, -155.4781),
        heading_deg: Some(180.0),
        picture: "https://gml.noaa.gov/webdata/mlo/webcam/mkcam.jpg",
        page: "https://gml.noaa.gov/obop/mlo/livecam/livecam.html",
    },
    Fixed {
        id: "spo",
        name: "South Pole Observatory, Atmospheric Research Observatory roof",
        at: (-89.98, -24.8),
        heading_deg: None,
        picture: "https://gml.noaa.gov/webdata/spo/webcam/cmdlfullsize.jpg",
        page: "https://gml.noaa.gov/obop/spo/",
    },
    Fixed {
        id: "brw-town",
        name: "Barrow Observatory, toward Utqiaġvik",
        at: (71.3230, -156.6114),
        heading_deg: None,
        picture: "https://gml.noaa.gov/webdata/brw/webcam/town.jpg",
        page: "https://gml.noaa.gov/obop/brw/",
    },
];

/// Monteput's and the Government of Montenegro's cameras on IPCamLive, by alias; its
/// snapshots are served (and redirected to `s{N}.ipcamlive.com`) by its documented
/// endpoint. The places are approximate: none is published.
const MONTENEGRO: [Fixed; 3] = [
    Fixed {
        id: "sozina",
        name: "Sozina tunnel",
        at: (42.2228, 19.0861),
        heading_deg: None,
        picture: "https://ipcamlive.com/player/snapshot.php?alias=sozina",
        page: "https://www.ipcamlive.com/player/player.php?alias=sozina",
    },
    Fixed {
        id: "matesevo",
        name: "A1 Mateševo toll station",
        at: (42.7528, 19.5442),
        heading_deg: None,
        picture: "https://ipcamlive.com/player/snapshot.php?alias=matesevo",
        page: "https://www.ipcamlive.com/player/player.php?alias=matesevo",
    },
    Fixed {
        id: "smokovac",
        name: "A1 Smokovac toll ramp, Podgorica",
        at: (42.4485, 19.3016),
        heading_deg: None,
        picture: "https://ipcamlive.com/player/snapshot.php?alias=smokovac",
        page: "https://www.ipcamlive.com/player/player.php?alias=smokovac",
    },
];

/// The cameras of a service GlobeCraft lists itself, when `source` is one.
pub(super) fn fixed(source: WebcamSource) -> Option<Vec<Webcam>> {
    let table: &[Fixed] = match source {
        WebcamSource::NoaaGml => &NOAA_GML,
        WebcamSource::Montenegro => &MONTENEGRO,
        _ => return None,
    };
    Some(
        table
            .iter()
            .filter_map(|cam| {
                camera(
                    source,
                    Fields {
                        id: cam.id.to_owned(),
                        name: cam.name.to_owned(),
                        at: cam.at,
                        heading_deg: cam.heading_deg,
                        fov_deg: None,
                        views: vec![cam.picture.to_owned()],
                        page: Some(cam.page.to_owned()),
                        interval_secs: None,
                        stream: None,
                    },
                )
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUOYS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://earth.google.com/kml/2.2" xmlns:atom="http://www.w3.org/2005/Atom">
<Document><name>NDBC BuoyCAM Stations</name>
<Placemark><name>41004</name>
<description><![CDATA[EDISTO - 41 NM Southeast of Charleston, SC - picture taken at 12/07/2026 1510 UTC</br><img src="https://www.ndbc.noaa.gov/images/buoycam/Z20A_2026_12_07_1510.jpg"/>]]></description>
<Point><coordinates>-79.099,32.502,0</coordinates></Point></Placemark>
<Placemark><name>46001</name>
<description><![CDATA[Gulf of Alaska - picture taken at 10/01/2026 1200 UTC]]></description>
<Point><coordinates>-148.0,56.3,0</coordinates></Point></Placemark>
</Document></kml>"#;

    #[test]
    fn buoys_with_a_recent_picture() {
        // 2026-12-07 16:00 UTC.
        let now = 1_796_659_200.0;
        let buoys = ndbc(BUOYS.as_bytes(), now).unwrap();
        assert_eq!(buoys.len(), 1);
        assert_eq!(&*buoys[0].id, "41004");
        assert_eq!(
            &*buoys[0].views[0],
            "https://www.ndbc.noaa.gov/buoycam.php?station=41004"
        );
        assert!((buoys[0].lat - 32.502).abs() < 1e-9);
        assert!(buoys[0].panorama());
    }

    #[test]
    fn jma_cameras_and_their_pictures() {
        let index = "<li><a href='./volcam.php?VC=31401'>富士山 萩原</a></li>\
                     <li><a href='./volcam.php?VC=99901'>不明 X</a></li>";
        let cameras = jma(index.as_bytes());
        assert_eq!(cameras.len(), 1);
        assert_eq!(&*cameras[0].name, "Fujisan · 萩原");
        assert!((cameras[0].lat - 35.361).abs() < 1e-9);
        let page = r#"var file_array = new Array();
file_array[0]="../camera/314_82008084/20261208010800.jpg";
file_array[1]="../camera/314_82008084/20261208010600.jpg";
file_array[2]="../camera/../../etc/20261208010400.jpg";"#;
        let frames = jma_frames(page);
        assert_eq!(frames.len(), 2);
        assert_eq!(&*frames[0].label, "2026-12-08 01:06 JST");
        assert_eq!(
            jma_newest(page).as_deref(),
            Some("https://www.data.jma.go.jp/vois/data/obs/camera/314_82008084/20261208010800.jpg")
        );
    }

    #[test]
    fn fixed_cameras_are_on_their_hosts() {
        assert_eq!(fixed(WebcamSource::NoaaGml).unwrap().len(), NOAA_GML.len());
        assert_eq!(
            fixed(WebcamSource::Montenegro).unwrap().len(),
            MONTENEGRO.len()
        );
        assert!(fixed(WebcamSource::Tfl).is_none());
    }
}
