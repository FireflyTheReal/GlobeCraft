//! Live flights and symbols against a local fake server.
use super::*;

/// A selected flight: its track so far coloured by altitude, the rest
/// of its way to its destination dashed, both airports and the route card. Made-up
/// Frankfurt to New York flight over the Atlantic; nothing is downloaded. Manual.
#[test]
#[ignore = "manual: renders a selected flight's track, route and card"]
fn selected_flight_screenshot() {
    use globecraft_data::aircraft::{
        Aircraft,
        route::{Route, RouteAirport, SelectedFlight, TrackPoint},
    };
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let (frankfurt, new_york) = ((50.033, 8.570), (40.640, -73.779));
    // Three hours along the great circle, one point a minute, climbing for 25 min.
    let now = globecraft_core::math::now_unix();
    let path = globecraft_core::math::great_circle(frankfurt, new_york, 480);
    let track: Vec<TrackPoint> = path[..=180]
        .iter()
        .enumerate()
        .map(|(minute, point)| {
            let (lat, lon) = globecraft_core::math::v3_to_ll(*point);
            TrackPoint {
                unix: now - 60.0 * (180 - minute) as f64 - 4.0,
                lat,
                lon,
                altitude_feet: Some((minute as f64 * 1500.0).min(37_000.0)),
            }
        })
        .collect();
    let last = *track.last().expect("track");
    let next = globecraft_core::math::v3_to_ll(path[181]);
    let heading = {
        let (a, b) = (
            (last.lat.to_radians(), last.lon.to_radians()),
            (next.0.to_radians(), next.1.to_radians()),
        );
        let y = (b.1 - a.1).sin() * b.0.cos();
        let x = a.0.cos() * b.0.sin() - a.0.sin() * b.0.cos() * (b.1 - a.1).cos();
        y.atan2(x).to_degrees().rem_euclid(360.0)
    };
    let airport = |code: &str, name: &str, (lat, lon): (f64, f64)| RouteAirport {
        code: code.into(),
        name: name.into(),
        lat,
        lon,
    };
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.run("layer.show", json!({"layer": "flights", "visible": true}))
        .expect("layer");
    app.picked.flight.set(SelectedFlight {
        hex: "3c6a9a".into(),
        callsign: "DLH400".into(),
        track: track.into(),
        aircraft: globecraft_data::aircraft::route::AircraftInfo {
            description: Some("BOEING 747-8".into()),
            operator: Some("Lufthansa".into()),
            year: Some("2015".into()),
        },
        route: Some(Route {
            origin: airport("FRA", "Frankfurt am Main", frankfurt),
            destination: airport("JFK", "New York", new_york),
            plausible: true,
        }),
        position: Some(Aircraft {
            hex: "3c6a9a".into(),
            callsign: "DLH400".into(),
            latitude: last.lat,
            longitude: last.lon,
            heading_deg: heading,
            speed_knots: Some(482.0),
            altitude_feet: Some(37_000.0),
            vertical_rate_fpm: Some(0.0),
            turn_rate_deg_s: None,
            observed_unix: now - 4.0,
            details: Some(Arc::new(globecraft_data::aircraft::AircraftDetails {
                registration: Some("D-ABYT".into()),
                type_code: Some("B748".into()),
                category: Some("A5".into()),
                squawk: Some("2311".into()),
                geometric_altitude_feet: Some(37_425.0),
                indicated_airspeed_knots: Some(262.0),
                true_airspeed_knots: Some(478.0),
                mach: Some(0.84),
                wind: Some((265.0, 62.0)),
                outside_air_celsius: Some(-56.0),
                selected_altitude_feet: Some(37_008.0),
                selected_heading_deg: Some(281.0),
                source: Some("adsb_icao".into()),
                ..Default::default()
            })),
            class: globecraft_data::aircraft::AircraftClass::Heavy,
        }),
        route_known: true,
        error: None,
    });
    app.run(
        "camera.set",
        json!({"lat": 52.0, "lon": -30.0, "altitude_km": 7000.0}),
    )
    .expect("camera");
    settle(&mut h, 3.0);
    save(&mut h, &dir, "29-selected-flight");
    // From behind Frankfurt, tilted: the track climbs from the ground to its height.
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 50.4, "lon": 9.6, "altitude_km": 60.0, "tilt_deg": 74.0, "heading_deg": 290.0}),
        )
        .expect("camera");
    settle(&mut h, 3.0);
    save(&mut h, &dir, "29-selected-flight-tilted");
    // E9: followed from behind, then from its cockpit; a drag and Escape leave.
    let following = h
        .state_mut()
        .run("camera.follow", json!({}))
        .expect("follow");
    assert_eq!(following["following"], true);
    settle(&mut h, 1.0);
    let cam = h.state().cam;
    assert!(h.state().following());
    assert!(
        (cam.lat - last.lat).abs() < 0.5 && (cam.lon - last.lon).abs() < 0.5,
        "{cam:?}"
    );
    assert!(
        (cam.heading - heading).abs() < 2.0,
        "{} {heading}",
        cam.heading
    );
    assert!(
        (cam.alt - 37_000.0 * 0.000_304_8 * 3.0).abs() < 1.0,
        "{}",
        cam.alt
    );
    save(&mut h, &dir, "e9-follow-behind");
    h.state_mut()
        .run("camera.follow", json!({"view": "cockpit"}))
        .expect("cockpit");
    settle(&mut h, 1.0);
    let cam = h.state().cam;
    assert_eq!(cam.tilt, 80.0);
    assert!((cam.alt - 37_000.0 * 0.000_304_8 / 80f64.to_radians().cos()).abs() < 1.0);
    save(&mut h, &dir, "e9-follow-cockpit");
    let rect = crate::app::ui::surface::globe_rect(&h.ctx).expect("globe drawn");
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let from = rect.center();
    h.event(egui::Event::PointerMoved(from));
    h.step();
    h.event(button(from, true));
    h.step();
    for step in 1..=4 {
        h.event(egui::Event::PointerMoved(
            from + egui::vec2(20.0 * step as f32, 0.0),
        ));
        h.step();
    }
    h.event(button(from + egui::vec2(80.0, 0.0), false));
    h.step();
    assert!(!h.state().following(), "a drag leaves");
    h.state_mut()
        .run("camera.follow", json!({}))
        .expect("follow");
    h.step();
    h.key_press(egui::Key::Escape);
    h.step();
    assert!(!h.state().following(), "Escape leaves");
    let selected = h.state_mut().run("flight.clear", json!({})).expect("clear");
    assert_eq!(selected["selected"], Value::Null);
    assert!(
        h.state_mut()
            .run("flight.select", json!({"hex": "nothex"}))
            .is_err()
    );
}

