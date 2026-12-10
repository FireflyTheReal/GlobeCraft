//! State road cameras on Castle Rock's CARS "511x" platform: each state's map serves
//! all its cameras keyless as GeoJSON (`/cameras/map-features`). It is the map's own
//! feed, with no published terms, so the services wait to be turned on.
//!
//! A feature is a site; each of its `views` looks one way and is a camera here:
//! `STILL_IMAGE` views give a picture at `url`, `WMP` views a live stream at `url`
//! and a picture at `videoPreviewUrl`.
use super::decode::{Fields, camera, number, place, text_or_number};
use super::{Webcam, WebcamSource};
use serde_json::Value;

/// One state's CARS map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CarsState {
    Colorado,
    Minnesota,
    NewYork,
}

/// What GlobeCraft knows of a state's CARS map.
pub struct CarsSite {
    pub code: &'static str,
    pub name: &'static str,
    pub credit: &'static str,
    pub home: &'static str,
    pub list: &'static str,
    pub image_hosts: &'static [&'static str],
    /// Hosts of its streams (HLS: MPEG-TS, or Colorado's fragmented MP4).
    pub stream_hosts: &'static [&'static str],
}

static COLORADO: CarsSite = CarsSite {
    code: "cars-colorado",
    name: "COtrip (Colorado)",
    credit: "Colorado DOT, COtrip (CARS 511)",
    home: "https://maps.cotrip.org/",
    list: "https://api-511x-co.carsprogram.org/cameras/map-features",
    image_hosts: &["cocam.carsprogram.org"],
    // `publicstreamer{N}.cotrip.org`.
    stream_hosts: &["*.cotrip.org"],
};

static MINNESOTA: CarsSite = CarsSite {
    code: "cars-minnesota",
    name: "511mn (Minnesota)",
    credit: "Minnesota DOT, 511mn (CARS 511)",
    home: "https://511mn.org/",
    list: "https://api-511x-mn.carsprogram.org/cameras/map-features",
    image_hosts: &["public.carsprogram.org"],
    stream_hosts: &["video.dot.state.mn.us"],
};

static NEW_YORK: CarsSite = CarsSite {
    code: "cars-newyork",
    name: "511NY (New York State)",
    credit: "New York State DOT, 511NY (CARS 511)",
    home: "https://511ny.org/",
    list: "https://api-511x-nysdot.carsprogram.org/cameras/map-features",
    image_hosts: &["public.carsprogram.org"],
    stream_hosts: &["*.nysdot.skyvdn.com"],
};

impl CarsState {
    pub const ALL: [Self; 3] = [Self::Colorado, Self::Minnesota, Self::NewYork];

    pub fn site(self) -> &'static CarsSite {
        match self {
            Self::Colorado => &COLORADO,
            Self::Minnesota => &MINNESOTA,
            Self::NewYork => &NEW_YORK,
        }
    }
}

/// A state's map features: `features[]` with `geometry.coordinates` (longitude first),
/// `properties.id` and `properties.views[]` (`name`, `type`, `url`, `videoPreviewUrl`,
/// `broken`). Views on other services' hosts (New York City's own cameras, which NYC
/// DOT gives) fall out with the host check.
pub(super) fn cameras(state: CarsState, json: &Value) -> Vec<Webcam> {
    let source = WebcamSource::Cars(state);
    let features = json["features"].as_array().into_iter().flatten();
    features
        .flat_map(|feature| {
            let point = &feature["geometry"]["coordinates"];
            // A few sites sit at 0, 0 or lost their longitude's sign.
            let at = place(number(&point[1]), number(&point[0])).filter(|(_, lon)| *lon < -1.0);
            let id = text_or_number(&feature["properties"]["id"]);
            let views = feature["properties"]["views"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            views
                .into_iter()
                .enumerate()
                .filter_map(move |(index, view)| {
                    if view["broken"] == true {
                        return None;
                    }
                    let url = view["url"].as_str()?;
                    let (picture, stream) = if view["type"] == "WMP" {
                        (view["videoPreviewUrl"].as_str()?, Some(url.to_owned()))
                    } else {
                        (url, None)
                    };
                    camera(
                        source,
                        Fields {
                            id: format!("{}-{index}", id.as_deref()?),
                            name: view["name"].as_str().unwrap_or_default().to_owned(),
                            at: at?,
                            heading_deg: None,
                            fov_deg: None,
                            views: vec![picture.to_owned()],
                            page: None,
                            interval_secs: None,
                            stream,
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
    fn each_view_is_a_camera_with_its_picture_and_stream() {
        let json: Value = serde_json::from_str(
            r#"{"features":[
              {"geometry":{"coordinates":[-93.12,44.0]},"properties":{"id":9,"views":[
                {"name":"T.H.52 SB @ 6th St SW","type":"WMP",
                 "url":"https://video.dot.state.mn.us/public/D6-C009.stream/playlist.m3u8",
                 "videoPreviewUrl":"https://public.carsprogram.org/cameras/MN/D6-C009","broken":false},
                {"name":"View 2","type":"STILL_IMAGE","url":"https://public.carsprogram.org/cameras/MN/C30319-v1"},
                {"name":"Broken","type":"STILL_IMAGE","url":"https://public.carsprogram.org/x","broken":true}]}},
              {"geometry":{"coordinates":[0,0]},"properties":{"id":10,"views":[
                {"name":"Null island","type":"STILL_IMAGE","url":"https://public.carsprogram.org/y"}]}}]}"#,
        )
        .unwrap();
        let found = cameras(CarsState::Minnesota, &json);
        assert_eq!(found.len(), 2);
        assert_eq!(&*found[0].id, "9-0");
        assert_eq!(
            found[0].stream.as_deref(),
            Some("https://video.dot.state.mn.us/public/D6-C009.stream/playlist.m3u8")
        );
        assert_eq!(
            &*found[1].views[0],
            "https://public.carsprogram.org/cameras/MN/C30319-v1"
        );
        assert_eq!(found[1].stream, None);
    }
}
