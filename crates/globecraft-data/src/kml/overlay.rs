//! Pictures on the ground (E5) as KML `GroundOverlay`: written with a `gx:LatLonQuad`
//! (any four corners), read from a `LatLonBox` (with its rotation) or a
//! `gx:LatLonQuad`. GeoRust's `kml` keeps them as plain elements (local names).
use ::kml::types::Element;
use globecraft_core::placemark::{GroundOverlay, KMZ_ENTRY_MARK};
use std::path::Path;

pub(super) const GX_NAMESPACE: &str = "http://www.google.com/kml/ext/2.2";
/// The colour's alpha byte at full opacity.
const OPAQUE_ALPHA: f32 = 255.0;

pub(super) fn text(name: &str, content: String) -> Element {
    Element {
        name: name.into(),
        content: Some(content),
        ..Default::default()
    }
}

pub(super) fn parent(name: &str, children: Vec<Element>) -> Element {
    Element {
        name: name.into(),
        children,
        ..Default::default()
    }
}

pub(super) fn encode(overlay: &GroundOverlay, visible: bool) -> Element {
    let alpha = (overlay.opacity.clamp(0.0, 1.0) * OPAQUE_ALPHA).round() as u8;
    let corners = overlay
        .corners
        .iter()
        .map(|(lat, lon)| format!("{lon},{lat}"))
        .collect::<Vec<_>>()
        .join(" ");
    Element {
        attrs: [("xmlns:gx".into(), GX_NAMESPACE.into())].into(),
        ..parent(
            "GroundOverlay",
            vec![
                text("name", overlay.name.clone()),
                text("description", overlay.desc.clone()),
                text("visibility", if visible { "1" } else { "0" }.into()),
                text("color", format!("{alpha:02x}ffffff")),
                parent("Icon", vec![text("href", overlay.href.clone())]),
                parent("gx:LatLonQuad", vec![text("coordinates", corners)]),
            ],
        )
    }
}

pub(super) fn child<'a>(element: &'a Element, name: &str) -> Option<&'a Element> {
    element.children.iter().find(|child| child.name == name)
}

pub(super) fn content<'a>(element: &'a Element, name: &str) -> Option<&'a str> {
    child(element, name)?.content.as_deref().map(str::trim)
}

