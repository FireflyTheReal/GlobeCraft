//! The window, panes, menus, settings and icons.
use super::*;

#[test]
#[ignore = "manual: renders the full interface offscreen; see the module documentation"]
fn interface_screenshots() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");

    let mut h = harness(ThemePreference::Light);
    settle(&mut h, 6.0);
    save(&mut h, &dir, "01-home-light");
    drag_the_tilt_thumb(&mut h);
    save(&mut h, &dir, "01-tilt-arc-light");
    let _ = h.state_mut().run("camera.topDown", Value::Null);
    let _ = h
        .state_mut()
        .run("ui.navigatorStyle", json!({"style": "classic"}));
    settle(&mut h, 0.5);
    save(&mut h, &dir, "01-classic-navigator-light");
    let _ = h
        .state_mut()
        .run("ui.navigatorStyle", json!({"style": "globe"}));

    let app = h.state_mut();
    app.settings.workspace.ribbon_tab = Tab::Map;
    let _ = app.run("ui.pane.layers", Value::Null);
    let _ = app.run("layer.show", json!({"layer": "grid"}));
    settle(&mut h, 2.0);
    save(&mut h, &dir, "02-layers-light");

    // The search narrows the list to matching rows and keeps their groups open.
    let app = h.state_mut();
    app.set_layers_search("parks", false);
    settle(&mut h, 0.5);
    save(&mut h, &dir, "02-layers-search-light");
    let app = h.state_mut();
    app.set_layers_search("", true);
    settle(&mut h, 0.5);
    save(&mut h, &dir, "02-layers-active-light");
    let app = h.state_mut();
    app.set_layers_search("no such layer", false);
    settle(&mut h, 0.5);
    save(&mut h, &dir, "02-layers-search-empty-light");
    let app = h.state_mut();
    app.set_layers_search("", false);

    let app = h.state_mut();
    app.settings.workspace.ribbon_tab = Tab::Live;
    app.settings.workspace.open_right(PaneTab::Measure);
    let _ = app.run("ruler.addPoint", json!({"lat": 38.72, "lon": -9.14}));
    let _ = app.run("ruler.addPoint", json!({"lat": -22.9, "lon": -43.2}));
    settle(&mut h, 2.0);
    save(&mut h, &dir, "03-live-measure-light");

    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.settings.workspace.open_right(PaneTab::Assistant);
    let _ = app.run("ui.pane.places", Value::Null);
    let _ = app.run(
        "places.add",
        json!({"lat": 27.988, "lon": 86.925, "name": "Mount Everest"}),
    );
    settle(&mut h, 6.0);
    save(&mut h, &dir, "04-assistant-dark");

    let app = h.state_mut();
    app.settings.workspace.ribbon_tab = Tab::View;
    let _ = app.run("ui.commandSearch", Value::Null);
    settle(&mut h, 1.0);
    save(&mut h, &dir, "05-command-search-dark");

    // A tilted view toward the horizon, then a steeper one closer in.
    h.key_press(egui::Key::Escape);
    settle(&mut h, 0.3);
    let _ = h.state_mut().run(
        "camera.set",
        json!({"lat": 46.5, "lon": 8.0, "altitude_km": 900.0, "heading_deg": 20.0, "tilt_deg": 55.0}),
    );
    settle(&mut h, 2.0);
    save(&mut h, &dir, "06-tilted-dark");
    let _ = h
        .state_mut()
        .run("camera.set", json!({"altitude_km": 60.0, "tilt_deg": 75.0}));
    settle(&mut h, 2.0);
    save(&mut h, &dir, "07-tilted-close-dark");
    let _ = h.state_mut().run("ui.tileDiagnostics", json!({"on": true}));
    settle(&mut h, 2.0);
    save(&mut h, &dir, "08-tile-diagnostics-dark");
}

/// The navigator's view footprint across altitudes and tilts (user, 2026-11-08: the
/// tilt representation was buggy): one screenshot per case, `nav-<alt>-<tilt>`.
#[test]
#[ignore = "writes screenshots; run with GLOBECRAFT_SHOTS=<dir>"]
fn navigator_tilt_sweep() {
    let Some(dir) = std::env::var_os("GLOBECRAFT_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("screenshot dir");
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 1.0);
    for alt in [20_000.0, 6_000.0, 900.0, 60.0, 2.0] {
        for tilt in [
            0.0,
            1.0,
            20.0,
            45.0,
            65.0,
            globecraft_core::camera::MAX_TILT_DEG,
        ] {
            let _ = h.state_mut().run(
                "camera.set",
                json!({"lat": 30.0, "lon": 105.0, "altitude_km": alt, "heading_deg": 15.0, "tilt_deg": tilt}),
            );
            settle(&mut h, 0.2);
            save(&mut h, &dir, &format!("nav-{alt}-{tilt}"));
        }
    }
    // The arc's sky end, and how far it reaches where the view levels out.
    for (alt, lean) in [(2.0, 150.0), (10_000.0, 175.0)] {
        let _ = h.state_mut().run(
            "camera.set",
            json!({"lat": 30.0, "lon": 105.0, "altitude_km": alt, "heading_deg": 15.0, "tilt_deg": 0.0}),
        );
        h.state_mut().cam.tilt_view(lean);
        settle(&mut h, 0.2);
        save(&mut h, &dir, &format!("nav-lean-{alt}-{lean}"));
    }
}

/// Settings → Network at the window's minimum size, in both languages, with a
/// remote user layer and an assistant provider so the dynamic groups are shown.
/// Manual because it renders offscreen with the project's screenshot renderer.
#[test]
#[ignore = "manual: renders the Settings Network page offscreen at minimum size"]
fn network_settings_screenshots() {
    use egui_kittest::kittest::Queryable;
    use globecraft_data::user_data::{FeatureFormat, UserLayer, UserSource};

    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut settings = Settings::default();
    settings.appearance.theme = ThemePreference::Light;
    settings.user_layers.push(UserLayer {
        id: 9_999,
        name: "City feed".into(),
        source: UserSource::Features {
            location: "https://data.example.org/cities.geojson".into(),
            format: FeatureFormat::GeoJson,
            refresh_minutes: 15,
            value_field: None,
        },
        visible: true,
        opacity: 1.0,
        attribution: "Example data".into(),
        color: "#ffb000".into(),
        preset: None,
    });
    settings.assistant.provider = "ollama".into();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 760.0))
        .with_pixels_per_point(1.5)
        .with_step_dt(0.1)
        .renderer(WgpuTestRenderer::new())
        .build_eframe(move |cc| App::new(cc, settings, Arc::new(RestartRequest::default())));
    settle(&mut h, 2.0);
    let _ = h.state_mut().run("ui.settings", Value::Null);
    settle(&mut h, 0.5);

    // Drag the bottom-right corner to the Settings window's 600×380 point minimum.
    let before = settings_window_rect(&h);
    let start = before.max - egui::vec2(4.0, 4.0);
    let delta = egui::vec2(600.0, 380.0) - before.size();
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.event(egui::Event::PointerMoved(start));
    h.step();
    h.event(button(start, true));
    h.step();
    for step in 1..=5 {
        h.event(egui::Event::PointerMoved(
            start + delta * (step as f32 / 5.0),
        ));
        h.step();
    }
    h.event(button(start + delta, false));
    settle(&mut h, 0.5);
    let rect = settings_window_rect(&h);
    println!("settings window after resize: {rect:?}");
    assert!(
        (rect.width() - 600.0).abs() < 3.0 && (rect.height() - 380.0).abs() < 4.0,
        "window did not reach its minimum: {rect:?}"
    );

    h.get_by_label("Data & network").click();
    settle(&mut h, 0.5);
    assert!(
        h.query_by_label_contains("server.arcgisonline.com")
            .is_some(),
        "no basemap host row"
    );
    save(&mut h, &dir, "network-en-top");
    scroll_settings(&mut h, rect.center(), true, 4);
    save(&mut h, &dir, "network-en-middle");
    scroll_settings(&mut h, rect.center(), true, 6);
    save(&mut h, &dir, "network-en-bottom");
    scroll_settings(&mut h, rect.center(), false, 10);
    // The keys section (adapter D), lower on the same page: one field per keyed service.
    settle(&mut h, 0.5);
    assert!(
        // The key row's label and its field, which is named after it.
        h.query_all_by_label_contains("TomTom").next().is_some(),
        "no TomTom key row"
    );
    save(&mut h, &dir, "keys-en");

    let _ = h
        .state_mut()
        .run("settings.language", json!({"language": "pt-BR"}));
    settle(&mut h, 0.5);
    save(&mut h, &dir, "network-pt-top");
    scroll_settings(&mut h, rect.center(), true, 4);
    save(&mut h, &dir, "network-pt-middle");
    scroll_settings(&mut h, rect.center(), true, 6);
    save(&mut h, &dir, "network-pt-bottom");
    assert!(
        h.query_by_label_contains("data.example.org").is_some(),
        "no user-layer host row"
    );
    assert!(
        h.query_by_label_contains("localhost:11434").is_some(),
        "no assistant host row"
    );
    // The language choice is saved for the next start: leave it as it was.
    let _ = h
        .state_mut()
        .run("settings.language", json!({"language": "en"}));
    settle(&mut h, 0.5);
}

