//! Keyboard bindings, ported from OpenMTM2 `src/game/input/bindings.js`: each action maps to the key codes that trigger
//! it. Codes are the W3C `KeyboardEvent.code` names ("KeyW", "ArrowUp"), which winit's `KeyCode` also follows. The
//! options keep only what the player changed (`settings.bindings`).

use std::collections::BTreeMap;

/// An action and the game's own tag for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    pub id: &'static str,
    pub label: &'static str,
}

const fn a(id: &'static str, label: &'static str) -> Action {
    Action { id, label }
}

/// The actions, in the order the options list them (`ACTIONS`).
pub const ACTIONS: &[Action] = &[
    a("accelerate", "Accelerate"),
    a("brake", "Brake"),
    a("left", "Turn Left"),
    a("right", "Turn Right"),
    a("shiftUp", "Shift Up"),
    a("shiftDown", "Shift Down"),
    // 4x4 Evolution's own "Emergency Brake": held, the rear brakes lock.
    a("handbrake", "Emergency Brake"),
    // 4x4 Evolution's own: the transfer case.
    a("driveMode", "Drive Mode"),
    a("helicopter", "Helicopter"),
    a("autoStage", "Auto Stage"),
    a("horn", "Horn"),
    a("yeehaw", "YeeHaw"),
    a("camera", "Camera"),
    // The game's Camera key (MONSTER_EXE_ANALYSIS.md 11): the camera to the truck before, with Shift to the next one.
    a("nextTruck", "Next truck"),
    a("dashboard", "Dashboard"),
    a("hud", "Timing display"),
    a("fps", "FPS counter"),
    // Separate continuous camera rotation from the forward/backward view shortcuts.
    a("cameraUp", "Camera Up"),
    a("cameraDown", "Camera Down"),
    a("viewLeft", "Camera Left"),
    a("viewRight", "Camera Right"),
    a("viewForward", "View Forward"),
    a("viewBackward", "View Backward"),
    a("recenterCamera", "Recenter Camera"),
    a("toggleMirror", "Toggle Rearview Mirror"),
    a("map", "Map"),
    a("mapZoomIn", "Map zoom in"),
    a("mapZoomOut", "Map zoom out"),
    a("names", "Names"),
    a("finder", "Finder"),
    a("dragBeams", "Drag beam lines"),
    a("headlights", "Headlights"),
    a("crashDamage", "Crash Damage"),
    a("pause", "Pause"),
    a("chat", "Chat"),
    // Not one of the game's: in a headset, makes where the head is the driving position.
    a("recenter", "Recentre VR view"),
];

/// The default keys of an action (`DEFAULT_BINDINGS`).
pub fn default_keys(id: &str) -> &'static [&'static str] {
    match id {
        "accelerate" => &["ArrowUp", "KeyW"],
        "brake" => &["ArrowDown", "KeyS"],
        "left" => &["ArrowLeft", "KeyA"],
        "right" => &["ArrowRight", "KeyD"],
        "shiftUp" => &["KeyQ", "PageUp"],
        "shiftDown" => &["KeyZ", "PageDown"],
        "handbrake" => &["KeyB"],
        "driveMode" => &["KeyR"],
        "helicopter" => &["KeyH"],
        // The game's own key is S, which is Brake here (WASD).
        "autoStage" => &["KeyT"],
        "horn" => &["Space"],
        "yeehaw" => &["KeyY"],
        "camera" => &["KeyV"],
        // The game's own K.
        "nextTruck" => &["KeyK"],
        "dashboard" => &["KeyG"],
        "hud" => &["KeyO"],
        "fps" => &["KeyU"],
        // The game's Insert and Delete.
        "viewLeft" => &["Insert"],
        "viewRight" => &["End"],
        "recenterCamera" => &["Delete"],
        // Held: the chase camera tilts (cameras.rs `CAMERA_PITCH_RATE`), as the game's keypad minus and plus.
        "cameraUp" => &["Minus", "NumpadSubtract"],
        "cameraDown" => &["Equal", "NumpadAdd"],
        "viewForward" => &["Home"],
        "viewBackward" => &["Backspace"],
        "toggleMirror" => &["KeyM"],
        "map" => &["Tab"],
        "mapZoomIn" => &["BracketRight"],
        "mapZoomOut" => &["BracketLeft"],
        "names" => &["KeyN"],
        "finder" => &["KeyF"],
        "dragBeams" => &["KeyI"],
        "headlights" => &["KeyL"],
        "crashDamage" => &["KeyX"],
        "pause" => &["Escape", "KeyP"],
        "chat" => &["Enter", "NumpadEnter"],
        "recenter" => &["KeyC"],
        _ => &[],
    }
}