pub(super) fn number(element: &Element, name: &str) -> Option<f64> {
    content(element, name)?
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

/// The corners of a `gx:LatLonQuad` (`lon,lat[,alt]` four times) or a `LatLonBox`.
fn corners(overlay: &Element) -> Result<[(f64, f64); 4], crate::Error> {
    let valid = |lat, lon| globecraft_core::coordinates::validate_coordinates(lat, lon);
    if let Some(quad) = content_of_quad(overlay) {
        let points = quad
            .split_whitespace()
            .map(|point| {
                let mut parts = point.split(',').map(|part| part.trim().parse::<f64>());
                match (parts.next(), parts.next()) {
                    (Some(Ok(lon)), Some(Ok(lat))) => Ok(valid(lat, lon)?),
                    _ => Err(crate::Error::msg(format!("bad LatLonQuad point '{point}'"))),
                }
            })
            .collect::<Result<Vec<_>, crate::Error>>()?;
        return <[(f64, f64); 4]>::try_from(points)
            .map_err(|_| crate::Error::msg("a LatLonQuad needs four corners"));
    }
    let bounds = child(overlay, "LatLonBox")
        .ok_or_else(|| crate::Error::msg("GroundOverlay without LatLonBox or LatLonQuad"))?;
    let edge = |name| {
        number(bounds, name).ok_or_else(|| crate::Error::msg(format!("LatLonBox without {name}")))
    };
    let (north, south, east, west) = (edge("north")?, edge("south")?, edge("east")?, edge("west")?);
    valid(north, east)?;
    valid(south, west)?;
    let rotation = number(bounds, "rotation").unwrap_or_default();
    Ok(GroundOverlay::box_corners(
        north, south, east, west, rotation,
    ))
}

fn content_of_quad(overlay: &Element) -> Option<&str> {
    content(child(overlay, "LatLonQuad")?, "coordinates")
}

/// A `GroundOverlay` read back, with whether it shows. Its picture's `href` is kept
/// as written; [`resolve`] places a relative one beside the file it came from.
pub(super) fn decode(
    overlay: &Element,
    fallback_name: &str,
) -> Result<(GroundOverlay, bool), crate::Error> {
    let alpha = content(overlay, "color")
        .and_then(|color| u8::from_str_radix(color.get(..2)?, 16).ok())
        .map_or(1.0, |alpha| f32::from(alpha) / OPAQUE_ALPHA);
    let visible = !matches!(content(overlay, "visibility"), Some("0" | "false"));
    let href = child(overlay, "Icon")
        .and_then(|icon| content(icon, "href"))
        .unwrap_or_default();
    Ok((
        GroundOverlay {
            name: content(overlay, "name")
                .filter(|name| !name.is_empty())
                .unwrap_or(fallback_name)
                .to_owned(),
            desc: content(overlay, "description")
                .unwrap_or_default()
                .to_owned(),
            href: href.to_owned(),
            corners: corners(overlay)?,
            opacity: alpha,
        },
        visible,
    ))
}

/// Where a picture named relatively in the file at `source` is: beside it, or for a
/// KMZ inside it (`archive.kmz#entry`). Web addresses and absolute paths stay.
pub(super) fn resolve(href: &str, source: &str, kmz: bool) -> String {
    let href = href.strip_prefix("file://").unwrap_or(href);
    if href.is_empty()
        || href.starts_with("http://")
        || href.starts_with("https://")
        || Path::new(href).is_absolute()
        || href.to_ascii_lowercase().contains(KMZ_ENTRY_MARK)
    {
        return href.to_owned();
    }
    // Loaded from the web (a network link): against its address.
    if source.starts_with("http://") || source.starts_with("https://") {
        return reqwest::Url::parse(source)
            .and_then(|base| base.join(href))
            .map_or_else(|_| href.to_owned(), String::from);
    }
    if kmz {
        return format!("{source}#{href}");
    }
    Path::new(source)
        .parent()
        .map_or_else(|| href.into(), |dir| dir.join(href))
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kml::{load_kml, parse_tree, save_kml};
    use globecraft_core::{
        language::Lang,
        placemark::{PlaceItem, PlaceNode, Places},
    };

    fn overlays(places: &Places) -> Vec<GroundOverlay> {
        places.overlays(false).map(|(_, o)| o.clone()).collect()
    }

    #[test]
    fn a_google_earth_box_and_quad_are_read() {
        let xml = r#"<kml xmlns:gx="http://www.google.com/kml/ext/2.2"><Document>
          <GroundOverlay><name>Map</name><color>80ffffff</color><Icon><href>map.png</href></Icon>
            <LatLonBox><north>48</north><south>47</south><east>9</east><west>7</west>
            <rotation>0</rotation></LatLonBox></GroundOverlay>
          <GroundOverlay><visibility>0</visibility><Icon><href>https://example.org/a.jpg</href></Icon>
            <gx:LatLonQuad><coordinates>20,10 23,10.5 22,12,0 19.5,11.8</coordinates></gx:LatLonQuad>
          </GroundOverlay></Document></kml>"#;
        let places = parse_tree(xml, Lang::En).unwrap();
        let read = overlays(&places);
        assert_eq!(read.len(), 2);
        assert_eq!(
            read[0].corners,
            [(47.0, 7.0), (47.0, 9.0), (48.0, 9.0), (48.0, 7.0)]
        );
        assert!((read[0].opacity - 128.0 / 255.0).abs() < 1e-6);
        assert_eq!(read[1].corners[2], (12.0, 22.0));
        assert_eq!(read[1].href, "https://example.org/a.jpg");
        let shown: Vec<bool> = places
            .overlays(true)
            .map(|(_, o)| o.name.clone())
            .map(|n| n == "Map")
            .collect();
        assert_eq!(shown, [true]);
    }

    #[test]
    fn an_overlay_comes_back_from_its_file_with_its_picture_beside_it() {
        let dir = std::env::temp_dir().join(format!("globecraft-overlay-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("places.kml");
        let file = file.to_str().unwrap();
        let wrote = GroundOverlay {
            name: "Plan".into(),
            desc: "Old map".into(),
            href: "plan.png".into(),
            corners: [(10.0, 20.0), (10.5, 23.0), (12.0, 22.0), (11.8, 19.5)],
            opacity: 0.5,
        };
        let mut hidden = PlaceNode::overlay(wrote.clone());
        hidden.visible = false;
        save_kml(
            file,
            &Places {
                roots: vec![hidden],
            },
        )
        .unwrap();
        let text = std::fs::read_to_string(file).unwrap();
        let back = load_kml(file, Lang::En).unwrap();
        std::fs::remove_file(file).unwrap();
        assert!(text.contains("<gx:LatLonQuad>"), "{text}");
        let mut found = Vec::new();
        back.walk(|_, node| {
            if let PlaceItem::Overlay(read) = &node.item {
                found.push((read.clone(), node.visible));
            }
        });
        let [(read, visible)] = &found[..] else {
            panic!("{back:?}")
        };
        assert!(!visible);
        assert_eq!(read.href, dir.join("plan.png").to_string_lossy());
        assert_eq!((read.corners, read.name.as_str()), (wrote.corners, "Plan"));
        assert!((read.opacity - wrote.opacity).abs() < 0.01);
    }

    #[test]
    fn a_relative_picture_is_found_beside_its_file_or_in_its_archive() {
        let dir = std::env::temp_dir();
        let in_dir = |name: &str| dir.join(name).to_string_lossy().into_owned();
        let kmz = in_dir("x.kmz");
        assert_eq!(
            resolve("files/a.png", &kmz, true),
            format!("{kmz}#files/a.png")
        );
        assert_eq!(resolve("a.png", &in_dir("x.kml"), false), in_dir("a.png"));
        let file = format!("file://{}", in_dir("e.png"));
        assert_eq!(resolve(&file, &in_dir("x.kml"), false), in_dir("e.png"));
        assert_eq!(
            resolve("https://h/a.png", &in_dir("x.kml"), false),
            "https://h/a.png"
        );
    }
}