/// The About window with the logo, light and dark (`about-<theme>`).
#[test]
#[ignore = "writes screenshots; run with GLOBECRAFT_SHOTS=<dir>"]
fn about_window() {
    let Some(dir) = std::env::var_os("GLOBECRAFT_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("screenshot dir");
    for (theme, name) in [
        (ThemePreference::Light, "about-light"),
        (ThemePreference::Dark, "about-dark"),
    ] {
        let mut h = harness(theme);
        settle(&mut h, 0.5);
        h.state_mut().run("ui.about", json!({})).expect("ui.about");
        settle(&mut h, 0.3);
        save(&mut h, &dir, name);
    }
}

/// Every ribbon tab in Advanced mode, every Settings page and the left panes: the
/// inventory for the layout redesign (`ribbon-tab-<code>`, `settings-<n>`).
#[test]
#[ignore = "writes screenshots; run with GLOBECRAFT_SHOTS=<dir>"]
fn layout_inventory_screenshots() {
    let Some(dir) = std::env::var_os("GLOBECRAFT_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("screenshot dir");
    let mut h = harness(ThemePreference::Light);
    settle(&mut h, 0.5);
    h.state_mut()
        .run("settings.experience", json!({"level": "advanced"}))
        .expect("advanced");
    // GLOBECRAFT_SHOT_LANG=pt-BR checks that the tabs fit in Portuguese too.
    let language = std::env::var("GLOBECRAFT_SHOT_LANG").ok();
    if let Some(code) = &language {
        h.state_mut()
            .run("settings.language", json!({"language": code}))
            .expect("language");
    }
    for tab in Tab::RIBBON {
        h.state_mut().settings.workspace.ribbon_tab = tab;
        settle(&mut h, 0.3);
        save(&mut h, &dir, &format!("ribbon-tab-{}", tab.code()));
    }
    // The status bar's menus: the coordinate format and the units (right-click).
    {
        use egui_kittest::kittest::Queryable;
        h.get_by_label_contains("Center:").click_secondary();
        settle(&mut h, 0.3);
        save(&mut h, &dir, "status-coordinate-format");
        h.key_press(egui::Key::Escape);
        settle(&mut h, 0.2);
        h.get_by_label_contains("Camera altitude").click_secondary();
        settle(&mut h, 0.3);
        save(&mut h, &dir, "status-units");
        h.key_press(egui::Key::Escape);
        settle(&mut h, 0.2);
    }
    // Search results as a finished search leaves them, listed at the top of Places.
    h.state_mut().search.results = ["Lisbon, Portugal", "Lisbon, Maine, United States"]
        .iter()
        .map(|name| globecraft_data::search::GeoResult {
            name: name.to_string(),
            lat: 38.7,
            lon: -9.1,
            alt: 30.0,
        })
        .collect();
    for pane in ["ui.pane.layers", "ui.pane.places"] {
        h.state_mut().run(pane, json!({})).expect(pane);
        settle(&mut h, 0.5);
        save(&mut h, &dir, &format!("pane-{pane}"));
    }
    h.state_mut()
        .run("ui.settings", json!({}))
        .expect("settings");
    settle(&mut h, 0.5);
    save(&mut h, &dir, "settings-window");
    {
        use egui_kittest::kittest::Queryable;
        let pages = [
            "Appearance",
            "Map style",
            "Navigation",
            "Globe & graphics",
            "Data & network",
            "Files & shortcuts",
        ];
        if language.is_none() {
            for (n, page) in pages.iter().enumerate() {
                h.get_by_label(page).click();
                settle(&mut h, 0.3);
                save(&mut h, &dir, &format!("settings-page-{}", n + 2));
            }
        }
    }
    if language.is_some() {
        // The language is saved: put English back for the next tests.
        h.state_mut()
            .run("settings.language", json!({"language": "en"}))
            .expect("language");
        settle(&mut h, 0.3);
    }
}

/// Every dialog, card and pane that replaced a floating window (layout redesign
/// step 4), in light and dark.
#[test]
#[ignore = "writes screenshots; run with GLOBECRAFT_SHOTS=<dir>"]
fn surfaces_screenshots() {
    let Some(dir) = std::env::var_os("GLOBECRAFT_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("screenshot dir");
    for (theme, name) in [
        (ThemePreference::Light, "light"),
        (ThemePreference::Dark, "dark"),
    ] {
        let mut h = harness(theme);
        settle(&mut h, 0.5);
        let steps: [(&str, Value, &str); 6] = [
            ("ui.about", json!({}), "about"),
            ("ui.shortcuts", json!({}), "shortcuts"),
            ("ui.addData", json!({}), "add-data"),
            ("ui.here", json!({"lat": 38.72, "lon": -9.14}), "here-card"),
            ("ui.explorer", json!({}), "explorer-pane"),
            ("ruler.editPoints", json!({}), "ruler-points"),
        ];
        for (id, params, shot) in steps {
            h.state_mut().run(id, params).expect(id);
            settle(&mut h, 0.5);
            save(&mut h, &dir, &format!("surface-{shot}-{name}"));
            h.key_press(egui::Key::Escape);
            settle(&mut h, 0.2);
        }
        h.state_mut()
            .run("ui.legend", json!({"on": true}))
            .expect("legend");
        h.state_mut()
            .run("layer.show", json!({"layer": "flights", "visible": true}))
            .expect("flights");
        settle(&mut h, 0.5);
        save(&mut h, &dir, &format!("surface-legend-pane-{name}"));
    }
}

/// The keyboard: F6 reaches the ribbon's tabs, the arrows move between them, Enter
/// opens one, F6 goes on to the side pane and the globe, and the focused control has a
/// ring (layout redesign step 5).
#[test]
#[ignore = "writes screenshots; run with GLOBECRAFT_SHOTS=<dir>"]
fn keyboard_navigation_screenshot() {
    use super::super::ui::focus::{pane_tab_id, ribbon_tab_id};
    let Some(dir) = std::env::var_os("GLOBECRAFT_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("screenshot dir");
    let mut h = harness(ThemePreference::Light);
    settle(&mut h, 0.5);
    let focused = |h: &Harness<'static, App>| h.ctx.memory(|m| m.focused());
    h.key_press(egui::Key::F6);
    settle(&mut h, 0.2);
    assert_eq!(
        focused(&h),
        Some(ribbon_tab_id(Tab::Explore)),
        "F6 reaches the ribbon"
    );
    h.key_press(egui::Key::ArrowRight);
    settle(&mut h, 0.2);
    assert_eq!(
        focused(&h),
        Some(ribbon_tab_id(Tab::Map)),
        "→ moves to the next tab"
    );
    h.key_press(egui::Key::Enter);
    settle(&mut h, 0.3);
    assert_eq!(
        h.state().settings.workspace.ribbon_tab,
        Tab::Map,
        "Enter opens it"
    );
    save(&mut h, &dir, "keyboard-ribbon-tab");
    h.key_press(egui::Key::F6);
    settle(&mut h, 0.2);
    let pane = h
        .state()
        .settings
        .workspace
        .right_pane
        .expect("a tab in view");
    assert_eq!(
        focused(&h),
        Some(pane_tab_id(pane)),
        "F6 goes on to the side pane"
    );
    save(&mut h, &dir, "keyboard-side-pane");
    h.key_press(egui::Key::F6);
    settle(&mut h, 0.2);
    assert_eq!(
        focused(&h),
        None,
        "then the globe, whose arrows move the view"
    );
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::F6);
    settle(&mut h, 0.2);
    assert_eq!(focused(&h), Some(pane_tab_id(pane)), "Shift+F6 goes back");
}

/// Side menus in the group drop-downs: Earth ▾ › Exaggeration ▸, My data ▾ ›
/// Ocean ▸ (the sources that were the Data pane), View › Window ▾ › Theme ▸.
#[test]
#[ignore = "writes screenshots; run with GLOBECRAFT_SHOTS=<dir>"]
fn side_menus_screenshot() {
    use egui_kittest::kittest::Queryable;
    let Some(dir) = std::env::var_os("GLOBECRAFT_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("screenshot dir");
    let mut h = harness(ThemePreference::Light);
    settle(&mut h, 0.5);
    for (tab, group, side, name) in [
        (Tab::Map, "Earth", "Exaggeration", "side-exaggeration"),
        (Tab::Map, "My data", "Ocean", "side-library-ocean"),
        (Tab::View, "Window", "Theme", "side-theme"),
    ] {
        h.state_mut().settings.workspace.ribbon_tab = tab;
        settle(&mut h, 0.3);
        let more = h
            .state()
            .lang
            .format("ribbon-group-more", &[("group", group.into())]);
        h.get_by_label(&more).click();
        settle(&mut h, 0.3);
        h.get_by_label_contains(side).hover();
        settle(&mut h, 0.5);
        save(&mut h, &dir, name);
        h.key_press(egui::Key::Escape);
        h.key_press(egui::Key::Escape);
        settle(&mut h, 0.3);
    }
}

/// A ribbon group's menu, a tool's ⋮ menu, a tool pinned to the ribbon and to the
/// quick-access row, and the keyboard shortcut dialog.
#[test]
#[ignore = "writes screenshots; run with GLOBECRAFT_SHOTS=<dir>"]
fn ribbon_menus_screenshot() {
    use egui_kittest::kittest::Queryable;
    let Some(dir) = std::env::var_os("GLOBECRAFT_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("screenshot dir");
    for (theme, name) in [
        (ThemePreference::Light, "light"),
        (ThemePreference::Dark, "dark"),
    ] {
        let mut h = harness(theme);
        settle(&mut h, 0.5);
        save(&mut h, &dir, &format!("ribbon-{name}"));
        let more = h
            .state()
            .lang
            .format("ribbon-group-more", &[("group", "Navigate".into())]);
        h.get_by_label(&more).click();
        settle(&mut h, 0.3);
        assert!(
            h.query_by_label("Auto-Rotate").is_some(),
            "the menu is open"
        );
        save(&mut h, &dir, &format!("ribbon-menu-{name}"));
        h.get_all_by_label("⋮").next().expect("a ⋮ button").hover();
        settle(&mut h, 0.2);
        h.get_all_by_label("⋮").next().expect("a ⋮ button").click();
        settle(&mut h, 0.3);
        save(&mut h, &dir, &format!("ribbon-menu-more-{name}"));
        h.key_press(egui::Key::Escape);
        h.key_press(egui::Key::Escape);
        settle(&mut h, 0.2);
        let app = h.state_mut();
        app.run(
            "ui.ribbon.pin",
            json!({"group": "explore.navigate", "tool": "camera.zoomIn"}),
        )
        .expect("pin");
        assert!(app.tool_pinned("explore.navigate", "camera.zoomIn"));
        app.run(
            "ui.ribbon.pin",
            json!({"group": "explore.navigate", "tool": "camera.resetNorth", "on": false}),
        )
        .expect("unpin");
        app.run(
            "ui.quickTools.pin",
            json!({"tool": r#"layer.show {"layer":"radar"}"#}),
        )
        .expect("quick tool");
        app.run(
            "ui.shortcut.set",
            json!({"tool": "ui.legend", "keys": "command+shift+E"}),
        )
        .expect("shortcut");
        // The keys were the screenshot's: it has none now.
        assert_eq!(crate::app::commands::shortcut("file.screenshot"), None);
        assert!(crate::app::commands::shortcut("ui.legend").is_some());
        settle(&mut h, 0.3);
        save(&mut h, &dir, &format!("ribbon-pinned-{name}"));
        h.state_mut()
            .run("ui.shortcut.edit", json!({"tool": "ui.legend"}))
            .expect("edit");
        settle(&mut h, 0.3);
        save(&mut h, &dir, &format!("shortcut-dialog-{name}"));
        h.event(egui::Event::Key {
            key: egui::Key::L,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND | egui::Modifiers::ALT,
        });
        settle(&mut h, 0.2);
        let app = h.state_mut();
        assert!(
            app.chrome.ribbon_tools.capture.is_none(),
            "the dialog closed"
        );
        assert_eq!(
            app.settings.workspace.shortcuts["ui.legend"],
            "command+alt+L"
        );
        app.run("ui.ribbon.resetTools", json!({})).expect("reset");
        assert!(crate::app::commands::shortcut("file.screenshot").is_some());
        assert!(!app.tool_pinned("explore.navigate", "camera.zoomIn"));
    }
}

/// Every icon the ribbon, the Layers pane and the timeline show, with drafts beside
/// each (`name~a`, `~b`, `~c` when drawn). `GLOBECRAFT_ICON_NAMES` lists the names,
/// `GLOBECRAFT_ICON_DRAFTS=1` adds the drafts. Manual.
#[test]
#[ignore = "manual: renders an icon sheet"]
fn icon_sheet() {
    use egui_kittest::Harness;
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let names: Vec<String> = std::env::var("GLOBECRAFT_ICON_NAMES")
        .expect("GLOBECRAFT_ICON_NAMES")
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let drafts = std::env::var("GLOBECRAFT_ICON_DRAFTS").is_ok();
    let variants: Vec<&str> = if drafts {
        vec!["", "~a", "~b", "~c"]
    } else {
        vec![""]
    };
    let per_row = if drafts { 3 } else { 8 };
    let cell_w = 70.0 * variants.len() as f32 + 20.0;
    let cell_h = 112.0;
    let rows = names.len().div_ceil(per_row);
    let size = egui::Vec2::new(cell_w * per_row as f32 + 20.0, cell_h * rows as f32 + 20.0);
    for (theme, dark) in [("dark", true), ("light", false)] {
        let (names, variants) = (names.clone(), variants.clone());
        let mut fonts_set = false;
        let mut h = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(1.5)
            .renderer(WgpuTestRenderer::new())
            .build_ui(move |ui| {
                // The interface's fonts arrive with the next frame; draw from then.
                if !fonts_set {
                    ui.ctx().set_fonts(super::super::fonts::base_definitions());
                    fonts_set = true;
                    ui.ctx().request_repaint();
                    return;
                }
                let (bg, card, ink, text) = if dark {
                    (
                        egui::Color32::from_rgb(24, 26, 30),
                        egui::Color32::from_rgb(36, 39, 44),
                        egui::Color32::from_rgb(220, 224, 230),
                        egui::Color32::from_rgb(200, 204, 210),
                    )
                } else {
                    (
                        egui::Color32::from_rgb(232, 234, 238),
                        egui::Color32::from_rgb(250, 251, 252),
                        egui::Color32::from_rgb(40, 44, 52),
                        egui::Color32::from_rgb(60, 64, 72),
                    )
                };
                let accent = egui::Color32::from_rgb(0x2B, 0x7B, 0xE4);
                let painter = ui.painter();
                painter.rect_filled(ui.max_rect(), 0.0, bg);
                for (n, name) in names.iter().enumerate() {
                    let origin = egui::pos2(
                        10.0 + (n % per_row) as f32 * cell_w,
                        10.0 + (n / per_row) as f32 * cell_h,
                    );
                    painter.rect_filled(
                        egui::Rect::from_min_size(origin, egui::vec2(cell_w - 8.0, cell_h - 8.0)),
                        8.0,
                        card,
                    );
                    painter.text(
                        origin + egui::vec2(10.0, 6.0),
                        egui::Align2::LEFT_TOP,
                        format!("{} {name}", n + 1),
                        egui::FontId::proportional(12.0),
                        text,
                    );
                    for (v, variant) in variants.iter().enumerate() {
                        let x = origin.x + 10.0 + v as f32 * 70.0;
                        let big = egui::Rect::from_min_size(
                            egui::pos2(x, origin.y + 26.0),
                            egui::Vec2::splat(44.0),
                        );
                        let full = format!("{name}{variant}");
                        super::super::ui::icons::paint(painter, big, &full, ink, accent);
                        let small = egui::Rect::from_min_size(
                            egui::pos2(x + 48.0, origin.y + 46.0),
                            egui::Vec2::splat(20.0),
                        );
                        super::super::ui::icons::paint(painter, small, &full, ink, accent);
                        let caption = match *variant {
                            "" => "now",
                            "~a" => "A",
                            "~b" => "B",
                            _ => "C",
                        };
                        painter.text(
                            egui::pos2(x + 22.0, origin.y + 84.0),
                            egui::Align2::CENTER_CENTER,
                            caption,
                            egui::FontId::proportional(12.0),
                            text,
                        );
                    }
                }
            });
        h.run();
        h.run();
        let image = h.render().expect("render");
        let suffix = if drafts { "-drafts" } else { "" };
        image
            .save(dir.join(format!("icons{suffix}-{theme}.png")))
            .expect("save");
    }
}

/// The legend opens when a coded layer appears and closes when the last one goes;
/// opened by hand with nothing on the globe, it stays (user, 2026-11-18). No rendering.
#[test]
fn the_legend_closes_when_its_last_key_goes() {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 760.0))
        .build_eframe(|cc| App::new(cc, Settings::default(), Arc::new(RestartRequest::default())));
    let app = h.state_mut();
    let show = |app: &mut App, visible: bool| {
        app.run("layer.show", json!({"layer": "aurora", "visible": visible}))
            .expect("aurora");
        app.legend_watch();
    };
    show(app, true);
    assert!(app.legend_open());
    show(app, false);
    assert!(!app.legend_open());
    app.run("ui.legend", json!({"on": true})).expect("legend");
    app.legend_watch();
    assert!(app.legend_open());
}

/// Switching on what uses a key asks for it (Julien, 2026-12-29): a layer that needs it
/// goes off again without one, and one with a free source works on and does not ask
/// twice. No rendering.
#[test]
fn a_layer_with_a_key_asks_for_it() {
    use egui_kittest::kittest::Queryable;
    use globecraft_core::layers::MapLayer;
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 760.0))
        .build_eframe(|cc| App::new(cc, Settings::default(), Arc::new(RestartRequest::default())));
    let show = |h: &mut Harness<App>, layer: MapLayer| {
        h.state_mut()
            .run(
                "layer.show",
                json!({"layer": layer.code(), "visible": true}),
            )
            .expect("layer.show")
    };
    assert_eq!(show(&mut h, MapLayer::Traffic)["asks_for_key"], "tomtom");
    h.run_steps(3);
    h.get_by_label("Not Now").click();
    h.run_steps(3);
    assert!(h.state().windows.key.is_none());
    assert!(!h.state().settings.layer_visible(MapLayer::Traffic));

    let asked = show(&mut h, MapLayer::Lightning);
    assert_eq!(asked["asks_for_key"], "eumetsat");
    h.run_steps(3);
    // Closed unanswered, it asks again; answered, it does not.
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.state().windows.key.is_none());
    assert!(h.state().settings.layer_visible(MapLayer::Lightning));
    show(&mut h, MapLayer::Lightning);
    h.run_steps(3);
    h.get_by_label("Use Without a Key").click();
    h.run_steps(3);
    assert!(h.state().settings.layer_visible(MapLayer::Lightning));
    let again = show(&mut h, MapLayer::Lightning);
    assert!(again.get("asks_for_key").is_none());
    assert!(h.state().windows.key.is_none());

    assert!(
        h.state_mut()
            .run("ui.key", json!({"service": "none"}))
            .is_err()
    );
}

/// The window that asks for a key, for a service that is needed and one beside a free
/// source (`key-<service>-<language>`).
#[test]
#[ignore = "writes screenshots; run with GLOBECRAFT_SHOTS=<dir>"]
fn key_window() {
    let Some(dir) = std::env::var_os("GLOBECRAFT_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("screenshot dir");
    for (theme, language) in [
        (ThemePreference::Light, "en"),
        (ThemePreference::Dark, "de"),
    ] {
        let mut h = harness(theme);
        h.state_mut()
            .run("settings.language", json!({"language": language}))
            .expect("settings.language");
        settle(&mut h, 0.5);
        for layer in ["traffic", "street_photos", "lightning"] {
            h.state_mut()
                .run("layer.show", json!({"layer": layer, "visible": true}))
                .expect("layer.show");
            settle(&mut h, 0.3);
            save(&mut h, &dir, &format!("key-{layer}-{language}"));
        }
    }
}

/// `camera.lookAround` turns the view about the eye; raised past the ground it looks
/// up at the sky (roadmap C8), and lowered it comes back. No rendering.
#[test]
fn looking_around_turns_the_view_about_the_eye() {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 760.0))
        .build_eframe(|cc| App::new(cc, Settings::default(), Arc::new(RestartRequest::default())));
    let app = h.state_mut();
    app.run(
        "camera.set",
        json!({"lat": 40.0, "lon": -74.0, "altitude_km": 2.0, "heading_deg": 0.0, "tilt_deg": 60.0}),
    )
    .expect("camera");
    let eye = |app: &App| app.view_basis(1.0).c;
    let before = eye(app);
    let turned = app
        .run("camera.lookAround", json!({"turn_deg": 30.0}))
        .expect("look");
    let heading = turned["heading_deg"].as_f64().unwrap();
    assert!((heading - 30.0).abs() < 1.0, "{heading}");
    let moved = eye(app).distance(before) * globecraft_core::EARTH_RADIUS_KM;
    assert!(moved < 1e-6, "{moved} km");
    let raised = app
        .run("camera.lookAround", json!({"raise_deg": 60.0}))
        .expect("look up");
    assert!(raised["look_up_deg"].as_f64().unwrap() > 0.0, "{raised}");
    let lowered = app
        .run("camera.lookAround", json!({"raise_deg": -60.0}))
        .expect("look down");
    assert_eq!(lowered["look_up_deg"].as_f64(), Some(0.0));
    let moved = eye(app).distance(before) * globecraft_core::EARTH_RADIUS_KM;
    assert!(moved < 1e-6, "{moved} km");
    // Without angles it switches look-around dragging on, and off again.
    let mode = app.run("camera.lookAround", json!({})).expect("mode");
    assert_eq!(mode["look_mode"], true);
    let mode = app.run("camera.lookAround", json!({})).expect("mode");
    assert_eq!(mode["look_mode"], false);
}

/// `camera.walk` puts the eye a person's height over the ground among the buildings,
/// walks and turns it there, and leaves it to whatever else takes the camera. No rendering.
#[test]
fn walking_keeps_the_eye_over_the_street_until_something_else_takes_it() {
    use globecraft_core::layers::MapLayer;
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 760.0))
        .build_eframe(|cc| App::new(cc, Settings::default(), Arc::new(RestartRequest::default())));
    let app = h.state_mut();
    app.settings.set_layer_visible(MapLayer::Buildings, false);
    app.settings.set_layer_visible(MapLayer::Terrain, false);
    let start = json!({"lat": 48.0, "lon": 11.0, "heading_deg": 90.0});
    app.run("camera.walk", start).expect("walk");
    let height_m = |app: &App| app.eye_height_km() * 1000.0;
    assert!((height_m(app) - 1.7).abs() < 0.05, "{} m", height_m(app));
    assert!(app.layer(MapLayer::Buildings));
    app.run("camera.walk", json!({"ahead_m": 20.0}))
        .expect("on");
    h.run_steps(40);
    let app = h.state_mut();
    let on = app
        .run("camera.walk", json!({"turn_deg": 90.0}))
        .expect("turn");
    let east_m = (on["lon"].as_f64().unwrap() - 11.0)
        * globecraft_core::METERS_PER_DEGREE
        * 48.0_f64.to_radians().cos();
    assert!((east_m - 20.0).abs() < 0.1, "{east_m} m");
    assert_eq!(on["heading_deg"], 180.0);
    assert!((height_m(app) - 1.7).abs() < 0.05, "{} m", height_m(app));
    app.run(
        "camera.set",
        json!({"lat": 40.0, "lon": -74.0, "altitude_km": 10.0}),
    )
    .expect("camera");
    h.run_steps(2);
    assert!(!h.state().walks() && !h.state().layer(MapLayer::Buildings));
    // Escape leaves, back up over the place.
    let app = h.state_mut();
    app.run("camera.walk", json!({})).expect("walk");
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().walks());
}

