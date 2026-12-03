//! Pictures on the ground (E5).
use super::*;
use globecraft_core::placemark::{GroundOverlay, PlaceItem};
use globecraft_core::ruler::RulerPointId;

/// A picture added at the view's centre is made as tall as it is for its width once
/// read, drawn over the ground, faded with its opacity, its corners dragged with the
/// ruler, and written to KML and read back. Manual.
#[test]
#[ignore = "manual: runs the app offscreen; see the module documentation"]
fn pictures_on_the_ground() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    // Twice as wide as tall: red on the left, blue on the right.
    let picture = dir.join("e5-picture.png");
    image::RgbaImage::from_fn(64, 32, |x, _| {
        image::Rgba(if x < 32 {
            [220, 30, 30, 255]
        } else {
            [30, 60, 220, 255]
        })
    })
    .save(&picture)
    .unwrap();
    let mut settings = Settings::default();
    settings.appearance.theme = ThemePreference::Light;
    settings.kml_dir = dir.to_string_lossy().into_owned();
    let mut h = harness_with(settings);
    settle(&mut h, 2.0);
    let app = h.state_mut();
    let _ = app.run(
        "camera.set",
        json!({"lat": 47.0, "lon": 8.3, "altitude_km": 900.0, "tilt_deg": 0.0, "heading_deg": 0.0}),
    );
    let added = app
        .run(
            "places.addOverlay",
            json!({"path": picture.to_string_lossy()}),
        )
        .unwrap();
    assert_eq!(added["added"], "e5-picture");
    let overlay = |app: &App| {
        app.places
            .items
            .overlays(false)
            .next()
            .map(|(_, o)| o.clone())
    };
    let square = overlay(h.state()).unwrap().bounds();
    for _ in 0..50 {
        h.step();
        if overlay(h.state()).unwrap().bounds() != square {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let laid = overlay(h.state()).unwrap();
    let (south, north, west, east) = laid.bounds();
    let tall_km = (north - south) * globecraft_core::KM_PER_DEGREE;
    let wide_km = (east - west) * globecraft_core::KM_PER_DEGREE * 47f64.to_radians().cos();
    assert!(
        (tall_km / wide_km - 0.5).abs() < 0.01,
        "{tall_km} {wide_km}"
    );
    assert!(
        (wide_km - 720.0).abs() < 1.0,
        "as wide as 0.8 of the camera's height"
    );
    let (_, sample) = h
        .state_mut()
        .ground_overlay_sample()
        .expect("its picture read");
    let at = |lat, lon| {
        let mut pixel = [0; 4];
        sample(lat, lon, &mut pixel);
        pixel
    };
    assert_eq!(at(47.0, west + 0.1), [220, 30, 30, 255]);
    assert_eq!(at(47.0, east - 0.1), [30, 60, 220, 255]);
    settle(&mut h, 1.0);
    save(&mut h, &dir, "e5-overlay");

    let app = h.state_mut();
    app.run("places.style", json!({"opacity": 0.5})).unwrap();
    assert_eq!(overlay(app).unwrap().opacity, 0.5);
    settle(&mut h, 1.0);
    save(&mut h, &dir, "e5-overlay-half");

    // Moved, scaled and turned by dragging it, a corner and its round handle.
    let rect = crate::app::ui::surface::globe_rect(&h.ctx).expect("globe drawn");
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let drag = |h: &mut Harness<'_, App>, from: egui::Pos2, to: egui::Pos2| {
        h.event(egui::Event::PointerMoved(from));
        h.step();
        h.event(button(from, true));
        h.step();
        for step in 1..=6 {
            h.event(egui::Event::PointerMoved(from.lerp(to, step as f32 / 6.0)));
            h.step();
        }
        h.event(button(to, false));
        h.step();
    };
    let before = overlay(h.state()).unwrap();
    let (corners, _) = h
        .state()
        .overlay_handle_points(rect)
        .expect("handles shown");
    let middle = corners[0].lerp(corners[2], 0.5);
    drag(
        &mut h,
        middle + egui::vec2(10.0, 10.0),
        middle + egui::vec2(90.0, 10.0),
    );
    let moved = overlay(h.state()).unwrap();
    assert!(
        moved.centre().1 > before.centre().1 + 0.5,
        "{:?} {:?}",
        before.centre(),
        moved.centre()
    );
    assert!((moved.centre().0 - before.centre().0).abs() < 0.3);
    let width = |o: &GroundOverlay| {
        let ((ax, ay), (bx, by)) = (
            o.offset_km(o.corners[0].0, o.corners[0].1),
            o.offset_km(o.corners[1].0, o.corners[1].1),
        );
        (
            (bx - ax).hypot(by - ay),
            (by - ay).atan2(bx - ax).to_degrees(),
        )
    };
    let (corners, _) = h.state().overlay_handle_points(rect).unwrap();
    let middle = corners[0].lerp(corners[2], 0.5);
    let far = corners[2] + (corners[2] - middle) * 0.5;
    drag(&mut h, corners[2], far);
    let scaled = overlay(h.state()).unwrap();
    let ratio = width(&scaled).0 / width(&moved).0;
    assert!((ratio - 1.5).abs() < 0.15, "scaled {ratio}");
    let (corners, rotate) = h.state().overlay_handle_points(rect).unwrap();
    let middle = corners[0].lerp(corners[2], 0.5);
    // A quarter turn counter-clockwise on screen (north up): up → left.
    let reach = (rotate - middle).length();
    drag(&mut h, rotate, middle - egui::vec2(reach, 0.0));
    let turned = overlay(h.state()).unwrap();
    assert!(
        (width(&turned).1 - 90.0).abs() < 8.0,
        "turned {}",
        width(&turned).1
    );
    assert!((width(&turned).0 / width(&scaled).0 - 1.0).abs() < 0.05);
    settle(&mut h, 1.0);
    save(&mut h, &dir, "e5-overlay-turned");

    // Its corners in the ruler: the picture follows a dragged one.
    let (_, north, _, east) = overlay(h.state()).unwrap().bounds();
    let app = h.state_mut();
    app.run("places.editPoints", Value::Null).unwrap();
    assert_eq!(app.measure.paths.point_count(), 4);
    let upper_right = RulerPointId { path: 0, point: 2 };
    app.measure.paths.begin_move();
    app.measure
        .paths
        .move_point(upper_right, (north + 1.0, east + 1.0));
    app.measure.paths.end_move();
    h.step();
    assert_eq!(
        overlay(h.state()).unwrap().corners[2],
        (north + 1.0, east + 1.0)
    );
    settle(&mut h, 1.0);
    save(&mut h, &dir, "e5-overlay-corner");
    h.state_mut().run("places.editPoints", Value::Null).unwrap();
    h.step();

    let file = dir.join("e5-overlays.kml");
    globecraft_data::kml::save_kml(file.to_str().unwrap(), &h.state().places.items).unwrap();
    let back = globecraft_data::kml::load_kml(file.to_str().unwrap(), h.state().lang).unwrap();
    let mut read = Vec::new();
    back.walk(|_, node| {
        if let PlaceItem::Overlay(o) = &node.item {
            read.push(o.clone());
        }
    });
    let shown = overlay(h.state()).unwrap();
    let [read] = &read[..] else {
        panic!("{back:?}")
    };
    assert_eq!(
        (&read.name, &read.href, read.corners),
        (&shown.name, &shown.href, shown.corners)
    );
    assert!((read.opacity - 0.5).abs() < 0.01);
}

