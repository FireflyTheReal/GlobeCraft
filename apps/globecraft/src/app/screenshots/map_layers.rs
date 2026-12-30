//! Map layers close up: map data, roads, places of interest, names, time zones, the poles, aurora.
use super::*;

/// Roads with their names, railways and place names close up over Munich, for
/// checking the map-data layers by eye. Needs network; manual.
#[test]
#[ignore = "manual: needs network; renders the map-data layers close up"]
fn map_data_close_up_screenshot() {
    use globecraft_core::layers::MapLayer;
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    let env_f64 = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<f64>().ok());
    let layers = std::env::var("GLOBECRAFT_SHOT_LAYERS")
        .unwrap_or_else(|_| "roads,railways,parks,waters".into());
    for code in layers.split(',') {
        if let Some(layer) = MapLayer::from_code(code.trim()) {
            h.state_mut().settings.set_layer_visible(layer, true);
        }
    }
    let altitude = std::env::var("GLOBECRAFT_SHOT_ALT_KM")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(3.0);
    let _ = h.state_mut().run(
        "camera.set",
        json!({
            "lat": env_f64("GLOBECRAFT_SHOT_LAT").unwrap_or(48.137),
            "lon": env_f64("GLOBECRAFT_SHOT_LON").unwrap_or(11.575),
            "altitude_km": altitude,
            "heading_deg": env_f64("GLOBECRAFT_SHOT_HEADING").unwrap_or(0.0),
        }),
    );
    let mut waited = 0.0;
    for seconds in [2.0, 4.0, 8.0, 30.0] {
        settle(&mut h, seconds - waited);
        waited = seconds;
        save(
            &mut h,
            &dir,
            &format!("07-map-data-{altitude}km-{seconds}s"),
        );
    }
}

/// Pans across northern Germany at 120 km with roads on while their tiles load,
/// saving a frame every half second: for catching drawing faults in motion. Manual.
#[test]
#[ignore = "manual: needs network; frames of a pan with roads"]
fn roads_pan_frames() {
    use globecraft_core::layers::MapLayer;
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    h.state_mut()
        .settings
        .set_layer_visible(MapLayer::Roads, true);
    // GLOBECRAFT_SHOT_LAT / _LON / _ALT_KM / _STEP_DEG move the pan elsewhere.
    let env_f64 = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<f64>().ok());
    let lat = env_f64("GLOBECRAFT_SHOT_LAT").unwrap_or(53.3);
    let start = env_f64("GLOBECRAFT_SHOT_LON").unwrap_or(6.0);
    let altitude_km = env_f64("GLOBECRAFT_SHOT_ALT_KM").unwrap_or(120.0);
    let step_deg = env_f64("GLOBECRAFT_SHOT_STEP_DEG").unwrap_or(0.08);
    for step in 0..40 {
        let lon = start + f64::from(step) * step_deg;
        let _ = h.state_mut().run(
            "camera.set",
            json!({"lat": lat, "lon": lon, "altitude_km": altitude_km}),
        );
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(100));
        if step % 5 == 4 {
            save(&mut h, &dir, &format!("11-pan-{step:02}"));
        }
    }
}

/// Zooms in over Berlin Mitte with places of interest on, as in the user's recording
/// of 2026-11-03, and counts names that were drawn and then vanished or changed side
/// while their point stayed well inside the view. Saves a frame per step. Manual.
#[test]
#[ignore = "manual: needs network; zooms in with places of interest on"]
fn poi_zoom_stability() {
    use globecraft_core::layers::MapLayer;
    use std::collections::HashMap;
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    let place_names = std::env::var_os("GLOBECRAFT_SHOT_NO_PLACES").is_none();
    h.state_mut()
        .settings
        .set_layer_visible(MapLayer::PointsOfInterest, true);
    h.state_mut()
        .settings
        .set_layer_visible(MapLayer::PlaceLabels, place_names);
    let at = |h: &mut Harness<'static, App>, altitude_km: f64| {
        let _ = h.state_mut().run(
            "camera.set",
            json!({"lat": 52.5206, "lon": 13.3942, "altitude_km": altitude_km, "heading_deg": 0.0}),
        );
    };
    at(&mut h, 6.0);
    settle(&mut h, 20.0);
    // Each drawn name's side and point, and the inner part of the view, last step.
    let mut previous: HashMap<String, (Option<usize>, egui::Pos2)> = HashMap::new();
    let mut previous_inner = egui::Rect::NOTHING;
    let (mut vanished, mut moved, mut drawn_total) = (0, 0, 0);
    for step in 0..30 {
        at(&mut h, 6.0 * 0.96f64.powi(step + 1));
        settle(&mut h, 0.4);
        let drawn: Vec<_> = h.state().map_data.poi_shapes.drawn().to_vec();
        let now: HashMap<String, (Option<usize>, egui::Pos2)> = drawn
            .iter()
            .filter(|(_, side, _)| side.is_some())
            .map(|(key, side, point)| (format!("{key:?}"), (*side, *point)))
            .collect();
        // A name well inside the view a step ago is still in view after zooming in
        // 4 %: it should still be drawn, on the same side.
        for (key, (side, point)) in &previous {
            if !previous_inner.contains(*point) {
                continue;
            }
            match now.get(key) {
                None => {
                    vanished += 1;
                    let reason = match drawn.iter().find(|(k, _, _)| format!("{k:?}") == *key) {
                        Some(_) => "name blocked",
                        None if h
                            .state()
                            .map_data
                            .poi_shapes
                            .blocked()
                            .iter()
                            .any(|k| format!("{k:?}") == *key) =>
                        {
                            "marker blocked"
                        }
                        None => "not projected",
                    };
                    println!("vanished at step {step}: {key} ({reason})");
                }
                Some((new, _)) if new != side => moved += 1,
                _ => {}
            }
        }
        // The area the points cover, less a fifth at each side.
        let covered =
            egui::Rect::from_points(&drawn.iter().map(|(_, _, p)| *p).collect::<Vec<_>>());
        previous_inner = covered.shrink2(covered.size() * 0.2);
        drawn_total += now.len();
        previous = now;
        save(&mut h, &dir, &format!("14-poi-zoom-{step:02}"));
    }
    println!(
        "POI zoom: {drawn_total} names drawn over 30 steps, {vanished} vanished, {moved} changed side"
    );
}

/// The wind (D6) over a made-up storm: a low west of Ireland, the wind turning
/// around it and strongest on its southern side. Manual.
#[test]
#[ignore = "manual: renders wind particles around a storm"]
fn wind_screenshot() {
    use globecraft_data::wind::{LATITUDES, LONGITUDES, WindField};
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let (mut east, mut north) = (Vec::new(), Vec::new());
    for row in 0..LATITUDES {
        let lat = 90.0 - row as f64;
        for column in 0..LONGITUDES {
            let lon = column as f64;
            // Degrees from the low (55° N, 20° W), east and north.
            let dx = ((lon + 20.0 + 180.0).rem_euclid(360.0) - 180.0) * lat.to_radians().cos();
            let dy = lat - 55.0;
            let distance = dx.hypot(dy).max(0.5);
            // Around it counter-clockwise, strongest 8° out, a westerly elsewhere.
            let strength = 28.0 * (distance / 8.0) * (-(distance / 8.0 - 1.0)).exp();
            east.push((-dy / distance * strength + 6.0) as f32);
            north.push((dx / distance * strength) as f32);
        }
    }
    let field = WindField::new(0.0, east, north).expect("wind sample");
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.live.wind.set_field(field);
    app.run("layer.show", json!({"layer": "wind", "visible": true}))
        .expect("wind");
    app.run(
        "camera.set",
        json!({"lat": 52.0, "lon": -18.0, "altitude_km": 5000.0}),
    )
    .expect("camera");
    settle(&mut h, 3.0);
    save(&mut h, &dir, "60-wind-storm");
}

/// The temperature and the pressure (`WTH-11`) of the newest GFS run over the North
/// Atlantic and Europe, then the pressure alone tilted over the Alps. Manual: downloads
/// from NOAA.
#[test]
#[ignore = "manual: needs network; downloads NOAA GFS"]
fn surface_weather_screenshot() {
    use globecraft_data::surface_weather::{Pressure, Temperature};
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let now = globecraft_core::math::now_unix();
    let runtime = globecraft_data::runtime::ServiceRuntime::new().expect("runtime");
    let (temperature, _) = runtime
        .handle()
        .block_on(globecraft_data::gfs::download::<Temperature>(now, None))
        .expect("temperature");
    let (pressure, _) = runtime
        .handle()
        .block_on(globecraft_data::gfs::download::<Pressure>(now, None))
        .expect("pressure");
    let (wind, _) = runtime
        .handle()
        .block_on(globecraft_data::gfs::download::<
            globecraft_data::wind::WindField,
        >(now, None))
        .expect("wind");
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.live.temperature.set_field((*temperature).clone());
    app.live.pressure.set_field((*pressure).clone());
    for layer in ["temperature", "pressure"] {
        app.run("layer.show", json!({"layer": layer, "visible": true}))
            .expect(layer);
    }
    app.run(
        "camera.set",
        json!({"lat": 50.0, "lon": -15.0, "altitude_km": 7000.0}),
    )
    .expect("camera");
    settle(&mut h, 4.0);
    save(&mut h, &dir, "62-temperature-pressure");
    let app = h.state_mut();
    app.run(
        "layer.show",
        json!({"layer": "temperature", "visible": false}),
    )
    .expect("temperature");
    app.run(
        "camera.set",
        json!({"lat": 46.5, "lon": 9.0, "altitude_km": 400.0, "tilt_deg": 60.0}),
    )
    .expect("camera");
    settle(&mut h, 6.0);
    save(&mut h, &dir, "62-pressure-tilted");
    // The wind alone over the North Pacific, as NOAA's weatherView shows it.
    let app = h.state_mut();
    app.live.wind.set_field((*wind).clone());
    for (layer, visible) in [("pressure", false), ("wind", true)] {
        app.run("layer.show", json!({"layer": layer, "visible": visible}))
            .expect(layer);
    }
    app.run(
        "camera.set",
        json!({"lat": 48.3, "lon": 178.4, "altitude_km": 6300.0, "tilt_deg": 0.0}),
    )
    .expect("camera");
    settle(&mut h, 6.0);
    save(&mut h, &dir, "62-wind-pacific");
    // The model's precipitation over the North Atlantic's storms.
    let (precipitation, _) = runtime
        .handle()
        .block_on(globecraft_data::gfs::download::<
            globecraft_data::surface_weather::Precipitation,
        >(now, None))
        .expect("precipitation");
    let app = h.state_mut();
    app.live.precipitation.set_field((*precipitation).clone());
    for (layer, visible) in [("wind", false), ("precipitation", true)] {
        app.run("layer.show", json!({"layer": layer, "visible": visible}))
            .expect(layer);
    }
    app.run(
        "camera.set",
        json!({"lat": 45.0, "lon": -30.0, "altitude_km": 9000.0, "tilt_deg": 0.0}),
    )
    .expect("camera");
    settle(&mut h, 4.0);
    save(&mut h, &dir, "62-precipitation");
}

/// A 360° street-level photo in the large view (D4): a made-up panorama, sky over
/// ground with a line every 30° and a red post straight ahead, looked at level and
/// then turned and tilted. Manual.
#[test]
#[ignore = "manual: renders the large view of a 360° photo"]
fn street_photo_large_screenshot() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let (width, height) = (2048, 1024);
    let pixels = (0..width * height)
        .map(|index| {
            let (column, row) = (index % width, index / width);
            let yaw = column as f32 / width as f32 * 360.0 - 180.0;
            let pitch = 90.0 - row as f32 / height as f32 * 180.0;
            let line = |degrees: f32| (degrees / 30.0 - (degrees / 30.0).round()).abs() < 0.006;
            if yaw.abs() < 1.0 && pitch < 10.0 && pitch > -30.0 {
                egui::Color32::RED
            } else if line(yaw) || line(pitch) {
                egui::Color32::WHITE
            } else if pitch > 0.0 {
                egui::Color32::from_rgb(90, 140, 200)
            } else {
                egui::Color32::from_rgb(70, 110, 60)
            }
        })
        .collect();
    let picture = egui::ColorImage::new([width, height], pixels);
    let photo = globecraft_data::street_photos::Photo {
        source: globecraft_data::street_photos::PhotoSource::Panoramax,
        id: "sample".into(),
        lat: 50.98,
        lon: 11.03,
        heading_deg: Some(0.0),
        panorama: true,
        taken_ms: None,
    };
    let mut h = harness(ThemePreference::Dark);
    let ctx = h.ctx.clone();
    h.state_mut()
        .map_data
        .photos
        .show_large(&ctx, photo, picture);
    settle(&mut h, 2.0);
    save(&mut h, &dir, "61-street-photo-360");
}