/// The status bar's camera altitude is the camera's height above sea level, and
/// entering one puts the camera there along its line of sight. No rendering.
#[test]
fn the_camera_altitude_is_its_height() {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 760.0))
        .build_eframe(|cc| App::new(cc, Settings::default(), Arc::new(RestartRequest::default())));
    let app = h.state_mut();
    app.run(
        "camera.set",
        json!({"lat": 40.0, "lon": -74.0, "altitude_km": 10.0, "heading_deg": 0.0, "tilt_deg": 60.0}),
    )
    .expect("camera");
    // Ten km from the point it looks at, leaning 60°: about 5 km up.
    let height = app.eye_height_km();
    assert!((height - 5.0).abs() < 0.1, "{height}");
    let alt = app.alt_for_eye_height(3.0);
    app.cam.alt = alt;
    assert!(
        (app.eye_height_km() - 3.0).abs() < 1e-3,
        "{}",
        app.eye_height_km()
    );
    assert!((alt - 6.0).abs() < 0.1, "{alt}");
}

/// The side pane (one since 2026-11-19): its tabs, What's here as a tab, docked on
/// the left, and its content at the narrowest and a wide width.
#[test]
#[ignore = "writes screenshots; run with GLOBECRAFT_SHOTS=<dir>"]
fn side_pane_screenshots() {
    use globecraft_data::settings::workspace::{
        MAX_RIGHT_PANE_WIDTH_POINTS, MIN_RIGHT_PANE_WIDTH_POINTS, PaneSide,
    };
    let Some(dir) = std::env::var_os("GLOBECRAFT_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("screenshot dir");
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 1.0);
    save(&mut h, &dir, "pane-default");
    let _ = h
        .state_mut()
        .run("ui.here", json!({"lat": 46.3, "lon": 8.3}));
    settle(&mut h, 1.0);
    assert_eq!(
        h.state().settings.workspace.right_pane,
        Some(PaneTab::Here),
        "What's here opens as a tab"
    );
    save(&mut h, &dir, "pane-here");
    let _ = h
        .state_mut()
        .run("ui.pane.moveTab", json!({"tab": "here", "to": 0}));
    let _ = h.state_mut().run("ui.pane.side", Value::Null);
    settle(&mut h, 1.0);
    assert_eq!(h.state().settings.workspace.pane_side, PaneSide::Left);
    assert_eq!(h.state().settings.workspace.right_open[0], PaneTab::Here);
    save(&mut h, &dir, "pane-left");
    for (width, name) in [
        (MIN_RIGHT_PANE_WIDTH_POINTS, "pane-narrow"),
        (MAX_RIGHT_PANE_WIDTH_POINTS, "pane-wide"),
    ] {
        let mut settings = Settings::default();
        settings.appearance.theme = ThemePreference::Dark;
        settings.workspace.right_width_points = width;
        settings.workspace.open_right(PaneTab::Measure);
        settings.workspace.open_right(PaneTab::Legend);
        settings.workspace.open_right(PaneTab::Layers);
        let mut h = harness_with(settings);
        settle(&mut h, 1.0);
        save(&mut h, &dir, name);
    }
    // Closing the tab clears what it showed.
    let mut h = harness(ThemePreference::Dark);
    let _ = h
        .state_mut()
        .run("ui.here", json!({"lat": 46.3, "lon": 8.3}));
    settle(&mut h, 0.5);
    h.state_mut().pointer.here_card = None;
    settle(&mut h, 0.5);
    assert!(
        !h.state().settings.workspace.right_is_open(PaneTab::Here),
        "the tab goes with its selection"
    );
}

