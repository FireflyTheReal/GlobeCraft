//! State road cameras on Iteris' traveller-information platform: each state's map
//! serves its cameras keyless as GeoJSON from its CDN. It is the map's own feed, with
//! no published terms, so the services wait to be turned on.
use super::americas::compass;
use super::decode::{Fields, camera, number, place, text_or_number};
use super::{Webcam, WebcamSource};
use serde_json::Value;

/// One state's Iteris map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IterisState {
    SouthDakota,
    Montana,
    SouthCarolina,
}

/// What GlobeCraft knows of a state's Iteris map.
pub struct IterisSite {
    pub code: &'static str,
    pub name: &'static str,
    pub credit: &'static str,
    pub home: &'static str,
    pub list: &'static str,
    pub image_hosts: &'static [&'static str],
    pub stream_hosts: &'static [&'static str],
}

static SOUTH_DAKOTA: IterisSite = IterisSite {
    code: "iteris-southdakota",
    name: "SD511 (South Dakota)",
    credit: "South Dakota DOT, SD511",
    home: "https://www.sd511.org/",
    list: "https://sd.cdn.iteris-atis.com/geojson/icons/metadata/icons.cameras.geojson",
    image_hosts: &["sd.cdn.iteris-atis.com"],
    stream_hosts: &[],
};

static MONTANA: IterisSite = IterisSite {
    code: "iteris-montana",
    name: "511MT (Montana)",
    credit: "Montana DOT, 511MT",
    home: "https://www.511mt.net/",
    list: "https://mt.cdn.iteris-atis.com/geojson/icons/metadata/icons.cameras.geojson",
    image_hosts: &["mt.cdn.iteris-atis.com"],
    stream_hosts: &[],
};

static SOUTH_CAROLINA: IterisSite = IterisSite {
    code: "iteris-southcarolina",
    name: "SC511 (South Carolina)",
    credit: "South Carolina DOT, SC511",
    home: "https://www.511sc.org/",
    list: "https://sc.cdn.iteris-atis.com/geojson/icons/metadata/icons.cameras.geojson",
    image_hosts: &["scdotsnap.us-east-1.skyvdn.com"],
    stream_hosts: &["*.us-east-1.skyvdn.com"],
};

impl IterisState {
    pub const ALL: [Self; 3] = [Self::SouthDakota, Self::Montana, Self::SouthCarolina];

    pub fn site(self) -> &'static IterisSite {
        match self {
            Self::SouthDakota => &SOUTH_DAKOTA,
            Self::Montana => &MONTANA,
            Self::SouthCarolina => &SOUTH_CAROLINA,
        }
    }
}

/// A state's camera GeoJSON. South Dakota and Montana list sites with
/// `properties.cameras[]` (`id`, `image`, `name`, `description`, `direction`), each
/// looking one way; South Carolina lists cameras with `image_url`, `https_url` (HLS)
/// and `active`.
pub(super) fn cameras(state: IterisState, json: &Value) -> Vec<Webcam> {
    let source = WebcamSource::Iteris(state);
    let features = json["features"].as_array().into_iter().flatten();
    features
        .flat_map(|feature| {
            let point = &feature["geometry"]["coordinates"];
            let at = place(number(&point[1]), number(&point[0]));
            let p = &feature["properties"];
            let site = text_or_number(&p["id"]).or_else(|| p["name"].as_str().map(str::to_owned));
            let site_name = p["name"]
                .as_str()
                .filter(|name| !name.is_empty())
                .or_else(|| p["description"].as_str())
                .unwrap_or_default()
                .to_owned();
            let listed: Vec<Value> = match p["cameras"].as_array() {
                Some(cameras) => cameras.clone(),
                None => vec![p.clone()],
            };
            listed.into_iter().filter_map(move |cam| {
                if cam["active"] == false {
                    return None;
                }
                let picture = cam["image"]
                    .as_str()
                    .or_else(|| cam["image_url"].as_str())?;
                let description = cam["description"].as_str().unwrap_or_default();
                // "… looking south", or a `direction` of the way it looks (South
                // Carolina's `direction` is the traffic's, "NB").
                let heading = cam["direction"]
                    .as_str()
                    .filter(|direction| direction.len() > 2)
                    .and_then(compass)
                    .or_else(|| {
                        let lower = description.to_ascii_lowercase();
                        let looking = lower.split("looking ").nth(1)?;
                        compass(looking.split_whitespace().next()?)
                    });
                let id = match (site.as_deref(), text_or_number(&cam["id"])) {
                    (Some(site), Some(cam)) if cam != site => format!("{site}-{cam}"),
                    (_, Some(cam)) => cam,
                    (Some(site), None) => site.to_owned(),
                    (None, None) => return None,
                };
                camera(
                    source,
                    Fields {
                        id: id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "_"),
                        name: if description.is_empty() {
                            site_name.clone()
                        } else {
                            description.to_owned()
                        },
                        at: at?,
                        heading_deg: heading,
                        fov_deg: None,
                        views: vec![picture.to_owned()],
                        page: None,
                        interval_secs: None,
                        stream: cam["https_url"].as_str().map(str::to_owned),
                    },
                )
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_cameras_and_flat_cameras_both_read() {
        let dakota: Value = serde_json::from_str(
            r#"{"features":[{"geometry":{"coordinates":[-97.06,44.95]},"properties":{"name":"Watertown North",
              "cameras":[{"image":"https://sd.cdn.iteris-atis.com/camera_images/CSDATY/1/latest.jpg","id":"1",
              "description":"Watertown-north of town along I-29 @ MP 179 looking south","name":"Camera Looking South"}]}}]}"#,
        )
        .unwrap();
        let found = cameras(IterisState::SouthDakota, &dakota);
        assert_eq!(found[0].heading_deg, Some(180.0));
        let carolina: Value = serde_json::from_str(
            r#"{"features":[{"geometry":{"coordinates":[-78.9,33.7]},"properties":{"id":"e71ff390",
              "name":"50001","description":"US 501 N @ 16th Ave","direction":"NB","active":true,
              "https_url":"https://s18.us-east-1.skyvdn.com/rtplive/50001/playlist.m3u8",
              "image_url":"https://scdotsnap.us-east-1.skyvdn.com/thumbs/50001.flv.png"}}]}"#,
        )
        .unwrap();
        let found = cameras(IterisState::SouthCarolina, &carolina);
        assert_eq!(found[0].heading_deg, None);
        assert_eq!(
            found[0].stream.as_deref(),
            Some("https://s18.us-east-1.skyvdn.com/rtplive/50001/playlist.m3u8")
        );
    }
}