/// Street view with Panoramax's own photos, from the network: a 360° photo in
/// Strasbourg sharp, then two steps on (`62-street-view-<n>`).
#[test]
#[ignore = "manual: loads street-level photos from the network"]
fn street_view_live() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let at = std::env::var("PROBE_AT").unwrap_or_else(|_| "48.5812,7.7503".into());
    let (lat, lon) = at.split_once(',').expect("lat,lon");
    let (lat, lon): (f64, f64) = (lat.parse().expect("lat"), lon.parse().expect("lon"));
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.run(
        "camera.set",
        json!({"lat": lat, "lon": lon, "altitude_km": 0.3}),
    )
    .expect("camera.set");
    app.run(
        "layer.show",
        json!({"layer": "street_photos", "visible": true}),
    )
    .expect("layer.show");
    app.windows.key = None;
    settle(&mut h, 12.0);
    save(&mut h, &dir, "62-street-view-0");
    let nearest = {
        let photos = h.state().map_data.photos.current.iter();
        photos
            .flat_map(|snapshot| &snapshot.tiles)
            .flat_map(|tile| &tile.photos)
            .filter(|photo| photo.panorama && photo.heading_deg.is_some())
            .min_by(|a, b| {
                let away = |photo: &globecraft_data::street_photos::Photo| {
                    globecraft_core::math::haversine_km((lat, lon), (photo.lat, photo.lon))
                };
                away(a).total_cmp(&away(b))
            })
            .cloned()
            .expect("a 360° photo around the view")
    };
    println!("{nearest:?}");
    let app = h.state_mut();
    app.run(
        "photo.select",
        json!({"source": "panoramax", "id": &*nearest.id}),
    )
    .expect("photo.select");
    app.run("photo.large", json!({"on": true}))
        .expect("photo.large");
    for step in 1..=3 {
        settle(&mut h, 8.0);
        save(&mut h, &dir, &format!("62-street-view-{step}"));
        let (_, _, heading) = h.state().photo_place().expect("a photo");
        let walked = h.state_mut().run(
            "photo.walk",
            json!({"bearing_deg": heading.expect("a heading")}),
        );
        println!("{step}: {walked:?}");
    }
    settle(&mut h, 6.0);
    let days = h.state_mut().run("photo.date", Value::Null);
    println!("{days:?}");
    settle(&mut h, 6.0);
    let days = h
        .state_mut()
        .run("photo.date", Value::Null)
        .expect("photo.date");
    println!("{days}");
    let oldest = days["dates"].as_array().and_then(|days| days.last());
    let oldest = oldest.expect("a day").clone();
    let step = h.state_mut().run("photo.date", json!({"date": oldest}));
    println!("{step:?}");
    let start = std::time::Instant::now();
    while h.state().map_data.photos.stepping() && start.elapsed().as_secs() < 60 {
        settle(&mut h, 0.5);
    }
    println!("there after {:?}", start.elapsed());
    settle(&mut h, 3.0);
    save(&mut h, &dir, "62-street-view-oldest");
}

/// What street view can do with a photo (`69-tools-<n>`) near `PROBE_AT` (`lat,lon`), of
/// `PROBE_LOOK` (`lat,lon`): names, two days, measuring, driving along, saving, and the
/// window of one's own photos.
#[test]
#[ignore = "manual: loads street-level photos, names and buildings from the network"]
fn street_tools_live() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let place = |name: &str, usual: &str| {
        let at = std::env::var(name).unwrap_or_else(|_| usual.into());
        let (lat, lon) = at.split_once(',').expect("lat,lon");
        let (lat, lon): (f64, f64) = (lat.parse().expect("lat"), lon.parse().expect("lon"));
        (lat, lon)
    };
    let (lat, lon) = place("PROBE_AT", "48.5815,7.7493");
    let (look_lat, look_lon) = place("PROBE_LOOK", "48.58180,7.75087");
    let wait = |h: &mut Harness<'_, App>, seconds: f32| {
        for _ in 0..(seconds * 10.0) as usize {
            std::thread::sleep(std::time::Duration::from_millis(100));
            h.step();
        }
    };
    let mut h = harness(ThemePreference::Dark);
    let near = json!({"lat": lat, "lon": lon});
    println!("{:?}", h.state_mut().run("photo.near", near));
    h.state_mut().windows.key = None;
    wait(&mut h, 25.0);
    save(&mut h, &dir, "69-tools-1-names");
    for id in ["photo.evenLight", "photo.names"] {
        println!("{:?}", h.state_mut().run(id, json!({"on": false})));
    }
    wait(&mut h, 1.0);
    save(&mut h, &dir, "69-tools-2-as-it-came");
    for id in ["photo.evenLight", "photo.names"] {
        println!("{:?}", h.state_mut().run(id, json!({"on": true})));
    }
    println!("{:?}", h.state_mut().run("photo.copyLink", Value::Null));
    println!("{:?}", h.state_mut().run("photo.keep", Value::Null));
    let _ = h.state_mut().run("photo.date", json!({}));
    wait(&mut h, 8.0);
    let days = h.state_mut().run("photo.date", json!({})).expect("days");
    println!("{days}");
    let oldest = days["dates"].as_array().and_then(|days| days.last());
    let oldest = oldest.expect("a day").clone();
    println!(
        "{:?}",
        h.state_mut().run("photo.compare", json!({"date": oldest}))
    );
    wait(&mut h, 10.0);
    save(&mut h, &dir, "69-tools-3-two-days");
    println!("{:?}", h.state_mut().run("photo.compare", json!({})));
    println!(
        "{:?}",
        h.state_mut().run("photo.measure", json!({"on": true}))
    );
    wait(&mut h, 1.0);
    let size = h.ctx.content_rect().size();
    for at in [(0.5, 0.74), (0.62, 0.70)] {
        let at = egui::pos2(size.x * at.0, size.y * at.1);
        h.hover_at(at);
        wait(&mut h, 0.3);
        h.drag_at(at);
        h.step();
        h.drop_at(at);
        wait(&mut h, 0.5);
    }
    save(&mut h, &dir, "69-tools-4-measure");
    println!(
        "{:?}",
        h.state_mut().run("photo.measure", json!({"on": false}))
    );
    let look = json!({"lat": look_lat, "lon": look_lon, "name": "Here"});
    println!("{:?}", h.state_mut().run("photo.lookAt", look));
    wait(&mut h, 20.0);
    save(&mut h, &dir, "69-tools-5-look-at");
    h.state_mut()
        .save_shown_photo(dir.join("69-saved.jpg"), false);
    h.state_mut()
        .save_shown_photo(dir.join("69-saved.jpg"), false);
    wait(&mut h, 12.0);
    println!("{}", h.state().status);
    println!(
        "{:?}",
        h.state_mut()
            .run("photo.drive", json!({"speed": 3, "on": true}))
    );
    for n in 0..6 {
        wait(&mut h, 4.0);
        println!("{n}: {:?} {}", h.state().photo_place(), h.state().status);
    }
    save(&mut h, &dir, "69-tools-6-driven");
    println!(
        "{:?}",
        h.state_mut().run("photo.large", json!({"on": false}))
    );
    println!(
        "{:?}",
        h.state_mut().run(
            "photo.filter",
            json!({"round_only": true, "since_year": 2024})
        )
    );
    println!("{:?}", h.state_mut().run("photo.own", json!({"on": true})));
    wait(&mut h, 8.0);
    save(&mut h, &dir, "69-tools-7-own");
}

/// One's own 360° photo beside the others, a drive along a ruler line, and a link to a
/// photo opened again (`70-own-<n>`), from `PROBE_AT` to `PROBE_TO` (`lat,lon`).
#[test]
#[ignore = "manual: loads street-level photos and buildings from the network"]
fn street_own_live() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let at = std::env::var("PROBE_AT").unwrap_or_else(|_| "48.5815,7.7493".into());
    let (lat, lon) = at.split_once(',').expect("lat,lon");
    let (lat, lon): (f64, f64) = (lat.parse().expect("lat"), lon.parse().expect("lon"));
    let wait = |h: &mut Harness<'_, App>, seconds: f32| {
        for _ in 0..(seconds * 10.0) as usize {
            std::thread::sleep(std::time::Duration::from_millis(100));
            h.step();
        }
    };
    // A picture all round: the ground, the sky, and a stripe every 30°.
    let file = std::env::temp_dir().join("GlobeCraft own photo.png");
    image::RgbImage::from_fn(2_400, 1_200, |x, y| {
        let stripe = x % 200 < 8;
        match (stripe, y < 600) {
            (true, _) => image::Rgb([240, 240, 240]),
            (_, true) => image::Rgb([90, 150, (x / 10) as u8]),
            (_, false) => image::Rgb([90, (60 + x / 20) as u8, 60]),
        }
    })
    .save(&file)
    .expect("a picture");
    let mut h = harness(ThemePreference::Dark);
    h.state_mut().cam.lat = lat;
    h.state_mut().cam.lon = lon;
    h.state_mut().cam.alt = 0.4 / 6371.0;
    let added = json!({"path": file.to_string_lossy()});
    println!("{:?}", h.state_mut().run("photo.addOwn", added));
    wait(&mut h, 15.0);
    h.state_mut().windows.key = None;
    save(&mut h, &dir, "70-own-1-listed");
    let own = globecraft_data::street_photos::own::list();
    let own = own.first().expect("the photo").clone();
    let turned = json!({"id": own.id, "lat": lat, "lon": lon, "heading_deg": 90.0});
    println!("{:?}", h.state_mut().run("photo.placeOwn", turned));
    println!("{:?}", h.state_mut().run("photo.own", json!({"on": false})));
    let near = json!({"lat": lat, "lon": lon});
    println!("{:?}", h.state_mut().run("photo.near", near));
    wait(&mut h, 10.0);
    save(&mut h, &dir, "70-own-2-shown");
    let link = h.state_mut().run("photo.copyLink", Value::Null);
    println!("a file here has no link: {link:?}");
    let removed = json!({"id": own.id});
    println!("{:?}", h.state_mut().run("photo.removeOwn", removed));
    assert!(file.exists(), "the file stays");
    println!("{:?}", h.state().photo_place());
    // Along a line, wherever one is.
    let to = std::env::var("PROBE_TO").unwrap_or_else(|_| "48.58077,7.75019".into());
    let (to_lat, to_lon) = to.split_once(',').expect("lat,lon");
    let to = (to_lat.parse().expect("lat"), to_lon.parse().expect("lon"));
    for point in [(lat, lon), to] {
        h.state_mut().measure.paths.add_point(point, false);
    }
    let drive = h.state_mut().run("photo.drive", json!({"line": true}));
    println!("{drive:?}");
    for n in 0..8 {
        wait(&mut h, 5.0);
        println!("{n}: {:?} {}", h.state().photo_place(), h.state().status);
    }
    save(&mut h, &dir, "70-own-3-line");
    let link = h.state().view_link().to_link();
    println!("{link}");
    println!(
        "{:?}",
        h.state_mut().run("photo.large", json!({"on": false}))
    );
    let opened = h.state_mut().run("view.openLink", json!({"link": link}));
    println!("{opened:?}");
    wait(&mut h, 10.0);
    println!("{:?}", h.state().photo_place());
    save(&mut h, &dir, "70-own-4-link");
}

/// Walking among the houses (`67-walk-<n>`) at `PROBE_AT` (`lat,lon`), looking towards
/// `PROBE_HEADING`: level, on ahead, a little down and up.
#[test]
#[ignore = "manual: loads tiles and buildings from the network"]
fn walking_live() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let at = std::env::var("PROBE_AT").unwrap_or_else(|_| "48.5812,7.7503".into());
    let (lat, lon) = at.split_once(',').expect("lat,lon");
    let (lat, lon): (f64, f64) = (lat.parse().expect("lat"), lon.parse().expect("lon"));
    let heading = std::env::var("PROBE_HEADING").map_or(0.0, |deg| deg.parse().expect("degrees"));
    let wait = |h: &mut Harness<'_, App>, seconds: f32| {
        for _ in 0..(seconds * 10.0) as usize {
            std::thread::sleep(std::time::Duration::from_millis(100));
            h.step();
        }
    };
    let mut h = harness(ThemePreference::Dark);
    (h.state_mut().settings).set_layer_visible(globecraft_core::layers::MapLayer::Terrain, true);
    let start = json!({"lat": lat, "lon": lon, "heading_deg": heading});
    println!("{:?}", h.state_mut().run("camera.walk", start));
    wait(&mut h, 45.0);
    save(&mut h, &dir, "67-walk-1");
    for (n, step) in [
        json!({"ahead_m": 30.0}),
        json!({"turn_deg": 90.0}),
        json!({"turn_deg": 90.0, "ahead_m": 20.0}),
    ]
    .into_iter()
    .enumerate()
    {
        println!("{:?}", h.state_mut().run("camera.walk", step));
        wait(&mut h, 15.0);
        println!("{:?} over {}", h.state().cam, h.state().motion.ground_km);
        save(&mut h, &dir, &format!("67-walk-{}", n + 2));
    }
}

/// The way from one photo to the next, frame by frame (`66-step-<n>`): 360° photos, or
/// with `PROBE_FLAT` set flat ones, near `PROBE_AT` (`lat,lon`).
#[test]
#[ignore = "manual: loads street-level photos and buildings from the network"]
fn street_view_steps_live() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let flat = std::env::var_os("PROBE_FLAT").is_some();
    let at = std::env::var("PROBE_AT").unwrap_or_else(|_| "48.5812,7.7503".into());
    let (lat, lon) = at.split_once(',').expect("lat,lon");
    let (lat, lon): (f64, f64) = (lat.parse().expect("lat"), lon.parse().expect("lon"));
    let wait = |h: &mut Harness<'_, App>, seconds: f32| {
        for _ in 0..(seconds * 10.0) as usize {
            std::thread::sleep(std::time::Duration::from_millis(100));
            h.step();
        }
    };
    let mut h = harness(ThemePreference::Dark);
    let camera = json!({"lat": lat, "lon": lon, "altitude_km": 0.3});
    h.state_mut().run("camera.set", camera).expect("camera.set");
    (h.state_mut().settings)
        .set_layer_visible(globecraft_core::layers::MapLayer::StreetPhotos, true);
    wait(&mut h, 20.0);
    let away = |photo: &globecraft_data::street_photos::Photo| {
        globecraft_core::math::haversine_km((lat, lon), (photo.lat, photo.lon))
    };
    let nearest = (h.state().map_data.photos.current.iter())
        .flat_map(|snapshot| &snapshot.tiles)
        .flat_map(|tile| &tile.photos)
        .filter(|photo| photo.panorama != flat)
        .min_by(|a, b| away(a).total_cmp(&away(b)))
        .cloned()
        .expect("a photo around the view");
    println!("{nearest:?}");
    let picked = json!({"source": "panoramax", "id": &*nearest.id});
    h.state_mut().run("photo.select", picked).expect("photo");
    h.state_mut()
        .run("photo.large", json!({"on": true}))
        .expect("photo.large");
    wait(&mut h, 10.0);
    save(&mut h, &dir, "66-step-0");
    let (_, _, heading) = h.state().photo_place().expect("a photo");
    let ahead = json!({"bearing_deg": heading.unwrap_or(0.0)});
    println!("{:?}", h.state_mut().run("photo.walk", ahead));
    while h.state().map_data.photos.stepping() {
        std::thread::sleep(std::time::Duration::from_millis(50));
        h.step();
    }
    for frame in 1..=8 {
        h.step();
        save(&mut h, &dir, &format!("66-step-{frame}"));
    }
    wait(&mut h, 6.0);
    save(&mut h, &dir, "66-step-there");
}

