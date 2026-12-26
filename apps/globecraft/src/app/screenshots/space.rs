//! The solar system as a window shows it.
use super::night::{run, wait};
use super::*;

#[test]
#[ignore = "manual: needs the network and writes pictures"]
fn solar_system_screenshots() {
    let Ok(dir) = std::env::var("GLOBECRAFT_SHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("create the pictures' folder");
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 3.0);
    run(&mut h, "world.solarSystem", json!({"on": true}));
    wait(&mut h, 8.0);
    save(&mut h, &dir, "space-1-earth-and-moon");
    for (name, look) in [
        (
            "space-2-inner",
            json!({"center": "sun", "along": 250, "over": 40, "distance_au": 5.2}),
        ),
        (
            "space-3-all",
            json!({"center": "sun", "along": 250, "over": 32, "distance_au": 82}),
        ),
        (
            "space-4-belt",
            json!({"center": "sun", "along": 250, "over": 80, "distance_au": 14}),
        ),
    ] {
        run(&mut h, "space.select", json!({}));
        run(&mut h, "space.look", look);
        wait(&mut h, 1.0);
        save(&mut h, &dir, name);
    }
    let began = std::time::Instant::now();
    for _ in 0..50 {
        h.step();
    }
    println!("a frame of the belt: {:?}", began.elapsed() / 50);
    for name in ["Jupiter", "Saturn", "Earth", "Apophis", "Halley", "Sun"] {
        run(&mut h, "space.find", json!({"name": name}));
        wait(&mut h, 4.0);
        save(&mut h, &dir, &format!("space-5-{}", name.to_lowercase()));
    }
    // An asteroid that passes, as the list shows it.
    let pass = h
        .state_mut()
        .space
        .next_pass()
        .expect("the passes have come");
    run(
        &mut h,
        "space.select",
        json!({"id": format!("small:{}", pass.0)}),
    );
    run(&mut h, "time.set", json!({"time": pass.1}));
    run(
        &mut h,
        "space.look",
        json!({"center": "earth", "distance_au": pass.2 * 3.2, "over": 40}),
    );
    wait(&mut h, 5.0);
    save(&mut h, &dir, "space-7-pass");
    run(&mut h, "time.set", json!({"time": "now"}));
    run(&mut h, "space.find", json!({"name": "Jupiter"}));
    wait(&mut h, 3.0);
    run(
        &mut h,
        "space.look",
        json!({"distance_au": 0.03, "over": 12}),
    );
    wait(&mut h, 1.0);
    save(&mut h, &dir, "space-6-jupiter-moons");
    // Down to Mars: near enough, its globe takes over where one was over it.
    run(&mut h, "space.find", json!({"name": "Mars"}));
    wait(&mut h, 3.0);
    h.hover_at(egui::pos2(500.0, 500.0));
    for _ in 0..30 {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, 60.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    }
    wait(&mut h, 8.0);
    let app = h.state_mut();
    assert!(!app.space.open && app.world() == Some(globecraft_core::body::Body::Mars));
    save(&mut h, &dir, "space-8-landed");
}

#[test]
#[ignore = "manual: needs the network and writes pictures"]
fn sun_and_eclipse_screenshots() {
    let Ok(dir) = std::env::var("GLOBECRAFT_SHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("create the pictures' folder");
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 3.0);
    run(&mut h, "world.sun", json!({"on": true}));
    wait(&mut h, 8.0);
    save(&mut h, &dir, "sun-1-now");
    run(&mut h, "sun.picture", json!({"light": "loops"}));
    wait(&mut h, 5.0);
    save(&mut h, &dir, "sun-2-loops");
    run(&mut h, "sun.eclipse", json!({"date": "2026-08-12"}));
    wait(&mut h, 8.0);
    save(&mut h, &dir, "sun-3-eclipse-2026");
    run(
        &mut h,
        "camera.set",
        json!({"lat": 41.6, "lon": -4.0, "altitude_km": 1400}),
    );
    run(&mut h, "time.set", json!({"time": "2026-08-12T18:29:30Z"}));
    wait(&mut h, 8.0);
    save(&mut h, &dir, "sun-4-spain");
    run(
        &mut h,
        "layer.show",
        json!({"layer": "aurora", "visible": true}),
    );
    run(&mut h, "ui.legend", json!({"on": true}));
    run(
        &mut h,
        "sun.eclipse",
        json!({"date": "2027-08-02", "of": "sun"}),
    );
    wait(&mut h, 6.0);
    save(&mut h, &dir, "sun-5-eclipse-2027");
    run(&mut h, "ui.legend", json!({"on": true}));
    wait(&mut h, 1.0);
    save(&mut h, &dir, "sun-5-legend");
    run(&mut h, "sun.eclipse", json!({"date": "next", "of": "moon"}));
    wait(&mut h, 6.0);
    save(&mut h, &dir, "sun-6-moon");
    run(&mut h, "time.set", json!({"time": "now"}));
    run(&mut h, "world.solarSystem", json!({"on": true}));
    run(&mut h, "space.find", json!({"name": "Sun"}));
    wait(&mut h, 5.0);
    // From where the Earth is: as the picture was taken.
    run(
        &mut h,
        "space.look",
        json!({"center": "sun", "along": 94, "over": 0}),
    );
    wait(&mut h, 1.0);
    save(&mut h, &dir, "sun-7-in-space");
}

