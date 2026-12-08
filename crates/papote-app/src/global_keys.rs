//! The system-wide keys of `global: true` commands (wiki: Screenshot plugin, "4. Host
//! capabilities in the app" and "5. Shell: wiring the key"; Plugin manifest, "`global` and
//! `event` commands").
//!
//! The shell calls `global_key_set` with a command's binding, as the keymap writes it
//! (`shell/src/keys/chord.ts`: `Mod`, `Ctrl`, `Alt`, `Shift`, then one key), or with none to
//! release it. This module turns the binding into the global-shortcut plugin's [`Shortcut`] and
//! keeps which command holds which key, so a press can name its command. The system calls go
//! through [`Registrar`], so the bookkeeping is tested without a display.

use serde::Serialize;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Mutex;
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};
use ts_rs::TS;

/// What `global_key_set` answers when the request itself was sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum GlobalKeyAnswer {
    /// The key is held for the command (or released, when none was asked).
    Ok,
    /// Another program holds the key: the command's key works only while Papote is in front,
    /// and the shell says so. The command holds no system-wide key now.
    Taken,
}

/// Why the system did not register a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RegisterFailure {
    /// Another program holds it.
    Taken,
    /// Anything else, in words.
    Failed(String),
}

/// The system's global keys: the global-shortcut plugin, or a fake in tests.
pub(crate) trait Registrar {
    /// Takes `key` system-wide; a press then reaches the app's handler.
    fn register(&self, key: Shortcut) -> Result<(), RegisterFailure>;
    /// Gives `key` back to the system.
    fn unregister(&self, key: Shortcut) -> Result<(), String>;
}

/// A dev build's [`Registrar`]: it takes no key, so the installed Papote keeps them
/// ([`crate::flavour::Flavour::takes_system_keys`]). Every key is `Taken` (the command works
/// while Papote is in front, as for a key another program holds); releasing one is a no-op.
pub(crate) struct LeftToTheRelease;

impl Registrar for LeftToTheRelease {
    fn register(&self, _key: Shortcut) -> Result<(), RegisterFailure> {
        Err(RegisterFailure::Taken)
    }

    fn unregister(&self, _key: Shortcut) -> Result<(), String> {
        Ok(())
    }
}

/// Which command holds which system-wide key. Shared app state.
#[derive(Default)]
pub(crate) struct GlobalKeys(Mutex<HashMap<String, Shortcut>>);

impl GlobalKeys {
    /// Registers, replaces or releases (`keys` = `None`) the system-wide key of command `id`.
    /// Asking for the key it already holds changes nothing. A replaced key is released before
    /// the new one is asked for, so a `Taken` answer leaves the command without one.
    pub(crate) fn set(
        &self,
        registrar: &dyn Registrar,
        id: &str,
        keys: Option<&str>,
    ) -> Result<GlobalKeyAnswer, String> {
        let wanted = keys.map(parse_binding).transpose()?;
        let mut held = self
            .0
            .lock()
            .map_err(|_| "The system-wide keys are unavailable.".to_owned())?;
        if held.get(id) == wanted.as_ref() {
            return Ok(GlobalKeyAnswer::Ok);
        }
        if let (Some(wanted), Some(keys)) = (wanted, keys)
            && let Some((other, _)) = held.iter().find(|(o, k)| *k == &wanted && *o != id)
        {
            return Err(format!(
                "{keys} is already the system-wide key of the command {other}."
            ));
        }
        if let Some(old) = held.get(id).copied() {
            registrar.unregister(old).map_err(|e| {
                format!("The previous system-wide key could not be released ({e}).")
            })?;
            held.remove(id);
        }
        let Some(wanted) = wanted else {
            return Ok(GlobalKeyAnswer::Ok);
        };
        match registrar.register(wanted) {
            Ok(()) => {
                held.insert(id.to_owned(), wanted);
                Ok(GlobalKeyAnswer::Ok)
            }
            Err(RegisterFailure::Taken) => Ok(GlobalKeyAnswer::Taken),
            Err(RegisterFailure::Failed(why)) => Err(format!(
                "{} could not be made a system-wide key ({why}).",
                keys.unwrap_or_default()
            )),
        }
    }

