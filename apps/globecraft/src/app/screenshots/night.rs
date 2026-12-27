//! The night sky as a window shows it.
use super::*;

/// 10 December 2026, 21:00 UTC: Orion, Jupiter and Saturn stand over Jena.
const EVENING: f64 = 1_796_936_400.0;

pub(super) fn run(h: &mut Harness<'static, App>, id: &str, params: Value) -> Value {
    let done = h.state_mut().run(id, params);
    done.unwrap_or_else(|error| panic!("{id}: {error}"))
}

/// Steps while the sky, its pictures and its land come in.
pub(super) fn wait(h: &mut Harness<'static, App>, seconds: f32) {
    for _ in 0..(seconds / 0.1) as usize {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[test]
#[ignore = "manual: needs the network and writes pictures"]
fn night_sky_screenshots() {
    let Ok(dir) = std::env::var("GLOBECRAFT_SHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("create the pictures' folder");
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 5.0);
    run(&mut h, "time.set", json!({"time": EVENING}));
    run(
        &mut h,
        "world.sky",
        json!({"on": true, "lat": 50.927, "lon": 11.589}),
    );
    wait(&mut h, 8.0);
    save(&mut h, &dir, "sky-here");
    run(&mut h, "sky.lightPollution", json!({"bortle": 1}));
    run(
        &mut h,
        "sky.look",
        json!({"bearing": 140, "up": 35, "field": 90}),
    );
    run(&mut h, "ui.timeline", json!({"on": true}));
    wait(&mut h, 3.0);
    save(&mut h, &dir, "sky-perfect");
    let began = std::time::Instant::now();
    for _ in 0..50 {
        h.step();
    }
    println!("a frame of the perfect sky: {:?}", began.elapsed() / 50);
    run(&mut h, "ui.timeline", json!({"on": false}));
    for (name, picture) in [
        ("Jupiter", "sky-jupiter"),
        ("Saturn", "sky-saturn"),
        ("M31", "sky-andromeda"),
        ("Orion Nebula", "sky-orion-nebula"),
        ("Pleiades", "sky-pleiades"),
        ("ISS", "sky-iss"),
    ] {
        let found = run(&mut h, "sky.find", json!({"name": name}));
        println!("{found}");
        wait(&mut h, 1.5);
        let unix = h.state().scene_unix();
        h.state_mut().night.fill_the_view(unix);
        wait(&mut h, 4.0);
        save(&mut h, &dir, picture);
        run(&mut h, "sky.look", json!({"field": 60}));
    }
    // 20 December 2026, 19:00 UTC: the Moon is up.
    run(&mut h, "time.set", json!({"time": 1_797_793_200.0}));
    for (field, picture) in [(60.0, "sky-moonlit"), (0.7, "sky-moon")] {
        run(&mut h, "sky.look", json!({"field": field}));
        run(&mut h, "sky.find", json!({"name": "Moon"}));
        wait(&mut h, 4.0);
        save(&mut h, &dir, picture);
    }
    // The next pass of the station from now.
    run(&mut h, "time.set", json!({"time": "now"}));
    if h.state().live.satellites.snapshot().is_empty() {
        // CelesTrak does not answer: a station on an orbit like the ISS's.
        let epoch = globecraft_core::time::format_utc(globecraft_core::math::now_unix());
        let record = json!({
            "OBJECT_NAME": "ISS (ZARYA)", "OBJECT_ID": "1998-067A",
            "EPOCH": format!("{}T{}:00.000000", &epoch[..10], &epoch[11..16]),
            "MEAN_MOTION": 15.501, "ECCENTRICITY": 0.0003, "INCLINATION": 51.64,
            "RA_OF_ASC_NODE": 100.0, "ARG_OF_PERICENTER": 90.0, "MEAN_ANOMALY": 270.0,
            "EPHEMERIS_TYPE": 0, "CLASSIFICATION_TYPE": "U", "NORAD_CAT_ID": 25544,
            "ELEMENT_SET_NO": 999, "REV_AT_EPOCH": 43000, "BSTAR": 0.0002,
            "MEAN_MOTION_DOT": 0.0001, "MEAN_MOTION_DDOT": 0
        });
        let group = globecraft_data::satellites::SatelliteGroup::Station;
        let answers = [(group, json!([record]))];
        h.state_mut().live.satellites.show_recorded(&answers);
    }
    run(&mut h, "sky.look", json!({"field": 80}));
    run(&mut h, "sky.find", json!({"name": "ISS"}));
    wait(&mut h, 4.0);
    let begins = h.state().night.pass_begins();
    println!("pass: {begins:?}");
    if let Some((unix, bearing)) = begins {
        run(&mut h, "time.set", json!({"time": unix + 60.0}));
        run(
            &mut h,
            "sky.look",
            json!({"bearing": bearing, "up": 35, "field": 90}),
        );
        wait(&mut h, 3.0);
        save(&mut h, &dir, "sky-pass");
    }
    run(&mut h, "sky.select", json!({}));
    run(&mut h, "ui.legend", json!({}));
    run(&mut h, "time.set", json!({"time": 1_796_990_000.0}));
    wait(&mut h, 3.0);
    save(&mut h, &dir, "sky-day");
    run(&mut h, "world.sky", json!({"on": false}));
    settle(&mut h, 3.0);
    save(&mut h, &dir, "sky-closed");
}

/// The tab in the light theme and in German.
#[test]
#[ignore = "manual: needs the network and writes pictures"]
fn night_sky_in_german() {
    let Ok(dir) = std::env::var("GLOBECRAFT_SHOTS") else {
        return;
    };
    let mut h = harness(ThemePreference::Light);
    settle(&mut h, 3.0);
    run(&mut h, "settings.language", json!({"language": "de"}));
    h.state_mut().settings.workspace.ribbon_tab = Tab::View;
    run(&mut h, "time.set", json!({"time": EVENING}));
    run(
        &mut h,
        "world.sky",
        json!({"on": true, "lat": 46.02, "lon": 7.75}),
    );
    run(&mut h, "sky.lightPollution", json!({"bortle": 1}));
    run(&mut h, "sky.find", json!({"name": "Wega"}));
    wait(&mut h, 10.0);
    save(&mut h, std::path::Path::new(&dir), "sky-german");
}

/// Vesta, a comet with its tail (NEOWISE in July 2020) and a Starlink train.
#[test]
#[ignore = "manual: needs the network and writes pictures"]
fn wanderers_and_trains_screenshots() {
    use globecraft_data::satellites::SatelliteGroup;
    let Ok(dir) = std::env::var("GLOBECRAFT_SHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("create the pictures' folder");
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 2.0);
    let here = json!({"on": true, "lat": 50.927, "lon": 11.589});
    run(&mut h, "time.set", json!({"time": EVENING}));
    run(&mut h, "world.sky", here);
    run(&mut h, "sky.lightPollution", json!({"bortle": 1}));
    wait(&mut h, 6.0);
    let seen = &h.state().night;
    println!("{}", seen.brightest_wanderers());
    run(&mut h, "sky.look", json!({"field": 25}));
    println!("{}", run(&mut h, "sky.find", json!({"name": "Vesta"})));
    wait(&mut h, 3.0);
    save(&mut h, &dir, "sky-vesta");
    // 14 July 2020, 21:30 UTC, in the north-west.
    run(&mut h, "time.set", json!({"time": 1_594_762_200.0}));
    run(&mut h, "sky.look", json!({"field": 45}));
    println!("{}", run(&mut h, "sky.find", json!({"name": "C/2020 F3"})));
    wait(&mut h, 6.0);
    println!("{}", h.state().night.brightest_wanderers());
    save(&mut h, &dir, "sky-comet");
    // Twenty-two satellites a little apart, 300 km up, on the first of twelve orbits
    // from which they show here.
    run(&mut h, "time.set", json!({"time": "now"}));
    let epoch = globecraft_core::time::format_utc(globecraft_core::math::now_unix());
    let one = |n: u32, node: u32| {
        json!({
            "OBJECT_NAME": format!("STARLINK-{}", 36_000 + n), "OBJECT_ID": "2026-300A",
            "EPOCH": format!("{}T{}:00.000000", &epoch[..10], &epoch[11..16]),
            "MEAN_MOTION": 15.9, "ECCENTRICITY": 0.0002, "INCLINATION": 53.0,
            "RA_OF_ASC_NODE": f64::from(node), "ARG_OF_PERICENTER": 0.0,
            "MEAN_ANOMALY": f64::from(n) * 0.12, "EPHEMERIS_TYPE": 0,
            "CLASSIFICATION_TYPE": "U", "NORAD_CAT_ID": 70_000 + n, "ELEMENT_SET_NO": 9,
            "REV_AT_EPOCH": 40, "BSTAR": 0.0002, "MEAN_MOTION_DOT": 0.0001,
            "MEAN_MOTION_DDOT": 0
        })
    };
    for node in (0..360).step_by(30) {
        let sets = Value::Array((0..22).map(|n| one(n, node)).collect());
        let answers = [(SatelliteGroup::Train, sets)];
        run(&mut h, "time.set", json!({"time": "now"}));
        run(&mut h, "sky.select", json!({}));
        h.state_mut().live.satellites.show_recorded(&answers);
        run(&mut h, "sky.find", json!({"name": "Starlink"}));
        wait(&mut h, 5.0);
        let Some((unix, up)) = h.state().night.pass_shows() else {
            continue;
        };
        println!("pass from the node at {node}: {unix} {up:?}");
        run(&mut h, "time.set", json!({"time": unix}));
        let look = json!({"bearing": up.bearing, "up": up.up.max(25.0), "field": 60});
        run(&mut h, "sky.look", look);
        wait(&mut h, 3.0);
        save(&mut h, &dir, "sky-train");
        break;
    }
}
