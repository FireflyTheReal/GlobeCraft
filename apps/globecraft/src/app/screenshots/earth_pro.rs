//! What people coming from Google Earth Pro look for: the flight simulator, tables of
//! addresses, volumes, and 3D models. No rendering, no network.
use super::*;
use globecraft_core::placemark::PlaceItem;

fn app() -> Harness<'static, App> {
    Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .with_step_dt(0.05)
        .build_eframe(|cc| App::new(cc, Settings::default(), Arc::new(RestartRequest::default())))
}

/// The aeroplane takes the camera with it, answers keys, starts again after a crash, and
/// Escape gives the camera back; so does going somewhere else.
#[test]
fn the_flight_simulator_flies_and_gives_the_camera_back() {
    let mut h = app();
    let start = json!({"lat": 0.0, "lon": -30.0, "altitude_km": 3.0, "tilt_deg": 40.0,
        "heading_deg": 0.0});
    h.state_mut().run("camera.set", start).expect("camera");
    let begun = h
        .state_mut()
        .run("camera.fly", json!({"height_m": 1500.0}))
        .expect("fly");
    assert_eq!(
        (&begun["state"], &begun["aircraft"]),
        (&json!("flying"), &json!("light"))
    );
    h.run_steps(60);
    let told =
        |h: &mut Harness<'static, App>, params| h.state_mut().run("camera.fly", params).unwrap();
    // North by about 3 s of its speed, and still up there.
    let on = told(&mut h, json!({"throttle": 0.7}));
    let north_m = on["lat"].as_f64().unwrap() * globecraft_core::METERS_PER_DEGREE;
    assert!((60.0..400.0).contains(&north_m), "{on}");
    let height = on["height_m"].as_f64().unwrap();
    assert!((height - 1500.0).abs() < 60.0, "{on}");
    // The right arrow banks it, and the view with it.
    h.key_down(egui::Key::ArrowRight);
    h.run_steps(15);
    h.key_up(egui::Key::ArrowRight);
    h.run_steps(5);
    let banked = told(&mut h, json!({"throttle": 0.7}))["bank_deg"]
        .as_f64()
        .unwrap();
    assert!(banked > 10.0, "{banked}");
    let leans = globecraft_core::bank::deg();
    assert!((leans - banked).abs() < 5.0, "{leans} {banked}");
    assert_eq!(
        h.state().flown_heading().map(f64::round),
        Some(
            told(&mut h, json!({"throttle": 0.7}))["heading_deg"]
                .as_f64()
                .unwrap()
        )
    );
    // Down into the sea; R starts again.
    told(&mut h, json!({"lat": 0.0, "lon": -30.0, "height_m": 100.0}));
    told(&mut h, json!({"back": -0.8}));
    h.run_steps(120);
    assert_eq!(told(&mut h, json!({"throttle": 0.5}))["state"], "crashed");
    h.key_press(egui::Key::R);
    h.run_steps(3);
    assert_eq!(told(&mut h, json!({"throttle": 0.5}))["state"], "flying");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().flies());
    assert_eq!(globecraft_core::bank::deg(), 0.0);
    // The view comes down to the ground again, leaning as before.
    h.run_steps(300);
    let cam = h.state().cam;
    assert_eq!(cam.look_up, 0.0);
    assert!((cam.tilt - 40.0).abs() < 1.0, "{cam:?}");
    // Another view takes the camera.
    told(&mut h, json!({"aircraft": "jet"}));
    h.run_steps(3);
    assert!(h.state().flies());
    let away = json!({"lat": 40.0, "lon": -74.0, "altitude_km": 10.0});
    h.state_mut().run("camera.set", away).expect("camera");
    h.run_steps(2);
    assert!(!h.state().flies());
    // From a runway: it is looked for first, until told otherwise.
    let looks = told(&mut h, json!({"start": "runway"}));
    assert_eq!(
        (&looks["looks_for_a_runway"], &looks["flying"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(h.state().runway_wanted(), Some((40.0, -74.0)));
    told(&mut h, json!({"on": false}));
    assert_eq!(h.state().runway_wanted(), None);
}

/// A table without coordinates opens the window with its columns found; nothing is asked
/// for before the start.
#[test]
fn a_table_of_addresses_asks_first() {
    let file = std::env::temp_dir().join(format!("gc-addresses-{}.csv", std::process::id()));
    std::fs::write(
        &file,
        "Name,Street,City\nTown hall,Markt 1,Jena\nTower,Leutragraben 1,Jena\n",
    )
    .unwrap();
    assert!(crate::app::ui::address_table::has_addresses(&file));
    let mut h = app();
    let told = h
        .state_mut()
        .run("places.addAddresses", json!({"path": file}))
        .expect("table");
    assert_eq!(
        (&told["rows"], &told["address"]),
        (&json!(2), &json!(["Street", "City"]))
    );
    h.run_steps(3);
    assert!(h.state().windows.addresses.is_some());
    assert_eq!(h.state().places.items.len(), 0);
    let wrong = json!({"path": file, "columns": "Telephone"});
    assert!(h.state_mut().run("places.addAddresses", wrong).is_err());
    std::fs::write(&file, "name,lat,lon\nHere,1,2\n").unwrap();
    assert!(!crate::app::ui::address_table::has_addresses(&file));
    std::fs::remove_file(file).unwrap();
}

/// A 3D model is added, moved and turned by commands, and kept in the tree; the volume
/// needs a closed shape.
#[test]
fn models_are_placed_and_volumes_need_a_shape() {
    let mut h = app();
    let start = json!({"lat": 50.0, "lon": 11.0, "altitude_km": 0.4});
    h.state_mut().run("camera.set", start).expect("camera");
    let app = h.state_mut();
    let added = app.run("places.addModel", json!({"path": "/nowhere/house.dae"}));
    assert_eq!(added.unwrap()["added"], "house");
    let turned = app
        .run(
            "places.transformModel",
            json!({"heading_deg": -90.0, "scale": 2.0, "height_m": 12.0}),
        )
        .unwrap();
    assert_eq!(
        (
            &turned["heading_deg"],
            &turned["scale"],
            &turned["height_from"]
        ),
        (
            &json!(270.0),
            &json!([2.0, 2.0, 2.0]),
            &json!("relativeToGround")
        )
    );
    assert!(
        app.run("places.transformModel", json!({"scale": 0.0}))
            .is_err()
    );
    assert!(app.run("places.photo", Value::Null).is_err());
    assert!(app.run("ruler.volume", json!({"base": "edge"})).is_err());
    let id = app.places.selection.unwrap();
    let node = app.places.items.find(id).unwrap();
    assert!(
        matches!(&node.item, PlaceItem::Model(model) if (model.lat, model.lon) == (50.0, 11.0))
    );
    h.run_steps(3);
}
