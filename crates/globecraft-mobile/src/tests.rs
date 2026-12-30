use super::*;

pub(crate) fn globe() -> Globe {
    let dir = std::env::temp_dir().join(format!("globecraft-mobile-test-{}", std::process::id()));
    let mut globe = Globe::new(dir, 4 << 30, "en").expect("start the globe");
    globe.set_size(400, 300, 2.0);
    globe
}

/// Gestures move the camera the way the desktop's mouse does, in points.
#[test]
fn gestures_move_the_camera() {
    let mut g = globe();
    let start = g.cam;
    g.pinch(2.0, 100.0, 75.0);
    assert!(
        g.cam.alt < start.alt * 0.6,
        "pinching out comes closer: {}",
        g.cam.alt
    );
    let before = g.cam;
    g.pan(50.0, 0.0);
    assert!(
        g.cam.lon < before.lon,
        "dragging right brings the west into view"
    );
    g.rotate(30.0);
    assert!((g.cam.heading - 330.0).abs() < 1e-6 || (g.cam.heading + 30.0).abs() < 1e-6);
    g.tilt(20.0);
    assert!(g.cam.view_tilt() > 0.0);
    // Nonsense from a host is ignored.
    let alt = g.cam.alt;
    g.pinch(f32::NAN, 0.0, 0.0);
    g.pinch(0.0, 0.0, 0.0);
    assert_eq!(g.cam.alt, alt);
}