    /// Releases every system-wide key and forgets which command held it: a new page in the
    /// main window registers the keys it wants again, and one it no longer wants must not stay
    /// taken from every program. The bookkeeping is emptied even when the system refuses to
    /// release a key (no command could name it again to release it); the refusals come back in
    /// words.
    pub(crate) fn clear(&self, registrar: &dyn Registrar) -> Result<(), String> {
        let held = std::mem::take(
            &mut *self
                .0
                .lock()
                .map_err(|_| "The system-wide keys are unavailable.".to_owned())?,
        );
        let refused: Vec<String> = held
            .into_iter()
            .filter_map(|(id, key)| {
                registrar
                    .unregister(key)
                    .err()
                    .map(|e| format!("the key of {id} ({e})"))
            })
            .collect();
        if refused.is_empty() {
            Ok(())
        } else {
            Err(format!("Could not release {}.", refused.join(", ")))
        }
    }

    /// The command whose key `pressed` is, if any.
    pub(crate) fn command_of(&self, pressed: &Shortcut) -> Option<String> {
        let held = self.0.lock().ok()?;
        held.iter()
            .find(|(_, k)| k.id() == pressed.id())
            .map(|(id, _)| id.clone())
    }
}

/// The global shortcut for a binding as the keymap writes it. `Mod` is ⌘ on macOS and Ctrl
/// elsewhere, as in the shell's `physical`. Modifiers are read in any case and order; the key is
/// one of the keymap's names (a letter, a digit, `F1`–`F24`, punctuation, `Enter`, `Esc`, ...).
///
/// A binding needs `Mod`, `Ctrl` or `Alt`, as the core's manifest reader requires: a system-wide
/// key with none (`Enter`, `Space`, a letter, `Shift+A`) would be taken from every program. This
/// is the second barrier, for a shell that asks without having read a manifest.
pub(crate) fn parse_binding(binding: &str) -> Result<Shortcut, String> {
    let mut parts: Vec<&str> = binding.split('+').map(str::trim).collect();
    let key = parts.pop().unwrap_or_default();
    let mut mods = Modifiers::empty();
    let mut system_modifier = false;
    for part in parts {
        let lower = part.to_ascii_lowercase();
        system_modifier |= matches!(lower.as_str(), "mod" | "ctrl" | "alt");
        mods |= match lower.as_str() {
            "mod" if cfg!(target_os = "macos") => Modifiers::SUPER,
            "mod" | "ctrl" => Modifiers::CONTROL,
            "alt" => Modifiers::ALT,
            "shift" => Modifiers::SHIFT,
            _ => return Err(format!("{binding:?} has an unknown modifier {part:?}.")),
        };
    }
    if !system_modifier {
        return Err(format!(
            "{binding:?} has no Mod, Ctrl or Alt: a system-wide key needs one, or it would be taken from every program."
        ));
    }
    let code = code_of(key).ok_or_else(|| {
        format!("{binding:?} ends on {key:?}, which cannot be a system-wide key.")
    })?;
    Ok(Shortcut::new(Some(mods), code))
}

/// The physical key for one of the keymap's key names.
fn code_of(key: &str) -> Option<Code> {
    let mut chars = key.chars();
    let name = match (chars.next(), chars.next()) {
        (Some(c @ ('a'..='z' | 'A'..='Z')), None) => format!("Key{}", c.to_ascii_uppercase()),
        (Some(c @ '0'..='9'), None) => format!("Digit{c}"),
        (Some(c), None) => punctuation(c)?.to_owned(),
        _ => named(key)?,
    };
    Code::from_str(&name).ok()
}

fn punctuation(c: char) -> Option<&'static str> {
    Some(match c {
        ',' => "Comma",
        '.' => "Period",
        '/' => "Slash",
        ';' => "Semicolon",
        '\'' => "Quote",
        '[' => "BracketLeft",
        ']' => "BracketRight",
        '\\' => "Backslash",
        '-' => "Minus",
        '=' => "Equal",
        '`' => "Backquote",
        _ => return None,
    })
}

/// `F1`–`F24` and the keymap's named keys, as the W3C key codes name them.
fn named(key: &str) -> Option<String> {
    const NAMED: [&str; 15] = [
        "Enter",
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
    let lower = key.to_ascii_lowercase();
    if lower == "esc" || lower == "escape" {
        return Some("Escape".into());
    }
    if let Some(n) = lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        return (1..=24).contains(&n).then(|| format!("F{n}"));
    }
    NAMED
        .iter()
        .find(|n| n.eq_ignore_ascii_case(key))
        .map(|n| (*n).to_owned())
}

#[cfg(test)]
#[path = "global_keys_tests.rs"]
mod tests;