/// The roads with photos (`68-roads-<altitude>`) around `PROBE_AT` (`lat,lon`), from low
/// to high, and a click on one.
#[test]
#[ignore = "manual: loads street-level photos from the network"]
fn street_roads_live() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let at = std::env::var("PROBE_AT").unwrap_or_else(|_| "48.5812,7.7503".into());
    let (lat, lon) = at.split_once(',').expect("lat,lon");
    let (lat, lon): (f64, f64) = (lat.parse().expect("lat"), lon.parse().expect("lon"));
    let mut h = harness(ThemePreference::Dark);
    (h.state_mut().settings)
        .set_layer_visible(globecraft_core::layers::MapLayer::StreetPhotos, true);
    for (altitude_km, tilt_deg) in [
        (100.0, 0.0),
        (20.0, 0.0),
        (4.0, 0.0),
        (0.8, 0.0),
        (0.3, 65.0),
    ] {
        let camera =
            json!({"lat": lat, "lon": lon, "altitude_km": altitude_km, "tilt_deg": tilt_deg});
        h.state_mut().run("camera.set", camera).expect("camera.set");
        for _ in 0..140 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            h.step();
        }
        let photos = &h.state().map_data.photos;
        println!(
            "{altitude_km} km: {:?} lines, {:?}, {} photos",
            photos.coverage.network().map(|network| network.lines.len()),
            photos.coverage.status(altitude_km),
            h.state().photo_marker_count(),
        );
        save(&mut h, &dir, &format!("68-roads-{altitude_km}"));
    }
}

/// Photo markers in a low view along Strasbourg's streets: with the blocks on, those
/// behind a house are left out (`64-photo-markers-<blocks>`).
#[test]
#[ignore = "manual: loads street-level photos and buildings from the network"]
fn photo_markers_behind_houses_live() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    use globecraft_core::layers::MapLayer;
    for layer in [MapLayer::StreetPhotos, MapLayer::Buildings] {
        h.state_mut().settings.set_layer_visible(layer, true);
    }
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 48.5812, "lon": 7.7503, "altitude_km": 0.35, "tilt_deg": 68.0}),
        )
        .expect("camera.set");
    h.state_mut()
        .run("time.set", json!({"time": "2026-06-21T11:00:00Z"}))
        .expect("time.set");
    for _ in 0..150 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        h.step();
    }
    let hidden = h.state().photo_marker_count();
    save(&mut h, &dir, "64-photo-markers-with-blocks");
    h.state_mut()
        .settings
        .set_layer_visible(MapLayer::Buildings, false);
    settle(&mut h, 3.0);
    let all = h.state().photo_marker_count();
    save(&mut h, &dir, "64-photo-markers-without");
    println!("{hidden} of {all} markers with the blocks on");
    assert!(hidden < all);
}

/// The street figure dragged from the navigator onto Strasbourg from 6 km up, with the
/// marks of where photos are, and let go (`63-figure-<step>`).
#[test]
#[ignore = "manual: loads street-level photos from the network"]
fn street_figure_live() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 48.5812, "lon": 7.7503, "altitude_km": 6.0}),
        )
        .expect("camera.set");
    settle(&mut h, 4.0);
    save(&mut h, &dir, "63-figure-rests");
    let (from, _) = h.state().nav.figure_at.expect("a figure");
    let to = egui::pos2(420.0, 420.0);
    let press = |h: &mut Harness<App>, pos, pressed| {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    };
    h.event(egui::Event::PointerMoved(from));
    h.step();
    press(&mut h, from, true);
    h.step();
    for step in 1..=10 {
        h.event(egui::Event::PointerMoved(from.lerp(to, step as f32 / 10.0)));
        h.step();
    }
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        h.step();
    }
    save(&mut h, &dir, "63-figure-held");
    press(&mut h, to, false);
    for _ in 0..80 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        h.step();
    }
    println!("{:?} {}", h.state().photo_place(), h.state().status);
    save(&mut h, &dir, "63-figure-let-go");
    assert!(h.state().photo_place().is_some());
}

/// The aurora layer (roadmap 5, `HAZ-01`) with a forecast of the usual shape: a ring
/// about 20° around each geomagnetic pole, strongest on its night side. Manual.
#[test]
#[ignore = "manual: renders the aurora oval on the night side"]
fn aurora_screenshot() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let moment = "2026-11-04T04:00:00Z";
    let unix = globecraft_core::time::parse_iso(moment).unwrap();
    let (sun_lat, sun_lon) = globecraft_core::math::subsolar(unix);
    let sun = globecraft_core::math::ll_to_v3(sun_lat, sun_lon);
    let mut rows = Vec::new();
    for lon in 0..360 {
        for lat in -90..=90 {
            let here = globecraft_core::math::ll_to_v3(f64::from(lat), f64::from(lon));
            let mut chance: f64 = 0.0;
            for pole in [(80.7, -72.7), (-80.7, 107.3)] {
                let pole = globecraft_core::math::ll_to_v3(pole.0, pole.1);
                let distance = here.dot(pole).clamp(-1.0, 1.0).acos().to_degrees();
                // Wider and stronger on the night side, as OVATION's ovals are.
                let night = (0.5 - 0.5 * here.dot(sun)).clamp(0.0, 1.0);
                let width = 3.0 + 3.0 * night;
                chance = chance
                    .max((25.0 + 50.0 * night) * (-((distance - 20.0) / width).powi(2)).exp());
            }
            rows.push(json!([lon, lat, chance.round()]));
        }
    }
    let grid = globecraft_data::aurora::AuroraGrid::parse(&json!({
        "Observation Time": moment,
        "Forecast Time": moment,
        "coordinates": rows,
    }))
    .expect("aurora sample");
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.live.aurora.set_grid(grid);
    app.run("layer.show", json!({"layer": "aurora", "visible": true}))
        .expect("aurora");
    app.run("layer.show", json!({"layer": "sunlight", "visible": true}))
        .expect("sunlight");
    app.run("time.set", json!({"time": moment})).expect("time");
    app.run(
        "camera.set",
        json!({"lat": 62.0, "lon": -95.0, "altitude_km": 9000.0}),
    )
    .expect("camera");
    settle(&mut h, 3.0);
    save(&mut h, &dir, "22-aurora-north-america");
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 85.0, "lon": 0.0, "altitude_km": 14000.0}),
        )
        .expect("camera");
    settle(&mut h, 2.0);
    save(&mut h, &dir, "23-aurora-over-the-pole");
    // Sunlight off: the whole oval.
    h.state_mut()
        .run("layer.show", json!({"layer": "sunlight", "visible": false}))
        .expect("sunlight");
    settle(&mut h, 2.0);
    save(&mut h, &dir, "24-aurora-without-sunlight");
    // Close up in the oval, the glow fills the view (it stopped in a rectangle
    // smaller than the view, user 2026-11-18), and from the ground it is in the sky.
    h.state_mut()
        .run("layer.show", json!({"layer": "sunlight", "visible": true}))
        .expect("sunlight");
    for (camera, name) in [
        (
            json!({"lat": 60.0, "lon": -72.0, "altitude_km": 110.0, "tilt_deg": 0.0}),
            "25-aurora-close",
        ),
        (
            json!({"lat": 56.0, "lon": -72.0, "altitude_km": 1.0, "tilt_deg": 85.0, "heading_deg": 0.0}),
            "26-aurora-from-below",
        ),
    ] {
        h.state_mut().run("camera.set", camera).expect("camera");
        settle(&mut h, 3.0);
        save(&mut h, &dir, name);
    }
}

/// An airport code in the search box (roadmap 5, `TRK-02`), with a sample airport
/// list: the airport is the first suggestion, and Enter flies there. Manual.
#[test]
#[ignore = "manual: renders the search box with an airport code"]
fn airport_search_screenshot() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let sample = "kind\tiata\ticao\tlat\tlon\televation_ft\tcountry\tmunicipality\tname\n\
        L\tFRA\tEDDF\t50.03625\t8.55929\t364\tDE\tFrankfurt am Main\tFrankfurt am Main Airport\n\
        L\tMUC\tEDDM\t48.35378\t11.78609\t1487\tDE\tMunich\tMunich Airport\n";
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.live
        .airports
        .set(globecraft_data::airports::Airports::parse(sample).expect("sample"));
    app.search.query = "fra".into();
    app.on_query_changed();
    settle(&mut h, 1.0);
    save(&mut h, &dir, "25-airport-search");
    let ctx = h.ctx.clone();
    h.state_mut().start_search(&ctx);
    settle(&mut h, 4.0);
    save(&mut h, &dir, "26-airport-flown-to");
}

/// A river's name written along it, as street names are (made-up river). Manual.
#[test]
#[ignore = "manual: renders a river name along the river"]
fn river_name_screenshot() {
    use egui_kittest::Harness;
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 500.0));
    let geometry = super::super::live_layers::river_scene(rect);
    let mut shapes = super::super::live_layers::PoiShapes::default();
    let mut fonts_set = false;
    let mut h = Harness::builder()
        .with_size(rect.size())
        .with_pixels_per_point(2.0)
        .renderer(WgpuTestRenderer::new())
        .build_ui(move |ui| {
            if !fonts_set {
                ui.ctx().set_fonts(super::super::fonts::base_definitions());
                fonts_set = true;
                return;
            }
            let painter = ui.painter();
            painter.rect_filled(rect, 0.0, egui::Color32::from_rgb(28, 40, 30));
            shapes.prepare(
                painter,
                &geometry,
                &globecraft_data::settings::map_style::MapStyle::default(),
                &globecraft_render::overlays::LabelSpace::default(),
            );
            shapes.draw_lines(painter);
            shapes.draw_labels(painter);
        });
    h.run_steps(3);
    std::thread::sleep(std::time::Duration::from_millis(900));
    h.run_steps(2);
    let image = h.render().expect("render");
    image.save(dir.join("27-river-name.png")).expect("save");
}