/// The bindings in force: every action's codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bindings(pub BTreeMap<&'static str, Vec<String>>);

impl Bindings {
    /// The codes of `id` (empty for an unknown action).
    pub fn keys(&self, id: &str) -> &[String] {
        self.0.get(id).map(|v| v.as_slice()).unwrap_or(&[])
    }
    /// Whether `code` is one of `id`'s keys.
    pub fn is(&self, id: &str, code: &str) -> bool {
        self.keys(id).iter().any(|c| c == code)
    }
}

/// The defaults with the player's changes on top; unknown actions are ignored; empty lists explicitly unbind (`mergeBindings`).
pub fn merge_bindings(saved: Option<&BTreeMap<String, Vec<String>>>) -> Bindings {
    let mut merged = BTreeMap::new();
    for action in ACTIONS {
        let codes = saved.and_then(|s| s.get(action.id));
        // Migrate the old default Delete binding when introducing camera recenter.
        let codes = if action.id == "viewRight" && saved.and_then(|s| s.get("recenterCamera")).is_none() && codes.is_some_and(|c| c.len() == 1 && c[0] == "Delete") { None } else { codes };
        merged.insert(
            action.id,
            match codes {
                Some(c) => c.clone(),
                None => default_keys(action.id).iter().map(|c| c.to_string()).collect(),
            },
        );
    }
    // Old options saved every action, including the former Tab/M map default.
    // Preserve custom assignments of M; migrate only the old default map pair.
    if saved.and_then(|s| s.get("toggleMirror")).is_none() {
        if let Some(map) = merged.get_mut("map") {
            if map.len() == 2 && map.iter().any(|k| k == "Tab") && map.iter().any(|k| k == "KeyM") {
                map.retain(|k| k != "KeyM");
            }
        }
        if merged.iter().any(|(&id, keys)| id != "toggleMirror" && keys.iter().any(|k| k == "KeyM")) {
            merged.insert("toggleMirror", Vec::new());
        }
    }
    // Do not steal a custom key from a pre-14.10 control when adding new defaults.
    for id in ["viewForward", "viewBackward"] {
        if saved.is_none_or(|s| !s.contains_key(id)) {
            let available: Vec<String> = merged[id].iter().filter(|key| {
                !merged.iter().any(|(&other, keys)| other != id && keys.contains(key))
            }).cloned().collect();
            merged.insert(id, available);
        }
    }
    Bindings(merged)
}

/// The action already using `code`, other than `except`, or None (`conflictFor`).
pub fn conflict_for(bindings: &Bindings, code: &str, except: &str) -> Option<&'static str> {
    ACTIONS.iter().find(|a| a.id != except && bindings.is(a.id, code)).map(|a| a.id)
}

