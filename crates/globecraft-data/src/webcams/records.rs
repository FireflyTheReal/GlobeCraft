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
}