#[test]
#[ignore = "manual: needs the network and writes pictures"]
fn rings_calendar_and_large_sun_screenshots() {
    let Ok(dir) = std::env::var("GLOBECRAFT_SHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("create the pictures' folder");
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 2.0);
    run(
        &mut h,
        "camera.set",
        json!({"lat": 50.93, "lon": 11.59, "altitude_km": 3000}),
    );
    run(
        &mut h,
        "sun.eclipses",
        json!({"year": 2081, "whole": true, "here": true, "moon": false}),
    );
    wait(&mut h, 5.0);
    save(&mut h, &dir, "new-1-calendar");
    run(
        &mut h,
        "world.sky",
        json!({"on": true, "lat": 50.93, "lon": 11.59}),
    );
    run(
        &mut h,
        "sky.look",
        json!({"bearing": 180, "up": -20, "field": 90}),
    );
    wait(&mut h, 5.0);
    save(&mut h, &dir, "new-8-under-the-horizon");
    run(&mut h, "world.sky", json!({"on": false}));
    run(&mut h, "sun.eclipse", json!({"date": "2081-09-03"}));
    wait(&mut h, 4.0);
    save(&mut h, &dir, "new-2-eclipse-2081");
    run(&mut h, "sun.large", json!({"on": true}));
    wait(&mut h, 12.0);
    save(&mut h, &dir, "new-3-large-sun");
    run(&mut h, "sun.large", json!({"on": false}));
    run(&mut h, "world.sun", json!({"on": false}));
    run(&mut h, "time.set", json!({"time": "now"}));
    run(&mut h, "world.solarSystem", json!({"on": true}));
    run(&mut h, "space.find", json!({"name": "Saturn"}));
    wait(&mut h, 4.0);
    save(&mut h, &dir, "new-4-saturn");
    run(
        &mut h,
        "space.look",
        json!({"center": "saturn", "along": 100, "over": 24}),
    );
    wait(&mut h, 1.0);
    save(&mut h, &dir, "new-5-saturn");
    run(&mut h, "time.set", json!({"time": "2032-06-01"}));
    run(
        &mut h,
        "space.look",
        json!({"center": "saturn", "along": 200, "over": 40}),
    );
    wait(&mut h, 1.0);
    save(&mut h, &dir, "new-6-saturn-2032");
    run(&mut h, "time.set", json!({"time": "now"}));
    run(&mut h, "world.body", json!({"body": "mars"}));
    run(&mut h, "world.show", json!({"what": "names", "on": false}));
    wait(&mut h, 8.0);
    save(&mut h, &dir, "new-7-mars-without-names");
}

#[test]
#[ignore = "manual: writes pictures of the top bar"]
fn top_bar_screenshots() {
    use globecraft_core::commands::Tab;
    let Ok(dir) = std::env::var("GLOBECRAFT_SHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("create the pictures' folder");
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 1.0);
    for tab in [Tab::Map, Tab::Live, Tab::Space, Tab::View, Tab::Explore] {
        h.state_mut().settings.workspace.ribbon_tab = tab;
        wait(&mut h, 0.5);
        save(&mut h, &dir, &format!("bar-{}", tab.code()));
    }
}
