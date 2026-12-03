//! Posters (E10).
use super::*;

/// A poster of the Alps with the flights' legend, saved as PNG and as PDF. Manual.
#[test]
#[ignore = "manual: runs the app offscreen; see the module documentation"]
fn posters_are_saved_as_png_and_pdf() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    )
    .join("e10-posters");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("poster folder");
    let mut settings = Settings::default();
    settings.appearance.theme = ThemePreference::Light;
    settings.screenshot_dir = dir.to_string_lossy().into_owned();
    let mut h = harness_with(settings);
    settle(&mut h, 2.0);
    let app = h.state_mut();
    app.run(
        "camera.set",
        json!({"lat": 46.6, "lon": 8.0, "altitude_km": 120.0, "tilt_deg": 40.0, "heading_deg": 30.0}),
    )
    .unwrap();
    app.run("layer.show", json!({"layer": "flights", "visible": true}))
        .unwrap();
    // Without a title, the dialog.
    app.run("file.poster", Value::Null).unwrap();
    assert!(app.frame.poster_draft.is_some());
    app.frame.poster_draft = None;
    for (format, extension) in [("png", "png"), ("pdf", "pdf")] {
        h.state_mut()
            .run(
                "file.poster",
                json!({"title": "Bernese Alps", "format": format}),
            )
            .unwrap();
        settle(&mut h, 2.0);
        if format == "png" {
            save(&mut h, &dir, "e10-poster-layout");
        }
        let image = h.render().expect("render");
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [image.width() as usize, image.height() as usize],
            image.as_raw(),
        );
        h.event(egui::Event::Screenshot {
            viewport_id: egui::ViewportId::ROOT,
            user_data: Default::default(),
            image: std::sync::Arc::new(image),
        });
        for _ in 0..50 {
            h.step();
            if !h.state().screenshot_running() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let saved: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension().is_some_and(|e| e == extension)
                    && path
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("globecraft_poster_")
            })
            .collect();
        assert_eq!(saved.len(), 1, "{format}: {} {:?}", h.state().status, saved);
        let bytes = std::fs::read(&saved[0]).unwrap();
        match format {
            "png" => {
                let poster = image::load_from_memory(&bytes).unwrap();
                assert!(poster.width() > 200 && poster.height() > 200);
            }
            _ => {
                assert!(bytes.starts_with(b"%PDF-1.4"));
                // A3 landscape whatever the screen's size.
                assert!(String::from_utf8_lossy(&bytes).contains("/MediaBox [0 0 1190.55 841.89]"));
            }
        }
        std::fs::rename(&saved[0], dir.join(format!("normal.{extension}"))).unwrap();
    }
    // Plus: rendered off screen at twice the size, the same layout drawn over it.
    let normal = image::open(dir.join("normal.png")).unwrap().to_rgb8();
    h.state_mut()
        .run(
            "file.poster",
            json!({"title": "Bernese Alps", "format": "png", "quality": "plus"}),
        )
        .unwrap();
    for _ in 0..1200 {
        h.step();
        if !h.state().screenshot_running() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let plus: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("globecraft_poster_")
        })
        .collect();
    assert_eq!(plus.len(), 1, "{}", h.state().status);
    let plus = image::open(&plus[0]).unwrap().to_rgb8();
    std::fs::rename(dir.join("normal.png"), dir.join("e10-poster-normal.png")).unwrap();
    plus.save(dir.join("e10-poster-plus.png")).unwrap();
    assert_eq!(plus.width(), normal.width() * 2, "{}", h.state().status);
    // The title band is there, light, at the same place.
    let band = |picture: &image::RgbImage, scale: u32| picture.get_pixel(4 * scale, 4 * scale).0;
    assert_eq!(band(&normal, 1)[0] > 200, band(&plus, 2)[0] > 200);
    assert!(band(&plus, 2).iter().all(|&channel| channel > 200));
}
