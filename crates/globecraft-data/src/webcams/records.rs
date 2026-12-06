//! Flat XML lists read as records: each `<record>` element's children, with their
//! attributes and text (Hong Kong's camera list, ARSO's stations).
use quick_xml::events::Event;

/// One child element of a record.
#[derive(Debug, Default)]
pub(super) struct Child {
    pub(super) name: String,
    pub(super) attributes: Vec<(String, String)>,
    pub(super) text: String,
}

impl Child {
    pub(super) fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// The records' children, in order.
pub(super) type Record = Vec<Child>;

/// The text of a record's first child named `name`.
pub(super) fn text<'a>(record: &'a Record, name: &str) -> Option<&'a str> {
    record
        .iter()
        .find(|child| child.name == name)
        .map(|child| child.text.as_str())
        .filter(|text| !text.is_empty())
}

/// Every `<{record}>` element's direct children.
pub(super) fn records(bytes: &[u8], record: &str) -> Result<Vec<Record>, crate::Error> {
    let mut reader = quick_xml::Reader::from_reader(bytes);
    let mut buffer = Vec::new();
    let mut records = Vec::new();
    let mut current: Option<Record> = None;
    // Elements open inside the record (1: a direct child).
    let mut depth = 0usize;
    loop {
        match reader.read_event_into(&mut buffer)? {
            Event::Start(element) if current.is_none() => {
                if element.local_name().as_ref() == record {
                    current = Some(Vec::new());
                    depth = 0;
                }
            }
            Event::Start(element) => {
                depth += 1;
                if depth == 1
                    && let Some(children) = &mut current
                {
                    children.push(Child {
                        name: element.local_name().as_ref().to_owned(),
                        attributes: element
                            .attributes()
                            .flatten()
                            .map(|attribute| {
                                (
                                    attribute.key.local_name().as_ref().to_owned(),
                                    attribute.value.trim().to_owned(),
                                )
                            })
                            .collect(),
                        text: String::new(),
                    });
                }
            }
            Event::Text(text) if depth == 1 => {
                if let Some(child) = current.as_mut().and_then(|children| children.last_mut()) {
                    child.text.push_str(text.xml10_content().trim());
                }
            }
            Event::End(element) if current.is_some() => {
                if depth == 0 {
                    if element.local_name().as_ref() == record {
                        records.extend(current.take());
                    }
                } else {
                    depth -= 1;
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    Ok(records)
}

/// A record read whole: its attributes, and the text of every element inside it at
/// any depth, by element name, in order.
#[derive(Debug, Default)]
pub(super) struct Deep {
    pub(super) attributes: Vec<(String, String)>,
    pub(super) texts: Vec<(String, String)>,
}

impl Deep {
    /// The first text inside an element named `name`.
    pub(super) fn first(&self, name: &str) -> Option<&str> {
        self.texts
            .iter()
            .find(|(element, text)| element == name && !text.is_empty())
            .map(|(_, text)| text.as_str())
    }
}

/// Every `<{record}>` element, read whole (DATEX II's nested records).
pub(super) fn deep_records(bytes: &[u8], record: &str) -> Result<Vec<Deep>, crate::Error> {
    let mut reader = quick_xml::Reader::from_reader(bytes);
    let mut buffer = Vec::new();
    let mut records = Vec::new();
    let mut current: Option<Deep> = None;
    // The elements open inside the record, innermost last.
    let mut open: Vec<String> = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer)? {
            Event::Start(element) => {
                let name = element.local_name().as_ref().to_owned();
                if current.is_none() {
                    if name == record {
                        current = Some(Deep {
                            attributes: element
                                .attributes()
                                .flatten()
                                .map(|attribute| {
                                    (
                                        attribute.key.local_name().as_ref().to_owned(),
                                        attribute.value.trim().to_owned(),
                                    )
                                })
                                .collect(),
                            texts: Vec::new(),
                        });
                        open.clear();
                    }
                } else {
                    open.push(name);
                }
            }
            Event::Text(text) => {
                if let (Some(deep), Some(element)) = (current.as_mut(), open.last()) {
                    let text = text.xml10_content();
                    let text = text.trim();
                    if !text.is_empty() {
                        deep.texts.push((element.clone(), text.to_owned()));
                    }
                }
            }
            Event::End(element) if current.is_some() => {
                if open.pop().is_none() && element.local_name().as_ref() == record {
                    records.extend(current.take());
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_hold_their_childrens_text_and_attributes() {
        let found = records(
            br#"<list><item><key>A1</key><nested><deep>x</deep></nested>
                <cam view-direction="nw">a_nw.jpg</cam><cam view-direction="s">a_s.jpg</cam></item>
                <item><key>B2</key></item></list>"#,
            "item",
        )
        .unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(text(&found[0], "key"), Some("A1"));
        let cams: Vec<_> = found[0].iter().filter(|c| c.name == "cam").collect();
        assert_eq!(cams[1].attribute("view-direction"), Some("s"));
        assert_eq!(cams[1].text, "a_s.jpg");
        assert_eq!(text(&found[1], "key"), Some("B2"));
    }

    #[test]
    fn deep_records_hold_every_text_inside() {
        let found = deep_records(
            br#"<list><rec id="7"><a><b><latitude>59.9</latitude></b></a><url>x.jpg</url></rec></list>"#,
            "rec",
        )
        .unwrap();
        assert_eq!(found[0].attributes[0], ("id".to_owned(), "7".to_owned()));
        assert_eq!(found[0].first("latitude"), Some("59.9"));
        assert_eq!(found[0].first("url"), Some("x.jpg"));
    }
}
