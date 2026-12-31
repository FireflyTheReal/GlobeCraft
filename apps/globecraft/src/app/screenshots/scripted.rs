//! Pictures of any state the commands can reach, from a script.
use super::*;

const DRAWN_EVERY_SECONDS: f32 = 2.0;

/// Runs the script in `GLOBECRAFT_SHOT_SCRIPT` (a JSON file) and saves its pictures in
/// `GLOBECRAFT_SHOTS`. The script is a list of steps: `{"run": "camera.set", "params":
/// {…}}` runs a command, `{"settle": 8}` waits up to that many seconds for the view to
/// come to rest, `{"wait": 8}` the whole time, `{"open": "file.kmz"}` opens places, `{"save": "name"}` saves the window. Manual: most views need the
/// network.
#[test]
#[ignore = "manual: runs the script in GLOBECRAFT_SHOT_SCRIPT"]
fn scripted_screenshots() {
    let script = std::env::var("GLOBECRAFT_SHOT_SCRIPT").expect("GLOBECRAFT_SHOT_SCRIPT");
    let steps: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(script).expect("the script"))
            .expect("a JSON list of steps");
    let dir = std::path::PathBuf::from(
        std::env::var("GLOBECRAFT_SHOTS").unwrap_or_else(|_| "target/screenshots".into()),
    );
    std::fs::create_dir_all(&dir).expect("screenshot folder");
    let mut h = harness(ThemePreference::Dark);
    for step in steps {
        if let Some(id) = step["run"].as_str() {
            let params = step.get("params").cloned().unwrap_or_else(|| json!({}));
            let answer = h.state_mut().run(id, params);
            println!("{id}: {answer:?}");
            h.step();
        }
        if let [Some(width), Some(height)] = [0, 1].map(|n| step["size"][n].as_f64()) {
            h.set_size(egui::vec2(width as f32, height as f32));
            h.step();
        }
        if let Some(tab) = step["tab"].as_str().and_then(Tab::ribbon_from_code) {
            h.state_mut().settings.workspace.ribbon_tab = tab;
            h.step();
        }
        // A KML or KMZ file opened.
        if let Some(file) = step["open"].as_str() {
            h.state_mut().load_kml_from(std::path::Path::new(file));
            h.step();
        }
        // A click at a place, points.
        if let [Some(x), Some(y)] = [0, 1].map(|n| step["click"][n].as_f64()) {
            let at = egui::pos2(x as f32, y as f32);
            h.hover_at(at);
            h.step();
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
                h.step();
            }
        }
        // The wheel turned by so many points in the middle of the window's left half.
        if let Some(points) = step["wheel"].as_f64() {
            const STEPS: u8 = 12;
            let size = h.ctx.content_rect().size();
            h.hover_at(egui::pos2(size.x / 3.0, size.y / 2.0));
            for _ in 0..STEPS {
                h.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, points as f32 / f32::from(STEPS)),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                });
                h.step();
            }
        }
        if let Some(seconds) = step["settle"].as_f64() {
            let mut left = seconds as f32;
            while left > 0.0 {
                settle(&mut h, left.min(DRAWN_EVERY_SECONDS));
                left -= DRAWN_EVERY_SECONDS;
                // The harness holds every frame's textures until it draws: 40 seconds
                // over a city took 6 GB.
                let _ = h.render();
            }
        }
        if let Some(seconds) = step["wait"].as_f64() {
            let until = std::time::Instant::now() + std::time::Duration::from_secs_f64(seconds);
            while std::time::Instant::now() < until {
                h.step();
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            let _ = h.render();
        }
        if let Some(name) = step["save"].as_str() {
            save(&mut h, &dir, name);
        }
    }
}
