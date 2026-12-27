//! Tours (E2) as Google Earth writes them: `gx:Tour` with a `gx:Playlist` of
//! `gx:FlyTo` (its duration and a `LookAt` with the view and a `gx:TimeStamp`) and
//! `gx:Wait`. GeoRust's `kml` keeps them as plain elements (local names).
use ::kml::types::Element;
use globecraft_core::{
    camera::Cam,
    language::Lang,
    time::{iso_utc, parse_kml_time},
    tour::{MAX_FLY_SECS, MAX_WAIT_SECS, MIN_FLY_SECS, Scene, Tour, TourStop},
};

const GX_NAMESPACE: &str = "http://www.google.com/kml/ext/2.2";
const METERS_PER_KM: f64 = 1000.0;

fn text(name: &str, content: String) -> Element {
    Element {
        name: name.into(),
        content: Some(content),
        ..Default::default()
    }
}

fn parent(name: &str, children: Vec<Element>) -> Element {
    Element {
        name: name.into(),
        children,
        ..Default::default()
    }
}

/// What the `id` of a stop's view begins with when it is not on the Earth: KML has no
/// place for another world, and other programs pass an `id` by. The stop's number and
/// its `Scene::code` follow.
const SCENE_ID: &str = "globecraft.";

fn scene_id(number: usize, scene: &Scene) -> Option<String> {
    if *scene == Scene::default() {
        return None;
    }
    let mut id = format!("{SCENE_ID}{number}.");
    for byte in scene.code().bytes() {
        // What an XML name may not hold is written as its number.
        if byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-' {
            id.push(byte.into());
        } else {
            id.push_str(&format!("_{byte:02x}"));
        }
    }
    Some(id)
}

fn scene_of(id: &str) -> Option<Scene> {
    let (_, name) = id.strip_prefix(SCENE_ID)?.split_once('.')?;
    let mut bytes = name.bytes();
    let mut code = Vec::new();
    while let Some(byte) = bytes.next() {
        code.push(match byte {
            b'_' => {
                let digits = [bytes.next()?, bytes.next()?];
                u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
            }
            byte => byte,
        });
    }
    Scene::from_code(std::str::from_utf8(&code).ok()?)
}

pub(super) fn encode(tour: &Tour) -> Element {
    let mut playlist = Vec::new();
    for (index, stop) in tour.stops.iter().enumerate() {
        let cam = stop.cam;
        let mut look_at = vec![
            text("longitude", cam.lon.to_string()),
            text("latitude", cam.lat.to_string()),
            text("altitude", "0".into()),
            text("heading", cam.heading.to_string()),
            text("tilt", cam.tilt.to_string()),
            text("range", (cam.alt * METERS_PER_KM).to_string()),
            text("altitudeMode", "relativeToGround".into()),
        ];
        if let Some(time) = stop.time {
            look_at.insert(0, parent("gx:TimeStamp", vec![text("when", iso_utc(time))]));
        }
        playlist.push(parent(
            "gx:FlyTo",
            vec![
                text("gx:duration", stop.fly_secs.to_string()),
                text("gx:flyToMode", "smooth".into()),
                Element {
                    attrs: (scene_id(index + 1, &stop.scene).into_iter())
                        .map(|id| ("id".into(), id))
                        .collect(),
                    ..parent("LookAt", look_at)
                },
            ],
        ));
        if stop.wait_secs > 0.0 {
            playlist.push(parent(
                "gx:Wait",
                vec![text("gx:duration", stop.wait_secs.to_string())],
            ));
        }
    }
    // The namespace is declared on the tour itself: one attribute, so the file's bytes
    // do not depend on a map's order, and files without tours stay as they were.
    Element {
        attrs: [("xmlns:gx".into(), GX_NAMESPACE.into())].into(),
        ..parent(
            "gx:Tour",
            vec![
                text("name", tour.name.clone()),
                text("description", tour.desc.clone()),
                parent("gx:Playlist", playlist),
            ],
        )
    }
}

fn child<'a>(element: &'a Element, name: &str) -> Option<&'a Element> {
    element.children.iter().find(|child| child.name == name)
}

