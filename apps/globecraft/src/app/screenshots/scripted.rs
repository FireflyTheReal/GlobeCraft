//! Pictures of any state the commands can reach, from a script.
use super::*;

/// Runs the script in `GLOBECRAFT_SHOT_SCRIPT` (a JSON file) and saves its pictures in
/// `GLOBECRAFT_SHOTS`. The script is a list of steps: `{"run": "camera.set", "params":
/// {…}}` runs a command, `{"settle": 8}` waits up to that many seconds for the view to
/// come to rest, `{"save": "name"}` saves the window. Manual: most views need the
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
            settle(&mut h, seconds as f32);
        }
        if let Some(name) = step["save"].as_str() {
            save(&mut h, &dir, name);
        }
    }
}