/// A frame of the requested size arrives without network (tiles missing): the host can
/// show something at once, then sharper frames as tiles land. Motion frames are half size.
#[test]
fn frames_arrive_at_full_and_motion_size() {
    let mut g = globe();
    g.call(
        "set_layers",
        r#"{"relief":false,"borders":false,"labels":false}"#,
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    while !g.tick() {
        assert!(Instant::now() < deadline, "no frame");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!((g.frame().width, g.frame().height), (400, 300));
    assert_eq!(g.frame().pixels.len(), 400 * 300 * 4);
    loop {
        assert!(Instant::now() < deadline, "no motion frame");
        // The finger goes on: a busy computer may draw the first one only after a single
        // short drag has settled.
        g.pan(1.0, 0.0);
        if g.tick() && g.frame().width == 200 {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(g.frame().height, 150);
    // Once the gesture settles, a full-size frame follows.
    loop {
        assert!(Instant::now() < deadline, "no full frame after the gesture");
        if g.tick() && g.frame().width == 400 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(g.stats().contains("400×300"), "{}", g.stats());
}

fn first_frame(g: &mut Globe) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !g.tick() {
        assert!(Instant::now() < deadline, "no frame");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The bundled borders and names reach a frame as host geometry without network.
#[test]
fn borders_and_names_arrive_with_frames() {
    let mut g = globe();
    g.call("set_layers", r#"{"relief":false}"#);
    // Europe from 12,000 km: country lines and names.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        assert!(Instant::now() < deadline, "no overlays");
        if g.tick() && !g.overlays().lines.is_empty() && !g.overlays().labels.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let lines = &g.overlays().lines;
    assert_eq!(lines.len() % 5, 0);
    let labels: serde_json::Value = serde_json::from_str(&g.call("labels", "").unwrap()).unwrap();
    assert!(labels.as_array().is_some_and(|l| !l.is_empty()), "{labels}");
    // Turned off, the next frame has none.
    g.call("set_layers", r#"{"borders":false,"labels":false}"#);
    loop {
        assert!(Instant::now() < deadline, "overlays stayed");
        if g.tick() && g.overlays().lines.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// While the globe moves, what lies over a frame is where that frame's camera has it.
#[test]
fn a_frame_and_what_lies_over_it_arrive_as_one() {
    let mut g = globe();
    g.call(
        "set_layers",
        r#"{"relief":false,"borders":false,"labels":false,"stars":false}"#,
    );
    g.call("set_pin", r#"{"lat":48.1,"lon":10.1}"#);
    first_frame(&mut g);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut places = std::collections::BTreeSet::new();
    while places.len() < 5 {
        assert!(Instant::now() < deadline, "only {} frames", places.len());
        g.pan(3.0, 1.0);
        if g.tick() {
            let markers: serde_json::Value =
                serde_json::from_str(&g.call("markers", "").unwrap()).unwrap();
            let pin = markers
                .as_array()
                .unwrap()
                .iter()
                .find(|marker| marker["k"] == "pin")
                .expect("the pin is drawn");
            let (x, y) = g.project(48.1, 10.1).unwrap();
            let far = (pin["x"].as_f64().unwrap() - f64::from(x))
                .hypot(pin["y"].as_f64().unwrap() - f64::from(y));
            assert!(far < 0.01, "{far} points beside the frame's own place");
            places.insert((x * 10.0) as i32);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Calls from the hosts: layers, flights, markers, picking, links and bad input.
#[test]
fn calls_answer_the_hosts() {
    let mut g = globe();
    g.call(
        "set_layers",
        r#"{"relief":false,"borders":false,"labels":false}"#,
    );
    let layers: serde_json::Value = serde_json::from_str(&g.call("layers", "").unwrap()).unwrap();
    assert_eq!(layers["relief"], false);
    assert_eq!(layers["basemap"], "satellite");
    assert!(g.call("basemaps", "").unwrap().contains("satellite"));
    assert!(g.call("nonsense", "{").is_none());
    first_frame(&mut g);
    // The view's centre (in points: 400 × 300 pixels at 2 per point) is picked.
    let pick: serde_json::Value =
        serde_json::from_str(&g.call("pick", r#"{"x":100,"y":75}"#).unwrap()).unwrap();
    assert!((pick["lat"].as_f64().unwrap() - 48.0).abs() < 1.0, "{pick}");
    // A location and a pin show as markers once a frame of the new view is shown.
    g.call("set_location", r#"{"lat":48.1,"lon":10.1,"accuracy":30}"#);
    g.call("fly_to", r#"{"lat":48.2,"lon":10.2,"alt":500}"#);
    let deadline = Instant::now() + Duration::from_secs(20);
    while g.busy() {
        assert!(Instant::now() < deadline, "flight did not end");
        g.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!((g.cam.alt - 500.0).abs() < 1.0, "{}", g.cam.alt);
    let markers = g.call("markers", "").unwrap();
    assert!(
        markers.contains("\"me\"") && markers.contains("\"pin\""),
        "{markers}"
    );
    // A shared view opens again.
    let link = g.share_text();
    let link = link.lines().last().unwrap().to_owned();
    g.fly_to(0.0, 0.0, 10_000.0);
    let opened: serde_json::Value = serde_json::from_str(
        &g.call(
            "open_link",
            &serde_json::json!({ "text": link }).to_string(),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(opened["ok"], true);
    // At once: the app begins anew where it was.
    g.fly_to(0.0, 0.0, 10_000.0);
    g.call(
        "open_link",
        &serde_json::json!({ "text": link, "at_once": true }).to_string(),
    );
    assert!(g.flight.is_none() && (g.cam.lat - 48.2).abs() < 0.01);
    // Standing still, looking level to the right; then down onto the same spot.
    let stood = g.cam;
    let camera = |g: &mut Globe| -> serde_json::Value {
        serde_json::from_str(&g.call("camera", "").unwrap()).unwrap()
    };
    g.call("look_around", r#"{"heading":10,"pitch":5}"#);
    std::thread::sleep(Duration::from_millis(700));
    g.call("look_around", r#"{"heading":100,"pitch":95}"#);
    // Its lean is told at the ground it leans over, which curves away.
    assert!(g.cam.look_up > 0.0 && g.cam.view_tilt() > 95.0);
    let height = camera(&mut g)["alt"].as_f64().unwrap();
    assert!((height - stood.alt).abs() < 1.0, "{height}");
    g.tick();
    assert!(g.looking_from_km().is_some());
    // Tilted onto its right side it sees the same, turned the other way on its screen:
    // the horizon stays level, and what is above it runs to the screen's left.
    let level = g.ground.basis(&g.cam, g.aspect());
    g.call("look_around", r#"{"heading":100,"pitch":95,"roll":90}"#);
    assert_eq!(g.roll_deg, 90.0);
    let (rolled, rect) = (level.rolled(g.roll_deg), g.rect());
    assert!((rolled.dir(0.0, 0.0) - level.dir(0.0, 0.0)).length() < 1e-12);
    let above = level.c + level.dir(0.0, 0.1);
    let (straight, turned) = (
        level.project_above(above, rect),
        rolled.project_above(above, rect),
    );
    let (straight, turned) = (straight.unwrap(), turned.unwrap());
    let middle = rect.center();
    assert!(straight.y < middle.y - 1.0 && (straight.x - middle.x).abs() < 0.01);
    assert!(turned.x < middle.x - 1.0 && (turned.y - middle.y).abs() < 0.01);
    // A drag to the left is one up over the level ground.
    let drag = g.levelled(vec2(-10.0, 0.0));
    assert!(drag.x.abs() < 1e-3 && (drag.y + 10.0).abs() < 1e-3);
    g.north_up();
    assert!(g.looking_from_km().is_none());
    while g.busy() && (g.flight.is_some() || g.levelling()) {
        g.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    let off = (g.cam.lat - stood.lat).hypot(g.cam.lon - stood.lon);
    assert!(off < 1e-3 && g.cam.look_up == 0.0, "{:?}", g.cam);
    assert_eq!(g.roll_deg, 0.0);
    // Nonsense numbers are ignored.
    g.call("look_around", r#"{"heading":"far"}"#);
    g.call("look", r#"{"heading":"north"}"#);
    g.set_time_offset(f64::NAN);
    g.set_motion_quality(9.0);
    assert_eq!(g.motion_scale, 1.0);
}

/// "View from here" looks level from the place, turned by a finger, raised by two; left, the
/// globe is seen as before.
#[test]
fn a_place_is_stood_on_and_looked_around_from() {
    let mut g = globe();
    g.call(
        "set_layers",
        r#"{"relief":false,"borders":false,"labels":false}"#,
    );
    g.set_size(1_000, 2_000, 2.0);
    g.fly_to(46.0, 8.0, 40.0);
    while g.flight.is_some() {
        g.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    let before = g.cam;
    assert!(!g.stands() && !g.drag_stand(1.0, 1.0));
    assert_eq!(
        g.call("stand", r#"{"lat":46.2,"lon":8.3}"#).unwrap(),
        r#"{"ok":true}"#
    );
    assert!(g.stands() && g.layers.relief);
    let eye = |g: &Globe| {
        let basis = g.ground.basis(&g.cam, g.aspect());
        EarthModel::default().geometry().coordinates(basis.c)
    };
    let near = |g: &Globe| {
        let (lat, lon) = eye(g);
        (lat - 46.2).hypot(lon - 8.3) < 1e-4
    };
    assert!(
        near(&g) && (80.0..90.0).contains(&g.cam.view_tilt()),
        "{:?}",
        g.cam
    );
    // Dragged to the left it looks to the right, from the same place.
    let heading = g.cam.heading;
    g.pan(-100.0, 0.0);
    g.tick();
    let turned = globecraft_core::math::wrap_lon(g.cam.heading - heading);
    assert!(turned > 3.0 && turned < 20.0 && near(&g), "{turned}");
    // Down with the land: up into the sky.
    g.pan(0.0, 400.0);
    assert!(g.cam.view_tilt() > 95.0 && near(&g), "{:?}", g.cam);
    // Two fingers together raise the eye.
    let height = g.looking_from_km().unwrap();
    g.pinch(0.5, 100.0, 100.0);
    assert!((g.looking_from_km().unwrap() / height - 2.0).abs() < 0.01 && near(&g));
    // The phone may turn it, and is put away.
    g.call("look_around", r#"{"heading":120,"pitch":90}"#);
    g.call("look_end", "");
    g.tick();
    assert!(g.stands() && near(&g));
    g.call("stand_end", "");
    while g.flight.is_some() {
        g.tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!g.stands() && !g.layers.relief);
    let off = (g.cam.lat - before.lat).hypot(g.cam.lon - before.lon);
    assert!(
        off < 1e-3 && (g.cam.alt / before.alt - 1.0).abs() < 0.01,
        "{:?}",
        g.cam
    );
    // A flight elsewhere leaves the place, too.
    assert!(g.stand_at(46.2, 8.3) && !g.stand_at(f64::NAN, 0.0));
    g.fly_to(10.0, 10.0, 500.0);
    g.tick();
    assert!(!g.stands() && !g.layers.relief);
}

/// A KML file's placemarks arrive as a message and as markers.
#[test]
fn kml_places_open() {
    let mut g = globe();
    g.call(
        "set_layers",
        r#"{"relief":false,"borders":false,"labels":false}"#,
    );
    let path = std::env::temp_dir().join(format!("globecraft-mobile-{}.kml", std::process::id()));
    std::fs::write(
        &path,
        r#"<?xml version="1.0"?><kml xmlns="http://www.opengis.net/kml/2.2"><Document>
<Placemark><name>Ulm</name><Point><coordinates>9.99,48.4,0</coordinates></Point></Placemark>
</Document></kml>"#,
    )
    .unwrap();
    g.call(
        "open_kml",
        &serde_json::json!({ "path": path.to_str().unwrap() }).to_string(),
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    let message = loop {
        assert!(Instant::now() < deadline, "no answer");
        g.tick();
        if let Some(message) = g.call("message", "") {
            break message;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(message.contains("Ulm"), "{message}");
    first_frame(&mut g);
    g.call("refresh", "");
    assert!(g.call("markers", "").unwrap().contains("Ulm"));
    // A missing file answers with its error.
    g.call("open_kml", r#"{"path":"/nonexistent/x.kml"}"#);
    let message = loop {
        assert!(Instant::now() < deadline, "no error");
        g.tick();
        if let Some(message) = g.call("message", "") {
            break message;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(message.contains("kml_error"), "{message}");
}

/// A half-size picture (the radar) lies over the whole frame, by its alpha.
#[test]
fn pictures_are_laid_over_the_frame_stretched() {
    let mut frame = [0, 0, 0, 255].repeat(4 * 2);
    // 2 × 1: opaque red on the left, clear on the right.
    let picture = [255, 0, 0, 255, 0, 255, 0, 0];
    lay_over(&mut frame, 4, 2, &picture, 2, 1);
    for y in 0..2 {
        assert_eq!(
            &frame[(y * 4) * 4..][..8],
            &[255, 0, 0, 255, 255, 0, 0, 255]
        );
        assert_eq!(
            &frame[(y * 4 + 2) * 4..][..8],
            &[0, 0, 0, 255, 0, 0, 0, 255]
        );
    }
}

/// The user's places are kept in the app's folder and read again at the next start.
#[test]
fn my_places_are_kept() {
    let dir = std::env::temp_dir().join(format!("globecraft-mobile-places-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("my-places.kml");
    let _ = std::fs::remove_file(&file);
    let mut g = Globe::new(dir.clone(), 0, "en").unwrap();
    g.call("save_place", r#"{"name":"Home","lat":52.52,"lon":13.4}"#);
    let list = g
        .call("save_place", r#"{"name":"","lat":48.1,"lon":11.6}"#)
        .unwrap();
    assert!(
        list.contains("Home") && list.contains("48.1000, 11.6000"),
        "{list}"
    );
    // Nonsense indexes remove nothing.
    assert_eq!(g.call("remove_place", r#"{"index":-1}"#).unwrap(), list);
    let left = g.call("remove_place", r#"{"index":1}"#).unwrap();
    assert!(left.contains("Home") && !left.contains("48.1"), "{left}");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !std::fs::read_to_string(&file)
        .is_ok_and(|kml| kml.contains("Home") && !kml.contains("48.1"))
    {
        assert!(Instant::now() < deadline, "not written");
        std::thread::sleep(Duration::from_millis(20));
    }
    let places = places::read_my_places(&dir);
    assert_eq!(places.len(), 1);
    assert_eq!(places[0].1.name, "Home");
}

/// The time's ruler is told where the Sun stands over the world shown and how fast it goes
/// round: once in 24 h 40 min over Mars, in a month over the Moon.
#[test]
fn the_ruler_knows_the_worlds_own_sun() {
    let mut g = Globe::new(std::env::temp_dir(), 0, "en").unwrap();
    assert!(
        g.sun_there().is_none(),
        "the Earth's the app reckons itself"
    );
    for (world, hours) in [("mars", 24.66), ("moon", 29.53 * 24.0)] {
        assert!(g.go_to_world(world));
        let [unix, lat, lon, hourly] = g.sun_there().unwrap();
        assert!(
            (-360.0 / hourly / hours - 1.0).abs() < 0.08,
            "{world}: {hourly}"
        );
        // Half a day on it stands where the numbers say.
        let (later_lat, later_lon) = g.subsolar(unix + 12.0 * 3_600.0);
        let off = (lon + 12.0 * hourly - later_lon + 180.0).rem_euclid(360.0) - 180.0;
        assert!(
            off.abs() < 0.5 && (later_lat - lat).abs() < 0.5,
            "{world}: {off}"
        );
    }
}

/// A place kept on Mars is kept there, shows there alone, and what is measured there is
/// as long as it is on Mars.
#[test]
fn places_and_measuring_belong_to_the_world_shown() {
    let dir = std::env::temp_dir().join(format!("globecraft-mobile-mars-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut g = Globe::new(dir.clone(), 0, "en").unwrap();
    let json = |text: Option<String>| -> serde_json::Value {
        serde_json::from_str(&text.unwrap()).unwrap()
    };
    let pole_to_pole = |g: &mut Globe| {
        g.measure_from(0.0, 0.0);
        g.ruler.add_point((0.0, 90.0), false);
        json(g.call("measure", ""))["km"].as_f64().unwrap()
    };
    let here = pole_to_pole(&mut g);
    assert!(g.go_to_world("mars"));
    let there = pole_to_pole(&mut g);
    assert!((there - 5_324.0).abs() < 15.0 && here > 10_000.0, "{there}");
    let list = json(g.call("save_place", r#"{"name":"Gale","lat":-4.6,"lon":137.4}"#));
    assert_eq!(
        (&list[0]["world"], &list[0]["there"]),
        (&"mars".into(), &"Mars".into())
    );
    assert_eq!(g.gather().places.len(), 1);
    assert!(g.go_to_world("earth"));
    assert!(g.gather().places.is_empty());
    let file = dir.join("my-places.kml");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !std::fs::read_to_string(&file).is_ok_and(|kml| kml.contains("Gale")) {
        assert!(Instant::now() < deadline, "not written");
        std::thread::sleep(Duration::from_millis(20));
    }
    let places = places::read_my_places(&dir);
    assert_eq!(places[0].0, globecraft_core::body::Body::Mars);
}

/// Measuring: taps add points, the distance and area follow, the ruler is drawn.
#[test]
fn measuring_takes_points_on_the_globe() {
    let mut g = globe();
    g.call(
        "set_layers",
        r#"{"relief":false,"borders":false,"labels":false,"stars":false}"#,
    );
    first_frame(&mut g);
    // Off the globe (a corner of the view from 12,000 km is space): nothing.
    let none: serde_json::Value =
        serde_json::from_str(&g.call("measure_add", r#"{"x":1,"y":1}"#).unwrap()).unwrap();
    assert_eq!(none["points"], 0);
    for (x, y) in [(90, 70), (110, 70), (110, 80)] {
        g.call("measure_add", &format!(r#"{{"x":{x},"y":{y}}}"#));
    }
    let open: serde_json::Value = serde_json::from_str(&g.call("measure", "").unwrap()).unwrap();
    assert_eq!(open["points"], 3);
    assert!(open["km"].as_f64().unwrap() > 100.0, "{open}");
    let closed: serde_json::Value =
        serde_json::from_str(&g.call("measure_close", r#"{"closed":true}"#).unwrap()).unwrap();
    assert!(closed["area_km2"].as_f64().unwrap() > 1000.0, "{closed}");
    g.call("refresh", "");
    let white = |g: &Globe| g.mesh().parts.iter().any(|part| part.colours.contains(&-1));
    assert!(white(&g), "the ruler's line and points");
    let cleared: serde_json::Value =
        serde_json::from_str(&g.call("measure_clear", "").unwrap()).unwrap();
    assert_eq!(cleared["points"], 0);
    g.call("refresh", "");
    assert!(!white(&g), "gone with it");
}

/// The catalogue switches live feeds and library layers; options and terrain answer.
#[test]
fn catalogue_options_and_terrain_answer() {
    let mut g = globe();
    let list: serde_json::Value = serde_json::from_str(&g.call("catalogue", "").unwrap()).unwrap();
    assert!(list.as_array().unwrap().len() > 20, "{list}");
    let ok: serde_json::Value = serde_json::from_str(
        &g.call("set_extra", r#"{"id":"lib:earthquakes","on":true}"#)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(ok["ok"], true);
    assert!(
        g.call("layers", "")
            .unwrap()
            .contains("U.S. Geological Survey")
    );
    let bad: serde_json::Value =
        serde_json::from_str(&g.call("set_extra", r#"{"id":"nope","on":true}"#).unwrap()).unwrap();
    assert_eq!(bad["ok"], false);
    let options: serde_json::Value = serde_json::from_str(
        &g.call("set_globe_options", r#"{"exaggeration":40,"grid":true}"#)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(options["exaggeration"], 5.0);
    assert_eq!(options["grid"], true);
    let sources = g.call("terrain_sources", "").unwrap();
    assert!(sources.contains("regional_ahn"), "{sources}");
    let unknown: serde_json::Value =
        serde_json::from_str(&g.call("set_terrain", r#"{"code":"nope"}"#).unwrap()).unwrap();
    assert_eq!(unknown["ok"], false);
    assert!(g.call("wayback", "").unwrap().contains("dates"));
}

/// A KML file's paths are drawn and its tours listed and played; unknown crafts are
/// not followed.
#[test]
fn kml_paths_and_tours_and_follow() {
    let mut g = globe();
    g.call(
        "set_layers",
        r#"{"relief":false,"borders":false,"labels":false,"stars":false}"#,
    );
    let path =
        std::env::temp_dir().join(format!("globecraft-mobile-tour-{}.kml", std::process::id()));
    std::fs::write(
        &path,
        r#"<?xml version="1.0"?><kml xmlns="http://www.opengis.net/kml/2.2" xmlns:gx="http://www.google.com/kml/ext/2.2"><Document>
<Placemark><name>Line</name><LineString><coordinates>9.0,48.0,0 11.0,48.5,0</coordinates></LineString></Placemark>
<gx:Tour><name>Hop</name><gx:Playlist>
<gx:FlyTo><gx:duration>1</gx:duration><LookAt><longitude>10</longitude><latitude>48</latitude><range>500000</range></LookAt></gx:FlyTo>
<gx:FlyTo><gx:duration>1</gx:duration><LookAt><longitude>11</longitude><latitude>48.5</latitude><range>300000</range></LookAt></gx:FlyTo>
</gx:Playlist></gx:Tour>
</Document></kml>"#,
    )
    .unwrap();
    g.call(
        "open_kml",
        &serde_json::json!({ "path": path.to_str().unwrap() }).to_string(),
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    let message = loop {
        assert!(Instant::now() < deadline, "no answer");
        g.tick();
        if let Some(message) = g.call("message", "") {
            break message;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(message.contains("Hop"), "{message}");
    first_frame(&mut g);
    g.call("refresh", "");
    assert!(!g.mesh().parts.is_empty(), "the line is drawn");
    let played: serde_json::Value =
        serde_json::from_str(&g.call("play_tour", r#"{"index":0}"#).unwrap()).unwrap();
    assert_eq!(played["ok"], true);
    assert!(g.busy());
    g.call("stop_tour", "");
    let follow: serde_json::Value =
        serde_json::from_str(&g.call("follow", r#"{"id":"plane:nothing"}"#).unwrap()).unwrap();
    assert_eq!(follow["ok"], false);
    assert!(g.call("satellite_passes", r#"{"norad":"1"}"#).is_none());
}

/// A viewshed is swept from a place and cleared; a line of sight colours the ruler's
/// first line; a KML ground overlay is read with its picture.
#[test]
fn viewshed_sight_and_ground_overlay() {
    let mut g = globe();
    g.call(
        "set_layers",
        r#"{"relief":false,"borders":false,"labels":false,"stars":false}"#,
    );
    first_frame(&mut g);
    g.call("viewshed", r#"{"lat":47.0,"lon":8.0}"#);
    let deadline = Instant::now() + Duration::from_secs(30);
    let state = loop {
        assert!(Instant::now() < deadline, "no viewshed");
        g.tick();
        if let Some(state) = g.call("viewshed_state", "") {
            break state;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(state.contains("seen_share"), "{state}");
    g.call("clear_viewshed", "");
    assert!(g.call("viewshed_state", "").is_none());

    g.call("measure_add", r#"{"x":100,"y":75}"#);
    g.call("measure_add", r#"{"x":104,"y":78}"#);
    g.call("sight", r#"{"on":true}"#);
    assert!(
        g.paths()
            .iter()
            .any(|path| [[60, 220, 90], [210, 40, 40]].contains(&path.colour)),
        "seen or hidden, the line has its colour"
    );

    let dir =
        std::env::temp_dir().join(format!("globecraft-mobile-overlay-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]))
        .save(dir.join("red.png"))
        .unwrap();
    let kml = dir.join("overlay.kml");
    std::fs::write(
        &kml,
        format!(
            r#"<?xml version="1.0"?><kml xmlns="http://www.opengis.net/kml/2.2"><Document>
<GroundOverlay><name>Red</name><Icon><href>{}</href></Icon>
<LatLonBox><north>48</north><south>46</south><east>9</east><west>7</west></LatLonBox></GroundOverlay>
</Document></kml>"#,
            dir.join("red.png").display()
        ),
    )
    .unwrap();
    g.call(
        "open_kml",
        &serde_json::json!({ "path": kml.to_str().unwrap() }).to_string(),
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    let message = loop {
        assert!(Instant::now() < deadline, "no answer");
        g.tick();
        if let Some(message) = g
            .call("message", "")
            .filter(|m| m.contains("places") || m.contains("kml_error"))
        {
            break message;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(
        g.ground_overlays.is_some(),
        "the overlay's picture is read: {message}"
    );
}

/// The live feeds are built into the phone library (the workspace turns them off by
/// default; without them aircraft, weather and clouds never ask for anything).
#[test]
fn live_feeds_are_on() {
    const { assert!(globecraft_data::live::ENABLED) };
}

/// A fling carries the globe on, slows and stops; a touch stops it at once.
#[test]
fn a_fling_coasts_and_stops() {
    let mut g = globe();
    let start = (g.cam.lat, g.cam.lon);
    g.call("fling", r#"{"vx":800,"vy":0,"zoom":0,"x":100,"y":75}"#);
    assert!(g.busy());
    g.tick();
    std::thread::sleep(Duration::from_millis(30));
    g.tick();
    assert!((g.cam.lon - start.1).abs() > 1e-6, "moved on");
    let deadline = Instant::now() + Duration::from_secs(5);
    while g.momentum.is_some() {
        assert!(Instant::now() < deadline, "never stopped");
        std::thread::sleep(Duration::from_millis(20));
        g.tick();
    }
    g.call("fling", r#"{"vx":0,"vy":0,"zoom":2,"x":100,"y":75}"#);
    assert!(g.momentum.is_some());
    g.call("stop_fling", "");
    assert!(g.momentum.is_none());
}

/// The Buildings layer goes on and off through the host's call, and is kept.
#[test]
fn the_buildings_layer_is_a_layer_switch() {
    let mut g = globe();
    assert!(!g.layers().buildings, "off at first: a large download");
    let answer: serde_json::Value =
        serde_json::from_str(&g.call("set_layers", r#"{"buildings":true}"#).unwrap()).unwrap();
    assert_eq!(answer["buildings"], true);
    assert!(g.layers().buildings);
    g.call("set_layers", r#"{"buildings":false}"#);
    assert!(!g.layers().buildings);
    // Trees on their own switch, off at first too.
    assert!(!g.layers().trees && !g.layers().three_d());
    let answer: serde_json::Value =
        serde_json::from_str(&g.call("set_layers", r#"{"trees":true}"#).unwrap()).unwrap();
    assert_eq!(answer["trees"], true);
    assert!(g.layers().three_d() && !g.layers().buildings);
}

/// Walking puts the eye down in the street, goes to a touched place, and leaves the
/// globe and its layers as they were.
#[test]
fn walking_goes_where_the_ground_is_touched() {
    let mut g = globe();
    g.call(
        "set_layers",
        r#"{"relief":false,"borders":false,"labels":false,"buildings":false}"#,
    );
    g.set_size(1_000, 2_000, 2.0);
    g.cam = Cam {
        lat: 48.0,
        lon: 11.0,
        heading: 0.0,
        alt: 1.0,
        tilt: 0.0,
        look_up: 0.0,
    };
    assert!(!g.walk_to(250.0, 700.0));
    assert_eq!(
        g.call("walk", r#"{"lat":48.0,"lon":11.0}"#).unwrap(),
        r#"{"ok":true}"#
    );
    assert!(g.stands() && g.walks() && g.layers.buildings);
    assert!((g.looking_from_km().unwrap() - 0.0017).abs() < 1e-6);
    // Pinched, one stays on the ground; dragged, one looks around.
    g.pinch(0.5, 250.0, 500.0);
    assert!((g.looking_from_km().unwrap() - 0.0017).abs() < 1e-6);
    // Below the middle of the screen lies the street ahead, once that view shows.
    let until = Instant::now() + Duration::from_secs(20);
    while !g.walk_to(250.0, 600.0) && Instant::now() < until {
        g.tick();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(g.walk_to(250.0, 600.0) && !g.walk_to(250.0, 10.0));
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(3) {
        g.tick();
        std::thread::sleep(Duration::from_millis(10));
    }
    let place = g.stand.as_ref().unwrap().walk.as_ref().unwrap().place();
    let north_m = (place.0 - 48.0) * globecraft_core::METERS_PER_DEGREE;
    assert!((5.0..40.0).contains(&north_m), "{north_m} m");
    assert!((place.1 - 11.0).abs() < 1e-6);
    g.call("stand_end", "");
    assert!(!g.walks() && !g.layers.buildings && !g.layers.relief);
}

/// Live pictures of a walk (`--ignored live_walk`), with and without relief, to
/// GLOBECRAFT_SHOTS.
#[test]
#[ignore = "asks public map services"]
fn live_walk_among_houses() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    for relief in [false, true] {
        let mut g = globe();
        g.set_size(1080, 2340, 2.0);
        g.call(
            "set_layers",
            &format!(r#"{{"borders":false,"labels":false,"relief":{relief},"trees":true}}"#),
        );
        let now = Globe::now_unix();
        let midday = (now / 86_400.0).floor() * 86_400.0 + 11.5 * 3_600.0;
        g.call("time_offset", &format!(r#"{{"secs":{}}}"#, midday - now));
        assert!(g.walk_at(48.5803, 7.7503));
        for part in ["start", "on"] {
            let until = Instant::now() + Duration::from_secs(40);
            while Instant::now() < until {
                g.tick();
                std::thread::sleep(Duration::from_millis(20));
            }
            let frame = g.frame();
            image::RgbaImage::from_raw(
                frame.width as u32,
                frame.height as u32,
                frame.pixels.to_vec(),
            )
            .unwrap()
            .save(dir.join(format!("walk-{relief}-{part}.png")))
            .unwrap();
            println!("{relief} {part}: {:?} over {} km", g.cam, g.ground.km);
            g.walk_to(270.0, 660.0);
        }
    }
}

/// Live check (`cargo test -p globecraft-mobile live_buildings -- --ignored
/// --nocapture`): the phone paints Delft's buildings into its frames. Writes the frame
/// with and without them to GLOBECRAFT_SHOTS (default `target/screenshots`).
#[test]
#[ignore = "asks public map services"]
fn live_buildings_are_painted_into_the_phone_s_frames() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    // (name, camera): the camera's height counts from the ground under the view.
    let places = [
        // Delft's old town, flat land at the sea's height, 3D BAG's models.
        ("delft", 52.0116, 4.3585, 200.0, 0.4),
        // Davos at 1,540 m, swissBUILDINGS3D: began inside the hill before the phone
        // followed the ground.
        ("davos", 46.7984, 9.8258, 60.0, 0.25),
    ];
    let only = std::env::var("GLOBECRAFT_SHOT_ONLY").unwrap_or_default();
    for (name, lat, lon, heading, alt) in places {
        if !name.contains(only.as_str()) {
            continue;
        }
        let mut g = globe();
        // A phone held upright, 2 points a pixel: 540 × 1170 points.
        g.set_size(1080, 2340, 2.0);
        g.cam = Cam {
            lat,
            lon,
            heading,
            alt,
            tilt: 60.0,
            look_up: 0.0,
        };
        g.call(
            "set_layers",
            r#"{"borders":false,"labels":false,"buildings":true,"trees":true}"#,
        );
        // Midday at both (11:30 UTC) of the day the test runs.
        let now = Globe::now_unix();
        let midday = (now / 86_400.0).floor() * 86_400.0 + 11.5 * 3_600.0;
        g.call("time_offset", &format!(r#"{{"secs":{}}}"#, midday - now));
        // Tiles, models and relief arrive over seconds: tick until a still frame has
        // held for a while with nothing new.
        let deadline = Instant::now() + Duration::from_secs(150);
        let mut last_new = Instant::now();
        while Instant::now() < deadline && last_new.elapsed() < Duration::from_secs(20) {
            if g.tick() {
                last_new = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let frame = g.frame();
        println!(
            "{name}: {}x{}, rendered in {} ms, ground {:.0} m",
            frame.width,
            frame.height,
            g.render_us.load(Ordering::Relaxed) / 1000,
            g.ground.km * 1000.0
        );
        image::RgbaImage::from_raw(
            frame.width as u32,
            frame.height as u32,
            frame.pixels.to_vec(),
        )
        .unwrap()
        .save(dir.join(format!("phone-{name}-buildings.png")))
        .unwrap();
        // Over the ground, not inside it: the picture is not one colour.
        let first = &frame.pixels[..4];
        let varied = frame.pixels.chunks_exact(4).filter(|p| p != &first).count();
        assert!(varied > frame.pixels.len() / 4 / 2, "{name}: a blank frame");
        // Moving, the buildings stay (the last still frame's, seen again): a moving
        // frame with them against one from the same place without them.
        let moving_frame = |g: &mut Globe, dx: f32| {
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                g.pan(dx, 0.0);
                if g.tick() && g.frame().width < 1080 {
                    let frame = g.frame();
                    return (frame.width, frame.height, frame.pixels.to_vec());
                }
                assert!(Instant::now() < deadline, "{name}: no moving frame");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let (width, height, with) = moving_frame(&mut g, 0.0);
        image::RgbaImage::from_raw(width as u32, height as u32, with.clone())
            .unwrap()
            .save(dir.join(format!("phone-{name}-buildings-moving.png")))
            .unwrap();
        g.call("set_layers", r#"{"buildings":false,"trees":false}"#);
        let (other_width, other_height, without) = moving_frame(&mut g, 0.0);
        // The two may be drawn at different sizes: compared in 32 × 64 cells.
        let cells = |pixels: &[u8], width: usize, height: usize| {
            let mut cells = vec![[0u64; 4]; 32 * 64];
            for (i, pixel) in pixels.chunks_exact(4).enumerate() {
                let (x, y) = (i % width * 32 / width, i / width * 64 / height);
                let cell = &mut cells[y * 32 + x];
                for k in 0..3 {
                    cell[k] += u64::from(pixel[k]);
                }
                cell[3] += 1;
            }
            cells
                .into_iter()
                .map(|c| [0, 1, 2].map(|k| c[k] / c[3].max(1)))
                .collect::<Vec<_>>()
        };
        let (a, b) = (
            cells(&with, width, height),
            cells(&without, other_width, other_height),
        );
        let differ = a
            .iter()
            .zip(&b)
            .filter(|(a, b)| (0..3).map(|k| a[k].abs_diff(b[k])).sum::<u64>() > 30)
            .count();
        println!("{name}: moving {width}x{height}, {differ} of 2048 cells show buildings");
        assert!(differ > 2048 / 20, "{name}: moving without buildings");
    }
}

/// A pinch let go while zooming glides on, closer, and does not move the map: zooming
/// about the middle of the view keeps the looked-at place (Julien, 11 Dec 2026).
#[test]
fn a_pinch_let_go_keeps_zooming_without_moving() {
    let mut g = globe();
    g.call("set_layers", r#"{"relief":false}"#);
    let (lat, lon, alt) = (g.cam.lat, g.cam.lon, g.cam.alt);
    let middle = (g.rect().center().x, g.rect().center().y);
    g.call(
        "fling",
        &format!(
            r#"{{"vx":0,"vy":0,"zoom":3.0,"x":{},"y":{}}}"#,
            middle.0, middle.1
        ),
    );
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(10));
        g.tick();
    }
    assert!(
        g.cam.alt < alt * 0.8,
        "it zoomed on: {} from {alt}",
        g.cam.alt
    );
    assert!((g.cam.lat - lat).abs() < 1e-6 && (g.cam.lon - lon).abs() < 1e-6);
}

/// Live check (`cargo test -p globecraft-mobile live_ship -- --ignored --nocapture`): a
/// ship under way off the Netherlands is picked, and its card and voyage arrive.
#[test]
#[ignore = "asks the public ship network"]
fn live_ship_shows_its_voyage() {
    let mut g = globe();
    g.cam = Cam {
        lat: 51.95,
        lon: 3.6,
        heading: 0.0,
        alt: 120.0,
        tilt: 0.0,
        look_up: 0.0,
    };
    g.call("metered", r#"{"on":false}"#);
    assert!(g.set_extra("ships", true));
    let wait = |g: &mut Globe, done: &dyn Fn(&Globe) -> bool| {
        let started = Instant::now();
        while !done(g) && started.elapsed() < Duration::from_secs(60) {
            g.tick();
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(done(g), "nothing after {:?}", started.elapsed());
    };
    wait(&mut g, &|g| !g.extras.vessels.snapshot().is_empty());
    let ship = g
        .extras
        .vessels
        .snapshot()
        .iter()
        .filter(|ship| ship.ship_type.is_some_and(|kind| (70..90).contains(&kind)))
        .find(|ship| ship.speed_knots.is_some_and(|knots| knots > 8.0))
        .expect("a cargo ship under way")
        .clone();
    let picked = g.call("select_ship", &format!(r#"{{"mmsi":"{}"}}"#, ship.mmsi));
    assert!(picked.is_some());
    wait(&mut g, &|g| {
        g.extras
            .ship
            .selected()
            .is_some_and(|ship| ship.track_known)
    });
    let now = Globe::now_unix();
    println!("{}", g.call("ship_card", "{}").unwrap());
    let paths = g.extras.ship_paths(now, now);
    println!(
        "{} lines, {} dashed, {} points",
        paths.len(),
        paths.iter().filter(|path| path.dashed).count(),
        paths.iter().map(|path| path.points.len()).sum::<usize>()
    );
    assert!(!paths.is_empty());
    assert!(g.follow(&format!("ship:{}", ship.mmsi)));
    g.call("select_ship", r#"{"mmsi":""}"#);
    assert!(g.ship_card().is_none() && g.extras.ship_paths(now, now).is_empty());
}

/// The height scale sets the camera's height, held to its limits.
#[test]
fn the_height_scale_sets_the_height() {
    let mut g = globe();
    let at = (g.cam.lat, g.cam.lon);
    g.call("set_alt", r#"{"km":120}"#);
    assert!((g.cam.alt - 120.0).abs() < 1e-6, "{}", g.cam.alt);
    assert!((g.cam.lat - at.0).abs() < 1e-6 && (g.cam.lon - at.1).abs() < 1e-6);
    g.call("set_alt", r#"{"km":0}"#);
    assert!((g.cam.alt - 120.0).abs() < 1e-6, "nonsense changes nothing");
    g.call("set_alt", r#"{"km":1e-9}"#);
    assert!(g.cam.alt > 0.0001);
}

/// Two fingers let go while turning or tilting: the globe goes on, then stops.
#[test]
fn turning_and_tilting_glide_on() {
    let mut g = globe();
    g.cam.alt = 5.0;
    g.cam.tilt = 20.0;
    let start = (g.cam.heading, g.cam.tilt);
    g.call("fling", r#"{"turn":90,"tilt":30}"#);
    for _ in 0..200 {
        g.coast(0.016);
    }
    let turned = (g.cam.heading - start.0 + 540.0).rem_euclid(360.0) - 180.0;
    assert!((-40.0..-15.0).contains(&turned), "{turned}");
    assert!(g.cam.tilt > start.1 + 4.0, "{}", g.cam.tilt);
    assert!(g.momentum.is_none(), "it stops");
}

/// The view's name and an unpicked trip.
#[test]
fn the_view_answers_the_controls() {
    let mut g = globe();
    let view: serde_json::Value = serde_json::from_str(&g.call("view", "").unwrap()).unwrap();
    assert_eq!(view["earth"], true);
    assert!(view["name"].is_null());
    assert!(g.call("trip", "").is_none());
    assert!(g.call("select_plane", r#"{"hex":""}"#).is_none());
    // No frame yet, so no area; and no area kept.
    assert!(g.call("area_plan", "").is_none());
    assert_eq!(g.call("areas", "").unwrap(), "[]");
    assert!(g.call("download_status", "").is_none());
}

/// In a tilted view of the Alps a place stands where its name does, and picking there
/// finds it again (it stood 95 points lower, where sea level would be).
#[test]
#[ignore = "uses the network"]
fn live_points_stand_on_the_relief() {
    let mut g = globe();
    g.set_size(822, 1782, 2.0);
    g.cam = Cam {
        lat: 46.008,
        lon: 7.767,
        heading: 160.0,
        alt: 12.5,
        tilt: 42.0,
        look_up: 0.0,
    };
    g.call("metered", r#"{"on":false}"#);
    g.call(
        "set_layers",
        r#"{"relief":true,"labels":true,"borders":false}"#,
    );
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut last = Instant::now();
    while Instant::now() < deadline && last.elapsed() < Duration::from_secs(10) {
        if g.tick() {
            last = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let labels = &g.overlays().labels;
    let name = labels.iter().find(|label| label.text == "Zermatt").unwrap();
    let (x, y) = g.project(46.0207, 7.7491).unwrap();
    println!("name at {} {}, place at {x} {y}", name.x, name.y);
    assert!((x - name.x).hypot(y - name.y) < 25.0);
    let picked: serde_json::Value = serde_json::from_str(&g.pick(x, y).unwrap()).unwrap();
    println!("{picked}");
    assert!((picked["lat"].as_f64().unwrap() - 46.0207).abs() < 0.001);
    assert!((picked["lon"].as_f64().unwrap() - 7.7491).abs() < 0.001);
    assert_eq!(picked["town"], "Zermatt");
}

/// A live aircraft picked: its card, track and trip.
#[test]
#[ignore = "uses the network"]
fn live_aircraft_shows_its_track() {
    let mut g = globe();
    g.set_size(822, 1782, 2.0);
    (g.cam.lat, g.cam.lon, g.cam.alt) = (50.0, 9.0, 900.0);
    g.call("set_layers", r#"{"aircraft":true}"#);
    let wait = |g: &mut Globe, secs: u64, done: &dyn Fn(&Globe) -> bool| {
        let until = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < until && !done(g) {
            g.tick();
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    wait(&mut g, 60, &|g| !g.planes.aircraft().is_empty());
    let list = g.planes.aircraft();
    println!("{} aircraft, {:?}", list.len(), g.planes.error());
    let plane = list
        .iter()
        .find(|p| p.altitude_feet.is_some_and(|feet| feet > 25_000.0) && p.callsign.len() > 4)
        .unwrap();
    let hex = plane.hex.to_string();
    g.select_plane(&hex).unwrap();
    wait(&mut g, 30, &|g| {
        g.picked_flight
            .selected()
            .is_some_and(|flight| flight.route_known && !flight.track.is_empty())
    });
    let flight = g.picked_flight.selected().unwrap();
    println!("{} points, {:?}", flight.track.len(), flight.error);
    println!("{}", g.plane_card().unwrap());
    if flight.track.is_empty() {
        println!("no track from here: {:?}", g.trip_json());
        return;
    }
    let trip = g.trip_json().unwrap();
    println!("{}", &trip[..trip.len().min(400)]);
    assert!(g.flight_paths(None).len() > 1);
}

/// Android ends the app at its start over a server without a name or one named twice in
/// this file (preview 16 did not open).
#[test]
fn the_rules_for_plain_http_name_every_server_once() {
    let rules =
        include_str!("../../../mobile/android/app/src/main/res/xml/network_security_config.xml");
    let mut seen = std::collections::HashSet::new();
    for entry in rules.split("<domain ").skip(1) {
        let name = entry.split(['>', '<']).nth(1).unwrap_or_default();
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-".contains(c);
        assert!(name.contains('.') && name.chars().all(plain), "{name:?}");
        assert!(seen.insert(name), "{name} twice");
    }
    assert!(seen.contains("ocsp.digicert.com") && !seen.contains("crl3.digicert.com"));
}