/// The Time zones layer (roadmap 5, `REF-05`) with made-up zones 15° wide: their
/// borders, and the local time under the cursor over Berlin at the app's time. Manual.
#[test]
#[ignore = "manual: renders time zone borders and the local time"]
fn time_zones_screenshot() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    // A zone's outline with a point every 5° along its sides, as real outlines have.
    let ring = |west: f64| {
        let east = west + 15.0;
        let mut points: Vec<[f64; 2]> = (0..=34)
            .map(|k| [east, -85.0 + 5.0 * f64::from(k)])
            .collect();
        points.extend((0..=34).map(|k| [west, 85.0 - 5.0 * f64::from(k)]));
        points.push([east, -85.0]);
        points
    };
    let mut features = Vec::new();
    for i in -12..12 {
        let west = f64::from(i) * 15.0 - 7.5;
        let tzid = match i {
            1 => "Europe/Berlin".to_owned(),
            0 => "Europe/London".to_owned(),
            _ => format!("Etc/GMT{:+}", -i),
        };
        features.push(json!({
            "type": "Feature",
            "properties": {"tzid": tzid},
            "geometry": {"type": "Polygon", "coordinates": [ring(west)]}
        }));
    }
    // Where the clock changes, and each clock's label, as the published file has.
    for i in -12..=12 {
        let lon = f64::from(i) * 15.0 - 7.5;
        features.push(json!({
            "type": "Feature", "properties": {"kind": "line"},
            "geometry": {"type": "LineString", "coordinates": [[lon, -85.0], [lon, 85.0]]}
        }));
    }
    for i in -12..12 {
        let label = if i == 0 {
            "UTC/+1".to_owned()
        } else if i == 1 {
            "UTC+1/+2".to_owned()
        } else {
            format!("UTC{i:+}")
        };
        features.push(json!({
            "type": "Feature", "properties": {"kind": "label", "label": label},
            "geometry": {"type": "Point", "coordinates": [f64::from(i) * 15.0, 20.0]}
        }));
    }
    // The published file instead, when given.
    let real = std::env::var("GLOBECRAFT_TIMEZONES_FILE").ok();
    let zones = match &real {
        Some(path) => globecraft_data::timezones::TimeZones::from_gzip(
            &std::fs::read(path).expect("time zones file"),
        ),
        None => globecraft_data::timezones::TimeZones::parse(&json!({
            "type": "FeatureCollection", "features": features
        })),
    }
    .expect("zones");
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.live.time_zones.set(zones);
    app.run(
        "layer.show",
        json!({"layer": "time_zones", "visible": true}),
    )
    .expect("layer");
    app.run("time.set", json!({"time": "2026-07-01T12:00:00Z"}))
        .expect("time");
    app.run(
        "camera.set",
        json!({"lat": 50.0, "lon": 10.0, "altitude_km": 9000.0}),
    )
    .expect("camera");
    settle(&mut h, 3.0);
    // The pointer on 10° E (the Berlin zone), found by moving it along the view's
    // middle row: the globe's place in the window changes with the panes and timeline.
    let size = h.ctx.content_rect().size();
    let lon_at = |h: &mut Harness<'static, App>, x: f32| {
        for _ in 0..3 {
            h.event(egui::Event::PointerMoved(egui::pos2(x, size.y / 2.0)));
            h.step();
        }
        h.state().pointer.cursor.expect("pointer over the globe").1
    };
    let mut x = size.x / 2.0;
    for _ in 0..4 {
        let (a, b) = (lon_at(&mut h, x), lon_at(&mut h, x + 40.0));
        x += ((10.0 - a) * 40.0 / (b - a)) as f32;
    }
    lon_at(&mut h, x);
    settle(&mut h, 1.0);
    save(
        &mut h,
        &dir,
        if real.is_some() {
            "28-time-zones-published"
        } else {
            "28-time-zones"
        },
    );
    let cursor = h.state().pointer.cursor.expect("pointer over the globe");
    assert!((2.5..17.5).contains(&cursor.1), "{cursor:?}");
    let local = h.state().cursor_local_time().expect("local time");
    assert_eq!(local, "14:00 CEST (UTC+2)");
    if real.is_some() {
        // The Americas, and the whole Earth from far away.
        for (name, lat, lon, altitude) in [
            ("28-time-zones-americas", 25.0, -90.0, 9000.0),
            ("28-time-zones-asia", 30.0, 95.0, 9000.0),
            // North of Greenland and the date line (user, 2026-11-08).
            ("28-time-zones-greenland", 80.0, -40.0, 4000.0),
            ("28-time-zones-date-line", 0.0, 180.0, 9000.0),
            ("28-time-zones-date-line-north", 62.0, -175.0, 4000.0),
            // The Antarctic Peninsula's base, where the coast lines strayed (user,
            // 2026-11-08).
            ("28-time-zones-peninsula", -72.3, -71.2, 520.0),
            ("28-time-zones-peninsula-wide", -72.0, -70.0, 2500.0),
        ] {
            h.state_mut()
                .run(
                    "camera.set",
                    json!({"lat": lat, "lon": lon, "altitude_km": altitude}),
                )
                .expect("camera");
            settle(&mut h, 3.0);
            save(&mut h, &dir, name);
        }
        // Opacity and solo (roadmap 6.1): the zones at 35 %, shown alone, with the
        // Layers pane open on them.
        let app = h.state_mut();
        app.settings.workspace.ribbon_tab = Tab::Map;
        let _ = app.run("ui.pane.layers", Value::Null);
        app.run(
            "layer.opacity",
            json!({"layer": "time_zones", "opacity": 0.35}),
        )
        .expect("opacity");
        app.run("layer.solo", json!({"layer": "time_zones"}))
            .expect("solo");
        assert!(!app.layer(globecraft_core::layers::MapLayer::CountryBorders));
        app.run(
            "camera.set",
            json!({"lat": 48.0, "lon": 10.0, "altitude_km": 9000.0}),
        )
        .expect("camera");
        settle(&mut h, 3.0);
        save(&mut h, &dir, "28-time-zones-solo-faded");
        let app = h.state_mut();
        app.run("layer.solo", Value::Null).expect("show all");
        assert!(app.layer(globecraft_core::layers::MapLayer::CountryBorders));
    }
}

/// The polar caps (roadmap 3.5): both poles from afar and Antarctica closer, with
/// the country borders and, given `GLOBECRAFT_TIMEZONES_FILE`, the time zones. Needs
/// the network (NASA GIBS polar tiles). Manual.
#[test]
#[ignore = "manual: renders both poles with their polar imagery"]
fn polar_screenshot() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    if let Ok(path) = std::env::var("GLOBECRAFT_TIMEZONES_FILE") {
        let zones = globecraft_data::timezones::TimeZones::from_gzip(
            &std::fs::read(path).expect("time zones file"),
        )
        .expect("zones");
        let app = h.state_mut();
        app.live.time_zones.set(zones);
        app.run(
            "layer.show",
            json!({"layer": "time_zones", "visible": true}),
        )
        .expect("time zones");
    }
    for (name, lat, lon, altitude, heading) in [
        ("31-polar-south", -90.0, 0.0, 6_000.0, 0.0),
        ("31-polar-south-close", -86.5, 30.0, 900.0, 0.0),
        // The seam between Esri's imagery and the cap, close enough to see its tones.
        ("31-polar-south-seam", -83.0, 60.0, 1_200.0, 0.0),
        // The user's view of 2026-11-05.
        ("31-polar-south-user", -85.676, -38.41, 6_882.0, 227.0),
        ("31-polar-north", 90.0, 0.0, 6_000.0, 0.0),
    ] {
        h.state_mut()
            .run(
                "camera.set",
                json!({"lat": lat, "lon": lon, "altitude_km": altitude, "heading_deg": heading}),
            )
            .expect("camera");
        settle(&mut h, 8.0);
        save(&mut h, &dir, name);
    }
}

/// 3D terrain past Web Mercator's limit (85.05°), on the global height map: the
/// Transantarctic Mountains and the plateau to the South Pole, tilted, then the same
/// in the LiDAR view. Prints each view's frame time. Manual: needs the network (the
/// height map, about 37 MB, and the imagery).
#[test]
#[ignore = "manual: renders Antarctica's relief past 85° S"]
fn polar_relief_screenshot() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    h.state_mut()
        .run("layer.show", json!({"layer": "terrain", "visible": true}))
        .expect("terrain");
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": -84.0, "lon": 170.0, "altitude_km": 200.0, "tilt_deg": 0.0}),
        )
        .expect("camera");
    // The first elevation tile starts the height map's download; wait for it.
    let started = std::time::Instant::now();
    while globecraft_data::tiles::global_heights::grid().is_none()
        && started.elapsed().as_secs() < 300
    {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    assert!(
        globecraft_data::tiles::global_heights::grid().is_some(),
        "no height map"
    );
    let views = [
        // Across the cap's edge toward the pole, over the Transantarctic Mountains.
        ("33-polar-relief-edge", -84.2, 175.0, 40.0, 78.0, 180.0),
        // The plateau and the pole from 86.5° S.
        ("33-polar-relief-plateau", -86.5, 30.0, 25.0, 80.0, 200.0),
        // Straight down on the pole.
        ("33-polar-relief-pole", -90.0, 0.0, 120.0, 0.0, 0.0),
    ];
    for lidar in [false, true] {
        h.state_mut()
            .run("layer.lidarView", json!({"enabled": lidar, "full": true}))
            .expect("lidar view");
        for (name, lat, lon, altitude, tilt, heading) in views {
            h.state_mut()
                .run(
                    "camera.set",
                    json!({"lat": lat, "lon": lon, "altitude_km": altitude,
                        "tilt_deg": tilt, "heading_deg": heading}),
                )
                .expect("camera");
            let shown = std::time::Instant::now();
            settle(&mut h, 12.0);
            let suffix = if lidar { "-lidar" } else { "" };
            println!(
                "{name}{suffix}: settled in {:.1} s",
                shown.elapsed().as_secs_f64()
            );
            save(&mut h, &dir, &format!("{name}{suffix}"));
        }
    }
}

/// The LiDAR view from afar, above the relief: the whole globe's heights from the
/// global height map, sea deep blue to mountains red. Manual: needs the network
/// (the height map, about 37 MB).
#[test]
#[ignore = "manual: renders the LiDAR view from afar"]
fn far_lidar_screenshot() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    h.state_mut()
        .run("layer.show", json!({"layer": "terrain", "visible": true}))
        .expect("terrain");
    h.state_mut()
        .run("layer.lidarView", json!({"enabled": true, "full": true}))
        .expect("lidar view");
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 30.0, "lon": 85.0, "altitude_km": 4_000.0, "tilt_deg": 0.0}),
        )
        .expect("camera");
    let started = std::time::Instant::now();
    while globecraft_data::tiles::global_heights::grid().is_none()
        && started.elapsed().as_secs() < 300
    {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    assert!(
        globecraft_data::tiles::global_heights::grid().is_some(),
        "no height map"
    );
    for (name, lat, lon, altitude) in [
        ("34-far-lidar-himalaya", 30.0, 85.0, 4_000.0),
        ("34-far-lidar-europe", 48.0, 10.0, 6_000.0),
        ("34-far-lidar-andes", -20.0, -65.0, 9_000.0),
    ] {
        h.state_mut()
            .run(
                "camera.set",
                json!({"lat": lat, "lon": lon, "altitude_km": altitude, "tilt_deg": 0.0}),
            )
            .expect("camera");
        settle(&mut h, 6.0);
        save(&mut h, &dir, name);
    }
}

/// Where each polar cap meets the imagery, under Esri's and under an early Wayback
/// release (`GLOBECRAFT_WAYBACK_DATE`, default its first, 2014), without sunlight: the
/// cap follows the release's colours there. Manual: needs the network.
#[test]
#[ignore = "manual: renders the polar seams under Esri and a Wayback release"]
fn polar_wayback_screenshot() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let date = std::env::var("GLOBECRAFT_WAYBACK_DATE").unwrap_or_else(|_| "2014-02-20".into());
    let mut h = harness(ThemePreference::Dark);
    // The Arctic's winter night would hide its seam.
    h.state_mut()
        .run("layer.show", json!({"layer": "sunlight", "visible": false}))
        .expect("sunlight");
    for (basemap, label) in [("satellite", "esri"), ("wayback", "wayback")] {
        h.state_mut()
            .run("layer.basemap", json!({"basemap": basemap}))
            .expect("basemap");
        if basemap == "wayback" {
            // The release list arrives from the network first.
            for _ in 0..50 {
                if h.state_mut()
                    .run("layer.waybackRelease", json!({"date": date}))
                    .is_ok()
                {
                    break;
                }
                settle(&mut h, 0.5);
            }
        }
        for (pole, lat, lon) in [("north", 83.5, 20.0), ("south", -83.0, 60.0)] {
            h.state_mut()
                .run(
                    "camera.set",
                    json!({"lat": lat, "lon": lon, "altitude_km": 1_200.0, "heading_deg": 0.0}),
                )
                .expect("camera");
            settle(&mut h, 8.0);
            save(&mut h, &dir, &format!("31-polar-{pole}-seam-{label}"));
        }
    }
}

/// Buildings as blocks over a city, straight down and tilted, by day with the sun and
/// without it: for judging their look by eye (roadmap 8.6). Manual.
/// `GLOBECRAFT_SHOT_LAT` / `_LON` move it elsewhere (default: Munich's old town).
#[test]
#[ignore = "manual: needs network; buildings over a city"]
fn buildings_screenshots() {
    use globecraft_core::layers::MapLayer;
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let env_f64 = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<f64>().ok());
    let lat = env_f64("GLOBECRAFT_SHOT_LAT").unwrap_or(48.1374);
    let lon = env_f64("GLOBECRAFT_SHOT_LON").unwrap_or(11.5755);
    let mut h = harness(ThemePreference::Dark);
    for layer in [MapLayer::Buildings, MapLayer::Roads] {
        h.state_mut().settings.set_layer_visible(layer, true);
    }
    // (name, altitude km, tilt, heading, sunlight)
    for (name, altitude_km, tilt_deg, heading_deg, sunlight) in [
        ("12-buildings-top", 1.2, 0.0, 0.0, false),
        ("12-buildings-tilt", 0.8, 60.0, 20.0, false),
        ("12-buildings-tilt-low", 0.35, 72.0, 200.0, false),
        ("12-buildings-sun", 0.8, 60.0, 20.0, true),
        ("12-buildings-street", 0.03, 78.0, 200.0, false),
    ] {
        h.state_mut()
            .settings
            .set_layer_visible(MapLayer::Sunlight, sunlight);
        let _ = h.state_mut().run(
            "camera.set",
            json!({"lat": lat, "lon": lon, "altitude_km": altitude_km,
                "tilt_deg": tilt_deg, "heading_deg": heading_deg}),
        );
        settle(&mut h, 25.0);
        save(&mut h, &dir, name);
        // What a camera move costs: the blocks projected again for this view.
        let app = h.state();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
        let input = app.live_layer_input(app.view_basis(1.6), rect, app.cam, 2.0);
        let blocks: usize = input
            .buildings
            .iter()
            .flat_map(|snapshot| &snapshot.tiles)
            .map(|tile| tile.buildings.len())
            .sum();
        let uncoloured = globecraft_render::live_layers::LiveInput {
            imagery: None,
            ..input.clone()
        };
        for (label, input) in [("imagery colours", input), ("default colours", uncoloured)] {
            let started = std::time::Instant::now();
            let geometry = globecraft_render::live_layers::LivePreparer::with_elevation(
                app.tiles.cache.clone(),
            )
            .prepare(input);
            println!(
                "{name}: {blocks} blocks, {} triangles, projected in {:?} ({label})",
                geometry.buildings.indices.len() / 3,
                started.elapsed()
            );
        }
    }
}

