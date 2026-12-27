//! The Moon, Mars and the other worlds as a window shows them.
use super::night::{run, wait};
use super::*;

/// Pictures of one world: whole, and of what is found there.
fn pictures(dir: &std::path::Path, theme: ThemePreference, worlds: &[(&str, &[&str])]) {
    let mut h = harness(theme);
    settle(&mut h, 4.0);
    // The Sun over the near side of the Moon.
    run(&mut h, "time.set", json!({"time": 1_796_936_400.0}));
    for (world, places) in worlds {
        run(&mut h, "world.body", json!({"body": world}));
        wait(&mut h, 14.0);
        save(&mut h, dir, &format!("world-{world}"));
        for place in *places {
            run(&mut h, "world.find", json!({"name": place}));
            wait(&mut h, 16.0);
            let name = place.to_lowercase().replace(' ', "-");
            save(&mut h, dir, &format!("world-{world}-{name}"));
        }
    }
}

fn folder() -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(std::env::var("GLOBECRAFT_SHOTS").ok()?);
    std::fs::create_dir_all(&dir).expect("create the pictures' folder");
    Some(dir)
}

#[test]
#[ignore = "manual: needs the network and writes pictures"]
fn moon_and_mars_screenshots() {
    let Some(dir) = folder() else {
        return;
    };
    pictures(
        &dir,
        ThemePreference::Dark,
        &[
            ("moon", &["Tycho", "Apollo 11"]),
            ("mars", &["Olympus Mons", "Gale"]),
        ],
    );
}

#[test]
#[ignore = "manual: needs the network and writes pictures"]
fn other_worlds_screenshots() {
    let Some(dir) = folder() else {
        return;
    };
    pictures(
        &dir,
        ThemePreference::Light,
        &[
            ("mercury", &[]),
            ("venus", &["Maat Mons", "Mead"]),
            ("ceres", &["Occator"]),
            ("vesta", &[]),
            ("jupiter", &[]),
            ("io", &["Loki Patera"]),
            ("europa", &[]),
            ("ganymede", &[]),
            ("callisto", &["Valhalla"]),
            ("saturn", &[]),
            ("mimas", &["Herschel"]),
            ("enceladus", &[]),
            ("tethys", &["Odysseus"]),
            ("dione", &[]),
            ("rhea", &[]),
            ("titan", &["Huygens"]),
            ("iapetus", &[]),
        ],
    );
}

#[test]
#[ignore = "manual: needs the network and writes pictures"]
fn farthest_worlds_screenshots() {
    let Some(dir) = folder() else {
        return;
    };
    pictures(
        &dir,
        ThemePreference::Dark,
        &[
            ("uranus", &[]),
            ("miranda", &["Inverness Corona"]),
            ("ariel", &[]),
            ("umbriel", &[]),
            ("titania", &[]),
            ("oberon", &[]),
            ("neptune", &[]),
            ("triton", &[]),
            ("pluto", &["Sputnik Planitia", "Wright Mons"]),
            ("charon", &["Dorothy"]),
        ],
    );
}

#[test]
#[ignore = "manual: needs the network and writes pictures"]
fn relief_and_rings_screenshots() {
    let Some(dir) = folder() else {
        return;
    };
    pictures(&dir, ThemePreference::Dark, &[("saturn", &[])]);
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 3.0);
    for (world, view) in [
        (
            "moon",
            json!({"lat": -43.0, "lon": -11.2, "altitude_km": 70, "tilt_deg": 72, "heading_deg": 20}),
        ),
        (
            "vesta",
            json!({"lat": -60.0, "lon": -60.0, "altitude_km": 1_500, "tilt_deg": 55, "heading_deg": 180}),
        ),
        (
            "pluto",
            json!({"lat": -2.0, "lon": 176.0, "altitude_km": 500, "tilt_deg": 68, "heading_deg": 200}),
        ),
        (
            "ceres",
            json!({"lat": -14.0, "lon": -43.5, "altitude_km": 200, "tilt_deg": 72, "heading_deg": 0}),
        ),
        (
            "mercury",
            json!({"lat": 27.0, "lon": 160.0, "altitude_km": 400, "tilt_deg": 65, "heading_deg": 0}),
        ),
        (
            "venus",
            json!({"lat": -2.5, "lon": -165.5, "altitude_km": 150, "tilt_deg": 72, "heading_deg": 0}),
        ),
        (
            "mars",
            json!({"lat": -13.6, "lon": -59.0, "altitude_km": 90, "tilt_deg": 72, "heading_deg": 280}),
        ),
    ] {
        run(&mut h, "world.body", json!({"body": world}));
        run(
            &mut h,
            "layer.show",
            json!({"layer": "terrain", "visible": true}),
        );
        run(&mut h, "camera.set", view);
        wait(&mut h, 40.0);
        save(&mut h, &dir, &format!("relief-{world}"));
    }
}

