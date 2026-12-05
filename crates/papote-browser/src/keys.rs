//! The keys `press` sends, as a US keyboard sends them: `KeyboardEvent.key`, `.code`, the
//! Windows key code (which Chromium needs to act on a key, Enter's submit among them), the text a
//! key types and the modifier bits, laid out as CDP's `Input.dispatchKeyEvent` takes them.
//!
//! Worked out before anything is sent, so an unknown key is refused whole rather than half
//! pressed. Cut to one key with modifiers.

use papote_core::plugin::browser::Modifier;
use serde_json::{Value, json};

/// A key of the keyboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Key {
    /// `e.key` without Shift.
    key: String,
    /// `e.key` with Shift; the same as `key` for a key Shift does not change.
    shifted: String,
    code: String,
    key_code: u32,
    /// What the key types: `None` nothing, `Some("")` its own `key` (or `shifted`), any other
    /// text that text (Enter's `\r`).
    types: Option<&'static str>,
    /// 0 standard, 1 left, 2 right.
    location: u32,
    /// The modifier this key is, if it is one.
    modifier: Option<Modifier>,
    /// The name given was the shifted character (`A`, `!`): Shift is held for it.
    needs_shift: bool,
}

/// Named keys: name, code, key code, text, location, modifier.
type Named = (
    &'static str,
    &'static str,
    u32,
    Option<&'static str>,
    u32,
    Option<Modifier>,
);

const NAMED: &[Named] = &[
    ("Backspace", "Backspace", 8, None, 0, None),
    ("Tab", "Tab", 9, None, 0, None),
    ("Enter", "Enter", 13, Some("\r"), 0, None),
    ("Shift", "ShiftLeft", 16, None, 1, Some(Modifier::Shift)),
    (
        "Control",
        "ControlLeft",
        17,
        None,
        1,
        Some(Modifier::Control),
    ),
    ("Alt", "AltLeft", 18, None, 1, Some(Modifier::Alt)),
    ("Pause", "Pause", 19, None, 0, None),
    ("CapsLock", "CapsLock", 20, None, 0, None),
    ("Escape", "Escape", 27, None, 0, None),
    ("PageUp", "PageUp", 33, None, 0, None),
    ("PageDown", "PageDown", 34, None, 0, None),
    ("End", "End", 35, None, 0, None),
    ("Home", "Home", 36, None, 0, None),
    ("ArrowLeft", "ArrowLeft", 37, None, 0, None),
    ("ArrowUp", "ArrowUp", 38, None, 0, None),
    ("ArrowRight", "ArrowRight", 39, None, 0, None),
    ("ArrowDown", "ArrowDown", 40, None, 0, None),
    ("Insert", "Insert", 45, None, 0, None),
    ("Delete", "Delete", 46, None, 0, None),
    ("Meta", "MetaLeft", 91, None, 1, Some(Modifier::Meta)),
    ("ContextMenu", "ContextMenu", 93, None, 0, None),
];

/// Right-hand modifiers, by code: key, code, key code, modifier.
const RIGHT: &[(&str, &str, u32, Modifier)] = &[
    ("Shift", "ShiftRight", 16, Modifier::Shift),
    ("Control", "ControlRight", 17, Modifier::Control),
    ("Alt", "AltRight", 18, Modifier::Alt),
    ("Meta", "MetaRight", 92, Modifier::Meta),
];

/// Other names people use for a key.
const ALIASES: &[(&str, &str)] = &[
    ("esc", "Escape"),
    ("return", "Enter"),
    ("del", "Delete"),
    ("ctrl", "Control"),
    ("cmd", "Meta"),
    ("command", "Meta"),
    ("option", "Alt"),
    ("up", "ArrowUp"),
    ("down", "ArrowDown"),
    ("left", "ArrowLeft"),
    ("right", "ArrowRight"),
];

