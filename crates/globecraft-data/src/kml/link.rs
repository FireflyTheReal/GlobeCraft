//! Network links (E6) as KML `NetworkLink`: a name, whether it shows, and its `Link`
//! (or the older `Url`) with `href`, `refreshMode` and `refreshInterval`, and the
//! view-based `viewRefreshMode` `onStop` with `viewRefreshTime` and `viewFormat`.
//! GeoRust's `kml` keeps them as plain elements (local names). The other view modes
//! (`onRequest`, `onRegion`) load once.
use ::kml::types::Element;
use globecraft_core::placemark::{NetworkLink, ViewRefresh};

/// The shortest refresh kept (seconds): a server asking for less is asked every this.
pub const MIN_REFRESH_SECS: f64 = 5.0;
/// A view-based link's wait after the view stops when it gives none, and the
/// shortest kept (seconds).
const DEFAULT_VIEW_REFRESH_SECS: f64 = 4.0;
const MIN_VIEW_REFRESH_SECS: f64 = 1.0;

fn text(name: &str, content: String) -> Element {
    Element {
        name: name.into(),
        content: Some(content),
        ..Default::default()
    }
}

pub(super) fn encode(name: &str, description: &str, visible: bool, link: &NetworkLink) -> Element {
    let mut inside = vec![text("href", link.href.clone())];
    if let Some(secs) = link.refresh_secs {
        inside.push(text("refreshMode", "onInterval".into()));
        inside.push(text("refreshInterval", secs.to_string()));
    }
    if let Some(view) = &link.view {
        inside.push(text("viewRefreshMode", "onStop".into()));
        inside.push(text("viewRefreshTime", view.delay_secs.to_string()));
        inside.push(text("viewFormat", view.format.clone()));
    }
    Element {
        name: "NetworkLink".into(),
        children: vec![
            text("name", name.to_owned()),
            text("description", description.to_owned()),
            text("visibility", if visible { "1" } else { "0" }.into()),
            Element {
                name: "Link".into(),
                children: inside,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn content<'a>(element: &'a Element, name: &str) -> Option<&'a str> {
    let child = element.children.iter().find(|child| child.name == name)?;
    child.content.as_deref().map(str::trim)
}

/// A `NetworkLink` read back: its name, description, whether it shows, and the link.
pub(super) fn decode(
    element: &Element,
    fallback_name: &str,
) -> Result<(String, String, bool, NetworkLink), crate::Error> {
    let link = element
        .children
        .iter()
        .find(|child| child.name == "Link" || child.name == "Url")
        .ok_or_else(|| crate::Error::msg("NetworkLink without Link"))?;
    let href = content(link, "href")
        .filter(|href| !href.is_empty())
        .ok_or_else(|| crate::Error::msg("NetworkLink without href"))?;
    let refresh_secs = (content(link, "refreshMode") == Some("onInterval"))
        .then(|| content(link, "refreshInterval")?.parse::<f64>().ok())
        .flatten()
        .filter(|secs| secs.is_finite() && *secs > 0.0)
        .map(|secs| secs.max(MIN_REFRESH_SECS));
    let view = (content(link, "viewRefreshMode") == Some("onStop")).then(|| ViewRefresh {
        delay_secs: content(link, "viewRefreshTime")
            .and_then(|secs| secs.parse::<f64>().ok())
            .filter(|secs| secs.is_finite())
            .unwrap_or(DEFAULT_VIEW_REFRESH_SECS)
            .max(MIN_VIEW_REFRESH_SECS),
        // An empty `viewFormat` asks for no parameters.
        format: link
            .children
            .iter()
            .find(|child| child.name == "viewFormat")
            .map_or(ViewRefresh::DEFAULT_FORMAT.into(), |format| {
                format
                    .content
                    .as_deref()
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            }),
    });
    let name = content(element, "name")
        .filter(|name| !name.is_empty())
        .unwrap_or(fallback_name);
    Ok((
        name.to_owned(),
        content(element, "description")
            .unwrap_or_default()
            .to_owned(),
        !matches!(content(element, "visibility"), Some("0" | "false")),
        NetworkLink {
            href: href.to_owned(),
            refresh_secs,
            view,
        },
    ))
}

#[cfg(test)]
mod tests {
    use crate::kml::{load_kml, parse_tree, save_kml};
    use globecraft_core::{
        language::Lang,
        placemark::{NetworkLink, PlaceItem, PlaceNode, Places, ViewRefresh},
    };

    fn links(places: &Places) -> Vec<(String, bool, NetworkLink)> {
        let mut found = Vec::new();
        places.walk(|_, node| {
            if let PlaceItem::Folder {
                name,
                link: Some(link),
                ..
            } = &node.item
            {
                found.push((name.clone(), node.visible, link.clone()));
            }
        });
        found
    }

    #[test]
    fn google_earths_network_links_are_read() {
        let xml = r#"<kml><Document>
          <NetworkLink><name>Quakes</name><Link><href>https://example.org/q.kml</href>
            <refreshMode>onInterval</refreshMode><refreshInterval>300</refreshInterval></Link></NetworkLink>
          <NetworkLink><visibility>0</visibility><Url><href>https://example.org/old.kmz</href></Url></NetworkLink>
          <NetworkLink><Link><href>https://example.org/fast.kml</href>
            <refreshMode>onInterval</refreshMode><refreshInterval>0.5</refreshInterval></Link></NetworkLink>
          <NetworkLink><Link><href>https://example.org/view</href>
            <viewRefreshMode>onStop</viewRefreshMode></Link></NetworkLink>
          <NetworkLink><Link><href>https://example.org/plain</href><viewRefreshMode>onStop</viewRefreshMode>
            <viewRefreshTime>0</viewRefreshTime><viewFormat/></Link></NetworkLink>
          <NetworkLink><Link><href>https://example.org/region</href>
            <viewRefreshMode>onRegion</viewRefreshMode></Link></NetworkLink>
        </Document></kml>"#;
        let read = links(&parse_tree(xml, Lang::En).unwrap());
        assert_eq!(read.len(), 6);
        let view = read[3].2.view.as_ref().unwrap();
        assert_eq!(view.delay_secs, super::DEFAULT_VIEW_REFRESH_SECS);
        assert_eq!(view.format, ViewRefresh::DEFAULT_FORMAT);
        let view = read[4].2.view.as_ref().unwrap();
        assert_eq!(
            (view.delay_secs, view.format.as_str()),
            (super::MIN_VIEW_REFRESH_SECS, "")
        );
        assert!(read[5].2.view.is_none() && read[0].2.view.is_none());
        assert_eq!((read[0].0.as_str(), read[0].1), ("Quakes", true));
        assert_eq!(read[0].2.refresh_secs, Some(300.0));
        assert_eq!(read[1].2.href, "https://example.org/old.kmz");
        assert_eq!((read[1].1, read[1].2.refresh_secs), (false, None));
        assert_eq!(read[2].2.refresh_secs, Some(super::MIN_REFRESH_SECS));
    }

    #[test]
    fn a_link_is_saved_without_what_it_loaded() {
        let dir = std::env::temp_dir().join(format!("globecraft-link-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("places.kml");
        let file = file.to_str().unwrap();
        let mut node = PlaceNode::link(
            "Feed".into(),
            String::new(),
            NetworkLink {
                href: "feed.kml".into(),
                refresh_secs: Some(60.0),
                view: Some(ViewRefresh {
                    delay_secs: 2.0,
                    format: "b=[bboxWest]".into(),
                }),
            },
        );
        if let PlaceItem::Folder { children, .. } = &mut node.item {
            children.push(PlaceNode::folder(
                "Loaded".into(),
                String::new(),
                false,
                vec![],
            ));
        }
        save_kml(file, &Places { roots: vec![node] }).unwrap();
        let text = std::fs::read_to_string(file).unwrap();
        let back = links(&load_kml(file, Lang::En).unwrap());
        std::fs::remove_file(file).unwrap();
        assert!(!text.contains("Loaded"), "{text}");
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].2.refresh_secs, Some(60.0));
        assert_eq!(
            back[0].2.view,
            Some(ViewRefresh {
                delay_secs: 2.0,
                format: "b=[bboxWest]".into(),
            })
        );
        assert_eq!(back[0].2.href, dir.join("feed.kml").to_string_lossy());
    }
}