/// Roadmap 13.6 and G: every kind of aircraft with its own symbol (made-up flights
/// over the Strait of Dover from a local server), ships coloured by type and sized by
/// length, and satellites by group at their real height, predicted with
/// SGP4 from CelesTrak's elements, with the legend. Needs the network. Manual.
#[test]
#[ignore = "manual: renders aircraft, ship and satellite symbols"]
fn live_symbols_screenshot() {
    use globecraft_data::aircraft::LiveAircraft;
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    // ADSB.lol categories for most, OpenSky's numbers (index 17) for the rest.
    let adsb: Vec<serde_json::Value> = [
        ("A3", "EZY81AB", 0.0, 0.0, 60.0),
        ("A5", "BAW117", 0.0, 0.35, 250.0),
        ("A1", "GBXYZ", 0.0, 0.7, 120.0),
        ("A6", "RRR7201", 0.25, 0.0, 300.0),
        ("A7", "GHELI", 0.25, 0.35, 15.0),
        ("B1", "GLIDER1", 0.25, 0.7, 200.0),
    ]
    .iter()
    .enumerate()
    .map(|(index, (category, flight, dlat, dlon, track))| {
        json!({
            "hex": format!("40{index:04x}"), "flight": flight, "category": category,
            "lat": 50.75 + dlat, "lon": 1.0 + dlon, "track": track, "gs": 240.0,
            "alt_baro": 4000 + 6000 * index, "seen_pos": 0.5
        })
    })
    .collect();
    let now = globecraft_core::math::now_unix();
    let opensky: Vec<serde_json::Value> = [(10, 0.0), (12, 0.35), (14, 0.7)]
        .iter()
        .enumerate()
        .map(|(index, (category, dlon))| {
            json!([
                format!("41{index:04x}"),
                format!("TEST{index}"),
                "United Kingdom",
                now,
                now,
                1.0 + dlon,
                50.5,
                600.0,
                false,
                30.0,
                90.0,
                0.0,
                null,
                null,
                null,
                false,
                0,
                category
            ])
        })
        .collect();
    let port = fake_aircraft_server(json!({"states": opensky}), json!({"ac": adsb}));
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.live.aircraft = LiveAircraft::with_sources(
        app.runtime.handle(),
        || {},
        format!("http://127.0.0.1:{port}/api/states/all?extended=1"),
        format!("http://127.0.0.1:{port}/v2"),
    );
    for layer in ["flights", "vessels"] {
        app.run("layer.show", json!({"layer": layer, "visible": true}))
            .expect("layer");
    }
    app.run(
        "camera.set",
        json!({"lat": 50.75, "lon": 1.35, "altitude_km": 160.0}),
    )
    .expect("camera");
    settle(&mut h, 12.0);
    save(&mut h, &dir, "32-live-symbols");
    // Tilted, the aircraft fly at their height above the Channel; flat, on it.
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 50.2, "lon": 1.35, "altitude_km": 25.0, "tilt_deg": 72.0}),
        )
        .expect("camera");
    settle(&mut h, 6.0);
    save(&mut h, &dir, "32-live-symbols-tilted");
    h.state_mut()
        .run("layer.flatLiveObjects", json!({"on": true}))
        .expect("flat");
    settle(&mut h, 3.0);
    save(&mut h, &dir, "32-live-symbols-flat");
    h.state_mut()
        .run("layer.flatLiveObjects", json!({"on": false}))
        .expect("heights");
    let app = h.state_mut();
    for (layer, visible) in [("flights", false), ("vessels", false), ("satellites", true)] {
        app.run("layer.show", json!({"layer": layer, "visible": visible}))
            .expect("layer");
    }
    // Recorded answers when CelesTrak is not reachable from here (it limits repeated
    // downloads): GLOBECRAFT_CELESTRAK_DIR holds STATIONS.json, GNSS.json, WEATHER.json
    // and VISUAL.json.
    if let Ok(folder) = std::env::var("GLOBECRAFT_CELESTRAK_DIR") {
        use globecraft_data::satellites::SatelliteGroup;
        let answers: Vec<_> = [
            (SatelliteGroup::Station, "STATIONS"),
            (SatelliteGroup::Navigation, "GNSS"),
            (SatelliteGroup::Weather, "WEATHER"),
            (SatelliteGroup::Bright, "VISUAL"),
        ]
        .into_iter()
        .map(|(group, name)| {
            let path = std::path::Path::new(&folder).join(format!("{name}.json"));
            let text = std::fs::read_to_string(&path).expect("recorded CelesTrak answer");
            (group, serde_json::from_str(&text).expect("CelesTrak JSON"))
        })
        .collect();
        h.state_mut().live.satellites.show_recorded(&answers);
    }
    for _ in 0..60 {
        if !h.state().live.satellites.snapshot().is_empty() {
            break;
        }
        settle(&mut h, 1.0);
    }
    let satellites = h.state().live.satellites.snapshot();
    assert!(
        !satellites.is_empty(),
        "{}",
        h.state().live.satellites.status(h.state().lang)
    );
    println!(
        "{} satellites, {} with SGP4",
        satellites.len(),
        satellites.iter().filter(|s| s.sgp4.is_some()).count()
    );
    // The ISS selected: one orbit at its height, from far away and from its side.
    let iss = h
        .state()
        .live
        .satellites
        .snapshot()
        .iter()
        .find(|satellite| satellite.norad == "25544")
        .and_then(|satellite| satellite.position(globecraft_core::math::now_unix()));
    if let Some(at) = iss {
        h.state_mut()
            .run("satellite.select", json!({"norad": "25544"}))
            .expect("select");
        for (name, camera) in [
            (
                "32-satellite-orbit",
                json!({"lat": at.lat, "lon": at.lon, "altitude_km": 14_000.0}),
            ),
            (
                "32-satellite-orbit-tilted",
                json!({"lat": at.lat, "lon": at.lon, "altitude_km": 2_500.0, "tilt_deg": 65.0}),
            ),
            // The craft docked to it drawn as the ISS, "+n" and the card listing them
            // (user, 2026-11-08).
            (
                "32-satellite-docked",
                json!({"lat": at.lat, "lon": at.lon, "altitude_km": 800.0, "tilt_deg": 0.0}),
            ),
            // Its next passes over the view's centre, Berlin (F3).
            (
                "32-satellite-passes",
                json!({"lat": 52.52, "lon": 13.40, "altitude_km": 3_000.0, "tilt_deg": 0.0}),
            ),
        ] {
            h.state_mut().run("camera.set", camera).expect("camera");
            settle(&mut h, 4.0);
            save(&mut h, &dir, name);
        }
        h.state_mut()
            .run("satellite.clear", json!({}))
            .expect("clear");
    }
    // Far orbits, closed loops in space (user, 2026-11-08): a GLONASS satellite (12 h,
    // round) and Arktika-M 1 (12 h, very eccentric), from 50,000 km.
    for (name, norad) in [
        ("32-satellite-orbit-glonass", "32395"),
        ("32-satellite-orbit-arktika", "47719"),
    ] {
        let loaded = h
            .state()
            .live
            .satellites
            .snapshot()
            .iter()
            .any(|satellite| satellite.norad == norad);
        if !loaded {
            println!("{norad} not in the recorded groups: {name} skipped");
            continue;
        }
        h.state_mut()
            .run("satellite.select", json!({"norad": norad}))
            .expect("select");
        h.state_mut()
            .run(
                "camera.set",
                json!({"lat": 0.0, "lon": -60.0, "altitude_km": 50_000.0}),
            )
            .expect("camera");
        settle(&mut h, 3.0);
        save(&mut h, &dir, name);
        h.state_mut()
            .run("satellite.clear", json!({}))
            .expect("clear");
    }
    for (name, camera) in [
        (
            "32-satellites",
            json!({"lat": 20.0, "lon": 10.0, "altitude_km": 50_000.0}),
        ),
        (
            "32-satellites-tilted",
            json!({"lat": 35.0, "lon": 5.0, "altitude_km": 4_000.0, "tilt_deg": 60.0}),
        ),
    ] {
        h.state_mut().run("camera.set", camera).expect("camera");
        settle(&mut h, 12.0);
        save(&mut h, &dir, name);
    }
}