/// Punctuation: unshifted, shifted, code, key code.
const SYMBOLS: &[(char, char, &str, u32)] = &[
    ('`', '~', "Backquote", 192),
    ('-', '_', "Minus", 189),
    ('=', '+', "Equal", 187),
    ('[', '{', "BracketLeft", 219),
    (']', '}', "BracketRight", 221),
    ('\\', '|', "Backslash", 220),
    (';', ':', "Semicolon", 186),
    ('\'', '"', "Quote", 222),
    (',', '<', "Comma", 188),
    ('.', '>', "Period", 190),
    ('/', '?', "Slash", 191),
];

/// The digits' shifted characters, `0` to `9`.
const SHIFTED_DIGITS: &str = ")!@#$%^&*(";

impl Key {
    fn printable(key: char, shifted: char, code: String, key_code: u32, needs_shift: bool) -> Self {
        Self {
            key: key.to_string(),
            shifted: shifted.to_string(),
            code,
            key_code,
            types: Some(""),
            location: 0,
            modifier: None,
            needs_shift,
        }
    }

    /// The key `name` names: a character, a name (any case) or a `KeyboardEvent.code`.
    pub(crate) fn find(name: &str) -> Option<Self> {
        let mut chars = name.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            return Self::of_char(c);
        }
        let lower = name.to_ascii_lowercase();
        let name = ALIASES
            .iter()
            .find(|(alias, _)| *alias == lower)
            .map_or(name, |(_, to)| *to);
        if name.eq_ignore_ascii_case("space") {
            return Self::of_char(' ');
        }
        if let Some(&(key, code, key_code, types, location, modifier)) =
            NAMED.iter().find(|(key, code, ..)| {
                key.eq_ignore_ascii_case(name) || code.eq_ignore_ascii_case(name)
            })
        {
            return Some(Self {
                key: key.into(),
                shifted: key.into(),
                code: code.into(),
                key_code,
                types,
                location,
                modifier,
                needs_shift: false,
            });
        }
        if let Some(&(key, code, key_code, modifier)) = RIGHT
            .iter()
            .find(|(_, code, ..)| code.eq_ignore_ascii_case(name))
        {
            return Some(Self {
                key: key.into(),
                shifted: key.into(),
                code: code.into(),
                key_code,
                types: None,
                location: 2,
                modifier: Some(modifier),
                needs_shift: false,
            });
        }
        if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
            if (1..=12).contains(&n) {
                let key = format!("F{n}");
                return Some(Self {
                    key: key.clone(),
                    shifted: key.clone(),
                    code: key,
                    key_code: 111 + n,
                    types: None,
                    location: 0,
                    modifier: None,
                    needs_shift: false,
                });
            }
        }
        Self::of_code(name)
    }

    /// A character of the US keyboard.
    fn of_char(c: char) -> Option<Self> {
        if c.is_ascii_alphabetic() {
            let lower = c.to_ascii_lowercase();
            let upper = c.to_ascii_uppercase();
            let code = format!("Key{upper}");
            return Some(Self::printable(
                lower,
                upper,
                code,
                u32::from(upper),
                c.is_ascii_uppercase(),
            ));
        }
        if let Some(d) = c.to_digit(10) {
            let shifted = SHIFTED_DIGITS.chars().nth(d as usize)?;
            return Some(Self::printable(
                c,
                shifted,
                format!("Digit{d}"),
                48 + d,
                false,
            ));
        }
        if let Some(d) = SHIFTED_DIGITS.find(c) {
            let digit = char::from_digit(u32::try_from(d).ok()?, 10)?;
            return Some(Self::printable(
                digit,
                c,
                format!("Digit{d}"),
                48 + d as u32,
                true,
            ));
        }
        if c == ' ' {
            return Some(Self::printable(' ', ' ', "Space".into(), 32, false));
        }
        SYMBOLS
            .iter()
            .find_map(|&(plain, shifted, code, key_code)| {
                (c == plain || c == shifted)
                    .then(|| Self::printable(plain, shifted, code.into(), key_code, c == shifted))
            })
    }

    /// A `KeyboardEvent.code` of a character key: `KeyA`, `Digit1`, `Minus`.
    fn of_code(code: &str) -> Option<Self> {
        let lower = code.to_ascii_lowercase();
        if let Some(rest) = lower
            .strip_prefix("key")
            .or_else(|| lower.strip_prefix("digit"))
        {
            let mut chars = rest.chars();
            if let (Some(c), None) = (chars.next(), chars.next()) {
                return Self::of_char(c);
            }
        }
        SYMBOLS
            .iter()
            .find(|(.., name, _)| name.eq_ignore_ascii_case(code))
            .and_then(|&(plain, ..)| Self::of_char(plain))
    }
}

