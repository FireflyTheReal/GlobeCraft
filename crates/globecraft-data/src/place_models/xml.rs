//! An XML file as a tree, for COLLADA, whose parts name each other in any order.
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;

/// Elements within elements deeper than this are refused.
const MAX_DEPTH: usize = 256;

#[derive(Debug, Default)]
pub(super) struct Node {
    /// Without its prefix.
    pub(super) name: String,
    attributes: Vec<(String, String)>,
    pub(super) children: Vec<Node>,
    pub(super) text: String,
}

impl Node {
    fn of(tag: &BytesStart<'_>) -> Self {
        let attributes = (tag.attributes().flatten())
            .map(|attribute| {
                let name = attribute.key.as_ref().to_owned();
                // Undone by hand: a file may use an entity of its own, read as written.
                let value = attribute.value.as_ref();
                let value = quick_xml::escape::unescape(value)
                    .map_or_else(|_| value.to_owned(), |value| value.into_owned());
                (name, value)
            })
            .collect();
        Self {
            name: tag.local_name().as_ref().to_owned(),
            attributes,
            ..Self::default()
        }
    }

    pub(super) fn attribute(&self, name: &str) -> Option<&str> {
        let (_, value) = self.attributes.iter().find(|(key, _)| key == name)?;
        Some(value)
    }

    pub(super) fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.children.iter().filter(move |child| child.name == name)
    }

    pub(super) fn child(&self, name: &str) -> Option<&Self> {
        self.children.iter().find(|child| child.name == name)
    }

    /// The element down `path`, the first of each name.
    pub(super) fn at(&self, path: &[&str]) -> Option<&Self> {
        path.iter().try_fold(self, |node, name| node.child(name))
    }

    /// Itself and everything in it called `name`.
    pub(super) fn named<'a>(&'a self, name: &str, out: &mut Vec<&'a Self>) {
        if self.name == name {
            out.push(self);
        }
        for child in &self.children {
            child.named(name, out);
        }
    }

    /// The numbers in its text; those that are none are left out.
    pub(super) fn numbers<T: std::str::FromStr>(&self) -> Vec<T> {
        (self.text.split_ascii_whitespace())
            .filter_map(|number| number.parse().ok())
            .collect()
    }

    /// Every element with an `id`, by it.
    pub(super) fn by_id<'a>(&'a self, out: &mut HashMap<&'a str, &'a Self>) {
        if let Some(id) = self.attribute("id") {
            out.entry(id).or_insert(self);
        }
        for child in &self.children {
            child.by_id(out);
        }
    }
}

/// The root of the document `text`.
pub(super) fn read(text: &str) -> Result<Node, crate::Error> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().expand_empty_elements = true;
    let mut open = vec![Node::default()];
    loop {
        match reader.read_event()? {
            Event::Start(tag) => {
                if open.len() > MAX_DEPTH {
                    return Err(crate::Error::msg("the model's file is nested too deep"));
                }
                open.push(Node::of(&tag));
            }
            Event::Text(text) => {
                if let Some(node) = open.last_mut() {
                    node.text.push_str(&text);
                }
            }
            Event::CData(text) => {
                if let Some(node) = open.last_mut() {
                    node.text.push_str(&text);
                }
            }
            Event::GeneralRef(reference) => {
                let known = crate::user_data::capabilities::reference_text(&reference);
                if let (Some(node), Some(known)) = (open.last_mut(), known) {
                    node.text.push_str(&known);
                }
            }
            event @ (Event::End(_) | Event::Eof) => {
                let ended = matches!(event, Event::Eof);
                // Cut short: what is open is closed.
                while open.len() > 1 {
                    let node = open.pop().unwrap_or_default();
                    if let Some(parent) = open.last_mut() {
                        parent.children.push(node);
                    }
                    if !ended {
                        break;
                    }
                }
                if ended {
                    let mut document = open.pop().unwrap_or_default();
                    if document.children.is_empty() {
                        return Err(crate::Error::msg("the model's file is empty"));
                    }
                    return Ok(document.children.swap_remove(0));
                }
            }
            _ => {}
        }
    }
}