/// The national 3D building models (3D BAG, basemap.de, swisstopo, PLATEAU LoD2 and
/// LoD1, Maa- ja Ruumiamet) in place of the blocks, tilted over a city of each.
/// Manual: streams their 3D Tiles and I3S layers.
#[test]
#[ignore = "manual: needs network; national 3D building models"]
fn building_models_screenshots() {
    use globecraft_core::layers::MapLayer;
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    h.state_mut()
        .settings
        .set_layer_visible(MapLayer::Buildings, true);
    // GLOBECRAFT_SHOT_TERRAIN=1: with 3D Terrain on (the Davos recording of 10 Dec).
    let terrain = std::env::var("GLOBECRAFT_SHOT_TERRAIN").is_ok_and(|v| v == "1");
    h.state_mut()
        .settings
        .set_layer_visible(MapLayer::Terrain, terrain);
    // (name, latitude, longitude, altitude km, tilt, heading)
    let only = std::env::var("GLOBECRAFT_SHOT_ONLY").unwrap_or_default();
    for (name, lat, lon, altitude_km, tilt_deg, heading_deg) in [
        ("46-models-delft", 52.0116, 4.3585, 0.6, 62.0, 200.0),
        ("46-models-munich", 48.1372, 11.5761, 0.6, 62.0, 20.0),
        ("46-models-zurich", 47.3712, 8.5434, 0.5, 62.0, 330.0),
        ("46-models-tokyo", 35.7295, 139.7155, 0.9, 62.0, 250.0),
        ("46-models-tallinn", 59.4365, 24.7470, 0.6, 62.0, 200.0),
        ("46-models-nobeoka", 32.5823, 131.6650, 0.8, 62.0, 30.0),
        ("46-models-davos", 46.8027, 9.8360, 0.7, 62.0, 60.0),
        // Julien's recording: the ice rink and the school beside it, close.
        ("46-models-davos-rink", 46.7984, 9.8258, 0.2, 60.0, 60.0),
        ("46-models-davos-slope", 46.7980, 9.8248, 0.25, 62.0, 304.0),
    ]
    .into_iter()
    .filter(|(name, ..)| only.is_empty() || name.contains(only.as_str()))
    {
        let name = if terrain {
            format!("{name}-terrain")
        } else {
            name.to_string()
        };
        let name = name.as_str();
        let _ = h.state_mut().run(
            "camera.set",
            json!({"lat": lat, "lon": lon, "altitude_km": altitude_km,
                "tilt_deg": tilt_deg, "heading_deg": heading_deg}),
        );
        // Midday there: about noon local solar time on a winter's day.
        let noon = 1_796_817_600.0 - lon / 15.0 * 3_600.0;
        let _ = h.state_mut().run("time.set", json!({"time": noon}));
        let started = std::time::Instant::now();
        while started.elapsed() < std::time::Duration::from_secs(120) {
            h.step();
            let models = &h.state().map_data.buildings;
            let covered = models
                .models_current
                .as_ref()
                .is_some_and(|snapshot| snapshot.covers(lat, lon));
            // Swisstopo's detailed tiles keep coming for minutes: what is in by then.
            let waited = started.elapsed() > std::time::Duration::from_secs(30);
            if covered && (!models.models.loading() || waited) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        settle(&mut h, 25.0);
        // The blocks' mesh is projected off the interface's thread: a few frames.
        for _ in 0..60 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        save(&mut h, &dir, name);
        let app = h.state();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
        let input = app.live_layer_input(app.view_basis(1.6), rect, app.cam, 2.0);
        let (tiles, buildings) = input.models.as_ref().map_or((0, 0), |models| {
            (
                models.tiles.len(),
                models
                    .tiles
                    .iter()
                    .map(|t| t.buildings.len())
                    .sum::<usize>(),
            )
        });
        // How far the relief under the corners of each building near the view's
        // middle falls below that under its middle: how far its base would hang in
        // the air if it stood on the ground at its middle (as it did before 10 Dec).
        if let (Some(models), Some(ground)) = (input.models.as_ref(), input.view.ground) {
            let heights = globecraft_data::tiles::LoadedElevation::new(&app.tiles.cache, 15);
            let scale = f64::from(ground.exaggeration);
            let mut offs = Vec::new();
            for building in models.tiles.iter().flat_map(|t| &t.buildings) {
                let near_m = (building.lat - lat)
                    .hypot((building.lon - lon) * lat.to_radians().cos())
                    * globecraft_core::METERS_PER_DEGREE;
                if near_m > 300.0 {
                    continue;
                }
                let at = |e: f32, n: f32| {
                    let dlat = f64::from(n) / globecraft_core::METERS_PER_DEGREE;
                    let dlon = f64::from(e)
                        / (globecraft_core::METERS_PER_DEGREE * building.lat.to_radians().cos());
                    heights
                        .height_m(building.lat + dlat, building.lon + dlon)
                        .map(|h| f64::from(h) * scale)
                };
                let Some(middle) = at(0.0, 0.0) else { continue };
                let base: Vec<f64> = building
                    .points
                    .iter()
                    .filter(|p| p[2] < 0.5)
                    .filter_map(|p| at(p[0], p[1]).map(|g| middle - g))
                    .collect();
                let worst = base.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                if worst.is_finite() {
                    offs.push(worst);
                }
            }
            offs.sort_by(f64::total_cmp);
            if !offs.is_empty() {
                let pick = |q: f64| offs[((offs.len() - 1) as f64 * q) as usize];
                println!(
                    "{name}: {} buildings near; base over the relief at its corners (m, exaggeration {scale}): median {:.1}, 90 % {:.1}, max {:.1}",
                    offs.len(),
                    pick(0.5),
                    pick(0.9),
                    pick(1.0)
                );
            }
        }
        let started = std::time::Instant::now();
        let geometry =
            globecraft_render::live_layers::LivePreparer::with_elevation(app.tiles.cache.clone())
                .prepare(input);
        // GLOBECRAFT_SHOT_CPU_PAINT=1: the same blocks painted on the CPU (as the phone
        // draws them) over the frame, beside the picture above.
        if std::env::var("GLOBECRAFT_SHOT_CPU_PAINT").is_ok_and(|v| v == "1")
            && let Some(frame) = app.frame.image.as_ref()
        {
            let screen_rows = frame.screen_height();
            let rect = egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(frame.width as f32, screen_rows as f32),
            );
            let aspect = f64::from(rect.width() / rect.height());
            let input = app.live_layer_input(app.view_basis(aspect), rect, app.cam, 1.0);
            let mesh = globecraft_render::live_layers::LivePreparer::with_elevation(
                app.tiles.cache.clone(),
            )
            .prepare(input);
            let mut pixels = frame.pixels.as_ref().clone();
            let started = std::time::Instant::now();
            globecraft_render::live_layers::paint_buildings(
                &mesh.buildings,
                rect,
                globecraft_render::live_layers::FramePixels {
                    pixels: &mut pixels,
                    width: frame.width,
                    height: frame.height,
                },
                frame.screen,
            );
            println!(
                "{name}: painted {} triangles on the CPU in {:?}",
                mesh.buildings.indices.len() / 3,
                started.elapsed()
            );
            let image = image::RgbaImage::from_raw(frame.width as u32, frame.height as u32, pixels)
                .expect("frame size");
            image
                .save(dir.join(format!("{name}-cpu.png")))
                .expect("save the CPU painting");
        }
        println!(
            "{name}: {tiles} model tiles, {buildings} buildings, {} triangles drawn, projected in {:?}",
            geometry.buildings.indices.len() / 3,
            started.elapsed()
        );
    }
}

/// A tilted view with 3D terrain over a regional model, for judging it by eye.
/// GLOBECRAFT_SHOT_VIEW is "lat,lon,altitude km,tilt,heading" and GLOBECRAFT_SHOT_TIME a
/// UTC time (default: Wellington from 3 km, midday there); GLOBECRAFT_SHOT_NAME the
/// file. Manual.
#[test]
#[ignore = "manual: needs network; regional terrain"]
fn regional_terrain_screenshot() {
    use globecraft_core::layers::MapLayer;
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let view: Vec<f64> = std::env::var("GLOBECRAFT_SHOT_VIEW")
        .unwrap_or_else(|_| "-41.30,174.78,3.0,65,350".into())
        .split(',')
        .filter_map(|v| v.trim().parse().ok())
        .collect();
    let [lat, lon, altitude_km, tilt_deg, heading_deg] = view[..] else {
        panic!("GLOBECRAFT_SHOT_VIEW: lat,lon,altitude km,tilt,heading");
    };
    let time =
        std::env::var("GLOBECRAFT_SHOT_TIME").unwrap_or_else(|_| "2026-12-15T00:30:00Z".into());
    let name = std::env::var("GLOBECRAFT_SHOT_NAME").unwrap_or_else(|_| "47-regional".into());
    let mut h = harness(ThemePreference::Dark);
    h.state_mut()
        .settings
        .set_layer_visible(MapLayer::Terrain, true);
    let _ = h.state_mut().run("time.set", json!({"time": time}));
    let _ = h.state_mut().run(
        "camera.set",
        json!({"lat": lat, "lon": lon, "altitude_km": altitude_km,
            "tilt_deg": tilt_deg, "heading_deg": heading_deg}),
    );
    // National servers take seconds a tile: settle, wait, settle.
    settle(&mut h, 30.0);
    for _ in 0..100 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    settle(&mut h, 30.0);
    save(&mut h, &dir, &name);
}

/// Manual probe: how the picture changes while relief loads for a fresh view.
/// Prints, every 50 ms, how much the displayed frame differs from the one before.
#[test]
#[ignore = "manual: network; prints frame-to-frame change while relief loads"]
fn relief_loading_probe() {
    use globecraft_core::layers::MapLayer;
    let mut h = harness(ThemePreference::Dark);
    h.state_mut()
        .settings
        .set_layer_visible(MapLayer::Terrain, true);
    let env_f64 = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<f64>().ok());
    let _ = h.state_mut().run(
        "camera.set",
        json!({"lat": env_f64("GLOBECRAFT_SHOT_LAT").unwrap_or(45.98),
            "lon": env_f64("GLOBECRAFT_SHOT_LON").unwrap_or(7.66),
            "altitude_km": 12.0, "tilt_deg": 65.0, "heading_deg": 200.0}),
    );
    let started = std::time::Instant::now();
    let mut before: Option<Vec<u8>> = None;
    for _ in 0..240 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let app = h.state();
        let Some(frame) = &app.frame.image else {
            println!(
                "{:5} ms  no frame yet (renderer idle: {}, loading {})",
                started.elapsed().as_millis(),
                app.frame.renderer.is_idle(),
                app.tiles.cache.inflight()
            );
            continue;
        };
        let sample: Vec<u8> = frame.pixels.iter().step_by(4 * 37).copied().collect();
        let change = before
            .as_ref()
            .filter(|old| old.len() == sample.len())
            .map(|old| {
                old.iter()
                    .zip(&sample)
                    .map(|(a, b)| f64::from(a.abs_diff(*b)))
                    .sum::<f64>()
                    / sample.len() as f64
            });
        println!(
            "{:5} ms  change {:6.2}  size {}x{}  relief gen {}  loading {}  fade step {}",
            started.elapsed().as_millis(),
            change.unwrap_or(-1.0),
            frame.width,
            frame.height,
            app.tiles.cache.elevation_generation(),
            app.tiles.cache.inflight(),
            app.tiles
                .cache
                .elevation_fade_step(std::time::Duration::from_millis(40)),
        );
        before = Some(sample);
    }
}

/// The Moon beside the Earth (F4): the camera 12° off the point opposite it, 40,000 km
/// out, with its phase. Manual.
#[test]
#[ignore = "manual: renders the Moon among the stars"]
fn moon_screenshot() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    // Two days before the first quarter of 17 December 2026: a fat crescent.
    h.state_mut()
        .run("time.set", json!({"time": "2026-12-15T12:00:00Z"}))
        .expect("time");
    let unix = h.state_mut().scene_unix();
    let frame = globecraft_core::celestial::CelestialFrame::at_unix(unix).expect("frame");
    let moon = frame.earth_fixed(frame.sky_bodies()[0].position_km);
    let (lat, lon) = (
        moon.z.atan2(moon.x.hypot(moon.y)).to_degrees(),
        moon.y.atan2(moon.x).to_degrees(),
    );
    let app = h.state_mut();
    app.run("layer.show", json!({"layer": "stars", "visible": true}))
        .expect("stars");
    app.run(
        "camera.set",
        json!({"lat": -lat + 12.0, "lon": (lon + 360.0).rem_euclid(360.0) - 180.0, "altitude_km": 40000.0}),
    )
    .expect("camera");
    settle(&mut h, 6.0);
    save(&mut h, &dir, "34d-moon-beside-the-earth");
}