/// The Windows virtual key code of the key `name` names (a character, a name or a code), as
/// a US keyboard has it; `None` for a key it has not. The relay fills in a key code the shell
/// did not give.
pub(crate) fn key_code(name: &str) -> Option<u32> {
    Key::find(name).map(|k| k.key_code)
}

/// The bits of `modifiers` held, as CDP's input events take them.
pub(crate) fn modifier_bits(modifiers: &[Modifier]) -> u32 {
    modifiers.iter().fold(0, |bits, m| bits | bit(*m))
}

/// `KeyboardEvent` modifier bits, as `Input.dispatchKeyEvent` takes them.
fn bit(modifier: Modifier) -> u32 {
    match modifier {
        Modifier::Alt => 1,
        Modifier::Control => 2,
        Modifier::Meta => 4,
        Modifier::Shift => 8,
    }
}

/// The events of one press: the modifiers down in order, the key down, then (after the hold)
/// the key up and the modifiers up in reverse.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Strokes {
    /// The modifiers' keydowns.
    pub(crate) before: Vec<Value>,
    /// The key's keydown.
    pub(crate) down: Value,
    /// The key's keyup.
    pub(crate) up: Value,
    /// The modifiers' keyups.
    pub(crate) after: Vec<Value>,
    /// `e.key` and `e.code` of the key, as sent.
    pub(crate) key: String,
    pub(crate) code: String,
}

/// The events that press `name` with `modifiers` held; `None` for a key this keyboard has not.
pub(crate) fn strokes(name: &str, modifiers: &[Modifier]) -> Option<Strokes> {
    let key = Key::find(name)?;
    let mut held = Vec::from(modifiers);
    if key.needs_shift && !held.contains(&Modifier::Shift) {
        held.push(Modifier::Shift);
    }
    let mut bits = 0;
    let mut before = Vec::new();
    for &modifier in &held {
        bits |= bit(modifier);
        let pressed = modifier_key(modifier);
        before.push(event("rawKeyDown", &pressed, &pressed.key, None, bits));
    }
    let shifted = bits & bit(Modifier::Shift) != 0;
    let sent = if shifted { &key.shifted } else { &key.key };
    // A key with Control, Alt or Meta held is a command, not text.
    let commanding =
        bits & (bit(Modifier::Control) | bit(Modifier::Alt) | bit(Modifier::Meta)) != 0;
    let text = match key.types {
        Some("") if !commanding => Some(sent.clone()),
        Some(text) if !text.is_empty() && !commanding => Some(text.to_owned()),
        _ => None,
    };
    let own = key.modifier.map_or(0, bit);
    let kind = if text.is_some() {
        "keyDown"
    } else {
        "rawKeyDown"
    };
    let down = event(kind, &key, sent, text.as_deref(), bits | own);
    let up = event("keyUp", &key, sent, None, bits);
    let mut after = Vec::new();
    for &modifier in held.iter().rev() {
        bits &= !bit(modifier);
        let released = modifier_key(modifier);
        after.push(event("keyUp", &released, &released.key, None, bits));
    }
    Some(Strokes {
        before,
        down,
        up,
        after,
        key: sent.clone(),
        code: key.code,
    })
}