/// The View tab's Worlds group (its lone button in the group's middle) and the
/// Settings window's page clear of its sidebar line (user, 2026-11-20).
#[test]
#[ignore = "writes screenshots; run with GLOBECRAFT_SHOTS=<dir>"]
fn view_ribbon_and_settings_screenshots() {
    use egui_kittest::kittest::Queryable;
    let Some(dir) = std::env::var_os("GLOBECRAFT_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("screenshot dir");
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    app.settings.workspace.ribbon_tab = globecraft_core::commands::Tab::View;
    app.settings.experience = globecraft_data::settings::experience::ExperienceLevel::Advanced;
    settle(&mut h, 0.5);
    // Twice: the group centres its tools from their width the frame before.
    settle(&mut h, 0.2);
    save(&mut h, &dir, "ribbon-view");
    // Earth Yesterday's day in Map › Imagery (not Wayback's release), its calendar's
    // years open (egui's submenus open on a pointer the harness does not move).
    h.state_mut().settings.workspace.ribbon_tab = globecraft_core::commands::Tab::Map;
    h.state_mut()
        .run("time.set", json!({"time": "2026-06-21T12:00:00Z"}))
        .unwrap();
    h.state_mut()
        .run(
            "data.source",
            json!({"preset": crate::app::ui::topics::YESTERDAY, "visible": true}),
        )
        .unwrap();
    settle(&mut h, 0.5);
    settle(&mut h, 0.2);
    save(&mut h, &dir, "ribbon-map-yesterday");
    h.get_by_label("2026-06-20 ⏷").click();
    settle(&mut h, 0.3);
    save(&mut h, &dir, "ribbon-map-yesterday-calendar");
    let _ = h.state_mut().run("ui.settings", json!({}));
    settle(&mut h, 0.5);
    save(&mut h, &dir, "settings-general");
}

/// The side pane mid-slide, closing and opening (user, 2026-11-20): the globe and
/// its overlays follow the pane's edge, the pane's text keeps its wrap.
#[test]
#[ignore = "writes screenshots; run with GLOBECRAFT_SHOTS=<dir>"]
fn side_pane_slide_screenshots() {
    let Some(dir) = std::env::var_os("GLOBECRAFT_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("screenshot dir");
    let mut h = harness(ThemePreference::Dark);
    // PROBE_CITY: over a city, where black bars beside a frame would show (user's
    // recording, 2026-11-21 08:39).
    let city = std::env::var_os("PROBE_CITY").is_some();
    if city {
        h.state_mut()
            .run(
                "camera.set",
                json!({"lat": 53.0758, "lon": 8.8071, "altitude_km": 2.0}),
            )
            .expect("camera");
    }
    settle(&mut h, if city { 30.0 } else { 3.0 });
    save(&mut h, &dir, "pane-open");
    // A slow slide, so a quarter-second step lands mid-way.
    h.ctx.global_style_mut(|style| style.animation_time = 1.0);
    for name in ["pane-closing", "pane-closed", "pane-opening", "pane-opened"] {
        if matches!(name, "pane-closing" | "pane-opening") {
            let _ = h.state_mut().run("ui.leftPane", json!({}));
            // Mid-way, with time for a frame to finish.
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(600));
        }
        h.step();
        if matches!(name, "pane-closed" | "pane-opened") {
            settle(&mut h, 1.0);
        }
        save(&mut h, &dir, name);
    }
    // Shut at once (Reduce Motion): until the wider frame comes, the gap beside the
    // frame is filled, not black.
    h.ctx.global_style_mut(|style| style.animation_time = 0.0);
    let _ = h.state_mut().run("ui.leftPane", json!({}));
    h.step();
    save(&mut h, &dir, "pane-shut-at-once");
    settle(&mut h, 1.0);
    // The window made larger and wider (user's recording, 2026-11-21 08:44): the
    // frame before grows with it, the sides filled, and no frame is rendered until
    // the size holds still.
    let size = h.ctx.content_rect().size();
    let before = h.state().frame.last_render;
    for step in 1..=6 {
        h.set_size(size + egui::vec2(60.0, 20.0) * step as f32);
        h.step();
    }
    let rendered_while_resizing = h.state().frame.last_render != before;
    save(&mut h, &dir, "window-grown-first");
    settle(&mut h, 2.0);
    save(&mut h, &dir, "window-grown");
    println!("rendered while resizing: {rendered_while_resizing}");
}

/// Interface size is egui's zoom, so everything scales together; egui's own zoom keys
/// change the setting too (design review 2026-11-20).
#[test]
fn interface_size_is_the_zoom() {
    let mut h = harness_with(Settings {
        ui_scale: 2.0,
        ..Settings::default()
    });
    h.step();
    assert_eq!(h.ctx.zoom_factor(), 2.0);
    h.ctx.set_zoom_factor(1.5);
    h.step();
    assert_eq!(h.state().settings.ui_scale, 1.5);
}

/// With Reduce motion on, a flight arrives at once (HIG: Accessibility).
#[test]
fn reduce_motion_arrives_without_flying() {
    let mut settings = Settings::default();
    settings.appearance.reduce_motion = true;
    let mut h = harness_with(settings);
    let _ = h.state_mut().run(
        "camera.flyTo",
        json!({"lat": 48.85, "lon": 2.35, "altitude_km": 50.0}),
    );
    let app = h.state();
    assert!(app.motion.fly.is_none());
    assert!((app.cam.lat - 48.85).abs() < 1e-6 && (app.cam.lon - 2.35).abs() < 1e-6);
}

/// Undo brings back a deleted folder with what was in it, in turn with the ruler's
/// edits; Redo deletes it again (design review 2026-11-20).
#[test]
fn undo_brings_back_deleted_places_in_turn_with_ruler_edits() {
    let mut h = harness(ThemePreference::Dark);
    let app = h.state_mut();
    let run = |app: &mut App, id: &str, params: Value| app.run(id, params).expect(id);
    run(app, "places.addFolder", json!({"name": "Trip"}));
    run(
        app,
        "places.add",
        json!({"lat": 1.0, "lon": 2.0, "name": "Inside", "folder": "Trip"}),
    );
    run(app, "ruler.addPoint", json!({"lat": 10.0, "lon": 10.0}));
    run(app, "places.remove", json!({"name": "Trip"}));
    // Not a step of its own: Undo leaves it alone.
    run(
        app,
        "places.add",
        json!({"lat": 3.0, "lon": 4.0, "name": "Later"}),
    );
    run(app, "ruler.addPoint", json!({"lat": 11.0, "lon": 11.0}));
    let found = |app: &App, name: &str| app.places.items.find_by_name(name).is_some();
    let points = |app: &App| app.measure.paths.paths().map(<[_]>::len).sum::<usize>();
    assert!(!found(app, "Trip") && points(app) == 2);
    // The newest step first: the ruler point, then the folder, then the first point.
    run(app, "edit.undo", Value::Null);
    assert!(!found(app, "Trip") && points(app) == 1);
    run(app, "edit.undo", Value::Null);
    assert!(found(app, "Trip") && found(app, "Inside") && points(app) == 1);
    run(app, "edit.undo", Value::Null);
    assert!(found(app, "Trip") && points(app) == 0);
    // Redo in the same order back.
    run(app, "edit.redo", Value::Null);
    assert!(found(app, "Trip") && points(app) == 1);
    run(app, "edit.redo", Value::Null);
    assert!(!found(app, "Trip") && points(app) == 1);
    run(app, "edit.redo", Value::Null);
    assert!(points(app) == 2 && found(app, "Later"));
}

#[test]
fn an_own_monochrome_colour_is_the_accent_everywhere() {
    let green = globecraft_data::settings::map_style::Rgba([0x1F, 0xA0, 0x3C, 0xFF]);
    let mut h = harness_with(Settings {
        appearance: globecraft_data::settings::appearance::AppearancePreferences {
            mono_icons: true,
            mono_icon_color: Some(green),
            ..Default::default()
        },
        ..Settings::default()
    });
    h.step();
    let own = egui::Color32::from_rgb(0x1F, 0xA0, 0x3C);
    assert_eq!(crate::app::ui::icons::mono(&h.ctx), Some(own));
    // Controls take it too, darkened only as far as white labels need.
    let accent = crate::app::ui::theme::Tokens::get(&h.ctx).accent;
    assert!(
        accent.g() > accent.r() && accent.g() > accent.b(),
        "{accent:?}"
    );
    h.state_mut().settings.appearance.mono_icons = false;
    h.step();
    assert_eq!(crate::app::ui::icons::mono(&h.ctx), None);
    let accent = crate::app::ui::theme::Tokens::get(&h.ctx).accent;
    assert!(
        accent.b() > accent.g(),
        "back to the system's blue: {accent:?}"
    );
}

/// E1: the question before quitting with unsaved places, then its Save button
/// writing them to their file and the app closing once it landed.
#[test]
#[ignore = "manual: renders the quit question offscreen; see the module documentation"]
fn quit_with_unsaved_places() {
    use super::super::quit::QuitAsk;
    use egui_kittest::kittest::Queryable;
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let places_dir = dir.join("quit-places");
    std::fs::create_dir_all(&places_dir).expect("places folder");
    let mut settings = Settings::default();
    settings.appearance.theme = ThemePreference::Light;
    settings.kml_dir = places_dir.to_string_lossy().into_owned();
    let mut h = harness_with(settings);
    settle(&mut h, 2.0);
    let _ = h.state_mut().run(
        "places.add",
        json!({"lat": 50.98, "lon": 11.03, "name": "Erfurt"}),
    );
    assert!(h.state().places.unsaved());
    // The window's close request is not fed back by the harness: ask as it would.
    h.state_mut().places.quit = QuitAsk::Asking { error: None };
    settle(&mut h, 0.5);
    save(&mut h, &dir, "quit-places-en");
    h.get_by_label("Save").click();
    for _ in 0..20 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(50));
        if h.state().places.quit == QuitAsk::Leaving {
            break;
        }
    }
    assert_eq!(h.state().places.quit, QuitAsk::Leaving);
    assert!(!h.state().places.unsaved());
    assert!(places_dir.join("placemarks.kml").is_file());
}

