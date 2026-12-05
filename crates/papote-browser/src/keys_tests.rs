use super::*;

fn tap(name: &str, modifiers: &[Modifier]) -> Strokes {
    strokes(name, modifiers).unwrap_or_else(|| panic!("{name} is a key"))
}

#[test]
fn a_letter_types_itself_and_shift_makes_it_upper_case() {
    let a = tap("a", &[]);
    assert_eq!((a.key.as_str(), a.code.as_str()), ("a", "KeyA"));
    assert_eq!(a.down["type"], "keyDown");
    assert_eq!(a.down["text"], "a");
    assert_eq!(a.down["windowsVirtualKeyCode"], 65);
    assert!(a.before.is_empty() && a.after.is_empty());
    assert_eq!(a.up["type"], "keyUp");
    assert!(a.up.get("text").is_none());

    // `A` holds Shift for itself, as `a` with Shift does.
    for upper in [tap("A", &[]), tap("a", &[Modifier::Shift])] {
        assert_eq!(upper.key, "A");
        assert_eq!(upper.down["text"], "A");
        assert_eq!(upper.down["modifiers"], 8);
        assert_eq!(upper.before.len(), 1);
        assert_eq!(upper.before[0]["key"], "Shift");
        assert_eq!(upper.after[0]["modifiers"], 0);
    }
}

#[test]
fn a_command_types_no_text_and_releases_in_reverse() {
    let save = tap("s", &[Modifier::Control, Modifier::Shift]);
    assert_eq!(save.down["type"], "rawKeyDown");
    assert!(save.down.get("text").is_none());
    assert_eq!(save.down["modifiers"], 2 | 8);
    let order: Vec<&Value> = save.before.iter().map(|e| &e["key"]).collect();
    assert_eq!(order, ["Control", "Shift"]);
    let order: Vec<&Value> = save.after.iter().map(|e| &e["key"]).collect();
    assert_eq!(order, ["Shift", "Control"]);
    assert_eq!(save.after[0]["modifiers"], 2);
    assert_eq!(save.after[1]["modifiers"], 0);
}

#[test]
fn names_codes_and_aliases_find_their_key() {
    let enter = tap("enter", &[]);
    assert_eq!(enter.key, "Enter");
    assert_eq!(enter.down["text"], "\r");
    assert_eq!(enter.down["windowsVirtualKeyCode"], 13);
    assert_eq!(tap("Esc", &[]).key, "Escape");
    assert_eq!(tap("ArrowLeft", &[]).down["type"], "rawKeyDown");
    let space = tap("Space", &[]);
    assert_eq!((space.key.as_str(), space.code.as_str()), (" ", "Space"));
    assert_eq!(tap("KeyQ", &[]).key, "q");
    assert_eq!(tap("Digit7", &[]).code, "Digit7");
    assert_eq!(tap("F5", &[]).down["windowsVirtualKeyCode"], 116);
    let bang = tap("!", &[]);
    assert_eq!((bang.key.as_str(), bang.code.as_str()), ("!", "Digit1"));
    let quote = tap("\"", &[]);
    assert_eq!((quote.key.as_str(), quote.code.as_str()), ("\"", "Quote"));
    assert_eq!(tap("Slash", &[]).key, "/");
    let right = tap("ShiftRight", &[]);
    assert_eq!(
        (right.key.as_str(), right.down["location"].as_u64()),
        ("Shift", Some(2))
    );
}

#[test]
fn a_modifier_pressed_alone_holds_its_own_bit_while_down() {
    let shift = tap("Shift", &[]);
    assert_eq!(shift.down["modifiers"], 8);
    assert_eq!(shift.up["modifiers"], 0);
}

const CTRL: &[Modifier] = &[Modifier::Control];
const CTRL_SHIFT: &[Modifier] = &[Modifier::Control, Modifier::Shift];

#[test]
fn browser_chords_are_named() {
    let cases: [(&str, &[Modifier], &str); 16] = [
        ("w", CTRL, "Ctrl+W"),
        ("t", &[Modifier::Meta], "Cmd+T"),
        ("n", CTRL_SHIFT, "Ctrl+Shift+N"),
        ("N", CTRL, "Ctrl+Shift+N"),
        ("k", CTRL_SHIFT, "Ctrl+Shift+K"),
        ("Tab", CTRL, "Ctrl+Tab"),
        ("Tab", CTRL_SHIFT, "Ctrl+Shift+Tab"),
        ("PageDown", CTRL, "Ctrl+PageDown"),
        ("5", CTRL, "Ctrl+5"),
        ("F4", &[Modifier::Alt], "Alt+F4"),
        ("ArrowLeft", &[Modifier::Alt], "Alt+ArrowLeft"),
        ("F5", &[], "F5"),
        ("r", CTRL, "Ctrl+R"),
        ("F11", &[], "F11"),
        ("F12", &[], "F12"),
        ("i", CTRL_SHIFT, "Ctrl+Shift+I"),
    ];
    for (key, modifiers, label) in cases {
        assert_eq!(
            browser_chord(key, modifiers).as_deref(),
            Some(label),
            "{key}"
        );
    }
    for (key, modifiers) in [
        ("l", CTRL),
        ("p", CTRL),
        ("h", CTRL),
        ("j", CTRL),
        ("j", CTRL_SHIFT),
        ("F5", CTRL),
    ] {
        assert!(browser_chord(key, modifiers).is_some(), "{key}");
    }
}

#[test]
fn the_pages_own_shortcuts_are_not_refused() {
    for (key, modifiers) in [
        ("s", CTRL),
        ("z", CTRL),
        ("z", CTRL_SHIFT),
        ("b", CTRL),
        ("a", CTRL),
        ("Tab", &[]),
        ("Tab", &[Modifier::Shift]),
        ("w", &[]),
        ("Enter", CTRL),
        ("ArrowLeft", &[]),
        ("0", &[]),
        ("1", &[]),
    ] {
        assert_eq!(browser_chord(key, modifiers), None, "{key}");
    }
}

#[test]
fn an_unknown_key_is_no_chord() {
    assert_eq!(browser_chord("Hyper", CTRL), None);
}

#[test]
fn a_key_the_keyboard_has_not_is_none() {
    for name in ["é", "Hyper", "F13", "KeyAB", "€"] {
        assert!(strokes(name, &[]).is_none(), "{name}");
    }
}
