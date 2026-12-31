//! What a KML file holds that is not taken over, told by name after opening it: things
//! the reader does not know, and entries it could not read. One broken entry does
//! not refuse the file.
use kml::types::Element;

/// Why an entry of a KML file is not among the places.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// A photo in the landscape cut into thousands of pieces.
    PhotoOverlay,
    /// A placemark without a place: a text alone.
    NoPlace,
    /// Its coordinates or its fields could not be read.
    Broken,
}

impl Why {
    pub const ALL: [Self; 3] = [Self::PhotoOverlay, Self::NoPlace, Self::Broken];

    /// The translation key of what these are called.
    pub fn name_key(self) -> &'static str {
        match self {
            Self::PhotoOverlay => "kml-left-photos",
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

/// A placemark that gave no place.
pub(super) fn placeless(name: &str) -> LeftOut {
    LeftOut {
        why: Why::NoPlace,
        name: name.to_owned(),
    }
}