/// Away from now, the layers that have only the present are dimmed and named above
/// the scale bar; the ones that follow the time are not (user, 2026-11-20).
#[test]
fn layers_without_the_time_shown_are_dimmed() {
    use globecraft_core::layers::MapLayer;
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    for layer in [
        "flights",
        "vessels",
        "aurora",
        "satellites",
        "clouds",
        "radar",
    ] {
        app.run("layer.show", json!({"layer": layer, "visible": true}))
            .expect(layer);
    }
    // Live: nothing dimmed.
    for layer in MapLayer::ALL {
        assert_eq!(app.time_dim(layer), 1.0, "{layer:?} live");
    }
    // Ten minutes back: still the present.
    let now = globecraft_core::math::now_unix();
    app.run("time.set", json!({"time": now - 600.0}))
        .expect("time");
    assert_eq!(app.time_dim(MapLayer::Flights), 1.0);
    // A day back: aircraft, ships, aurora and traffic dimmed, and the radar, whose
    // frames end two hours back; satellites and clouds follow the time.
    app.run("time.set", json!({"time": now - 86_400.0}))
        .expect("time");
    for layer in [
        MapLayer::Flights,
        MapLayer::Vessels,
        MapLayer::Aurora,
        MapLayer::Traffic,
        MapLayer::Radar,
    ] {
        assert!(app.time_dim(layer) < 1.0, "{layer:?} a day back");
    }
    for layer in [MapLayer::Satellites, MapLayer::Clouds, MapLayer::Sunlight] {
        assert_eq!(app.time_dim(layer), 1.0, "{layer:?} a day back");
    }
    // A month back: no orbits for then; satellites named and dimmed too.
    app.run("time.set", json!({"time": now - 30.0 * 86_400.0}))
        .expect("time");
    assert!(app.time_dim(MapLayer::Satellites) < 1.0);
    app.run("time.set", json!({"time": "now"})).expect("live");
    assert_eq!(app.time_dim(MapLayer::Flights), 1.0);
}

