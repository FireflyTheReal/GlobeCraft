//! Tools: a command with its parameters, as the ribbon's group menus, the quick-access row
//! and keyboard shortcuts know it. The user's pins and shortcuts are saved in the workspace
//! settings; this module turns them into what the interface asks for each frame.
use eframe::egui::{Key, KeyboardShortcut, Modifiers};
use globecraft_data::settings::workspace::{RIBBON_DEFAULTS, WorkspaceLayout};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

/// A tool's key: the command id, then a space and its parameters as JSON when it has any.
pub(in crate::app) fn tool_key(id: &str, params: &Value) -> String {
    let empty = params.is_null() || params.as_object().is_some_and(|o| o.is_empty());
    if empty {
        id.to_string()
    } else {
        format!("{id} {params}")
    }
}

/// The command id and parameters of a tool key.
pub(in crate::app) fn parse_tool(key: &str) -> Option<(String, Value)> {
    match key.split_once(' ') {
        None => (!key.is_empty()).then(|| (key.to_string(), Value::Null)),
        Some((id, json)) => Some((id.to_string(), serde_json::from_str(json).ok()?)),
    }
}

/// Keys as saved in the settings: `command+shift+E`. `command` is ⌘ on macOS and Ctrl
/// elsewhere; `ctrl` is the Control key where it differs from `command` (macOS).
pub(in crate::app) fn keys_text(shortcut: &KeyboardShortcut) -> String {
    let m = shortcut.modifiers;
    let mut parts: Vec<&str> = Vec::new();
    let command = m.command || m.mac_cmd;
    if command {
        parts.push("command");
    }
    // Control is its own key on macOS (⌃⌘E); elsewhere it is `command`.
    if m.ctrl && (!command || cfg!(target_os = "macos")) {
        parts.push("ctrl");
    }
    if m.alt {
        parts.push("alt");
    }
    if m.shift {
        parts.push("shift");
    }
    parts.push(shortcut.logical_key.name());
    parts.join("+")
}

/// Keys saved by [`keys_text`], or `None` when they don't name a key.
pub(in crate::app) fn parse_keys(text: &str) -> Option<KeyboardShortcut> {
    let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let key = Key::from_name(parts.pop()?)?;
    let mut modifiers = Modifiers::NONE;
    for part in parts {
        modifiers |= match part {
            "command" => Modifiers::COMMAND,
            "ctrl" => Modifiers::CTRL,
            "alt" => Modifiers::ALT,
            "shift" => Modifiers::SHIFT,
            _ => return None,
        };
    }
    Some(KeyboardShortcut::new(modifiers, key))
}

/// Whether keys may become a shortcut: a letter, digit or other key with Ctrl, Alt or ⌘,
/// or a function key alone. Plain keys stay with typing and the globe.
pub(in crate::app) fn allowed(shortcut: &KeyboardShortcut) -> bool {
    let m = shortcut.modifiers;
    let function = matches!(
        shortcut.logical_key,
        Key::F1
            | Key::F2
            | Key::F3
            | Key::F4
            | Key::F5
            | Key::F6
            | Key::F7
            | Key::F8
            | Key::F9
            | Key::F10
            | Key::F11
            | Key::F12
    );
    function || m.command || m.mac_cmd || m.ctrl || m.alt
}

/// The keys of a key event as a shortcut, in the form [`parse_keys`] reads back.
pub(in crate::app) fn pressed(key: Key, m: Modifiers) -> KeyboardShortcut {
    let mut modifiers = Modifiers::NONE;
    if m.command || m.mac_cmd {
        modifiers |= Modifiers::COMMAND;
    }
    if m.ctrl && cfg!(target_os = "macos") {
        modifiers |= Modifiers::CTRL;
    }
    if m.alt {
        modifiers |= Modifiers::ALT;
    }
    if m.shift {
        modifiers |= Modifiers::SHIFT;
    }
    KeyboardShortcut::new(modifiers, key)
}

struct Overrides {
    /// The settings these were read from, to notice changes.
    source: BTreeMap<String, String>,
    keys: HashMap<String, Option<KeyboardShortcut>>,
}

thread_local! {
    /// The user's shortcuts. Thread-local: the interface runs on one thread, and tests that
    /// change shortcuts don't see each other's.
    static OVERRIDES: RefCell<Overrides> = RefCell::new(Overrides {
        source: BTreeMap::new(),
        keys: HashMap::new(),
    });
}

/// Takes the user's shortcuts from the settings when they changed.
pub(in crate::app) fn sync_shortcuts(saved: &BTreeMap<String, String>) {
    OVERRIDES.with_borrow_mut(|o| {
        if &o.source == saved {
            return;
        }
        o.source = saved.clone();
        o.keys = saved
            .iter()
            .filter_map(|(tool, keys)| {
                if keys.is_empty() {
                    Some((tool.clone(), None))
                } else {
                    parse_keys(keys).map(|s| (tool.clone(), Some(s)))
                }
            })
            .collect();
    });
}