fn number(element: &Element, name: &str) -> Option<f64> {
    child(element, name)?
        .content
        .as_deref()?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

/// A tour read back: each `FlyTo` with a `LookAt` (or a `Camera`, read as the view
/// below it) is a stop, a `Wait` after it its pause. Flights and pauses are kept
/// within the recorder's limits; other playlist entries are skipped.
pub(super) fn decode(tour: &Element, lg: Lang) -> Result<Tour, crate::Error> {
    let mut stops: Vec<TourStop> = Vec::new();
    for entry in child(tour, "Playlist").map_or(&[][..], |list| &list.children) {
        match entry.name.as_str() {
            "FlyTo" => {
                let Some(view) = child(entry, "LookAt").or_else(|| child(entry, "Camera")) else {
                    continue;
                };
                let (lat, lon) = globecraft_core::coordinates::validate_coordinates(
                    number(view, "latitude").unwrap_or_default(),
                    number(view, "longitude").unwrap_or_default(),
                )?;
                let alt_m = number(view, "range")
                    .or_else(|| number(view, "altitude"))
                    .unwrap_or(METERS_PER_KM * METERS_PER_KM);
                let time = child(view, "TimeStamp")
                    .and_then(|stamp| child(stamp, "when"))
                    .and_then(|when| when.content.as_deref())
                    .and_then(parse_kml_time);
                let cam = Cam {
                    lat,
                    lon,
                    heading: number(view, "heading").unwrap_or_default(),
                    alt: alt_m / METERS_PER_KM,
                    tilt: number(view, "tilt").unwrap_or_default(),
                    look_up: 0.0,
                };
                let scene = view.attrs.get("id").and_then(|id| scene_of(id));
                stops.push(TourStop {
                    cam: cam.with_tilt_clamped(),
                    scene: scene.unwrap_or_default(),
                    time,
                    fly_secs: number(entry, "duration")
                        .unwrap_or(MIN_FLY_SECS)
                        .clamp(MIN_FLY_SECS, MAX_FLY_SECS),
                    wait_secs: 0.0,
                });
            }
            "Wait" => {
                if let Some(stop) = stops.last_mut() {
                    stop.wait_secs = (stop.wait_secs
                        + number(entry, "duration").unwrap_or_default())
                    .clamp(0.0, MAX_WAIT_SECS);
                }
            }
            _ => {}
        }
    }
    Ok(Tour {
        name: child(tour, "name")
            .and_then(|name| name.content.clone())
            .map(|name| name.trim().to_owned())
            .unwrap_or_else(|| lg.text("placemarks-fallback-name").into()),
        desc: child(tour, "description")
            .and_then(|desc| desc.content.clone())
            .unwrap_or_default()
            .trim()
            .to_owned(),
        stops,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_core::body::Body;
    use globecraft_core::placemark::{PlaceItem, PlaceNode, Places};
    use globecraft_core::tour::SpaceCam;

    fn stop(lat: f64, time: Option<f64>, wait_secs: f64) -> TourStop {
        TourStop {
            cam: Cam {
                lat,
                lon: 11.03,
                heading: 30.0,
                alt: 2.5,
                tilt: 45.0,
                look_up: 0.0,
            },
            scene: Scene::default(),
            time,
            fly_secs: 3.0,
            wait_secs,
        }
    }

    #[test]
    fn a_tour_is_written_as_gx_tour_and_read_back() {
        let tour = Tour {
            name: "Erfurt".into(),
            desc: "Old town".into(),
            stops: vec![
                stop(50.97, Some(1_700_000_000.0), 2.0),
                stop(50.98, None, 0.0),
                TourStop {
                    scene: Scene::World(Body::Mars),
                    ..stop(-4.6, None, 1.0)
                },
                TourStop {
                    scene: Scene::Space(SpaceCam {
                        center: "small:C/2023 A3".into(),
                        along: 120.25,
                        over: -14.0,
                        distance_au: 2.5e-7,
                    }),
                    ..stop(-4.6, None, 1.0)
                },
            ],
        };
        let file = std::env::temp_dir().join(format!(
            "globecraft-tour-{}-{}.kml",
            std::process::id(),
            globecraft_core::math::now_unix()
        ));
        let places = Places {
            roots: vec![PlaceNode::tour(tour.clone())],
        };
        super::super::save_kml(file.to_str().unwrap(), &places).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let back = super::super::load_kml(file.to_str().unwrap(), Lang::En).unwrap();
        std::fs::remove_file(file).unwrap();
        assert!(text.contains("<gx:Tour xmlns:gx="), "{text}");
        assert!(
            text.contains("<gx:Wait>") && text.contains("<gx:TimeStamp>"),
            "{text}"
        );
        let mut tours = Vec::new();
        back.walk(|_, node| {
            if let PlaceItem::Tour(tour) = &node.item {
                tours.push(tour.clone());
            }
        });
        assert_eq!(tours.len(), 1);
        let read = &tours[0];
        assert_eq!(
            (read.name.as_str(), read.desc.as_str()),
            ("Erfurt", "Old town")
        );
        assert_eq!(read.stops.len(), 4);
        // Only other worlds are marked.
        assert_eq!(text.matches("<LookAt id=").count(), 2, "{text}");
        for (read, wrote) in read.stops.iter().zip(&tour.stops) {
            assert!((read.cam.lat - wrote.cam.lat).abs() < 1e-9);
            assert!((read.cam.alt - wrote.cam.alt).abs() < 1e-9);
            assert_eq!((read.cam.heading, read.cam.tilt), (30.0, 45.0));
            assert_eq!(read.scene, wrote.scene);
            assert_eq!(
                (read.time, read.fly_secs, read.wait_secs),
                (wrote.time, 3.0, wrote.wait_secs)
            );
        }
    }

    #[test]
    fn a_google_earth_tour_with_cameras_and_odd_entries_is_read() {
        let xml = r#"<kml xmlns:gx="http://www.google.com/kml/ext/2.2"><Document>
          <gx:Tour><name>Flight</name><gx:Playlist>
            <gx:AnimatedUpdate><gx:duration>1</gx:duration></gx:AnimatedUpdate>
            <gx:FlyTo><gx:duration>99</gx:duration><Camera><longitude>2.35</longitude>
              <latitude>48.85</latitude><altitude>1500</altitude><tilt>60</tilt></Camera></gx:FlyTo>
            <gx:Wait><gx:duration>4</gx:duration></gx:Wait>
            <gx:Wait><gx:duration>40</gx:duration></gx:Wait>
          </gx:Playlist></gx:Tour></Document></kml>"#;
        let places = super::super::parse_tree(xml, Lang::En).unwrap();
        let mut tours = Vec::new();
        places.walk(|_, node| {
            if let PlaceItem::Tour(tour) = &node.item {
                tours.push(tour.clone());
            }
        });
        let stops = &tours[0].stops;
        assert_eq!(stops.len(), 1);
        assert_eq!((stops[0].cam.lat, stops[0].cam.alt), (48.85, 1.5));
        assert_eq!(
            (stops[0].fly_secs, stops[0].wait_secs),
            (MAX_FLY_SECS, MAX_WAIT_SECS)
        );
    }
}
