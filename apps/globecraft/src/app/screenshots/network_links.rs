//! Network links (E6).
use super::*;
use globecraft_core::placemark::PlaceItem;

/// A link to a KML file loads its places, takes the file's new places when refreshed,
/// is saved without them, and does not count as a change when it loads. Manual.
#[test]
#[ignore = "manual: runs the app offscreen; see the module documentation"]
fn network_links_load_and_refresh() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let feed = dir.join("e6-feed.kml");
    let write_feed = |name: &str, lon: f64| {
        std::fs::write(
            &feed,
            format!(
                "<kml><Document><name>Feed</name><Placemark><name>{name}</name>\
                 <Point><coordinates>{lon},47</coordinates></Point></Placemark></Document></kml>"
            ),
        )
        .unwrap();
    };
    write_feed("First", 8.0);
    let mut settings = Settings::default();
    settings.appearance.theme = ThemePreference::Light;
    settings.kml_dir = dir.to_string_lossy().into_owned();
    let mut h = harness_with(settings);
    settle(&mut h, 2.0);
    let markers = |app: &App| -> Vec<String> {
        app.places
            .items
            .markers(true)
            .map(|pm| pm.name.clone())
            .collect()
    };
    let wait_for = |h: &mut Harness<'_, App>, name: &str| {
        for _ in 0..50 {
            h.step();
            if markers(h.state()).iter().any(|n| n == name) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("{name} never loaded: {:?}", markers(h.state()));
    };
    h.state_mut()
        .run(
            "places.addLink",
            json!({"url": feed.to_string_lossy(), "name": "Feed link", "refresh_secs": 3600}),
        )
        .unwrap();
    // Saved with the link alone, so what it loads is the only difference after.
    h.state_mut().places.saved = h.state().places.items.clone();
    wait_for(&mut h, "First");
    assert!(!h.state().places.unsaved(), "a link's load is no change");

    write_feed("Second", 9.0);
    h.state_mut()
        .run("places.refreshLink", Value::Null)
        .unwrap();
    wait_for(&mut h, "Second");
    assert_eq!(markers(h.state()), ["Second"]);
    settle(&mut h, 1.0);
    save(&mut h, &dir, "e6-network-link");

    let file = dir.join("e6-places.kml");
    globecraft_data::kml::save_kml(file.to_str().unwrap(), &h.state().places.items).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("<NetworkLink>") && !text.contains("Second"),
        "{text}"
    );
    let back = globecraft_data::kml::load_kml(file.to_str().unwrap(), h.state().lang).unwrap();
    let mut links = 0;
    back.walk(|_, node| {
        if let PlaceItem::Folder {
            link: Some(link), ..
        } = &node.item
        {
            links += 1;
            assert_eq!(link.refresh_secs, Some(3600.0));
        }
    });
    assert_eq!(links, 1);

    // Without an address, the dialog.
    h.state_mut().run("places.addLink", Value::Null).unwrap();
    settle(&mut h, 0.5);
    assert!(h.state().places.links.draft.is_some());
    save(&mut h, &dir, "e6-network-link-dialog");
}
