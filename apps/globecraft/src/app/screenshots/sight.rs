//! Line of sight and viewshed (E8).
use super::*;

/// A placemark's viewshed is swept and tinted, and a line of sight drawn along the
/// ruler, over the Alps. Manual: uses the elevation the app loads.
#[test]
#[ignore = "manual: runs the app offscreen; see the module documentation"]
fn line_of_sight_and_viewshed() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut settings = Settings::default();
    settings.appearance.theme = ThemePreference::Light;
    settings.kml_dir = dir.to_string_lossy().into_owned();
    let mut h = harness_with(settings);
    settle(&mut h, 2.0);
    // Grindelwald, under the Eiger.
    let (lat, lon) = (46.624, 8.041);
    let app = h.state_mut();
    app.run(
        "camera.set",
        json!({"lat": lat, "lon": lon, "altitude_km": 60.0, "tilt_deg": 0.0, "heading_deg": 0.0}),
    )
    .unwrap();
    app.run("places.addAtCenter", json!({"name": "Eye"}))
        .unwrap();
    let on = app.run("places.viewshed", Value::Null).unwrap();
    assert_eq!(on["viewshed"], true);
    for _ in 0..100 {
        h.step();
        if h.state().viewshed_sample().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let (_, sample) = h.state().viewshed_sample().expect("swept");
    let mut pixel = [0; 4];
    sample(lat, lon + 0.001, &mut pixel);
    assert!(pixel[1] > pixel[0], "next to the eye is seen: {pixel:?}");
    let mut far = [0; 4];
    sample(lat + 0.5, lon, &mut far);
    assert_eq!(far, [0; 4], "beyond 20 km nothing");
    settle(&mut h, 3.0);
    save(&mut h, &dir, "e8-viewshed");

    let app = h.state_mut();
    app.run("places.viewshed", Value::Null).unwrap();
    assert!(app.viewshed_sample().is_none());
    app.run("ruler.addPoint", json!({"lat": lat, "lon": lon}))
        .unwrap();
    app.run(
        "ruler.addPoint",
        json!({"lat": lat + 0.12, "lon": lon + 0.2}),
    )
    .unwrap();
    let sight = app.run("ruler.lineOfSight", Value::Null).unwrap();
    assert_eq!(sight["line_of_sight"], true);
    settle(&mut h, 2.0);
    // The line agrees with the viewshed swept from the same eye.
    h.state_mut()
        .run("places.viewshed", json!({"radius_km": 25}))
        .unwrap();
    for _ in 0..100 {
        h.step();
        if h.state().viewshed_sample().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let (_, sample) = h.state().viewshed_sample().expect("swept");
    let line = h.state().sight_line().expect("line of sight");
    let agree = line
        .iter()
        .filter(|((lat, lon), seen)| {
            let mut pixel = [0; 4];
            sample(*lat, *lon, &mut pixel);
            (pixel[1] > pixel[0]) == *seen
        })
        .count();
    assert!(agree * 10 >= line.len() * 9, "{agree} of {}", line.len());
    h.state_mut().run("places.viewshed", Value::Null).unwrap();
    save(&mut h, &dir, "e8-line-of-sight");
    let off = h.state_mut().run("ruler.lineOfSight", Value::Null).unwrap();
    assert_eq!(off["line_of_sight"], false);
}