/// Space behind the globe (the sky layer): the stars and the limb's glow at rest,
/// then mid-flight, where the frame renders at a fraction of the size but the stars
/// must stay sharp and in place. Manual.
#[test]
#[ignore = "manual: renders the stars at rest and while the camera flies"]
fn sky_layer_screenshots() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.run("layer.show", json!({"layer": "stars", "visible": true}))
        .expect("stars");
    app.run(
        "camera.set",
        json!({"lat": 30.0, "lon": 10.0, "altitude_km": 9000.0, "tilt_deg": 45.0}),
    )
    .expect("camera");
    settle(&mut h, 4.0);
    save(&mut h, &dir, "30-sky-at-rest");
    h.state_mut()
        .run(
            "camera.flyTo",
            json!({"lat": 30.0, "lon": 40.0, "altitude_km": 9000.0}),
        )
        .expect("fly");
    for _ in 0..3 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    save(&mut h, &dir, "31-sky-in-flight");
    // Night lights without the sun: the night side everywhere, as with the sun on.
    let app = h.state_mut();
    for (layer, visible) in [("night_lights", true), ("sunlight", false)] {
        app.run("layer.show", json!({"layer": layer, "visible": visible}))
            .expect(layer);
    }
    app.run(
        "camera.set",
        json!({"lat": 40.0, "lon": 0.0, "altitude_km": 9000.0}),
    )
    .expect("camera");
    settle(&mut h, 6.0);
    save(&mut h, &dir, "32-night-lights-without-sun");
    h.state_mut()
        .run("layer.show", json!({"layer": "sunlight", "visible": true}))
        .expect("sunlight");
    settle(&mut h, 6.0);
    save(&mut h, &dir, "33-night-lights-with-sun");
    // The sun beside the Earth: the camera 12° off the point opposite it.
    let (lat, lon) = globecraft_core::math::subsolar(h.state_mut().scene_unix());
    let app = h.state_mut();
    app.run(
        "camera.set",
        json!({"lat": -lat + 12.0, "lon": (lon + 360.0).rem_euclid(360.0) - 180.0, "altitude_km": 40000.0}),
    )
    .expect("camera");
    settle(&mut h, 6.0);
    save(&mut h, &dir, "34-sun-beside-the-earth");
    // The sun's glint on the water, over the point under the sun and from aside.
    for (offset, name) in [(0.0, "34b-glint-under-the-sun"), (35.0, "34c-glint-aside")] {
        h.state_mut()
            .run(
                "camera.set",
                json!({"lat": lat, "lon": lon + offset, "altitude_km": 12000.0, "tilt_deg": 0.0}),
            )
            .expect("camera");
        settle(&mut h, 30.0);
        save(&mut h, &dir, name);
    }
    // The cloud layer 8 km up: by day and night from afar, then close and tilted.
    let app = h.state_mut();
    app.run("layer.show", json!({"layer": "clouds", "visible": true}))
        .expect("clouds");
    app.run(
        "camera.set",
        json!({"lat": -lat + 60.0, "lon": lon + 120.0, "altitude_km": 12000.0, "tilt_deg": 0.0}),
    )
    .expect("camera");
    // The 8192-wide map is some 20 MB.
    settle(&mut h, 60.0);
    save(&mut h, &dir, "35-clouds-day-and-night");
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": lat, "lon": lon + 30.0, "altitude_km": 300.0, "tilt_deg": 70.0}),
        )
        .expect("camera");
    settle(&mut h, 8.0);
    save(&mut h, &dir, "36-clouds-close-and-tilted");
    // From below, 1 km up, looking at the horizon.
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": lat + 10.0, "lon": lon + 20.0, "altitude_km": 1.0, "tilt_deg": 85.0}),
        )
        .expect("camera");
    settle(&mut h, 8.0);
    save(&mut h, &dir, "39-clouds-from-below");
    // From afar again, the map surely loaded by now: day and night.
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": -lat + 60.0, "lon": lon + 120.0, "altitude_km": 12000.0, "tilt_deg": 0.0}),
        )
        .expect("camera");
    settle(&mut h, 6.0);
    save(&mut h, &dir, "40-clouds-day-and-night-loaded");
    // Sunsets from 2 km up: the sun 6° and half a degree over the horizon, west of
    // the point under it, looking east... toward it.
    h.state_mut()
        .run("layer.show", json!({"layer": "clouds", "visible": false}))
        .expect("clouds");
    for (elevation, name) in [(6.0, "37-sun-low"), (0.5, "38-sun-setting")] {
        let arc_km = (90.0 - elevation) * globecraft_core::EARTH_RADIUS_KM.to_radians();
        let (camera_lat, camera_lon) = globecraft_core::math::destination(lat, lon, 270.0, arc_km);
        // From there, the way back to the point under the sun.
        let heading = globecraft_core::earth_model::EarthModel::PerfectSphere
            .initial_bearing((camera_lat, camera_lon), (lat, lon))
            .expect("bearing");
        h.state_mut()
            .run(
                "camera.set",
                json!({"lat": camera_lat, "lon": camera_lon, "altitude_km": 2.0,
                    "tilt_deg": 85.0, "heading_deg": heading}),
            )
            .expect("camera");
        settle(&mut h, 8.0);
        save(&mut h, &dir, name);
    }
}

/// Zooms in by mouse wheel from 230 km to under 90 km and prints how long each UI
/// step takes and how many frames arrive per altitude band. Manual (network).
#[test]
#[ignore = "manual: times zooming through 230–90 km"]
fn zoom_lag_probe() {
    let mut h = harness(ThemePreference::Dark);
    if std::env::var_os("PROBE_TERRAIN").is_some() {
        h.state_mut()
            .run("layer.show", json!({"layer": "terrain", "visible": true}))
            .expect("terrain");
    }
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 46.6, "lon": 6.5, "altitude_km": 230.0, "tilt_deg": 0.0}),
        )
        .expect("camera");
    settle(&mut h, 8.0);
    let centre = egui::pos2(900.0, 550.0);
    h.event(egui::Event::PointerMoved(centre));
    let mut bands: std::collections::BTreeMap<i64, (u32, f64, f64, u32)> = Default::default();
    let mut last_frame = h
        .state()
        .frame
        .image
        .as_ref()
        .map(|f| Arc::as_ptr(&f.pixels));
    let started = std::time::Instant::now();
    while h.state().cam.alt > 90.0 && started.elapsed().as_secs() < 120 {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, 4.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        });
        let t = std::time::Instant::now();
        h.step();
        let ms = t.elapsed().as_secs_f64() * 1e3;
        std::thread::sleep(std::time::Duration::from_millis(16));
        let app = h.state();
        let frame = app.frame.image.as_ref().map(|f| Arc::as_ptr(&f.pixels));
        let band = (app.cam.alt / 10.0).floor() as i64 * 10;
        let entry = bands.entry(band).or_default();
        entry.0 += 1;
        entry.1 += ms;
        entry.2 = entry.2.max(ms);
        entry.3 += u32::from(frame != last_frame);
        last_frame = frame;
    }
    for (band, (steps, total, max, frames)) in bands.iter().rev() {
        println!(
            "{band:4} km: {steps:3} steps, {:6.1} ms mean, {max:6.1} ms max, {frames} frames",
            total / f64::from(*steps)
        );
    }
    let app = h.state();
    println!(
        "end: lat {:.4} lon {:.4} alt {:.1} ground {:.3}",
        app.cam.lat, app.cam.lon, app.cam.alt, app.motion.ground_km
    );
}

/// Over steep relief, close and tilted (the user's recordings of 2026-11-17): the
/// looked-at point must settle and stay, and wheel zooming must bring the camera
/// steadily closer. Prints the camera each step. Manual (network).
#[test]
#[ignore = "manual: the looked-at point over mountains, at rest and while zooming"]
fn pivot_over_mountains_probe() {
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.run("layer.show", json!({"layer": "terrain", "visible": true}))
        .expect("terrain");
    app.run(
        "camera.set",
        json!({"lat": 30.18, "lon": 80.17, "altitude_km": 3.0, "tilt_deg": 70.0, "heading_deg": 354.0}),
    )
    .expect("camera");
    settle(&mut h, 15.0);
    let print = |h: &Harness<'static, App>, what: &str| {
        let app = h.state();
        println!(
            "{what:8} lat {:.5} lon {:.5} alt {:7.3} km, point {:6.3} km high",
            app.cam.lat, app.cam.lon, app.cam.alt, app.motion.ground_km
        );
    };
    for _ in 0..10 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(100));
        print(&h, "rest");
    }
    h.event(egui::Event::PointerMoved(egui::pos2(900.0, 550.0)));
    for _ in 0..20 {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, 4.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(50));
        print(&h, "zoom in");
    }
    // Turning (as the ring does): the turn's centre must stay where it is.
    h.state_mut().cam.tilt = 75.0;
    for _ in 0..30 {
        h.state_mut().cam.heading += 4.0;
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(30));
        print(&h, "turn");
    }
    settle(&mut h, 2.0);
    print(&h, "after");
}

/// A jump onto Everest's flank, 500 m from the face: every elevation level arrives
/// at once and grows in, and the looked-at point starts at sea level inside the
/// mountain. The first frame must come within seconds and the camera stay where it
/// was put (it took half a minute and ended inside the rock, 2026-11-17). Prints
/// the camera each second (`PROBE_SECONDS`, 25). Manual (network).
#[test]
#[ignore = "manual: a jump onto Everest, its first frame and its camera"]
fn mountain_jump_probe() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.run("layer.show", json!({"layer": "terrain", "visible": true}))
        .expect("terrain");
    app.run(
        "camera.set",
        json!({"lat": 28.0025, "lon": 86.9389, "altitude_km": 0.5, "tilt_deg": 75.0, "heading_deg": 210.0}),
    )
    .expect("camera");
    let seconds: u32 = std::env::var("PROBE_SECONDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(25);
    for second in 0..seconds {
        settle(&mut h, 1.0);
        let app = h.state();
        println!(
            "{second:2} s: lat {:.5} lon {:.5} alt {:.3} km tilt {:.1} point {:.3} km, frame {}, idle {}",
            app.cam.lat,
            app.cam.lon,
            app.cam.alt,
            app.cam.tilt,
            app.motion.ground_km,
            app.frame.image.is_some(),
            app.frame.renderer.is_idle()
        );
    }
    save(&mut h, &dir, "40-mountain-jump");
}

/// A close tilted view from cold (roadmap B5): when the far third of the frame, the
/// middle and the near third stop changing as imagery lands, and how many tiles are
/// still loading. Saves the view at 5, 15 and 40 s. Manual (network).
#[test]
#[ignore = "manual: needs network; how a tilted view fills in, near to far"]
fn tilted_far_field_probe() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot directory");
    let mut h = harness(ThemePreference::Dark);
    let env_f64 = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<f64>().ok());
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": env_f64("GLOBECRAFT_SHOT_LAT").unwrap_or(40.74),
                "lon": env_f64("GLOBECRAFT_SHOT_LON").unwrap_or(-73.99),
                "altitude_km": env_f64("GLOBECRAFT_SHOT_ALT").unwrap_or(3.0),
                "tilt_deg": env_f64("GLOBECRAFT_SHOT_TILT").unwrap_or(80.0),
                "heading_deg": 30.0}),
        )
        .expect("camera");
    let started = std::time::Instant::now();
    let mut before: Option<[Vec<u8>; 3]> = None;
    let mut settled = [0u128; 3];
    for step in 0..400 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(100));
        let elapsed = started.elapsed().as_millis();
        for (at, name) in [(50, "tilted-5s"), (150, "tilted-15s"), (399, "tilted-40s")] {
            if step == at {
                save(&mut h, &dir, name);
            }
        }
        let app = h.state();
        let Some(frame) = &app.frame.image else {
            continue;
        };
        // Bands of rows: the far third (top, below the sky), the middle, the near third.
        let band = |band: usize| -> Vec<u8> {
            let rows = frame.height / 3;
            let row_bytes = frame.width * 4;
            frame.pixels[band * rows * row_bytes..(band + 1) * rows * row_bytes]
                .iter()
                .step_by(4 * 29)
                .copied()
                .collect()
        };
        let now = [band(0), band(1), band(2)];
        if let Some(old) = &before
            && old[0].len() == now[0].len()
        {
            let mut line = format!("{elapsed:6} ms  loading {:3}", app.tiles.cache.inflight());
            for index in 0..3 {
                let change = old[index]
                    .iter()
                    .zip(&now[index])
                    .map(|(a, b)| f64::from(a.abs_diff(*b)))
                    .sum::<f64>()
                    / now[index].len() as f64;
                if change > 0.3 {
                    settled[index] = elapsed;
                }
                line += &format!("  {}: {change:5.2}", ["far", "mid", "near"][index]);
            }
            if step % 10 == 0 {
                println!("{line}");
            }
        }
        before = Some(now);
    }
    println!(
        "last change: far {} ms, middle {} ms, near {} ms",
        settled[0], settled[1], settled[2]
    );
}

/// Looking around past the horizon (roadmap C8): from 2 km over the Alps, the view
/// raised 30° into the afternoon sky, then 30° more, then by night. Manual (network).
#[test]
#[ignore = "manual: needs network; the view raised into the sky"]
fn look_up_screenshots() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot directory");
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.run("layer.show", json!({"layer": "clouds", "visible": true}))
        .expect("clouds");
    // 2026-11-18 14:00 UTC: afternoon over the Alps.
    app.run("time.set", json!({"time": 1_795_010_400.0}))
        .expect("time");
    app.run(
        "camera.set",
        json!({"lat": 46.5, "lon": 8.0, "altitude_km": 2.0, "tilt_deg": 80.0, "heading_deg": 200.0}),
    )
    .expect("camera");
    settle(&mut h, 20.0);
    save(&mut h, &dir, "look-up-0");
    for (name, raise) in [("look-up-30", 30.0), ("look-up-60", 30.0)] {
        let reply = h
            .state_mut()
            .run("camera.lookAround", json!({"raise_deg": raise}))
            .expect("look up");
        println!("{reply}");
        settle(&mut h, 15.0);
        save(&mut h, &dir, name);
    }
    h.state_mut()
        .run("time.set", json!({"time": 1_795_042_800.0}))
        .expect("night");
    settle(&mut h, 15.0);
    save(&mut h, &dir, "look-up-night");
}