/// E4: the ruler's line and shape kept as a path and a polygon, drawn on the globe;
/// their points edited with the ruler; styled; written to KML and read back.
#[test]
#[ignore = "manual: renders paths and polygons offscreen; see the module documentation"]
fn paths_and_polygons_as_places() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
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
    for (lat, lon) in [(46.2, 6.1), (46.9, 7.4), (47.4, 8.5)] {
        app.run("ruler.addPoint", json!({"lat": lat, "lon": lon}))
            .unwrap();
    }
    let added = app
        .run("places.addPath", json!({"name": "Geneva–Zürich"}))
        .unwrap();
    assert_eq!(added["added"][0], "Geneva–Zürich");
    assert_eq!(app.measure.paths.point_count(), 0, "the ruler is cleared");
    for (lat, lon) in [(46.0, 9.0), (46.0, 10.0), (46.8, 10.4), (47.0, 9.4)] {
        app.run("ruler.addPoint", json!({"lat": lat, "lon": lon}))
            .unwrap();
    }
    app.run("places.addPolygon", Value::Null).unwrap();
    app.run(
        "places.style",
        json!({"fill": "#2080ff60", "line": "#2080ff", "width": 2}),
    )
    .unwrap();
    settle(&mut h, 1.0);
    save(&mut h, &dir, "e4-paths-polygon");

    // Edit the polygon's points: the place follows the ruler.
    let app = h.state_mut();
    app.run("places.editPoints", Value::Null).unwrap();
    assert_eq!(app.measure.paths.point_count(), 4);
    app.run("ruler.addPoint", json!({"lat": 45.8, "lon": 9.6}))
        .unwrap();
    h.step();
    let polygon = |app: &App| {
        app.places
            .items
            .paths(false)
            .find(|(_, path)| path.closed)
            .map(|(_, path)| path.points.len())
    };
    assert_eq!(polygon(h.state()), Some(5));
    // Run again: the editing ends and the ruler is cleared.
    h.state_mut().run("places.editPoints", Value::Null).unwrap();
    h.step();
    assert!(h.state().places.editing.is_none());
    assert_eq!(h.state().measure.paths.point_count(), 0);
    settle(&mut h, 0.5);
    save(&mut h, &dir, "e4-polygon-edited");

    // Written as KML LineString and Polygon, and read back the same.
    let file = dir.join("e4-paths.kml");
    globecraft_data::kml::save_kml(file.to_str().unwrap(), &h.state().places.items).unwrap();
    let back = globecraft_data::kml::load_kml(file.to_str().unwrap(), h.state().lang).unwrap();
    let kinds: Vec<bool> = back.paths(false).map(|(_, path)| path.closed).collect();
    assert_eq!(kinds, [false, true]);
    assert_eq!(back.markers(false).count(), 0);
}

