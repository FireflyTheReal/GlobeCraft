//! The world KML's places lie on. KML knows the Earth alone; Google Earth marks files of
//! the Moon and Mars with a `hint` on their root, which is written and read here. A
//! place not on the Earth also says so itself, in its `ExtendedData`.
use ::kml::{Kml, types::Element};
use globecraft_core::body::Body;
use globecraft_core::placemark::{PlaceItem, Places};

const HINT: &str = "hint";
const HINT_TARGET: &str = "target=";
/// The name of the `Data` that holds a place's world.
const DATA_NAME: &str = "globecraft.world";

pub(super) fn encode(world: Body) -> Option<Element> {
    if world == Body::Earth {
        return None;
    }
    let value = Element {
        name: "value".into(),
        content: Some(world.code().into()),
        ..Default::default()
    };
    let data = Element {
        name: "Data".into(),
        attrs: [("name".into(), DATA_NAME.into())].into(),
        children: vec![value],
        ..Default::default()
    };
    Some(Element {
        name: "ExtendedData".into(),
        children: vec![data],
        ..Default::default()
    })
}

/// The (name, value) pairs of a place's `ExtendedData`.
fn pairs(children: &[Element]) -> impl Iterator<Item = (&str, &str)> {
    fn named<'a>(element: &'a Element, value: Option<&'a String>) -> Option<(&'a str, &'a str)> {
        Some((element.attrs.get("name")?, value?.trim()))
    }
    (children.iter())
        .filter(|child| child.name == "ExtendedData")
        .flat_map(|data| &data.children)
        .flat_map(|data| match data.name.as_str() {
            "Data" => {
                let value = data.children.iter().find(|child| child.name == "value");
                let pair = named(data, value.and_then(|value| value.content.as_ref()));
                pair.into_iter().collect::<Vec<_>>()
            }
            "SchemaData" => (data.children.iter())
                .filter_map(|simple| named(simple, simple.content.as_ref()))
                .collect(),
            _ => Vec::new(),
        })
}

pub(super) fn decode(children: &[Element]) -> Option<Body> {
    let (_, world) = pairs(children).find(|(name, _)| *name == DATA_NAME)?;
    Body::from_code(world)
}

/// What a place's data say, line by line, for one that has no description.
pub(super) fn told(children: &[Element]) -> String {
    let lines: Vec<String> = pairs(children)
        .filter(|(name, value)| *name != DATA_NAME && !value.is_empty())
        .map(|(name, value)| format!("{name}: {value}"))
        .collect();
    lines.join("\n")
}

/// The root's `hint` when every place lies on the same other world.
pub(super) fn hint(places: &Places) -> Option<(String, String)> {
    let mut worlds = Vec::new();
    places.walk(|_, node| {
        if !matches!(
            node.item,
            PlaceItem::Folder { .. } | PlaceItem::Tour(_) | PlaceItem::Screen(_)
        ) && !worlds.contains(&node.world)
        {
            worlds.push(node.world);
        }
    });
    match worlds.as_slice() {
        [world] if *world != Body::Earth => {
            Some((HINT.into(), format!("{HINT_TARGET}{}", world.code())))
        }
        _ => None,
    }
}

/// The world a document's `hint` names, the Earth without one.
pub(super) fn hinted(document: &Kml<f64>) -> Body {
    let hint = match document {
        Kml::KmlDocument(root) => root.attrs.get(HINT),
        _ => None,
    };
    hint.and_then(|hint| Body::from_code(hint.trim().strip_prefix(HINT_TARGET)?))
        .unwrap_or(Body::Earth)
}
