//! Pictures of any state the commands can reach, from a script.
use super::*;

const DRAWN_EVERY_SECONDS: f32 = 2.0;

/// Runs the script in `GLOBECRAFT_SHOT_SCRIPT` (a JSON file) and saves its pictures in
/// `GLOBECRAFT_SHOTS`. The script is a list of steps: `{"run": "camera.set", "params":
/// {…}}` runs a command, `{"settle": 8}` waits up to that many seconds for the view to
/// come to rest, `{"wait": 8}` the whole time, `{"save": "name"}` saves the window. Manual: most views need the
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