/// A placemark dragged on the globe moves over the ground (`places.move`) and the
/// view stays put; a drag beside it still turns the globe.
#[test]
#[ignore = "manual: runs the app offscreen; see the module documentation"]
fn placemarks_drag_on_the_globe() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Light);
    settle(&mut h, 1.0);
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 48.0, "lon": 2.0, "altitude_km": 2000.0, "tilt_deg": 0.0, "heading_deg": 0.0}),
        )
        .unwrap();
    h.state_mut()
        .run("places.addAtCenter", json!({"name": "Dragged"}))
        .unwrap();
    settle(&mut h, 1.0);
    let rect = crate::app::ui::surface::globe_rect(&h.ctx).expect("globe drawn");
    let start = rect.center();
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let drag = |h: &mut Harness<'_, App>, from: egui::Pos2, by: egui::Vec2| {
        h.event(egui::Event::PointerMoved(from));
        h.step();
        h.event(button(from, true));
        h.step();
        for step in 1..=6 {
            h.event(egui::Event::PointerMoved(from + by * (step as f32 / 6.0)));
            h.step();
        }
        h.event(button(from + by, false));
        h.step();
    };
    drag(&mut h, start, egui::vec2(120.0, 0.0));
    settle(&mut h, 0.5);
    let marker = |h: &Harness<'_, App>| {
        h.state()
            .places
            .items
            .marker_nodes(false)
            .find(|(_, pm)| pm.name == "Dragged")
            .map(|(_, pm)| (pm.lat, pm.lon))
            .expect("placemark kept")
    };
    let (lat, lon) = marker(&h);
    let cam = h.state().cam;
    println!(
        "moved to {lat:.3}, {lon:.3}; camera {:.3}, {:.3}",
        cam.lat, cam.lon
    );
    assert!(
        (cam.lat - 48.0).abs() < 1e-6 && (cam.lon - 2.0).abs() < 1e-6,
        "the view moved"
    );
    assert!(
        lon > 4.0 && (lat - 48.0).abs() < 1.5,
        "placemark at {lat}, {lon}"
    );
    assert!(h.state().places.dragging.is_none());
    save(&mut h, &dir, "placemark-dragged");
    // Beside the placemark the same gesture turns the globe.
    drag(
        &mut h,
        start + egui::vec2(-150.0, 80.0),
        egui::vec2(-80.0, 0.0),
    );
    settle(&mut h, 1.0);
    assert!(
        (h.state().cam.lon - 2.0).abs() > 0.1,
        "the globe did not turn"
    );
    assert_eq!(marker(&h), (lat, lon));
    // Dragged into the bin at the globe's top, it is removed; Undo brings it back
    // where the drag began (Julien, 2026-12-02).
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": lat, "lon": lon, "altitude_km": 2000.0, "tilt_deg": 0.0, "heading_deg": 0.0}),
        )
        .unwrap();
    settle(&mut h, 1.0);
    let bin = egui::pos2(rect.center().x, rect.top() + 56.0);
    let from = rect.center();
    h.event(egui::Event::PointerMoved(from));
    h.step();
    h.event(button(from, true));
    h.step();
    for step in 1..=6 {
        h.event(egui::Event::PointerMoved(
            from + (bin - from) * (step as f32 / 6.0),
        ));
        h.step();
    }
    save(&mut h, &dir, "placemark-over-bin");
    h.event(button(bin, false));
    h.step();
    settle(&mut h, 0.5);
    let kept = |h: &Harness<'_, App>| {
        h.state()
            .places
            .items
            .marker_nodes(false)
            .any(|(_, pm)| pm.name == "Dragged")
    };
    assert!(!kept(&h), "the placemark dropped in the bin is still there");
    assert!(h.state().places.dragging.is_none());
    h.state_mut().run("edit.undo", json!({})).unwrap();
    settle(&mut h, 0.5);
    assert_eq!(marker(&h), (lat, lon));
}

