//! Key bindings a `shell.command` declares (wiki: Plugin manifest, Keys and focus scopes).
//!
//! Syntax: modifiers then one key, joined by `+` (`Mod+K`, `Ctrl+Shift+F`, `Alt+Enter`, `F2`).
//! `Mod` is Ctrl on Windows and Linux, ⌘ on macOS. No chords. The core's reserved keys
//! (`Mod+K`, `Esc`, `Mod+,`) are never a plugin's: a claim on one is dropped with a warning,
//! the rest of the manifest stands (decision 29 of the Files plugin page).

/// Modifiers, in the order a binding is compared in.
const MODIFIERS: [&str; 4] = ["Mod", "Ctrl", "Alt", "Shift"];

/// Named keys besides letters, digits, `F1`–`F24` and punctuation.
const NAMED: [&str; 17] = [
    "Enter",
    "Esc",
    "Escape",
    "Tab",
    "Space",
    "Backspace",
    "Delete",
    "Insert",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "ContextMenu",
];

/// Punctuation keys that may stand alone after the modifiers.
const PUNCTUATION: &str = ",./;'[]\\-=`";

/// A binding split and normalised: modifiers in [`MODIFIERS`] order, the key upper-cased when
/// it is a letter, `Escape` as `Esc`. Used to compare with the reserved keys.
fn normalise(binding: &str) -> Result<(Vec<&'static str>, String), String> {
    let parts: Vec<&str> = binding.split('+').collect();
    let Some((key, mods)) = parts.split_last() else {
        return Err(format!("key {binding:?} is empty"));
    };
    let mut seen: Vec<&'static str> = Vec::new();
    for m in mods {
        let Some(known) = MODIFIERS.iter().find(|k| **k == *m) else {
            return Err(format!(
                "key {binding:?}: {m:?} is not a modifier (Mod, Ctrl, Alt, Shift)"
            ));
        };
        if seen.contains(known) {
            return Err(format!("key {binding:?}: {m:?} appears twice"));
        }
        seen.push(known);
    }
    seen.sort_by_key(|m| MODIFIERS.iter().position(|k| k == m));
    let key = normal_key(key).ok_or_else(|| format!("key {binding:?}: {key:?} is not a key"))?;
    Ok((seen, key))
}

fn normal_key(key: &str) -> Option<String> {
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphanumeric() => return Some(c.to_ascii_uppercase().into()),
        (Some(c), None) if PUNCTUATION.contains(c) => return Some(c.into()),
        _ => {}
    }
    if key == "Escape" {
        return Some("Esc".into());
    }
    if NAMED.contains(&key) {
        return Some(key.into());
    }
    let f = key.strip_prefix('F')?.parse::<u8>().ok()?;
    (1..=24).contains(&f).then(|| key.into())
}

/// Whether a normalised binding is one of the core's. `Ctrl` counts as `Mod`: they are the
/// same key on Windows and Linux.
fn reserved(mods: &[&str], key: &str) -> bool {
    let primary = matches!(mods, ["Mod"] | ["Ctrl"]);
    (primary && (key == "K" || key == ",")) || (mods.is_empty() && key == "Esc")
}

/// The core's keys, as [`canonical`] writes them; no command may take one.
pub const RESERVED_KEYS: [&str; 5] = ["Mod+K", "Ctrl+K", "Mod+,", "Ctrl+,", "Esc"];

/// `binding` written one way only: modifiers in `Mod`, `Ctrl`, `Alt`, `Shift` order, a letter
/// upper-cased, `Escape` as `Esc` (`ctrl` is not a modifier: case counts there). With whether
/// it is one of the core's. Malformed: why.
pub(crate) fn canonical(binding: &str) -> Result<(String, bool), String> {
    let (mods, key) = normalise(binding)?;
    let is_reserved = reserved(&mods, &key);
    let mut parts: Vec<&str> = mods;
    parts.push(&key);
    Ok((parts.join("+"), is_reserved))
}

/// Whether a well-formed `binding` carries `Mod`, `Ctrl` or `Alt`: the modifiers a system-wide
/// key needs. A bare key (`Enter`) or `Shift+A` would be taken from every program; the spec
/// names no other modifier (no `Super`/`Meta`). `false` for a malformed one.
pub(super) fn has_system_modifier(binding: &str) -> bool {
    normalise(binding)
        .is_ok_and(|(mods, _)| mods.iter().any(|m| matches!(*m, "Mod" | "Ctrl" | "Alt")))
}

/// Checks each binding's syntax and drops the reserved ones, saying so in `warnings`
/// (prefixed with `at`). A malformed binding refuses the manifest.
pub(super) fn check_keys(
    at: &str,
    keys: Vec<String>,
    warnings: &mut Vec<String>,
) -> Result<Vec<String>, String> {
    let mut kept = Vec::with_capacity(keys.len());
    for binding in keys {
        let (mods, key) = normalise(&binding)?;
        if reserved(&mods, &key) {
            warnings.push(format!(
                "{at}: key {binding:?} is reserved for Papote; the binding is ignored"
            ));
        } else {
            kept.push(binding);
        }
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(keys: &[&str]) -> (Result<Vec<String>, String>, Vec<String>) {
        let mut warnings = Vec::new();
        let keys = keys.iter().map(|k| (*k).to_owned()).collect();
        (check_keys("cmd", keys, &mut warnings), warnings)
    }

    #[test]
    fn valid_bindings_are_kept() {
        let ok = [
            "Mod+P",
            "Ctrl+Shift+F",
            "Alt+Enter",
            "F2",
            "Shift+F3",
            "Mod+/",
        ];
        let (kept, warnings) = check(&ok);
        assert_eq!(kept.unwrap(), ok);
        assert!(warnings.is_empty());
    }

    #[test]
    fn malformed_bindings_refuse() {
        for bad in [
            "",
            "Mod+",
            "Hyper+K",
            "Mod+Mod+K",
            "F25",
            "Mod+KK",
            "Ctrl+K Ctrl+S",
        ] {
            assert!(check(&[bad]).0.is_err(), "{bad}");
        }
    }

    #[test]
    fn a_binding_has_one_canonical_form() {
        assert_eq!(canonical("Shift+Mod+p"), Ok(("Mod+Shift+P".into(), false)));
        assert_eq!(canonical("Escape"), Ok(("Esc".into(), true)));
        assert_eq!(canonical("Ctrl+k"), Ok(("Ctrl+K".into(), true)));
        assert_eq!(canonical("F2"), Ok(("F2".into(), false)));
        for key in RESERVED_KEYS {
            assert_eq!(canonical(key), Ok((key.to_owned(), true)), "{key}");
        }
        assert!(canonical("Hyper+K").is_err());
    }

    #[test]
    fn reserved_bindings_are_dropped_with_a_warning() {
        let (kept, warnings) = check(&["Mod+K", "Ctrl+k", "Escape", "Mod+,", "Shift+Esc"]);
        assert_eq!(kept.unwrap(), ["Shift+Esc"]);
        assert_eq!(warnings.len(), 4);
        assert!(warnings[0].contains("reserved"), "{warnings:?}");
    }
}