/// The timeline with its track (roadmap C4), set three days back with a day's window
/// of events and the clouds and night lights on; then a tilted view across the change
/// of Esri's imagery sources between levels 11 and 12 (roadmap C6). Manual (network).
#[test]
#[ignore = "manual: needs network; the timeline's track and imagery levels' colours"]
fn timeline_and_levels_screenshots() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot directory");
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    for (id, params) in [
        ("layer.show", json!({"layer": "clouds", "visible": true})),
        (
            "layer.show",
            json!({"layer": "night_lights", "visible": true}),
        ),
        ("ui.timeline", json!({"on": true})),
        ("time.step", json!({"hours": -72.0})),
        ("time.window", json!({"hours": 24.0})),
        (
            "camera.set",
            json!({"lat": 46.3, "lon": 8.3, "altitude_km": 40.0, "tilt_deg": 75.0, "heading_deg": 20.0}),
        ),
    ] {
        app.run(id, params)
            .unwrap_or_else(|error| panic!("{id}: {error}"));
    }
    settle(&mut h, 40.0);
    save(&mut h, &dir, "timeline-track");
    h.state_mut()
        .run("time.range", json!({"days": 365.0}))
        .expect("range");
    settle(&mut h, 5.0);
    save(&mut h, &dir, "timeline-track-year");
    // By day, without the clouds: the near ground at levels 12 and finer, the far at 11
    // and coarser (2026-11-15 11:00 UTC).
    let app = h.state_mut();
    app.run("layer.show", json!({"layer": "clouds", "visible": false}))
        .expect("clouds");
    app.run("time.set", json!({"time": 1_794_740_400.0}))
        .expect("time");
    settle(&mut h, 40.0);
    save(&mut h, &dir, "levels-day");
}

/// Relief while the view turns, as Julien moves it (2026-11-24: "I still don't quite
/// see the improvements"): over the Alps with 3D terrain and the sun, after the tiles
/// have loaded, 120 interface steps of about 16 ms turning 0.5° each, then the wait
/// for the sharp frame once the turn stops. Prints the globe frames shown, their sizes,
/// how many each renderer drew, and the GPU's status. Manual (network; on the Mac it
/// times Metal). `PROBE_LAT`, `PROBE_LON`, `PROBE_ALT_KM`, `PROBE_TILT`.
#[test]
#[ignore = "manual: needs network; relief frames while turning"]
fn relief_turn_frames() {
    let mut h = harness(ThemePreference::Dark);
    let env = |name: &str, default: f64| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(default)
    };
    let app = h.state_mut();
    for layer in ["terrain", "sunlight"] {
        app.run("layer.show", json!({"layer": layer, "visible": true}))
            .expect(layer);
    }
    app.run(
        "camera.set",
        json!({"lat": env("PROBE_LAT", 46.55), "lon": env("PROBE_LON", 8.0),
            "altitude_km": env("PROBE_ALT_KM", 16.0), "tilt_deg": env("PROBE_TILT", 70.0),
            "heading_deg": 0.0}),
    )
    .expect("camera");
    settle(&mut h, 90.0);
    let shown = |h: &Harness<'static, App>| {
        h.state()
            .frame
            .image
            .as_ref()
            .map(|f| (Arc::as_ptr(&f.pixels), f.width, f.height))
    };
    let before = globecraft_render::backend::status();
    let mut last = shown(&h);
    let mut sizes: std::collections::BTreeMap<(usize, usize), usize> = Default::default();
    let mut arrivals = Vec::new();
    let turning = std::time::Instant::now();
    for step in 0..120 {
        h.state_mut()
            .run(
                "camera.set",
                json!({"heading_deg": 0.5 * f64::from(step + 1)}),
            )
            .expect("turn");
        h.step();
        let now = shown(&h);
        if now.map(|f| f.0) != last.map(|f| f.0) {
            if let Some((_, w, h)) = now {
                *sizes.entry((w, h)).or_default() += 1;
            }
            arrivals.push(turning.elapsed().as_secs_f64() * 1e3);
        }
        last = now;
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    let turned = turning.elapsed().as_secs_f64() * 1e3;
    let during = globecraft_render::backend::status();
    // After the turn: until a frame of the full size is shown.
    let stopped = std::time::Instant::now();
    let full = loop {
        h.step();
        let now = shown(&h);
        if now.map(|f| f.0) != last.map(|f| f.0)
            && now.is_some_and(|(_, w, _)| sizes.keys().all(|&(seen, _)| w > seen))
        {
            break Some(stopped.elapsed().as_secs_f64() * 1e3);
        }
        last = now;
        if stopped.elapsed().as_secs() > 10 {
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
    };
    let gaps: Vec<f64> = arrivals.windows(2).map(|w| w[1] - w[0]).collect();
    let mut sorted = gaps.clone();
    sorted.sort_by(f64::total_cmp);
    let at = |share: f64| {
        sorted
            .get(((sorted.len() as f64 * share) as usize).min(sorted.len().saturating_sub(1)))
            .copied()
            .unwrap_or(f64::NAN)
    };
    println!(
        "RELIEF TURN: {} globe frames in {turned:.0} ms ({:.1} a second); between frames median {:.0} ms, 90th {:.0} ms, longest {:.0} ms; sizes {sizes:?}",
        arrivals.len(),
        arrivals.len() as f64 / turned * 1e3,
        at(0.5),
        at(0.9),
        sorted.last().copied().unwrap_or(f64::NAN),
    );
    println!(
        "RELIEF TURN: drawn by the GPU {} and by the CPU {} while turning; sharp frame {full:?} ms after the turn stopped; GPU {:?}, note {:?}",
        during.gpu_frames - before.gpu_frames,
        during.cpu_frames - before.cpu_frames,
        during.adapter,
        during.note,
    );
}

/// The interface thread's time per frame while the view turns slowly over New York
/// at 1.2 km with the buildings on (roadmap B1, B7): after the tiles have loaded,
/// 120 steps of 0.25° each, the mean and the slowest step, and how many new globe
/// frames arrived. Manual (network).
#[test]
#[ignore = "manual: needs network; interface time per frame over a dense city"]
fn city_turn_frame_times() {
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    // PROBE_NO_BUILDINGS: the same turn without them.
    let buildings = std::env::var_os("PROBE_NO_BUILDINGS").is_none();
    app.run(
        "layer.show",
        json!({"layer": "buildings", "visible": buildings}),
    )
    .expect("buildings");
    // PROBE_CLOUDS: with the clouds on; PROBE_ALT_KM: from higher up.
    if std::env::var_os("PROBE_CLOUDS").is_some() {
        app.run("layer.show", json!({"layer": "clouds", "visible": true}))
            .expect("clouds");
    }
    let altitude_km = std::env::var("PROBE_ALT_KM")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(1.2);
    app.run(
        "camera.set",
        json!({"lat": 40.752, "lon": -73.985, "altitude_km": altitude_km, "tilt_deg": 65.0, "heading_deg": 30.0}),
    )
    .expect("camera");
    settle(&mut h, 60.0);
    let mut times = Vec::new();
    let mut frames = 0;
    let mut last = h
        .state()
        .frame
        .image
        .as_ref()
        .map(|f| Arc::as_ptr(&f.pixels));
    // PROBE_RESIZE: the window grows a few points a step instead (user, 2026-11-21:
    // "why is making the screen bigger so laggy?").
    let resize = std::env::var_os("PROBE_RESIZE").is_some();
    let size = h.ctx.content_rect().size();
    for step in 0..120 {
        if resize {
            h.set_size(size + egui::vec2(4.0, 3.0) * step as f32);
        } else {
            let heading = 30.0 + 0.25 * f64::from(step);
            h.state_mut()
                .run("camera.set", json!({"heading_deg": heading}))
                .expect("turn");
        }
        let started = std::time::Instant::now();
        h.step();
        times.push(started.elapsed().as_secs_f64() * 1e3);
        let shown = h
            .state()
            .frame
            .image
            .as_ref()
            .map(|f| Arc::as_ptr(&f.pixels));
        frames += usize::from(shown != last);
        last = shown;
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
    times.sort_by(f64::total_cmp);
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    println!(
        "interface step: {mean:.1} ms mean, {:.1} ms median, {:.1} ms 95th, {:.1} ms slowest; {frames} globe frames in 120 steps",
        times[times.len() / 2],
        times[times.len() * 95 / 100],
        times[times.len() - 1]
    );
}

/// A playing timeline with the sun on: how many of the frames finished reach the
/// screen (user 2026-11-19: playback very choppy, mostly the sunlight). Prints the
/// globe frames shown in 120 interface steps of ~16 ms and the scene time covered.
#[test]
#[ignore = "manual probe: plays the timeline and counts the frames shown"]
fn timeline_playback_frames() {
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.run("layer.show", json!({"layer": "sunlight", "visible": true}))
        .expect("sunlight");
    // PROBE_ALT_KM, PROBE_TILT, PROBE_LAT, PROBE_LON: the view (default the whole
    // globe from 14,000 km); PROBE_RELIEF=1 turns 3D terrain on.
    let env = |name: &str, default: f64| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(default)
    };
    if std::env::var("PROBE_RELIEF").is_ok_and(|v| v == "1") {
        app.run("layer.show", json!({"layer": "terrain", "visible": true}))
            .expect("terrain");
    }
    app.run(
        "camera.set",
        json!({"lat": env("PROBE_LAT", 20.0), "lon": env("PROBE_LON", 10.0),
               "altitude_km": env("PROBE_ALT_KM", 14_000.0), "tilt_deg": env("PROBE_TILT", 0.0)}),
    )
    .expect("camera");
    settle(&mut h, 10.0);
    // PROBE_SPEED: hours of scene time a second.
    let speed = std::env::var("PROBE_SPEED")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(1.0);
    // PROBE_SCRUB=1: the time moved step by step as the timeline's handle is dragged
    // (each interface step `time.step` by the speed's share), not played.
    let scrub = std::env::var("PROBE_SCRUB").is_ok_and(|v| v == "1");
    if !scrub {
        h.state_mut()
            .run("time.play", json!({"hours_per_second": speed}))
            .expect("play");
    }
    let started_at = h.state().scene_unix();
    let shown_ptr = |h: &Harness<'static, App>| {
        h.state()
            .frame
            .image
            .as_ref()
            .map(|f| Arc::as_ptr(&f.pixels))
    };
    let mut last = shown_ptr(&h);
    let mut frames = 0;
    let started = std::time::Instant::now();
    let (mut last_at, mut gaps, mut sizes) = (0.0, Vec::new(), std::collections::BTreeMap::new());
    for _ in 0..120 {
        if scrub {
            h.state_mut()
                .run("time.step", json!({"hours": speed * 0.016}))
                .expect("step");
        }
        h.step();
        let shown = shown_ptr(&h);
        if shown != last {
            frames += 1;
            let at = started.elapsed().as_secs_f64() * 1e3;
            gaps.push(at - last_at);
            last_at = at;
            if let Some(frame) = &h.state().frame.image {
                *sizes.entry((frame.width, frame.height)).or_insert(0) += 1;
            }
        }
        last = shown;
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    let elapsed = started.elapsed().as_secs_f64();
    gaps.sort_by(f64::total_cmp);
    let at = |share: f64| {
        gaps.get(((gaps.len() as f64 * share) as usize).min(gaps.len().saturating_sub(1)))
            .copied()
            .unwrap_or(0.0)
    };
    println!(
        "PLAYBACK: {frames} globe frames shown in 120 steps ({:.1} a second); scene time moved {:.0} min; between frames median {:.0} ms, 90th {:.0}, longest {:.0}; sizes {sizes:?}",
        frames as f64 / elapsed,
        (h.state().scene_unix() - started_at) / 60.0,
        at(0.5),
        at(0.9),
        at(1.0),
    );
}

/// The timeline with a loop (its row of handles under the dates), and the Clouds
/// button's drop-down of the cloud map's detail (user, 2026-11-19).
#[test]
#[ignore = "writes screenshots; run with GLOBECRAFT_SHOTS=<dir>"]
fn loop_and_cloud_detail_screenshots() {
    use egui_kittest::kittest::Queryable;
    let Some(dir) = std::env::var_os("GLOBECRAFT_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("screenshot dir");
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.settings.workspace.ribbon_tab = globecraft_core::commands::Tab::Live;
    for (id, params) in [
        ("ui.timeline", json!({"on": true})),
        ("time.step", json!({"hours": -72.0})),
    ] {
        app.run(id, params)
            .unwrap_or_else(|error| panic!("{id}: {error}"));
    }
    let unix = app.scene_unix();
    app.run(
        "time.loop",
        json!({"from": unix - 86_400.0, "to": unix + 43_200.0}),
    )
    .expect("loop");
    settle(&mut h, 2.0);
    save(&mut h, &dir, "timeline-loop");
    // The Clouds button's label opens its menu.
    let clouds = h.get_by_label("Clouds").rect();
    let at = egui::pos2(clouds.center().x, clouds.max.y - 6.0);
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.event(egui::Event::PointerMoved(at));
    h.step();
    h.event(button(true));
    h.step();
    h.event(button(false));
    settle(&mut h, 0.5);
    save(&mut h, &dir, "clouds-detail-menu");
    assert!(
        !h.state().layer(globecraft_core::layers::MapLayer::Clouds),
        "opening the menu does not switch the layer"
    );
}

/// Terrain shadows at sunrise over the Adamello (user's recording, 2026-11-20 22:48:
/// "buggy and weird shadow during sunrise/set"): settled at 06:29 UTC, then the
/// frames while the time plays a few minutes on. Writes `sunrise-*.png`.
#[test]
#[ignore = "manual: needs network; terrain shadows at sunrise while the time plays"]
fn sunrise_shadow_screenshots() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot directory");
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    let env_f64 = |name: &str, or: f64| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(or)
    };
    for (id, params) in [
        ("layer.show", json!({"layer": "terrain", "visible": true})),
        (
            "layer.show",
            json!({"layer": "sunlight", "visible": std::env::var_os("PROBE_NO_SUN").is_none()}),
        ),
        (
            "camera.set",
            json!({"lat": 46.0934, "lon": 10.5336, "altitude_km": env_f64("PROBE_ALT_KM", 9.0),
                "tilt_deg": env_f64("PROBE_TILT", 72.0), "heading_deg": 30.0}),
        ),
        (
            "time.set",
            json!({"time": env_f64("PROBE_TIME", 1_795_156_140.0)}),
        ),
    ] {
        app.run(id, params)
            .unwrap_or_else(|error| panic!("{id}: {error}"));
    }
    settle(&mut h, 60.0);
    save(&mut h, &dir, "sunrise-rest");
    // PROBE_SIZES: the same moment drawn at the full size and a motion frame's.
    if std::env::var_os("PROBE_SIZES").is_some() {
        let app = h.state_mut();
        let (fw, fh) = app
            .frame
            .image
            .as_ref()
            .map(|f| (f.width, f.height))
            .expect("a frame");
        for (name, w, hh) in [("full", fw, fh), ("small", fw * 28 / 100, fh * 28 / 100)] {
            let basis = app.view_basis(fw as f64 / fh as f64);
            let cfg = app.frame_config(w, hh, w as f32 / fw as f32);
            let view = globecraft_render::render_view(w, hh, &basis, &cfg, &app.tiles.cache);
            image::RgbaImage::from_raw(w as u32, hh as u32, view.pixels)
                .expect("pixels")
                .save(dir.join(format!("sizes-{name}.png")))
                .expect("save");
            println!("{name}: {w}x{hh}, {} tiles missing", view.requests.len());
        }
        return;
    }
    // PROBE_MOTION_SCALE: the playing frames' size (1 = as at rest).
    if let Ok(scale) = std::env::var("PROBE_MOTION_SCALE") {
        h.state_mut().settings.motion_resolution_relief = scale.parse().ok();
    }
    // The recording's pace: about a minute of scene time a second.
    h.state_mut()
        .run(
            "time.play",
            json!({"hours_per_second": env_f64("PROBE_SPEED", 0.02)}),
        )
        .expect("play");
    for shot in 0..4 {
        for _ in 0..30 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        let app = h.state();
        println!(
            "shot {shot}: loading {}, relief generation {}, frame {:?}",
            app.tiles.cache.inflight(),
            app.tiles.cache.elevation_generation(),
            app.frame.image.as_ref().map(|f| (f.width, f.height)),
        );
        save(&mut h, &dir, &format!("sunrise-play-{shot}"));
    }
    // The globe's own raster of the last playing frame, at its size.
    if let Some(frame) = &h.state().frame.image {
        let raw = image::RgbaImage::from_raw(
            frame.width as u32,
            frame.height as u32,
            frame.pixels.to_vec(),
        )
        .expect("frame pixels");
        raw.save(dir.join("sunrise-play-raster.png"))
            .expect("save raster");
    }
    // The last moment at rest, at full size.
    h.state_mut().run("time.pause", json!({})).expect("pause");
    settle(&mut h, 30.0);
    save(&mut h, &dir, "sunrise-after");
    if let Some(frame) = &h.state().frame.image {
        image::RgbaImage::from_raw(
            frame.width as u32,
            frame.height as u32,
            frame.pixels.to_vec(),
        )
        .expect("frame pixels")
        .save(dir.join("sunrise-after-raster.png"))
        .expect("save raster");
    }
}