/// The user's shortcut of a tool: `Some(None)` when they removed it, `None` when unchanged.
pub(in crate::app) fn user_shortcut(key: &str) -> Option<Option<KeyboardShortcut>> {
    OVERRIDES.with_borrow(|o| o.keys.get(key).copied())
}

/// Tools the user gave keys to.
pub(in crate::app) fn user_shortcuts() -> Vec<(String, KeyboardShortcut)> {
    OVERRIDES.with_borrow(|o| {
        o.keys
            .iter()
            .filter_map(|(tool, keys)| keys.map(|k| (tool.clone(), k)))
            .collect()
    })
}

/// Ribbon tools drawn in a group but kept in its menu until the user pins them: the ribbon
/// shows a few of each group, its drop-down has all (Julien, 26 Dec 2026: "only a few
/// nicely placed default pinned settings please").
pub(in crate::app) const MENU_ONLY: &[(&str, &str)] = &[
    ("map.borders", r#"layer.show {"layer":"municipal_borders"}"#),
    (
        "map.borders",
        r#"layer.show {"layer":"points_of_interest"}"#,
    ),
    ("map.borders", r#"layer.show {"layer":"coastlines"}"#),
    ("map.nature", r#"layer.show {"layer":"point_clouds"}"#),
    ("map.nature", r#"layer.show {"layer":"parks"}"#),
    ("map.transport", r#"layer.show {"layer":"railways"}"#),
    ("map.transport", r#"layer.show {"layer":"airports"}"#),
    ("map.transport", r#"layer.show {"layer":"ferries"}"#),
    ("map.reference", r#"layer.show {"layer":"grid_labels"}"#),
    ("live.weather", r#"layer.show {"layer":"aurora"}"#),
    ("live.weather", r#"layer.show {"layer":"pressure"}"#),
    ("live.weather", r#"layer.show {"layer":"air_quality"}"#),
    ("live.tracking", r#"layer.show {"layer":"traffic"}"#),
    ("live.hazards", r#"layer.show {"layer":"cyclones"}"#),
    ("live.hazards", r#"data.source {"preset":"gdacs_alerts"}"#),
    ("live.time", r#"time.set {"time":"now"}"#),
    ("live.time", "time.play"),
    ("live.time", "time.pause"),
    ("space.worlds", r#"world.body {"body":"moon"}"#),
    ("space.worlds", r#"world.body {"body":"mars"}"#),
    ("space.worlds", r#"world.body {"body":"earth"}"#),
    ("space.worlds", r#"world.show {"what":"names"}"#),
    ("space.worlds", r#"world.show {"what":"landings"}"#),
    ("space.sky", "sky.constellations"),
    ("space.sky", "sky.ground"),
    ("space.system", r#"space.show {"what":"orbits"}"#),
    ("space.system", r#"space.show {"what":"names"}"#),
    ("space.system", r#"space.show {"what":"asteroids"}"#),
    ("space.system", r#"space.show {"what":"comets"}"#),
    ("space.sun", "sun.large"),
    ("space.sun", r#"sun.eclipse {"date":"next","of":"sun"}"#),
    ("space.sun", r#"sun.eclipse {"date":"next","of":"moon"}"#),
    ("space.sun", r#"layer.show {"layer":"aurora"}"#),
];

/// Tools a group's menu offers beyond its ribbon buttons; pinned, they join the ribbon.
/// The plan's tables (`docs/plans/2026-11-09-ribbon-organization.md`) list them.
pub(in crate::app) const EXTRAS: &[(&str, &str)] = &[
    ("explore.navigate", "camera.zoomIn"),
    ("explore.navigate", "camera.zoomOut"),
    ("explore.navigate", "camera.autoRotate"),
    ("explore.navigate", "camera.lookAround"),
    ("explore.navigate", "camera.walk"),
    ("explore.navigate", "camera.fly"),
    ("explore.navigate", "camera.follow"),
    ("explore.navigate", "ui.explorer"),
    ("explore.places", "places.addPath"),
    ("explore.places", "places.addPolygon"),
    ("explore.places", "places.addModel"),
    ("explore.places", "places.addAddresses"),
    ("explore.places", "places.addLink"),
    ("explore.places", "places.viewshed"),
    ("explore.places", "places.save"),
    ("explore.places", "places.saveAs"),
    ("explore.places", "places.export"),
    ("explore.places", "places.clear"),
    ("explore.places", "ui.pane.places"),
    ("explore.measure", "ruler.closeShape"),
    ("explore.measure", "ruler.profile"),
    ("explore.measure", "edit.undo"),
    ("explore.measure", "edit.redo"),
    ("explore.measure", "ui.pane.measure"),
    ("explore.capture", "view.copyLink"),
    ("explore.capture", "tour.new"),
    ("explore.capture", "tour.play"),
    ("map.nature", "layer.surface"),
    ("map.ocean", "layer.seafloor"),
    ("map.transport", "data.buildingPhotos"),
    ("map.data", "offline.list"),
    ("live.tracking", "layer.flatLiveObjects"),
    ("live.tracking", "vessel.clear"),
    ("live.tracking", "flight.clear"),
    ("live.tracking", "satellite.clear"),
    ("view.panes", "ui.pane.layers"),
    ("view.panes", "ui.pane.places"),
    ("view.panes", "ui.tileDiagnostics"),
    ("view.window", "ui.ribbon"),
];

/// Library sources that were on the ribbon by default until 26 Dec 2026.
const SOURCES_ONCE_SHOWN: &[&str] = &[
    "light_pollution",
    "forest_loss",
    "power_plants",
    "gebco",
    "eez_boundaries",
    "marine_ecosystems",
    "ozone",
    "aerosols",
];

/// Pins are saved as differences from the default. Where the default changed, one saved
/// before means the opposite now: those tools the user had hidden are hidden anyway.
pub(in crate::app) fn follow_new_defaults(workspace: &mut WorkspaceLayout) {
    if workspace.ribbon_defaults >= RIBBON_DEFAULTS {
        return;
    }
    let changed = |entry: &str| {
        MENU_ONLY.iter().any(|(g, k)| group_entry(g, k) == entry)
            || SOURCES_ONCE_SHOWN.iter().any(|code| {
                let key = tool_key("data.source", &crate::app::ui::topics::source_params(code));
                entry.split_once('/').is_some_and(|(_, tool)| tool == key)
            })
    };
    workspace.ribbon_toggled.retain(|entry| !changed(entry));
    workspace.ribbon_defaults = RIBBON_DEFAULTS;
}

/// Whether a tool is on the ribbon by default.
pub(in crate::app) fn pinned_by_default(group: &str, key: &str) -> bool {
    let listed = |list: &[(&str, &str)]| list.iter().any(|&(g, k)| g == group && k == key);
    // A topic's library sources beside its buttons (`topics::Topic::menu`).
    let menu_source = crate::app::ui::topics::of_group(group).is_some_and(|topic| {
        topic.menu.iter().any(|code| {
            tool_key("data.source", &crate::app::ui::topics::source_params(code)) == key
        })
    });
    !listed(MENU_ONLY) && !listed(EXTRAS) && !menu_source
}

/// The settings entry of a tool in a group.
pub(in crate::app) fn group_entry(group: &str, key: &str) -> String {
    format!("{group}/{key}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_and_tools_read_back() {
        for text in ["command+shift+E", "ctrl+F1", "alt+3", "command+Comma", "F5"] {
            let keys = parse_keys(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(keys_text(&keys), text);
        }
        assert!(parse_keys("hyper+E").is_none());
        assert!(parse_keys("command+").is_none());
        assert!(allowed(&parse_keys("F5").unwrap()));
        assert!(!allowed(&parse_keys("shift+E").unwrap()));
        let params = json!({"layer": "radar"});
        let key = tool_key("layer.show", &params);
        assert_eq!(key, r#"layer.show {"layer":"radar"}"#);
        assert_eq!(parse_tool(&key), Some(("layer.show".into(), params)));
        assert_eq!(tool_key("ui.legend", &json!({})), "ui.legend");
        assert!(pinned_by_default("explore.navigate", "search.place"));
        assert!(!pinned_by_default("explore.navigate", "camera.zoomIn"));
    }

    #[test]
    fn what_was_hidden_before_the_defaults_changed_stays_hidden() {
        let source = r#"data.source {"preset":"ozone"}"#;
        let mut workspace = WorkspaceLayout {
            ribbon_defaults: 0,
            ribbon_toggled: vec![
                group_entry("live.weather", source),
                group_entry("explore.navigate", "camera.zoomIn"),
            ],
            ..WorkspaceLayout::default()
        };
        follow_new_defaults(&mut workspace);
        assert!(!pinned_by_default("live.weather", source));
        let kept = [group_entry("explore.navigate", "camera.zoomIn")];
        assert_eq!(workspace.ribbon_toggled, kept);
        // Pinned since then, it stays.
        workspace.set_ribbon_toggled(&group_entry("live.weather", source), true);
        follow_new_defaults(&mut workspace);
        assert_eq!(workspace.ribbon_toggled.len(), 2);
    }

    #[test]
    fn what_waits_in_a_menu_is_a_command() {
        for (_, tool) in MENU_ONLY {
            let (id, params) = parse_tool(tool).unwrap_or_else(|| panic!("{tool}"));
            assert!(globecraft_core::commands::find(&id).is_some(), "{tool}");
            assert_eq!(tool_key(&id, &params), *tool);
        }
    }

    #[test]
    fn user_shortcuts_follow_the_settings() {
        let mut saved = BTreeMap::new();
        saved.insert("ui.legend".to_string(), "command+L".to_string());
        saved.insert("ui.settings".to_string(), String::new());
        saved.insert("bad".to_string(), "nonsense+".to_string());
        sync_shortcuts(&saved);
        assert_eq!(
            user_shortcut("ui.legend"),
            Some(Some(KeyboardShortcut::new(Modifiers::COMMAND, Key::L)))
        );
        assert_eq!(user_shortcut("ui.settings"), Some(None));
        assert_eq!(user_shortcut("bad"), None);
        assert_eq!(user_shortcuts().len(), 1);
        sync_shortcuts(&BTreeMap::new());
        assert_eq!(user_shortcut("ui.legend"), None);
    }
}