#[test]
#[ignore = "manual: needs the network and writes pictures"]
fn air_and_sunset_screenshots() {
    let Some(dir) = folder() else {
        return;
    };
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 3.0);
    run(&mut h, "time.set", json!({"time": 1_796_936_400.0}));
    for (world, lat, lon) in [
        ("mars", -13.6, -59.0),
        ("venus", -2.5, -165.5),
        ("titan", -10.3, 167.6),
        ("pluto", 20.0, 175.0),
        ("moon", -43.3, -11.2),
    ] {
        run(&mut h, "world.body", json!({"body": world}));
        wait(&mut h, 14.0);
        save(&mut h, &dir, &format!("air-{world}"));
        run(
            &mut h,
            "camera.set",
            json!({"lat": lat, "lon": lon, "altitude_km": 300, "tilt_deg": 0}),
        );
        run(&mut h, "world.sunset", json!({}));
        wait(&mut h, 25.0);
        save(&mut h, &dir, &format!("sunset-{world}"));
    }
}

#[test]
#[ignore = "manual: needs the network"]
fn the_ground_has_its_height_on_the_moon() {
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 1.0);
    run(&mut h, "world.body", json!({"body": "moon"}));
    run(
        &mut h,
        "layer.show",
        json!({"layer": "terrain", "visible": true}),
    );
    // Tycho's floor.
    run(
        &mut h,
        "camera.set",
        json!({"lat": -43.0, "lon": -12.5, "altitude_km": 30}),
    );
    let Some(dir) = folder() else {
        return;
    };
    for (index, (altitude, heading)) in [(70, 20), (70, 200), (40, 110)].into_iter().enumerate() {
        run(
            &mut h,
            "camera.set",
            json!({"lat": -43.3, "lon": -11.2, "altitude_km": altitude, "tilt_deg": 75,
                "heading_deg": heading}),
        );
        wait(&mut h, 25.0);
        let app = h.state_mut();
        let metres = app.tiles.cache.elevation_m(-43.0, -12.5, 6);
        println!(
            "{:?} active {} ground {} exaggeration {}",
            metres.map(|metres| f64::from(metres) * app.world_scale()),
            app.terrain_active(),
            app.motion.ground_km,
            app.relief_exaggeration(),
        );
        save(&mut h, &dir, &format!("tycho-{index}"));
    }
}

#[test]
fn nothing_of_the_earths_map_shows_on_another_world() {
    let mut h = harness(ThemePreference::Dark);
    run(&mut h, "world.body", json!({"body": "neptune"}));
    let app = h.state_mut();
    for layer in globecraft_core::layers::MapLayer::ALL {
        assert!(
            !app.layer(layer) || crate::app::worlds::shows(app.explorer.active, layer),
            "{layer:?}"
        );
    }
}

