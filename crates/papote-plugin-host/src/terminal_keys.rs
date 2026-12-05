//! What `terminal.write` types (wiki: Terminal plugin, MCP tools, `write`): text as given, a
//! newline sent as Enter, then named keys encoded as a terminal sends them, and Enter last when
//! asked. An unknown key name refuses the whole call before anything is sent, and so does
//! input over [`MAX_INPUT_BYTES`].
//!
//! Keys are those of xterm in its normal (not application) cursor mode, which is what a shell
//! at its prompt expects: `Up` is `ESC [A`. A chord is `C-<key>` (Ctrl), `A-<key>` (Alt, sent
//! as `ESC` before the key) or `S-Tab`. `C-c` sends the byte 0x03; what it does is the
//! program's: the core signals no process.

/// The most bytes one `terminal.write` may type.
pub(crate) const MAX_INPUT_BYTES: usize = 64 * 1024;

/// Enter, as a PTY expects it.
const ENTER: &[u8] = b"\r";

/// The bytes of `text`, then `keys`, then Enter when `enter`; `Err` (why, for the agent) for an
/// unknown key or input over [`MAX_INPUT_BYTES`].
pub(crate) fn input(text: Option<&str>, keys: &[String], enter: bool) -> Result<Vec<u8>, String> {
    let mut bytes = text.map(typed).unwrap_or_default();
    for name in keys {
        bytes.extend_from_slice(&key(name)?);
    }
    if enter {
        bytes.extend_from_slice(ENTER);
    }
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(format!(
            "at most {} KiB may be typed in one call",
            MAX_INPUT_BYTES / 1024
        ));
    }
    Ok(bytes)
}

/// `text` with each line end (`\n` or `\r\n`) sent as Enter.
fn typed(text: &str) -> Vec<u8> {
    text.replace("\r\n", "\n").replace('\n', "\r").into_bytes()
}

/// The bytes of the key `name`.
fn key(name: &str) -> Result<Vec<u8>, String> {
    if let Some(plain) = named(name) {
        return Ok(plain.to_vec());
    }
    if let Some(rest) = name.strip_prefix("C-")
        && let Some(byte) = ctrl(rest)
    {
        return Ok(vec![byte]);
    }
    if let Some(rest) = name.strip_prefix("A-") {
        let mut chars = rest.chars();
        if let (Some(c), None) = (chars.next(), chars.next())
            && !c.is_control()
        {
            let mut bytes = vec![0x1b];
            bytes.extend_from_slice(c.to_string().as_bytes());
            return Ok(bytes);
        }
        if let Some(plain) = named(rest) {
            return Ok([&[0x1b], plain].concat());
        }
    }
    Err(format!(
        "unknown key {name:?}: keys are Enter, Tab, Escape, Backspace, Delete, Up, Down, Left, \
         Right, Home, End, PageUp, PageDown, F1 to F12, S-Tab, C-<letter> and A-<key>"
    ))
}

/// A key without a modifier.
fn named(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "Enter" => ENTER,
        "Tab" => b"\t",
        "S-Tab" => b"\x1b[Z",
        "Escape" => b"\x1b",
        "Backspace" => b"\x7f",
        "Delete" => b"\x1b[3~",
        "Up" => b"\x1b[A",
        "Down" => b"\x1b[B",
        "Right" => b"\x1b[C",
        "Left" => b"\x1b[D",
        "Home" => b"\x1b[H",
        "End" => b"\x1b[F",
        "PageUp" => b"\x1b[5~",
        "PageDown" => b"\x1b[6~",
        "F1" => b"\x1bOP",
        "F2" => b"\x1bOQ",
        "F3" => b"\x1bOR",
        "F4" => b"\x1bOS",
        "F5" => b"\x1b[15~",
        "F6" => b"\x1b[17~",
        "F7" => b"\x1b[18~",
        "F8" => b"\x1b[19~",
        "F9" => b"\x1b[20~",
        "F10" => b"\x1b[21~",
        "F11" => b"\x1b[23~",
        "F12" => b"\x1b[24~",
        _ => return None,
    })
}

/// Ctrl with one character: a letter (either case), or one of `@ [ \ ] ^ _` and `Space`.
fn ctrl(rest: &str) -> Option<u8> {
    if rest == "Space" {
        return Some(0);
    }
    let [c] = rest.as_bytes() else {
        return None;
    };
    match c.to_ascii_uppercase() {
        c @ b'@'..=b'_' => Some(c - b'@'),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(names: &[&str]) -> Result<Vec<u8>, String> {
        let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
        input(None, &names, false)
    }

    #[test]
    fn text_goes_first_with_newlines_as_enter_then_keys_then_enter() {
        let names = vec!["Up".to_owned(), "C-c".to_owned()];
        assert_eq!(
            input(Some("ls\r\npwd\n"), &names, true).unwrap(),
            b"ls\rpwd\r\x1b[A\x03\r"
        );
    }

    #[test]
    fn chords_and_named_keys() {
        assert_eq!(keys(&["C-c", "C-D", "C-z"]).unwrap(), b"\x03\x04\x1a");
        assert_eq!(keys(&["C-[", "C-Space"]).unwrap(), b"\x1b\x00");
        assert_eq!(keys(&["A-b", "A-Left"]).unwrap(), b"\x1bb\x1b\x1b[D");
        assert_eq!(
            keys(&["S-Tab", "F1", "F12"]).unwrap(),
            b"\x1b[Z\x1bOP\x1b[24~"
        );
        assert_eq!(keys(&["Enter", "Tab", "Escape"]).unwrap(), b"\r\t\x1b");
    }

    #[test]
    fn an_unknown_key_refuses_the_whole_call() {
        for bad in ["Ctrl+C", "C-", "C-cc", "F13", "A-", "enter"] {
            let why = keys(&["Enter", bad]).unwrap_err();
            assert!(why.contains("unknown key"), "{bad}: {why}");
        }
    }

    #[test]
    fn input_is_bounded() {
        let big = "x".repeat(MAX_INPUT_BYTES);
        assert_eq!(
            input(Some(&big), &[], false).unwrap().len(),
            MAX_INPUT_BYTES
        );
        let why = input(Some(&big), &[], true).unwrap_err();
        assert!(why.contains("64 KiB"), "{why}");
    }
}