/// A readable name for a key code: "KeyW" is "W", "ArrowUp" is "Up Arrow" (`codeLabel`).
pub fn code_label(code: &str) -> String {
    if let Some(r) = code.strip_prefix("Key") {
        return r.to_string();
    }
    if let Some(r) = code.strip_prefix("Digit") {
        return r.to_string();
    }
    if let Some(r) = code.strip_prefix("Arrow") {
        return format!("{r} Arrow");
    }
    if let Some(r) = code.strip_prefix("Numpad") {
        return format!("Numpad {r}");
    }
    // "PageUp" is "Page Up": a space between a lower case letter and the capital after it.
    let mut out = String::with_capacity(code.len() + 4);
    let mut prev_lower = false;
    for ch in code.chars() {
        if prev_lower && ch.is_ascii_uppercase() {
            out.push(' ');
        }
        prev_lower = ch.is_ascii_lowercase();
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests/bindings.test.mjs
    #[test]
    fn defaults_overrides_and_bad_saved_data() {
        let m = merge_bindings(None);
        assert_eq!(m.keys("accelerate"), ["ArrowUp", "KeyW"]);
        assert_eq!(m.keys("horn"), ["Space"]);
        assert_eq!(m.keys("camera"), ["KeyV"]);
        assert_eq!(m.keys("nextTruck"), ["KeyK"]);
        let mut saved = BTreeMap::new();
        saved.insert("accelerate".to_string(), vec!["KeyI".to_string()]);
        assert_eq!(merge_bindings(Some(&saved)).keys("accelerate"), ["KeyI"]);
        saved.insert("accelerate".to_string(), vec![]);
        saved.insert("bogus".to_string(), vec!["KeyZ".to_string()]);
        let m = merge_bindings(Some(&saved));
        assert!(m.keys("accelerate").is_empty());
        assert_eq!(m.0.len(), ACTIONS.len());
    }

    #[test]
    fn k_is_the_camera_key_alone_and_chat_is_enter() {
        let b = merge_bindings(None);
        assert_eq!(conflict_for(&b, "KeyK", "nextTruck"), None);
        assert!(!ACTIONS.iter().any(|a| a.id == "teamChat"));
        let mut saved = BTreeMap::new();
        saved.insert("teamChat".to_string(), vec!["KeyK".to_string()]);
        assert!(!merge_bindings(Some(&saved)).0.contains_key("teamChat"));
        assert_eq!(b.keys("chat"), ["Enter", "NumpadEnter"]);
    }

    #[test]
    fn mirror_defaults_and_old_map_migration() {
        let mut saved = BTreeMap::new();
        saved.insert("map".to_string(), vec!["Tab".into(), "KeyM".into()]);
        saved.insert("cameraUp".to_string(), vec!["Home".into()]);
        let b = merge_bindings(Some(&saved));
        assert_eq!(b.keys("map"), ["Tab"]);
        assert_eq!(b.keys("toggleMirror"), ["KeyM"]);
        assert_eq!(b.keys("cameraUp"), ["Home"]);
        saved.insert("horn".to_string(), vec!["KeyM".into()]);
        assert!(merge_bindings(Some(&saved)).keys("toggleMirror").is_empty());
        saved.insert("toggleMirror".to_string(), vec!["KeyJ".into()]);
        assert_eq!(merge_bindings(Some(&saved)).keys("toggleMirror"), ["KeyJ"]);
    }

    #[test]
    fn camera_rotation_and_direction_bindings_are_independent() {
        let defaults = merge_bindings(None);
        assert_eq!(defaults.keys("cameraUp"), ["Minus", "NumpadSubtract"]);
        assert_eq!(defaults.keys("cameraDown"), ["Equal", "NumpadAdd"]);
        assert_eq!(defaults.keys("viewForward"), ["Home"]);
        assert_eq!(defaults.keys("viewBackward"), ["Backspace"]);
        let mut saved = BTreeMap::new();
        saved.insert("cameraUp".into(), vec!["Home".into()]);
        let migrated = merge_bindings(Some(&saved));
        assert_eq!(migrated.keys("cameraUp"), ["Home"]);
        assert!(migrated.keys("viewForward").is_empty());
        assert_eq!(migrated.keys("viewBackward"), ["Backspace"]);
    }

    #[test]
    fn conflicts_and_labels() {
        let b = merge_bindings(None);
        assert_eq!(conflict_for(&b, "KeyW", "brake"), Some("accelerate"));
        assert_eq!(conflict_for(&b, "KeyW", "accelerate"), None);
        assert_eq!(code_label("KeyW"), "W");
        assert_eq!(code_label("ArrowUp"), "Up Arrow");
        assert_eq!(code_label("PageUp"), "Page Up");
    }
}