/// One tour from the Alps into the solar system, to Mars and home again: played, kept
/// as KML and rendered to pictures.
#[test]
#[ignore = "manual: needs the network and writes pictures"]
fn a_tour_goes_over_worlds() {
    use globecraft_core::body::Body;
    let Some(dir) = folder() else {
        return;
    };
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 2.0);
    run(&mut h, "time.set", json!({"time": 1_796_936_400.0}));
    run(
        &mut h,
        "camera.set",
        json!({"lat": 46.0, "lon": 8.0, "altitude_km": 900.0}),
    );
    run(&mut h, "tour.new", Value::Null);
    run(&mut h, "world.solarSystem", json!({"on": true}));
    run(
        &mut h,
        "space.look",
        json!({"center": "sun", "along": 250, "over": 40, "distance_au": 5.2}),
    );
    run(&mut h, "tour.addStop", Value::Null);
    run(&mut h, "world.body", json!({"body": "mars"}));
    run(&mut h, "tour.addStop", Value::Null);
    run(&mut h, "world.body", json!({"body": "earth"}));
    run(&mut h, "tour.addStop", Value::Null);
    let stops = (h.state().selected_tour().expect("a tour").stops).len();
    for stop in 1..=stops {
        run(
            &mut h,
            "tour.timeStop",
            json!({"stop": stop, "fly_secs": 4.0, "wait_secs": 0.5}),
        );
    }
    wait(&mut h, 1.0);
    save(&mut h, &dir, "world-tour-0-stops");
    run(&mut h, "tour.play", Value::Null);
    let began = std::time::Instant::now();
    let (mut seen, mut shot) = (Vec::new(), Vec::new());
    while h.state().places.playing.is_some() && began.elapsed().as_secs_f64() < 90.0 {
        h.step();
        let dark = h.state().places.dark;
        let scene = h.state().viewed().1.code();
        let scene = scene.split('/').next().unwrap_or_default().to_owned();
        if seen.last() != Some(&scene) {
            seen.push(scene);
        }
        // Each world once as it fades and once in full.
        let fades = (0.2..0.8).contains(&dark);
        let picture = (seen.len(), fades);
        if (fades || dark == 0.0) && !shot.contains(&picture) {
            shot.push(picture);
            let word = if fades { "fades" } else { "full" };
            let (at, scene) = (seen.len(), &seen[seen.len() - 1]);
            save(&mut h, &dir, &format!("world-tour-{at}-{scene}-{word}"));
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    println!("the tour showed {seen:?} in {:?}", began.elapsed());
    assert_eq!(seen, ["earth", "space", "mars", "earth"]);
    assert_eq!(h.state().world(), None);
    assert_eq!(h.state().explorer.active, Body::Earth);
    assert_eq!(h.state().places.dark, 0.0);
    // The same as a movie, two pictures a second.
    let path = dir.join("world-tour.mp4");
    run(&mut h, "tour.exportMovie", json!({"path": path, "fps": 2}));
    let began = std::time::Instant::now();
    while h.state().places.prerender.is_some() && began.elapsed().as_secs_f64() < 240.0 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    println!("the movie took {:?}: {}", began.elapsed(), h.state().status);
    wait(&mut h, 3.0);
    assert!(path.is_file());
}

/// Places of the user's own on Mars, from a file as Google Earth writes it and made
/// there, which the Earth does not show.
#[test]
#[ignore = "manual: needs the network and writes pictures"]
fn own_places_on_mars_screenshots() {
    use globecraft_core::body::Body;
    let Some(dir) = folder() else {
        return;
    };
    let mut icon = image::RgbaImage::new(32, 32);
    for (x, y, pixel) in icon.enumerate_pixels_mut() {
        if x.abs_diff(16) + y.abs_diff(16) < 15 {
            *pixel = image::Rgba([90, 220, 255, 255]);
        }
    }
    icon.save(dir.join("rover.png"))
        .expect("the icon is written");
    let file = dir.join("mars.kml");
    let ring = |r: f64| {
        let corner = |i: i32| {
            let turn = f64::from(i) * std::f64::consts::TAU / 24.0;
            format!("{:.3},{:.3}", 137.8 + r * turn.cos(), -5.4 + r * turn.sin())
        };
        (0..=24).map(corner).collect::<Vec<_>>().join(" ")
    };
    let text = format!(
        r#"<kml hint="target=mars" xmlns:gx="http://www.google.com/kml/ext/2.2"><Document>
        <name>Gale</name><Placemark><name>Curiosity</name><Style><IconStyle><scale>1.2</scale>
          <Icon><href>rover.png</href></Icon></IconStyle><LabelStyle><color>ff80ffff</color>
          <scale>1.3</scale></LabelStyle></Style>
          <Point><coordinates>137.4417,-4.5895</coordinates></Point></Placemark>
        <Placemark><name>Crater floor</name><Style><LineStyle><color>ff40c0ff</color><width>2</width>
          </LineStyle><PolyStyle><color>5040c0ff</color></PolyStyle></Style>
          <Polygon><outerBoundaryIs><LinearRing><coordinates>{}</coordinates></LinearRing></outerBoundaryIs>
          <innerBoundaryIs><LinearRing><coordinates>{}</coordinates></LinearRing></innerBoundaryIs>
          </Polygon></Placemark></Document></kml>"#,
        ring(1.25),
        ring(0.5),
    );
    std::fs::write(&file, text).expect("the places are written");
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 2.0);
    h.state_mut().load_kml_from(&file);
    wait(&mut h, 2.0);
    let found = h.state().places.items.markers_on(Body::Mars).count();
    assert_eq!(found, 1, "{}", h.state().status);
    run(&mut h, "places.flyTo", json!({"name": "Crater floor"}));
    assert_eq!(h.state().world(), Some(Body::Mars));
    wait(&mut h, 14.0);
    run(&mut h, "places.addAtCenter", json!({"name": "Mount Sharp"}));
    run(
        &mut h,
        "places.style",
        json!({"color": "#ff4060", "scale": 1.4}),
    );
    wait(&mut h, 1.0);
    save(&mut h, &dir, "mars-own-places");
    assert_eq!(h.state().places.items.markers_on(Body::Mars).count(), 2);
    run(&mut h, "world.body", json!({"body": "earth"}));
    wait(&mut h, 2.0);
    save(&mut h, &dir, "mars-own-places-from-earth");
}