/// The note above the scale bar while the time is set back (manual: look at it).
#[test]
#[ignore = "manual: needs network"]
fn present_only_note_screenshot() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    for layer in ["flights", "vessels", "radar"] {
        app.run("layer.show", json!({"layer": layer, "visible": true}))
            .expect(layer);
    }
    app.run(
        "camera.set",
        json!({"lat": 50.0, "lon": 5.0, "altitude_km": 2_500.0}),
    )
    .expect("camera");
    settle(&mut h, 20.0);
    save(&mut h, &dir, "34-live-now");
    let back = globecraft_core::math::now_unix() - 86_400.0;
    h.state_mut()
        .run("time.set", json!({"time": back}))
        .expect("time");
    settle(&mut h, 20.0);
    save(&mut h, &dir, "34-live-dimmed-a-day-back");
    // An hour back: the radar of an hour ago (its frames reach two hours back), not
    // dimmed; the aircraft and ships still are.
    let hour_back = globecraft_core::math::now_unix() - 3_600.0;
    h.state_mut()
        .run("time.set", json!({"time": hour_back}))
        .expect("time");
    for _ in 0..60 {
        settle(&mut h, 1.0);
        let shown = h.state().live.maps.radar_time();
        if shown.is_some_and(|t| (t as f64 - hour_back).abs() < 900.0) {
            break;
        }
    }
    let shown = h.state().live.maps.radar_time().expect("a radar frame");
    println!(
        "radar frame {:.0} min from the time shown",
        (shown as f64 - hour_back) / 60.0
    );
    assert!((shown as f64 - hour_back).abs() < 900.0);
    assert_eq!(
        h.state().time_dim(globecraft_core::layers::MapLayer::Radar),
        1.0
    );
    save(&mut h, &dir, "34-live-radar-an-hour-back");
}