/// A tour's stops are listed in Places and edited there: added from the view now,
/// timed, moved, given the view now, removed, and flown to.
#[test]
#[ignore = "manual: runs the app offscreen; see the module documentation"]
fn tour_stops_are_edited_in_places() {
    use egui_kittest::kittest::Queryable;
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Light);
    settle(&mut h, 1.0);
    let view = |lat: f64, lon: f64| json!({"lat": lat, "lon": lon, "altitude_km": 800.0, "tilt_deg": 20.0, "heading_deg": 0.0});
    let run = |h: &mut Harness<'static, App>, id: &str, params: Value| {
        let done = h
            .state_mut()
            .run(id, params)
            .unwrap_or_else(|e| panic!("{id}: {e}"));
        h.step();
        done
    };
    run(&mut h, "camera.set", view(48.0, 2.0));
    run(&mut h, "tour.record", Value::Null);
    run(&mut h, "tour.record", Value::Null);
    for lon in [8.0, 13.0] {
        run(&mut h, "camera.set", view(50.0, lon));
        run(&mut h, "tour.addStop", Value::Null);
    }
    let lons = |h: &Harness<'static, App>| {
        h.state()
            .selected_tour()
            .expect("tour selected")
            .stops
            .iter()
            .map(|s| s.cam.lon.round())
            .collect::<Vec<_>>()
    };
    assert_eq!(lons(&h), [2.0, 8.0, 13.0]);
    run(&mut h, "camera.set", view(45.0, 5.0));
    run(&mut h, "tour.addStop", json!({"after": 1}));
    assert_eq!(lons(&h), [2.0, 5.0, 8.0, 13.0]);
    let timed = run(
        &mut h,
        "tour.timeStop",
        json!({"stop": 2, "fly_secs": 7, "wait_secs": 2.5}),
    );
    assert_eq!(
        (timed["fly_secs"].as_f64(), timed["wait_secs"].as_f64()),
        (Some(7.0), Some(2.5))
    );
    run(&mut h, "tour.moveStop", json!({"stop": 4, "to": 1}));
    assert_eq!(lons(&h), [13.0, 2.0, 5.0, 8.0]);
    run(&mut h, "camera.set", view(41.0, 12.0));
    run(&mut h, "tour.updateStop", json!({"stop": 4}));
    run(&mut h, "tour.removeStop", json!({"stop": 2}));
    assert_eq!(lons(&h), [13.0, 5.0, 12.0]);
    assert!(
        h.state_mut()
            .run("tour.removeStop", json!({"stop": 9}))
            .is_err()
    );
    // A new tour brings the Tour panel forward (it showed Places, 2026-12-02).
    assert_eq!(
        h.state().settings.workspace.right_pane,
        Some(globecraft_data::settings::workspace::PaneTab::Tour)
    );
    settle(&mut h, 0.5);
    save(&mut h, &dir, "tour-stops");
    // The panel's own buttons: stop 1 one later.
    h.query_all_by_label("Move later")
        .next()
        .expect("a Move later button")
        .click();
    settle(&mut h, 0.3);
    assert_eq!(lons(&h), [5.0, 13.0, 12.0]);
    run(&mut h, "tour.goToStop", json!({"stop": 3}));
    settle(&mut h, 6.0);
    let cam = h.state().cam;
    assert!(
        (cam.lat - 41.0).abs() < 0.01 && (cam.lon - 12.0).abs() < 0.01,
        "at {}, {}",
        cam.lat,
        cam.lon
    );
}

/// E2: a tour recorded from two rested views and a time change, kept in Places,
/// played back to its last stop with the time, and stopped by a move of the view.
#[test]
#[ignore = "manual: runs the app offscreen; see the module documentation"]
fn tours_record_and_play() {
    use globecraft_core::placemark::PlaceItem;
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Light);
    settle(&mut h, 1.0);
    let view = |lat: f64, lon: f64, alt: f64| json!({"lat": lat, "lon": lon, "altitude_km": alt, "tilt_deg": 30.0, "heading_deg": 0.0});
    h.state_mut()
        .run("camera.set", view(48.0, 2.0, 800.0))
        .unwrap();
    h.state_mut().run("tour.record", Value::Null).unwrap();
    for _ in 0..10 {
        h.step();
    }
    h.state_mut()
        .run("camera.set", view(50.0, 8.0, 600.0))
        .unwrap();
    h.state_mut()
        .run("time.set", json!({"time": "2026-06-21T12:00:00Z"}))
        .unwrap();
    for _ in 0..12 {
        h.step();
    }
    assert_eq!(h.state().recorded_stops(), Some(2));
    h.state_mut()
        .run("camera.set", view(52.0, 13.0, 400.0))
        .unwrap();
    for _ in 0..12 {
        h.step();
    }
    let done = h.state_mut().run("tour.record", Value::Null).unwrap();
    assert_eq!(done["stops"], 3, "{done}");
    settle(&mut h, 0.3);
    save(&mut h, &dir, "e2-tour-recorded");
    let tour = match &h
        .state()
        .places
        .items
        .find(h.state().places.selection.unwrap())
        .unwrap()
        .item
    {
        PlaceItem::Tour(tour) => tour.clone(),
        _ => panic!("the tour is selected"),
    };
    assert!(tour.stops[1].time.is_some());

    // Play from elsewhere: it ends at the last stop with its time.
    h.state_mut()
        .run("camera.set", view(0.0, 0.0, 9_000.0))
        .unwrap();
    h.state_mut()
        .run("time.set", json!({"time": "now"}))
        .unwrap();
    h.state_mut().run("tour.play", Value::Null).unwrap();
    let mut steps = 0;
    while h.state().places.playing.is_some() && steps < 400 {
        h.step();
        steps += 1;
    }
    let app = h.state();
    assert!(app.places.playing.is_none(), "the tour ended");
    assert!((app.cam.lat - 52.0).abs() < 1e-6 && (app.cam.lon - 13.0).abs() < 1e-6);
    assert!(!app.time.is_live(), "the time rode along");
    // A move of the view stops a tour playing.
    h.state_mut().run("tour.play", Value::Null).unwrap();
    h.step();
    h.state_mut()
        .run("camera.set", view(10.0, 10.0, 5_000.0))
        .unwrap();
    h.step();
    assert!(h.state().places.playing.is_none());
    // Resumed, it flies on to where it was going and ends at the last stop.
    let resumed = h.state_mut().run("tour.resume", Value::Null).unwrap();
    assert_eq!(resumed["from"], 1, "{resumed}");
    let mut steps = 0;
    while h.state().places.playing.is_some() && steps < 400 {
        h.step();
        steps += 1;
    }
    let app = h.state();
    assert!((app.cam.lat - 52.0).abs() < 1e-6 && (app.cam.lon - 13.0).abs() < 1e-6);
    assert!(
        h.state_mut().run("tour.resume", Value::Null).is_err(),
        "nothing left to resume"
    );
}

/// Julien 1 Dec 19:01: flat land near Bremen at 35 m, tilted 65°, with 3D terrain:
/// jagged imagery from the GPU's quarter-metre heights. Renders it by day for a look
/// (GLOBECRAFT_RENDERER picks the renderer, GLOBECRAFT_SHOT_NAME the file).
#[test]
#[ignore = "manual: renders a close relief view offscreen"]
fn close_flat_relief() {
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    settle(&mut h, 1.0);
    // GLOBECRAFT_PROBE_TERRAIN=0: the same view without the relief.
    let terrain = std::env::var("GLOBECRAFT_PROBE_TERRAIN").map_or(true, |v| v != "0");
    let _ = h.state_mut().run(
        "layer.show",
        json!({"layer": "terrain", "visible": terrain}),
    );
    // By day, as in the recording.
    let _ = h
        .state_mut()
        .run("time.set", json!({"time": "2026-07-01T10:00:00Z"}));
    let _ = h.state_mut().run(
        "camera.set",
        json!({"lat": 53.18555, "lon": 8.62089, "altitude_km": 0.035, "tilt_deg": 65.0, "heading_deg": 65.0}),
    );
    settle(&mut h, 25.0);
    let name = std::env::var("GLOBECRAFT_SHOT_NAME").unwrap_or_else(|_| "close-flat-relief".into());
    save(&mut h, &dir, &name);
    // GLOBECRAFT_PROBE_DUMP_DEM=<dir>: the elevation tiles the app holds, as raw f32
    // heights (`z-x-y.f32`), for the GPU test to walk the same set.
    if let Ok(out) = std::env::var("GLOBECRAFT_PROBE_DUMP_DEM") {
        std::fs::create_dir_all(&out).expect("dump folder");
        let tiles = h
            .state()
            .tiles
            .cache
            .ready_tiles(globecraft_data::tiles::Provider::TerrainDem, 0);
        for (key, tile) in &tiles {
            let (_, z, x, y, _) = globecraft_data::tiles::unkey(*key);
            if let Some(elevation) = tile.elevation() {
                let bytes: Vec<u8> = elevation
                    .heights()
                    .iter()
                    .flat_map(|h| h.to_le_bytes())
                    .collect();
                std::fs::write(
                    std::path::Path::new(&out).join(format!("{z}-{x}-{y}.f32")),
                    bytes,
                )
                .expect("dump");
            }
        }
        println!("dumped {} elevation tiles", tiles.len());
    }
}