/// GlobeCraft at the places and moments of Julien's Bing Maps sun recordings
/// (2026-11-21): the standard to reach. Writes `bing-<view>.png`; `PROBE_ONLY`
/// keeps the views whose name starts with it.
#[test]
#[ignore = "manual: needs network; compare with the Bing recordings"]
fn bing_sun_comparison() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot directory");
    let only = std::env::var("PROBE_ONLY").unwrap_or_default();
    // name, centre, altitude km, tilt, heading, Unix time
    // Julien's recording of 2026-11-22 09:21 (Manhattan from 139 m, looking south-west)
    // and his screenshot from 12,695 km come first.
    let views: [(&str, f64, f64, f64, f64, f64, f64); 36] = [
        // Julien's recording over Antarctica (2026-11-22 22:50): past Web Mercator's
        // limit the relief stood on its tiles' edge row.
        (
            "julien-pole-2150",
            -85.38,
            165.51,
            21.0,
            80.0,
            41.0,
            1_795_384_200.0,
        ),
        (
            "julien-fuji-0727",
            35.38737,
            138.63678,
            5.0,
            82.0,
            231.0,
            1_795_246_020.0,
        ),
        (
            "julien-midtown-1157",
            40.766722,
            -73.989692,
            0.292,
            78.0,
            306.0,
            1_795_348_620.0,
        ),
        (
            "julien-midtown-1210",
            40.766722,
            -73.989692,
            0.292,
            78.0,
            306.0,
            1_795_349_400.0,
        ),
        (
            "julien-midtown-1230",
            40.766722,
            -73.989692,
            0.292,
            78.0,
            306.0,
            1_795_350_600.0,
        ),
        (
            "julien-nyc-1215",
            40.722_97,
            -73.983_22,
            0.139,
            80.0,
            241.0,
            1_795_608_900.0,
        ),
        (
            "julien-nyc-1230",
            40.722_97,
            -73.983_22,
            0.139,
            80.0,
            241.0,
            1_795_609_800.0,
        ),
        (
            "julien-alps-1558",
            45.48456,
            7.67664,
            4.0,
            78.0,
            247.0,
            1_795_276_680.0,
        ),
        (
            "julien-alps-0620",
            45.48456,
            7.67664,
            4.0,
            78.0,
            247.0,
            1_795_242_000.0,
        ),
        (
            "julien-alps-0650",
            45.48456,
            7.67664,
            4.0,
            78.0,
            247.0,
            1_795_243_800.0,
        ),
        (
            "julien-alps-0730",
            45.48456,
            7.67664,
            4.0,
            78.0,
            247.0,
            1_795_246_200.0,
        ),
        (
            "julien-odake-0735",
            35.70573,
            138.97513,
            2.0,
            80.0,
            242.0,
            1_795_332_900.0,
        ),
        (
            "julien-nyc-1144",
            40.722_97,
            -73.983_22,
            0.139,
            80.0,
            241.0,
            1_795_607_040.0,
        ),
        (
            "julien-nyc-1208",
            40.722_97,
            -73.983_22,
            0.139,
            80.0,
            241.0,
            1_795_608_480.0,
        ),
        (
            "julien-nyc-1302",
            40.722_97,
            -73.983_22,
            0.139,
            80.0,
            241.0,
            1_795_611_720.0,
        ),
        (
            "julien-nyc-1623",
            40.722_97,
            -73.983_22,
            0.139,
            80.0,
            241.0,
            1_795_623_780.0,
        ),
        (
            "julien-nyc-1902",
            40.722_97,
            -73.983_22,
            0.139,
            80.0,
            241.0,
            1_795_633_320.0,
        ),
        (
            "julien-nyc-2052",
            40.722_97,
            -73.983_22,
            0.139,
            80.0,
            241.0,
            1_795_639_920.0,
        ),
        (
            "julien-nyc-2130",
            40.722_97,
            -73.983_22,
            0.139,
            80.0,
            241.0,
            1_795_642_200.0,
        ),
        (
            "julien-nyc-2156",
            40.722_97,
            -73.983_22,
            0.139,
            80.0,
            241.0,
            1_795_643_760.0,
        ),
        (
            "julien-space-1100",
            32.237,
            91.485,
            12_695.0,
            0.0,
            206.0,
            1_795_345_200.0,
        ),
        (
            "nyc-skyline-0628",
            40.774,
            -74.012,
            0.35,
            87.0,
            110.0,
            1_795_260_480.0,
        ),
        (
            "nyc-skyline-0642",
            40.774,
            -74.012,
            0.35,
            87.0,
            110.0,
            1_795_261_320.0,
        ),
        (
            "nyc-skyline-0651",
            40.774,
            -74.012,
            0.35,
            87.0,
            110.0,
            1_795_261_860.0,
        ),
        (
            "nyc-skyline-1355",
            40.774,
            -74.012,
            0.35,
            87.0,
            110.0,
            1_795_287_300.0,
        ),
        (
            "nyc-skyline-1619",
            40.774,
            -74.012,
            0.35,
            87.0,
            110.0,
            1_795_295_940.0,
        ),
        (
            "nyc-skyline-1631",
            40.774,
            -74.012,
            0.35,
            87.0,
            110.0,
            1_795_296_660.0,
        ),
        (
            "nyc-midtown-0642",
            40.752,
            -73.985,
            1.2,
            70.0,
            330.0,
            1_795_261_320.0,
        ),
        (
            "nyc-midtown-0651",
            40.752,
            -73.985,
            1.2,
            70.0,
            330.0,
            1_795_261_860.0,
        ),
        (
            "nyc-midtown-0658",
            40.752,
            -73.985,
            1.2,
            70.0,
            330.0,
            1_795_262_280.0,
        ),
        (
            "berlin-0719",
            52.5208,
            13.4094,
            1.5,
            72.0,
            20.0,
            1_795_241_940.0,
        ),
        (
            "berlin-0742",
            52.5208,
            13.4094,
            1.5,
            72.0,
            20.0,
            1_795_243_320.0,
        ),
        (
            "annapurna-0620",
            28.55,
            83.85,
            25.0,
            70.0,
            20.0,
            1_795_221_300.0,
        ),
        (
            "annapurna-0635",
            28.55,
            83.85,
            25.0,
            70.0,
            20.0,
            1_795_222_200.0,
        ),
        (
            "annapurna-0645",
            28.55,
            83.85,
            25.0,
            70.0,
            20.0,
            1_795_222_800.0,
        ),
        (
            "annapurna-0700",
            28.55,
            83.85,
            25.0,
            70.0,
            20.0,
            1_795_223_700.0,
        ),
    ];
    let mut h = harness(ThemePreference::Dark);
    for layer in ["terrain", "buildings", "sunlight"] {
        h.state_mut()
            .run("layer.show", json!({"layer": layer, "visible": true}))
            .expect(layer);
    }
    for (name, lat, lon, alt, tilt, heading, time) in views {
        if !name.starts_with(&only) {
            continue;
        }
        let app = h.state_mut();
        app.run(
            "camera.set",
            json!({"lat": lat, "lon": lon, "altitude_km": alt, "tilt_deg": tilt,
                "heading_deg": heading}),
        )
        .expect("camera");
        app.run("time.set", json!({"time": time})).expect("time");
        settle(&mut h, 45.0);
        save(&mut h, &dir, &format!("bing-{name}"));
    }
}

/// The plain basemap: the relief and buildings in one colour, lit by the sun and
/// shaded (Julien, 2026-12-02). Over the Alps tilted, with the sun and without; then
/// close over Bremen's houses. Needs network for the heights and blocks; manual.
#[test]
#[ignore = "manual: needs network; renders the plain basemap over the Alps"]
fn plain_basemap_screenshot() {
    use globecraft_core::layers::MapLayer;
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    h.state_mut()
        .run("layer.basemap", json!({"basemap": "plain"}))
        .unwrap();
    h.state_mut()
        .run("time.set", json!({"time": "2026-06-21T15:00:00Z"}))
        .unwrap();
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 46.0, "lon": 7.75, "altitude_km": 16.0, "tilt_deg": 65.0, "heading_deg": 20.0}),
        )
        .unwrap();
    settle(&mut h, 20.0);
    save(&mut h, &dir, "plain-alps-sun");
    h.state_mut()
        .settings
        .set_layer_visible(MapLayer::Sunlight, false);
    settle(&mut h, 4.0);
    save(&mut h, &dir, "plain-alps-no-sun");
    h.state_mut()
        .settings
        .set_layer_visible(MapLayer::Sunlight, true);
    h.state_mut()
        .settings
        .set_layer_visible(MapLayer::Buildings, true);
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 53.0758, "lon": 8.8072, "altitude_km": 0.4, "tilt_deg": 60.0, "heading_deg": 30.0}),
        )
        .unwrap();
    settle(&mut h, 20.0);
    save(&mut h, &dir, "plain-bremen-buildings");
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 40.0, "lon": 10.0, "altitude_km": 9000.0, "tilt_deg": 0.0, "heading_deg": 0.0}),
        )
        .unwrap();
    settle(&mut h, 10.0);
    save(&mut h, &dir, "plain-globe");
}

/// A jump from mountains to lowland (camera.set, a search, a link) brings the
/// looked-at point down onto the low ground: it stayed at the mountains' height in
/// the air, and the camera that far too high (found 2 Dec: Bremen at 0.4 km after the
/// Alps showed 3.2 km). Needs network for the heights; manual.
#[test]
#[ignore = "manual: needs network for the heights"]
fn a_jump_down_from_mountains_lands_on_the_low_ground() {
    use globecraft_core::layers::MapLayer;
    let mut h = harness(ThemePreference::Dark);
    h.state_mut()
        .settings
        .set_layer_visible(MapLayer::Terrain, true);
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 46.0, "lon": 7.75, "altitude_km": 16.0, "tilt_deg": 65.0, "heading_deg": 20.0}),
        )
        .unwrap();
    settle(&mut h, 20.0);
    let alps = h.state().motion.ground_km;
    assert!(alps > 1.5, "the Alps' ground under the view: {alps} km");
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 53.0758, "lon": 8.8072, "altitude_km": 0.4, "tilt_deg": 60.0, "heading_deg": 30.0}),
        )
        .unwrap();
    settle(&mut h, 20.0);
    let bremen = h.state().motion.ground_km;
    assert!(
        bremen < 0.1,
        "the looked-at point stayed in the air at {bremen} km"
    );
    assert!(
        (h.state().cam.alt - 0.4).abs() < 0.05,
        "{}",
        h.state().cam.alt
    );
}