/// The planes seen are replayed when the time is set back a little, not dimmed;
/// before the session saw them they are dimmed. From a local server standing in for
/// ADSB.lol (slow: ~40 s, waits for its reports).
#[test]
#[ignore = "slow: waits for the aircraft feed's reports"]
fn aircraft_are_replayed_from_the_session() {
    use globecraft_core::layers::MapLayer;
    use globecraft_data::aircraft::LiveAircraft;
    let planes: Vec<serde_json::Value> = (0..5)
        .map(|index| {
            json!({
                "hex": format!("40{index:04x}"), "flight": format!("TST{index}"),
                "category": "A3", "lat": 50.0 + 0.1 * f64::from(index), "lon": 8.5,
                "track": 90.0, "gs": 400.0, "alt_baro": 30_000, "seen_pos": 0.5
            })
        })
        .collect();
    let port = fake_aircraft_server(json!({"states": []}), json!({"ac": planes}));
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.live.aircraft = LiveAircraft::with_sources(
        app.runtime.handle(),
        || {},
        format!("http://127.0.0.1:{port}/api/states/all?extended=1"),
        format!("http://127.0.0.1:{port}/v2"),
    );
    app.run("layer.show", json!({"layer": "flights", "visible": true}))
        .expect("flights");
    app.run(
        "camera.set",
        json!({"lat": 50.0, "lon": 8.5, "altitude_km": 600.0}),
    )
    .expect("camera");
    // Two of the local feed's reports (every ten seconds) or more.
    let started = std::time::Instant::now();
    while started.elapsed() < std::time::Duration::from_secs(35) {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let live = h.state().live.aircraft.snapshot();
    assert!(
        !live.aircraft.is_empty(),
        "no planes from the feeds: {:?} / {:?} / {:?}",
        live.error,
        live.local.error,
        live.global.error
    );
    let back = globecraft_core::math::now_unix() - 20.0;
    h.state_mut()
        .run("time.set", json!({"time": back}))
        .expect("time");
    let app = h.state();
    assert_eq!(
        app.aircraft_replay_time().map(f64::floor),
        Some(back.floor())
    );
    let replayed = app.aircraft_snapshot();
    assert!(!Arc::ptr_eq(&replayed, &live));
    println!(
        "{} planes live, {} replayed 20 s back",
        live.aircraft.len(),
        replayed.aircraft.len()
    );
    assert_eq!(replayed.aircraft.len(), live.aircraft.len());
    assert_eq!(app.time_dim(MapLayer::Flights), 1.0);
    // Before the session began: dimmed.
    h.state_mut()
        .run("time.set", json!({"time": back - 3_600.0}))
        .expect("time");
    assert!(h.state().aircraft_replay_time().is_none());
    assert!(h.state().time_dim(MapLayer::Flights) < 1.0);
}

/// The ships layer as it loads from the network: the world from far out, then a crowded
/// strait, then a ship picked there. Prints how long each took, and the credits.
/// Manual: needs the network.
#[test]
#[ignore = "manual: loads live ships from the network"]
fn live_ships_screenshot() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut settings = Settings::default();
    settings.set_layer_visible(globecraft_core::layers::MapLayer::Vessels, true);
    let mut h = harness_with(settings);
    let near = |app: &App, lat: f64, lon: f64| {
        let ships = app.live.vessels.snapshot().iter();
        ships
            .filter(|ship| (ship.lat - lat).abs() < 1.0 && (ship.lon - lon).abs() < 1.0)
            .count()
    };
    for (name, lat, lon, altitude_km) in [
        ("35-ships-world", 25.0, 60.0, 14_000.0),
        ("35-ships-singapore", 1.2, 103.8, 90.0),
    ] {
        h.state_mut()
            .run(
                "camera.set",
                json!({"lat": lat, "lon": lon, "altitude_km": altitude_km, "tilt_deg": 0.0, "heading_deg": 0.0}),
            )
            .unwrap();
        let started = std::time::Instant::now();
        let mut shown = (0, 0);
        while started.elapsed().as_secs() < 25 {
            h.step();
            let now = (
                h.state().live.vessels.snapshot().len(),
                near(h.state(), lat, lon),
            );
            if now != shown {
                shown = now;
                let after = started.elapsed().as_secs_f64();
                println!(
                    "{name}: {} ships ({} near) after {after:.1} s",
                    now.0, now.1
                );
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(shown.0 > 0, "no ships");
        settle(&mut h, 2.0);
        save(&mut h, &dir, name);
    }
    let lang = h.state().lang;
    println!(
        "{}; credits {:?}",
        h.state().live.vessels.status(lang),
        h.state().live.vessels.credits(lang)
    );
    let ships = h.state().live.vessels.snapshot().to_vec();
    let picked = ships
        .iter()
        .filter(|ship| ship.speed_knots.is_some_and(|speed| speed > 8.0) && !ship.name.is_empty())
        .min_by(|a, b| {
            let far =
                |ship: &globecraft_data::vessels::Vessel| (ship.lat - 1.2).hypot(ship.lon - 103.8);
            far(a).total_cmp(&far(b))
        })
        .expect("a ship under way");
    h.state_mut()
        .run("vessel.select", json!({"mmsi": picked.mmsi}))
        .unwrap();
    settle(&mut h, 6.0);
    println!("picked: {:?}", h.state().picked.vessel.selected());
    save(&mut h, &dir, "35-ships-picked");
}

/// F1: a ship picked (here by its command), its Ship tab, and followed from behind
/// and from its bridge. Manual.
#[test]
#[ignore = "manual: runs the app offscreen; see the module documentation"]
fn selected_ship_is_followed() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut settings = Settings::default();
    settings.appearance.theme = ThemePreference::Light;
    settings.set_layer_visible(globecraft_core::layers::MapLayer::Vessels, true);
    let mut h = harness_with(settings);
    let now = globecraft_core::math::now_unix();
    h.state_mut()
        .live
        .vessels
        .show_recorded(vec![globecraft_data::vessels::Vessel {
            mmsi: "211234560".into(),
            name: "NORDLICHT".into(),
            lat: 53.9,
            lon: 8.3,
            course: 300.0,
            speed_knots: Some(14.0),
            ship_type: Some(70),
            destination: Some("ROTTERDAM".into()),
            eta: Some("12-05 06:00".into()),
            draught_m: Some(9.1),
            length_m: Some(180.0),
            beam_m: Some(28.0),
            observed_unix: now - 120.0,
        }]);
    let app = h.state_mut();
    app.run(
        "camera.set",
        json!({"lat": 53.9, "lon": 8.3, "altitude_km": 60.0, "tilt_deg": 0.0, "heading_deg": 0.0}),
    )
    .unwrap();
    app.run("vessel.select", json!({"mmsi": "211234560"}))
        .unwrap();
    settle(&mut h, 1.0);
    assert!(h.state().settings.workspace.right_is_open(PaneTab::Ship));
    save(&mut h, &dir, "f1-ship-selected");
    let following = h.state_mut().run("camera.follow", json!({})).unwrap();
    assert_eq!(following["following"], true);
    settle(&mut h, 1.0);
    let cam = h.state().cam;
    assert!((cam.heading - 300.0).abs() < 1.0, "{}", cam.heading);
    assert!(
        (cam.lat - 53.9).abs() < 0.2 && (cam.lon - 8.3).abs() < 0.3,
        "{cam:?}"
    );
    save(&mut h, &dir, "f1-ship-followed");
    h.state_mut()
        .run("camera.follow", json!({"view": "cockpit"}))
        .unwrap();
    settle(&mut h, 1.0);
    assert_eq!(h.state().cam.tilt, 80.0);
    save(&mut h, &dir, "f1-ship-bridge");
    h.state_mut().run("vessel.clear", json!({})).unwrap();
    settle(&mut h, 0.5);
    assert!(!h.state().following(), "the ship gone, following ends");
    assert!(!h.state().settings.workspace.right_is_open(PaneTab::Ship));
}

/// Frankfurt's board (F8) from recorded lines: arrivals and departures in the Airport
/// tab, beside the Flights layer; closing the tab clears it.
#[test]
fn airport_board_lists_arrivals_and_departures() {
    use egui_kittest::kittest::Queryable;
    use globecraft_data::aircraft::{board::BoardFlight, route::RouteAirport};
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut settings = Settings::default();
    settings.appearance.theme = ThemePreference::Light;
    settings.set_layer_visible(globecraft_core::layers::MapLayer::Flights, true);
    settings.set_layer_visible(globecraft_core::layers::MapLayer::Airports, true);
    let mut h = harness_with(settings);
    let sample = "kind\tiata\ticao\tlat\tlon\televation_ft\tcountry\tmunicipality\tname\n\
        L\tFRA\tEDDF\t50.03625\t8.55929\t364\tDE\tFrankfurt am Main\tFrankfurt am Main Airport\n";
    let app = h.state_mut();
    app.live
        .airports
        .set(globecraft_data::airports::Airports::parse(sample).expect("sample"));
    app.run(
        "camera.set",
        json!({"lat": 50.03, "lon": 8.56, "altitude_km": 60.0, "tilt_deg": 0.0}),
    )
    .unwrap();
    assert!(app.run("airport.board", json!({"code": "xx"})).is_err());
    app.run("airport.board", json!({"code": "eddf"})).unwrap();
    let line =
        |callsign: &str, arriving: bool, code: &str, name: &str, km: f64, feet| BoardFlight {
            hex: format!("3c{km:04.0}"),
            callsign: callsign.into(),
            arriving,
            other: RouteAirport {
                code: code.into(),
                name: name.into(),
                lat: 0.0,
                lon: 0.0,
            },
            altitude_feet: feet,
            distance_km: km,
        };
    app.picked.airport.show_recorded(vec![
        line("UAE45", true, "DXB", "Dubai", 2.0, None),
        line("DLH400", false, "JFK", "New York", 9.0, Some(4_000.0)),
        line("BAW903", true, "LHR", "London", 48.0, Some(9_500.0)),
    ]);
    settle(&mut h, 1.0);
    assert!(h.state().settings.workspace.right_is_open(PaneTab::Airport));
    assert!(
        h.query_by_label_contains("DLH400 to JFK New York")
            .is_some()
    );
    assert!(
        h.query_by_label_contains("BAW903 from LHR London")
            .is_some()
    );
    save(&mut h, &dir, "f8-airport-board");
    h.state_mut().run("airport.clear", json!({})).unwrap();
    settle(&mut h, 0.5);
    assert!(!h.state().settings.workspace.right_is_open(PaneTab::Airport));
}
