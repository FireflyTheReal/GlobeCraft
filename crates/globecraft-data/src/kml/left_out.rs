//! What a KML file holds that is not taken over, told by name after opening it: things
//! the reader does not know yet, and entries it could not read. One broken entry does
//! not refuse the file.
use kml::types::{Element, Placemark};

/// Why an entry of a KML file is not among the places.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// A 3D model.
    Model,
    /// A photo standing in the landscape.
    PhotoOverlay,
    /// A picture that stays on the screen.
    ScreenOverlay,
    /// A placemark without a place: a text alone.
    NoPlace,
    /// Its coordinates or its fields could not be read.
    Broken,
}

impl Why {
    pub const ALL: [Self; 5] = [
        Self::Model,
        Self::PhotoOverlay,
        Self::ScreenOverlay,
        Self::NoPlace,
        Self::Broken,
    ];

    /// The translation key of what these are called.
    pub fn name_key(self) -> &'static str {
        match self {
            Self::Model => "kml-left-models",
            Self::PhotoOverlay => "kml-left-photos",
            Self::ScreenOverlay => "kml-left-screen",
            Self::NoPlace => "kml-left-no-place",
            Self::Broken => "kml-left-broken",
        }
    }
}

/// An entry of a KML file that is not among the places.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    pub why: Why,
    /// Its name in the file; empty without one.
    pub name: String,
}

fn child<'a>(children: &'a [Element], name: &str) -> Option<&'a Element> {
    children.iter().find(|child| child.name == name)
}

/// The name an element of a KML file gives itself.
pub(super) fn name_of(children: &[Element]) -> String {
    child(children, "name")
        .and_then(|name| name.content.as_deref())
        .map(|name| name.trim().to_owned())
        .unwrap_or_default()
}

/// The entry `element` is, when it is one that is not read yet.
pub(super) fn unread(element: &Element) -> Option<LeftOut> {
    let why = match element.name.as_str() {
        "PhotoOverlay" => Why::PhotoOverlay,
        "ScreenOverlay" => Why::ScreenOverlay,
        _ => return None,
    };
    Some(LeftOut {
        why,
        name: name_of(&element.children),
    })
}

/// A placemark that gave no place.
pub(super) fn placeless(name: &str, placemark: &Placemark<f64>) -> LeftOut {
    LeftOut {
        why: if child(&placemark.children, "Model").is_some() {
            Why::Model
        } else {
            Why::NoPlace
        },
        name: name.to_owned(),
    }
}
