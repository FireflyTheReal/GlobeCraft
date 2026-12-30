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
    h.state_mut().places.links.draft = None;

    // A view-based link (a local server answering with a placemark at the middle of
    // the box asked): asked for the view's box, and again once the view rests.
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/view.kml", server.local_addr().unwrap());
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let seen = asked.clone();
    std::thread::spawn(move || {
        use std::io::{BufRead, Write};
        for stream in server.incoming().flatten() {
            let mut reader = std::io::BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let path = line.split(' ').nth(1).unwrap_or_default().to_owned();
            let bbox: Vec<f64> = path
                .split("BBOX=")
                .nth(1)
                .unwrap_or("0,0,0,0")
                .split(',')
                .filter_map(|n| n.parse().ok())
                .collect();
            let (lon, lat) = ((bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0);
            seen.lock().unwrap().push(path);
            let body = format!(
                "<kml><Placemark><name>View {lon:.0}</name>\
                 <Point><coordinates>{lon},{lat}</coordinates></Point></Placemark></kml>"
            );
            let _ = write!(
                &stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let app = h.state_mut();
    app.run(
        "camera.set",
        json!({"lat": 46.5, "lon": 8.0, "altitude_km": 300.0, "tilt_deg": 0.0, "heading_deg": 0.0}),
    )
    .unwrap();
    app.places.items.insert(
        None,
        globecraft_core::placemark::PlaceNode::link(
            "View link".into(),
            String::new(),
            globecraft_core::placemark::NetworkLink {
                href: url,
                refresh_secs: None,
                view: Some(globecraft_core::placemark::ViewRefresh {
                    delay_secs: 1.0,
                    format: globecraft_core::placemark::ViewRefresh::DEFAULT_FORMAT.into(),
                }),
            },
        ),
    );
    settle(&mut h, 1.0);
    wait_for(&mut h, "View 8");
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 40.0, "lon": -3.7, "altitude_km": 300.0, "tilt_deg": 0.0, "heading_deg": 0.0}),
        )
        .unwrap();
    settle(&mut h, 2.0);
    wait_for(&mut h, "View -4");
    let asked = asked.lock().unwrap().clone();
    assert!(
        asked.iter().all(|path| path.contains("?BBOX=")),
        "{asked:?}"
    );
    // Asked once per view the camera rested at, not on every frame of the move.
    assert!(asked.len() <= 3, "{asked:?}");
}

/// Google Earth's places are opened as a copy, and what is not read is told by name
/// (`65-taken-over`).
#[test]
fn places_of_google_earth_are_taken_over_as_a_copy() {
    let folder = std::env::temp_dir().join(format!("gc-taken-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let from = folder.join("myplaces.kml");
    let entry =
        |name: &str, inside: &str| format!("<Placemark><name>{name}</name>{inside}</Placemark>");
    let text = format!(
        "<kml><Document><name>My Places</name>{}{}{}{}<ScreenOverlay><name>Compass rose</name></ScreenOverlay></Document></kml>",
        entry(
            "Jena",
            "<Point><coordinates>11.586,50.927</coordinates></Point>"
        ),
        entry(
            "Weimar",
            "<Point><coordinates>11.329,50.979</coordinates></Point>"
        ),
        entry(
            "Way to Weimar",
            "<LineString><coordinates>11.586,50.927 11.329,50.979</coordinates></LineString>"
        ),
        entry(
            "Town church",
            "<Model><Link><href>church.dae</href></Link></Model>"
        ),
    );
    std::fs::write(&from, &text).expect("a file");
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.settings.kml_dir = folder.join("Documents").to_string_lossy().into_owned();
    app.take_over(&from).expect("taken over");
    for _ in 0..200 {
        if h.state().windows.taken_over.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        h.step();
    }
    let app = h.state();
    assert!(app.windows.taken_over.is_some());
    assert_eq!(
        (
            app.places.items.len(),
            app.places.items.paths(false).count()
        ),
        (2, 1)
    );
    // Saving goes to the copy, never into Google Earth's own file.
    assert!(
        app.places
            .kml_path
            .ends_with("My Places from Google Earth.kml")
    );
    settle(&mut h, 0.5);
    if let Ok(dir) = std::env::var("GLOBECRAFT_SHOTS") {
        save(&mut h, std::path::Path::new(&dir), "65-taken-over");
    }
    assert_eq!(std::fs::read_to_string(&from).expect("still there"), text);
    std::fs::remove_dir_all(folder).expect("removed");
}