/// E3: the timeline's loop at the view now becomes a movie of one picture per frame,
/// as long as the loop takes at the timeline's speed, ending a step before the loop's
/// end.
#[test]
#[ignore = "manual: runs the app offscreen; see the module documentation"]
fn a_time_loop_becomes_a_movie() {
    use std::time::{Duration, Instant};
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Light);
    settle(&mut h, 1.0);
    h.state_mut()
        .run(
            "camera.set",
            json!({"lat": 30.0, "lon": 10.0, "altitude_km": 9000.0}),
        )
        .unwrap();
    h.state_mut()
        .run("time.set", json!({"time": "2026-06-21T03:00:00Z"}))
        .unwrap();
    assert!(
        h.state_mut().run("time.exportMovie", Value::Null).is_err(),
        "no loop yet"
    );
    // Six hours at six hours a second: one second, 10 frames at 10 a second.
    h.state_mut()
        .run(
            "time.loop",
            json!({"from": "2026-06-21T03:00:00Z", "to": "2026-06-21T09:00:00Z"}),
        )
        .unwrap();
    h.state_mut()
        .run("time.speed", json!({"hours_per_second": 6.0}))
        .unwrap();
    settle(&mut h, 4.0);
    let prerenders = || {
        let root = globecraft_data::tour_frames::folder(0);
        std::fs::read_dir(root.parent().expect("frames folder"))
            .map(|folders| folders.count())
            .unwrap_or(0)
    };
    let prerenders_before = prerenders();
    let movie = std::path::absolute(dir.join("time-loop.mp4")).expect("movie path");
    let _ = std::fs::remove_file(&movie);
    let started = h
        .state_mut()
        .run(
            "time.exportMovie",
            json!({"fps": 10, "path": movie.to_string_lossy()}),
        )
        .unwrap();
    println!("{started}");
    let begun = Instant::now();
    let mut screens = 0;
    let mut first = None;
    while h.state().places.prerender.is_some() {
        assert!(
            begun.elapsed() < Duration::from_secs(300),
            "loop movie stuck: {}",
            h.state().status
        );
        h.step();
        if h.state().prerender_asks_screen() {
            let image = h.render().expect("render");
            if first.is_none() {
                first = Some(image.clone());
            }
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                image.as_raw(),
            );
            h.event(egui::Event::Screenshot {
                viewport_id: egui::ViewportId::ROOT,
                user_data: Default::default(),
                image: Arc::new(image),
            });
            screens += 1;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("{} after {screens} pictures", h.state().status);
    assert_eq!(screens, 10, "one picture a frame");
    let bytes = std::fs::read(&movie).expect("the movie");
    assert_eq!(&bytes[4..8], b"ftyp", "an MP4 movie");
    assert_eq!(
        prerenders(),
        prerenders_before,
        "a movie keeps nothing in the cache"
    );
    // The last frame is a step before the loop's end, and the view stayed.
    let end = globecraft_core::time::parse_iso("2026-06-21T09:00:00Z").unwrap();
    let shown = h.state().scene_unix();
    assert!(
        (shown - (end - 2_160.0)).abs() < 1.0,
        "{shown} against {}",
        end - 2_160.0
    );
    assert!((h.state().cam.lat - 30.0).abs() < 1e-6);
    // Dawn moves across the globe between the first and the last picture.
    let last = h.render().expect("render");
    let first = first.expect("a picture");
    let differing = first
        .pixels()
        .zip(last.pixels())
        .filter(|(a, b)| {
            a.0[..3]
                .iter()
                .zip(&b.0[..3])
                .any(|(x, y)| x.abs_diff(*y) > 40)
        })
        .count();
    assert!(differing > 10_000, "{differing} pixels changed");
}

/// A tour pre-rendered into the cache and played back as a video (Julien,
/// 2026-12-02): every frame is kept once its view is still and loaded, a pause keeps
/// one picture, Play shows the pictures without drawing the globe, and the view ends
/// where the video ends. The harness answers the screen requests with its own picture.
#[test]
#[ignore = "manual: runs the app offscreen; see the module documentation"]
fn tours_are_prerendered_and_played_as_video() {
    use egui_kittest::kittest::Queryable;
    use std::time::{Duration, Instant};
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Light);
    // Over the Alps with the relief: following the ground nudges the camera under
    // each view, which must not stop the pre-render (it did on the M1, 2026-12-02).
    h.state_mut()
        .settings
        .set_layer_visible(globecraft_core::layers::MapLayer::Terrain, true);
    settle(&mut h, 1.0);
    let view = |lat: f64, lon: f64| json!({"lat": lat, "lon": lon, "altitude_km": 12.0, "tilt_deg": 60.0, "heading_deg": 0.0});
    h.state_mut().run("camera.set", view(46.0, 7.7)).unwrap();
    settle(&mut h, 8.0);
    h.state_mut()
        .run("time.set", json!({"time": "2026-06-21T12:00:00Z"}))
        .unwrap();
    h.state_mut()
        .run("tour.new", json!({"name": "Pre"}))
        .unwrap();
    // A new tour is empty (it no longer records): the view now as its first stop.
    h.state_mut().run("tour.addStop", Value::Null).unwrap();
    h.state_mut().run("camera.set", view(46.05, 7.8)).unwrap();
    settle(&mut h, 8.0);
    h.state_mut().run("tour.addStop", Value::Null).unwrap();
    h.state_mut()
        .run("tour.timeStop", json!({"stop": 1, "wait_secs": 0.5}))
        .unwrap();
    h.state_mut()
        .run(
            "tour.timeStop",
            json!({"stop": 2, "fly_secs": 1.0, "wait_secs": 0.5}),
        )
        .unwrap();
    let started = h
        .state_mut()
        .run("tour.prerender", json!({"fps": 10}))
        .unwrap();
    println!("{started}");
    let begun = Instant::now();
    let mut screens = 0;
    while h.state().places.prerender.is_some() {
        assert!(
            begun.elapsed() < Duration::from_secs(300),
            "pre-render stuck"
        );
        h.step();
        if h.state().prerender_asks_screen() {
            let image = h.render().expect("render");
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                image.as_raw(),
            );
            h.event(egui::Event::Screenshot {
                viewport_id: egui::ViewportId::ROOT,
                user_data: Default::default(),
                image: Arc::new(image),
            });
            screens += 1;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("{} after {screens} pictures", h.state().status);
    assert!(
        h.state_mut().selected_tour_prerendered(),
        "{}",
        h.state().status
    );
    // 0.5 s at the first stop, 1 s of flight, 0.5 s at the last: 21 frames at 10 a
    // second, the pauses one picture each.
    assert!((10..=14).contains(&screens), "{screens} pictures");
    let end = {
        let tour = h.state().selected_tour().unwrap();
        tour.stops.last().unwrap().cam
    };
    h.state_mut().run("camera.set", view(45.0, 7.0)).unwrap();
    // The Tour panel's own Play button, as in the app.
    if h.state().settings.workspace.right_pane
        != Some(globecraft_data::settings::workspace::PaneTab::Tour)
    {
        h.state_mut().run("ui.pane.tour", Value::Null).unwrap();
    }
    settle(&mut h, 0.3);
    h.query_all_by_label("Play Tour")
        .next()
        .expect("the panel's Play button")
        .click();
    h.step();
    println!("after Play: {}", h.state().status);
    assert!(h.state().places.video.is_some(), "{}", h.state().status);
    std::thread::sleep(Duration::from_millis(900));
    h.step();
    h.step();
    save(&mut h, &dir, "tour-video-playing");
    let begun = Instant::now();
    while h.state().places.video.is_some() {
        assert!(
            begun.elapsed() < Duration::from_secs(10),
            "video did not end"
        );
        h.step();
        std::thread::sleep(Duration::from_millis(30));
    }
    let cam = h.state().cam;
    assert!(
        // Within a few metres: the relief may settle the looked-at point after it.
        (cam.lat - end.lat).abs() < 1e-4 && (cam.lon - end.lon).abs() < 1e-4,
        "the view stays where the video ended: {cam:?}"
    );
    // Live, it draws the globe again.
    let live = h
        .state_mut()
        .run("tour.play", json!({"live": true}))
        .unwrap();
    assert_ne!(live["playing"], "pre-rendered");
    assert!(h.state().places.playing.is_some());
    // Live over the relief it plays to the end: following the ground is no move.
    let begun = Instant::now();
    while h.state().places.playing.is_some() {
        assert!(
            begun.elapsed() < Duration::from_secs(30),
            "live tour did not end"
        );
        h.step();
        std::thread::sleep(Duration::from_millis(16));
    }
    // A tour stopped early keeps where to resume; one played to its end does not.
    assert!(
        h.state().places.resume.is_none(),
        "the live tour stopped early at {:?}",
        h.state().cam
    );
}

/// A run with settings of its own keeps its places beside them: a test copy of the app
/// saved over the user's `~/Documents/GlobeCraft/placemarks.kml` (2026-12-02). Manual:
/// on the Windows runner the test process crashed (access violation) in about half the
/// runs while this test ran; `an_isolated_run_keeps_its_places_and_pictures_beside_its_
/// settings` checks the same folders without starting the app.
#[test]
#[ignore = "manual: runs the app offscreen; see the module documentation"]
fn a_test_run_saves_its_places_in_its_own_folder() {
    let mut h = harness(ThemePreference::Light);
    let user_places = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
        .join("Documents")
        .join("GlobeCraft");
    let kml_dir = std::path::PathBuf::from(&h.state().settings.kml_dir);
    assert!(!kml_dir.starts_with(&user_places), "{}", kml_dir.display());
    h.state_mut()
        .run(
            "places.add",
            json!({"name": "Isolated", "lat": 1.0, "lon": 2.0}),
        )
        .unwrap();
    h.state_mut().run("places.save", json!({})).unwrap();
    settle(&mut h, 1.0);
    assert!(
        kml_dir.join("placemarks.kml").is_file(),
        "{}",
        kml_dir.display()
    );
}
