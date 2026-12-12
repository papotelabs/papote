use super::*;
use papote_core::plugin::browser::Modifier;
use papote_core::plugin::browser::screencast::StreamId;
use papote_core::plugin::browser::screencast::relay::RelayButton;

fn mouse(kind: MouseKind) -> ScreencastMouseParams {
    ScreencastMouseParams {
        stream: StreamId(1),
        kind,
        x: 100.0,
        y: 150.5,
        button: None,
        buttons: 0,
        click_count: None,
        modifiers: Vec::new(),
        delta_x: None,
        delta_y: None,
    }
}

fn key(kind: KeyKind, name: &str, code: &str, text: Option<&str>) -> ScreencastKeyParams {
    ScreencastKeyParams {
        stream: StreamId(1),
        kind,
        key: name.into(),
        code: code.into(),
        text: text.map(str::to_owned),
        key_code: None,
        location: 0,
        repeat: false,
        modifiers: Vec::new(),
    }
}

#[test]
fn a_press_is_one_click_of_its_button_at_its_point() {
    let mut down = mouse(MouseKind::Down);
    down.button = Some(RelayButton::Right);
    down.buttons = 2;
    down.modifiers = vec![Modifier::Shift, Modifier::Control];
    let event = mouse_event(&down);
    assert_eq!(event["type"], "mousePressed");
    assert_eq!(
        (event["x"].as_f64(), event["y"].as_f64()),
        (Some(100.0), Some(150.5))
    );
    assert_eq!(event["button"], "right");
    assert_eq!(event["buttons"], 2);
    assert_eq!(event["clickCount"], 1);
    assert_eq!(event["modifiers"], 8 | 2);
    assert!(event.get("deltaY").is_none());
}

#[test]
fn a_move_has_no_click_and_a_wheel_its_turn() {
    let moved = mouse_event(&mouse(MouseKind::Move));
    assert_eq!(moved["type"], "mouseMoved");
    assert_eq!(moved["button"], "none");
    assert_eq!(moved["clickCount"], 0);
    let mut turn = mouse(MouseKind::Wheel);
    turn.delta_y = Some(120.0);
    let wheel = mouse_event(&turn);
    assert_eq!(wheel["type"], "mouseWheel");
    assert_eq!(
        (wheel["deltaX"].as_f64(), wheel["deltaY"].as_f64()),
        (Some(0.0), Some(120.0))
    );
}

#[test]
fn a_key_that_types_is_a_key_down_with_its_text_and_code() {
    let event = key_event(&key(KeyKind::Down, "a", "KeyA", Some("a")));
    assert_eq!(event["type"], "keyDown");
    assert_eq!(event["text"], "a");
    assert_eq!(event["windowsVirtualKeyCode"], 65);
    // A key that types nothing is a raw key down, its code from its name.
    let shift = key_event(&key(KeyKind::Down, "Shift", "ShiftLeft", None));
    assert_eq!(shift["type"], "rawKeyDown");
    assert_eq!(shift["windowsVirtualKeyCode"], 16);
    assert!(shift.get("text").is_none());
    // The shell's own key code wins: an AZERTY "a" is on the US Q key.
    let mut azerty = key(KeyKind::Down, "a", "KeyQ", Some("a"));
    azerty.key_code = Some(65);
    assert_eq!(key_event(&azerty)["windowsVirtualKeyCode"], 65);
    assert_eq!(
        key_event(&key(KeyKind::Up, "a", "KeyA", None))["type"],
        "keyUp"
    );
    let char = key_event(&key(KeyKind::Char, "é", "", Some("é")));
    assert_eq!(
        (char["type"].as_str(), char["text"].as_str()),
        (Some("char"), Some("é"))
    );
}

#[test]
fn enter_types_a_carriage_return_unless_a_command() {
    let enter = key_event(&key(KeyKind::Down, "Enter", "Enter", None));
    assert_eq!(
        (enter["type"].as_str(), enter["text"].as_str()),
        (Some("keyDown"), Some("\r"))
    );
    let mut ctrl = key(KeyKind::Down, "Enter", "Enter", None);
    ctrl.modifiers = vec![Modifier::Control];
    assert_eq!(key_event(&ctrl)["type"], "rawKeyDown");
}

#[test]
fn browser_shortcuts_are_refused_by_key_or_code() {
    let mut close = key(KeyKind::Down, "w", "KeyW", None);
    close.modifiers = vec![Modifier::Control];
    let why = refuse_chord(&close).expect_err("Ctrl+W");
    assert!(
        why.to_string().contains("Ctrl+W is a browser shortcut"),
        "{why}"
    );
    // On AZERTY the W is where US has Z: refused by its key all the same.
    let mut azerty = key(KeyKind::Down, "w", "KeyZ", None);
    azerty.modifiers = vec![Modifier::Control];
    assert!(refuse_chord(&azerty).is_err());
    let mut duplicate = key(KeyKind::Down, "K", "KeyK", None);
    duplicate.modifiers = vec![Modifier::Control, Modifier::Shift];
    assert!(refuse_chord(&duplicate).is_err());
    assert!(refuse_chord(&key(KeyKind::Down, "F5", "F5", None)).is_err());
    // Its key going up is let through; the page's own shortcuts too.
    close.kind = KeyKind::Up;
    assert!(refuse_chord(&close).is_ok());
    let mut save = key(KeyKind::Down, "s", "KeyS", None);
    save.modifiers = vec![Modifier::Control];
    assert!(refuse_chord(&save).is_ok());
    assert!(refuse_chord(&key(KeyKind::Down, "Tab", "Tab", None)).is_ok());
    assert!(refuse_chord(&key(KeyKind::Down, "Dead", "BracketLeft", None)).is_ok());
}
