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