/// The name of a browser-level shortcut `name` with `modifiers` is (`Ctrl+W`), or `None` when
/// the page may have it. Chromium takes these before the page, even from synthesised input:
/// Ctrl+W closes the agent's page and Ctrl+Shift+K duplicated it, so `press` refuses them whole.
/// Control and Meta count as one (Cmd on macOS); the page's own shortcuts (Ctrl+S, Ctrl+Z,
/// Ctrl+B, a bare Tab) are not here.
pub(crate) fn browser_chord(name: &str, modifiers: &[Modifier]) -> Option<String> {
    let key = Key::find(name)?;
    let has = |m: Modifier| modifiers.contains(&m);
    let ctrl = has(Modifier::Control) || has(Modifier::Meta);
    let alt = has(Modifier::Alt);
    let shift = has(Modifier::Shift) || key.needs_shift;
    let code = key.code.as_str();
    let letter = code.strip_prefix("Key").filter(|l| l.len() == 1);
    let digit = code.strip_prefix("Digit").is_some_and(|d| d != "0");
    let taken = match (ctrl, alt, shift) {
        // F5 reloads with any modifier; F11, F12, F6 and F10 are the browser's alone.
        _ if code == "F5" => true,
        (false, false, _) => matches!(code, "F6" | "F10" | "F11" | "F12"),
        (false, true, false) => matches!(
            code,
            "F4" | "ArrowLeft" | "ArrowRight" | "Home" | "KeyD" | "KeyE" | "KeyF"
        ),
        (false, true, true) => false,
        (true, false, false) => {
            digit
                || matches!(code, "Tab" | "PageUp" | "PageDown" | "F4" | "Digit0")
                || matches!(letter, Some("W" | "T" | "N" | "R" | "L" | "P" | "H" | "J"))
                || matches!(letter, Some("D" | "E" | "O" | "U"))
                || matches!(code, "Minus" | "Equal")
        }
        (true, false, true) => {
            matches!(code, "Tab" | "PageUp" | "PageDown" | "Delete" | "Equal")
                || matches!(
                    letter,
                    Some("N" | "T" | "W" | "Q" | "K" | "I" | "J" | "R" | "B" | "O" | "A" | "D")
                )
        }
        (true, true, _) => matches!(letter, Some("I" | "J")),
    };
    // Shift alone with Escape opens Chromium's task manager.
    let taken = taken || (shift && !ctrl && !alt && code == "Escape");
    taken.then(|| chord_label(&key, modifiers, shift))
}

/// `Ctrl+Shift+K`: the modifiers in a fixed order, then the key.
fn chord_label(key: &Key, modifiers: &[Modifier], shift: bool) -> String {
    let has = |m: Modifier| modifiers.contains(&m);
    let mut parts: Vec<String> = Vec::new();
    if has(Modifier::Control) {
        parts.push("Ctrl".into());
    }
    if has(Modifier::Meta) {
        parts.push("Cmd".into());
    }
    if has(Modifier::Alt) {
        parts.push("Alt".into());
    }
    if shift {
        parts.push("Shift".into());
    }
    parts.push(if key.key.chars().count() == 1 {
        key.key.to_uppercase()
    } else {
        key.key.clone()
    });
    parts.join("+")
}

/// The left-hand key of `modifier`.
fn modifier_key(modifier: Modifier) -> Key {
    let name = match modifier {
        Modifier::Alt => "Alt",
        Modifier::Control => "Control",
        Modifier::Meta => "Meta",
        Modifier::Shift => "Shift",
    };
    // Every modifier's name is in `NAMED`.
    Key::find(name).unwrap_or(Key {
        key: name.into(),
        shifted: name.into(),
        code: name.into(),
        key_code: 0,
        types: None,
        location: 1,
        modifier: Some(modifier),
        needs_shift: false,
    })
}

/// One `Input.dispatchKeyEvent`.
fn event(kind: &str, key: &Key, sent: &str, text: Option<&str>, modifiers: u32) -> Value {
    let mut event = json!({
        "type": kind, "key": sent, "code": key.code, "modifiers": modifiers,
        "windowsVirtualKeyCode": key.key_code, "nativeVirtualKeyCode": key.key_code,
        "location": key.location, "autoRepeat": false,
    });
    if let Some(text) = text {
        event["text"] = json!(text);
        event["unmodifiedText"] = json!(text);
    }
    event
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