/// On the globe: a press on a picture selects and moves it, dragged onto the bin it is
/// removed (Undo brings it back where the drag began); a click on a path selects it with
/// its points to edit; a click on nothing clears the selection; Backspace over a
/// placemark removes it. Manual.
#[test]
#[ignore = "manual: runs the app offscreen; see the module documentation"]
fn places_are_picked_on_the_globe() {
    use globecraft_core::placemark::{PathStyle, PlaceNode, PlacePath};
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    )
    .join("places-picked");
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let picture = dir.join("picture.png");
    image::RgbaImage::from_pixel(32, 32, image::Rgba([30, 60, 220, 255]))
        .save(&picture)
        .unwrap();
    let mut settings = Settings::default();
    settings.appearance.theme = ThemePreference::Light;
    settings.kml_dir = dir.to_string_lossy().into_owned();
    let mut h = harness_with(settings);
    settle(&mut h, 1.0);
    let app = h.state_mut();
    app.run(
        "camera.set",
        json!({"lat": 48.0, "lon": 2.0, "altitude_km": 2000.0, "tilt_deg": 0.0, "heading_deg": 0.0}),
    )
    .unwrap();
    app.run("places.addAtCenter", json!({"name": "Pin"}))
        .unwrap();
    let path = PlaceNode::path(PlacePath {
        name: "Line".into(),
        desc: String::new(),
        points: vec![(44.0, -4.0), (52.0, -4.0)],
        closed: false,
        style: PathStyle::default(),
    });
    let path_id = path.id();
    app.places.items.insert(None, path);
    let overlay = PlaceNode::overlay(GroundOverlay {
        name: "Picture".into(),
        desc: String::new(),
        href: picture.to_string_lossy().into_owned(),
        corners: GroundOverlay::box_corners(49.0, 47.0, 9.0, 6.0, 0.0),
        opacity: 1.0,
    });
    let overlay_id = overlay.id();
    app.places.items.insert(None, overlay);
    app.places.selection = None;
    settle(&mut h, 1.5);
    let rect = crate::app::ui::surface::globe_rect(&h.ctx).expect("globe drawn");
    let screen = |h: &Harness<'_, App>, lat: f64, lon: f64| {
        let aspect = f64::from(rect.width() / rect.height());
        h.state()
            .view_basis(aspect)
            .project(globecraft_core::math::ll_to_v3(lat, lon), rect)
            .expect("on screen")
    };
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let drag = |h: &mut Harness<'_, App>, from: egui::Pos2, to: egui::Pos2| {
        h.event(egui::Event::PointerMoved(from));
        h.step();
        h.event(button(from, true));
        h.step();
        for step in 1..=6 {
            h.event(egui::Event::PointerMoved(
                from + (to - from) * (step as f32 / 6.0),
            ));
            h.step();
        }
        h.event(button(to, false));
        h.step();
    };
    let click = |h: &mut Harness<'_, App>, at: egui::Pos2| {
        h.event(egui::Event::PointerMoved(at));
        h.step();
        h.event(button(at, true));
        h.step();
        h.event(button(at, false));
        h.step();
        h.step();
    };
    let centre = |h: &Harness<'_, App>| match h.state().places.items.find(overlay_id) {
        Some(PlaceNode {
            item: PlaceItem::Overlay(overlay),
            ..
        }) => Some(overlay.centre()),
        _ => None,
    };
    // A press on the picture, not selected, selects and moves it.
    let before = centre(&h).unwrap();
    let on_picture = screen(&h, 48.0, 7.5);
    drag(&mut h, on_picture, on_picture + egui::vec2(60.0, 0.0));
    settle(&mut h, 0.5);
    let moved = centre(&h).unwrap();
    assert_eq!(h.state().places.selection, Some(overlay_id));
    assert!(moved.1 > before.1 + 1.0, "{before:?} → {moved:?}");
    assert!((h.state().cam.lon - 2.0).abs() < 1e-6, "the view moved");
    save(&mut h, &dir, "picture-moved");
    // Onto the bin: removed; Undo brings it back where this drag began.
    let bin = egui::pos2(rect.center().x, rect.top() + 56.0);
    let from = screen(&h, moved.0, moved.1);
    drag(&mut h, from, bin);
    settle(&mut h, 0.5);
    assert_eq!(
        centre(&h),
        None,
        "the picture dropped in the bin is still there"
    );
    h.state_mut().run("edit.undo", json!({})).unwrap();
    settle(&mut h, 0.5);
    let back = centre(&h).expect("undone");
    assert!(
        (back.0 - moved.0).abs() < 1e-6 && (back.1 - moved.1).abs() < 1e-6,
        "{back:?} against {moved:?}"
    );
    // A click on the path selects it with its points in the ruler.
    let on_line = screen(&h, 48.0, -4.0) + egui::vec2(3.0, 0.0);
    click(&mut h, on_line);
    assert_eq!(h.state().places.selection, Some(path_id));
    assert_eq!(h.state().places.editing, Some(path_id));
    save(&mut h, &dir, "path-picked");
    h.state_mut().run("places.editPoints", Value::Null).unwrap();
    settle(&mut h, 0.3);
    // A click on nothing clears the selection.
    let empty = screen(&h, 45.0, 2.0);
    click(&mut h, empty);
    assert_eq!(h.state().places.selection, None);
    // Backspace over the placemark removes it.
    let pin = screen(&h, 48.0, 2.0);
    h.event(egui::Event::PointerMoved(pin));
    h.step();
    h.event(egui::Event::Key {
        key: egui::Key::Backspace,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
    settle(&mut h, 0.3);
    assert!(
        !h.state()
            .places
            .items
            .marker_nodes(false)
            .any(|(_, pm)| pm.name == "Pin"),
        "Backspace left the placemark"
    );
}
