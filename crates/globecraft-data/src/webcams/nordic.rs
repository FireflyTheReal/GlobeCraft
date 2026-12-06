//! Nordic road administrations: Iceland's Vegagerðin (keyless WFS, source to be
//! credited) and Sweden's Trafikverket (a free key; the camera's direction in degrees).
use super::decode::{Fields, camera, number, place, text_or_number};
use super::{Webcam, WebcamSource};
use serde_json::Value;

/// Vegagerðin's camera layer `gis:vefmyndavel_2024_1` as GeoJSON in WGS 84:
/// `properties.{OBJECTID, MYNDAVEL (place), SKYRING (what it shows, often "séð til
/// vesturs"), SLOD (picture), MAELIST_NR}`.
pub(super) fn vegagerdin(json: &Value) -> Vec<Webcam> {
    let features = json["features"].as_array().into_iter().flatten();
    features
        .filter_map(|feature| {
            let p = &feature["properties"];
            let point = &feature["geometry"]["coordinates"];
            let place_name = p["MYNDAVEL"].as_str().unwrap_or_default();
            let shows = p["SKYRING"].as_str().unwrap_or_default();
            camera(
                WebcamSource::Vegagerdin,
                Fields {
                    id: text_or_number(&p["OBJECTID"])?,
                    name: if shows.is_empty() {
                        place_name.to_owned()
                    } else {
                        shows.to_owned()
                    },
                    at: place(number(&point[1]), number(&point[0]))?,
                    heading_deg: icelandic_heading(shows),
                    fov_deg: None,
                    views: vec![p["SLOD"].as_str()?.to_owned()],
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// "séð til norðausturs" ("seen towards the north-east") as a bearing.
fn icelandic_heading(shows: &str) -> Option<f32> {
    let towards = shows.split("séð til ").nth(1)?.split_whitespace().next()?;
    let bearing = match towards.trim_end_matches([',', '.']) {
        "norðurs" => 0.0,
        "norðausturs" => 45.0,
        "austurs" => 90.0,
        "suðausturs" => 135.0,
        "suðurs" => 180.0,
        "suðvesturs" => 225.0,
        "vesturs" => 270.0,
        "norðvesturs" => 315.0,
        _ => return None,
    };
    Some(bearing)
}

/// Trafikverket's query for its cameras, with the user's key.
pub(super) fn trafikverket_query(key: &str) -> String {
    let key: String = key
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    format!(
        "<REQUEST><LOGIN authenticationkey=\"{key}\"/>\
         <QUERY objecttype=\"Camera\" namespace=\"road.infrastructure\" schemaversion=\"1\">\
         <FILTER><EQ name=\"Active\" value=\"true\"/><EQ name=\"Deleted\" value=\"false\"/></FILTER>\
         </QUERY></REQUEST>"
    )
}

/// Trafikverket's answer: `RESPONSE.RESULT[0].Camera[]` with `Id`, `Name`, `Direction`
/// (degrees), `Geometry.WGS84` (`POINT (lon lat)`), `PhotoUrl` and `HasFullSizePhoto`.
pub(super) fn trafikverket(json: &Value) -> Vec<Webcam> {
    let cameras = json["RESPONSE"]["RESULT"][0]["Camera"]
        .as_array()
        .into_iter()
        .flatten();
    cameras
        .filter_map(|cam| {
            let point = cam["Geometry"]["WGS84"].as_str()?;
            let mut numbers = point
                .trim_start_matches("POINT")
                .trim()
                .trim_matches(['(', ')'])
                .split_whitespace()
                .map(|n| n.parse::<f64>().ok());
            let lon = numbers.next().flatten();
            let lat = numbers.next().flatten();
            let photo = cam["PhotoUrl"].as_str()?;
            let picture = if cam["HasFullSizePhoto"] == true {
                format!("{photo}?type=fullsize")
            } else {
                photo.to_owned()
            };
            camera(
                WebcamSource::Trafikverket,
                Fields {
                    id: cam["Id"].as_str()?.to_owned(),
                    name: cam["Name"].as_str().unwrap_or_default().to_owned(),
                    at: place(lat, lon)?,
                    heading_deg: number(&cam["Direction"])
                        .filter(|d| (0.0..=360.0).contains(d))
                        .map(|d| d as f32),
                    fov_deg: None,
                    views: vec![picture],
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
    fn vegagerdin_reads_the_way_a_camera_looks() {
        let json: Value = serde_json::from_str(
            r#"{"features":[{"geometry":{"coordinates":[-19.6222498,65.74291668]},"properties":{
              "OBJECTID":324,"MYNDAVEL":"Sauðárkrókur","SKYRING":"Sauðárkrókur séð til vesturs að Gönguskörðum",
              "SLOD":"https://www.vegagerdin.is/vgdata/vefmyndavelar/saudarkrokur_3.jpg"}}]}"#,
        )
        .unwrap();
        let found = vegagerdin(&json);
        assert_eq!(found[0].heading_deg, Some(270.0));
        assert_eq!(&*found[0].id, "324");
    }

    #[test]
    fn trafikverket_cameras_look_their_given_way() {
        let json: Value = serde_json::from_str(
            r#"{"RESPONSE":{"RESULT":[{"Camera":[{"Id":"SE_STA_CAMERA_Orion_39635434","Name":"Kalmar",
              "Direction":215,"Geometry":{"WGS84":"POINT (16.3616 56.6634)"},"HasFullSizePhoto":true,
              "PhotoUrl":"https://api.trafikinfo.trafikverket.se/v2/Images/RoadConditionCamera_39635434.Jpeg"}]}]}}"#,
        )
        .unwrap();
        let found = trafikverket(&json);
        assert_eq!((found[0].lat, found[0].lon), (56.6634, 16.3616));
        assert_eq!(found[0].heading_deg, Some(215.0));
        assert!(found[0].views[0].ends_with("?type=fullsize"));
        assert!(trafikverket_query("abc\"/>").contains("authenticationkey=\"abc\""));
    }
}
