//! The app's own update settings: which channel, when to check, when to install.
//!
//! They are instance-wide and owned by the app, not the server (the server may be the very
//! thing being replaced), and kept apart from the plugin update policy. They live in
//! `updates.json` in the app's data folder. A missing file means the defaults; a file that
//! cannot be read is reported once and the defaults are used, so a damaged file never stops
//! Papote from starting or from updating itself.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// The settings file's name, in the app's data folder.
const FILE_NAME: &str = "updates.json";

/// Which feed of the release repository the app follows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum UpdateChannel {
    /// Tested releases (the default).
    #[default]
    Stable,
    /// Releases a few weeks early; may have bugs.
    Beta,
}

impl UpdateChannel {
    /// The channel's name in the release repository's paths (`updater/<name>/latest.json`).
    pub fn as_str(self) -> &'static str {
        match self {
            UpdateChannel::Stable => "stable",
            UpdateChannel::Beta => "beta",
        }
    }
}

/// When the app looks for a new version by itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum UpdateCheck {
    /// At start, then once a day while running (the default).
    #[default]
    StartAndDaily,
    /// Only when the person clicks Check now.
    Manual,
}

/// When a downloaded update is installed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum UpdateInstall {
    /// Only when the person says so (the default).
    #[default]
    Ask,
    /// As Papote quits, if an update has been downloaded.
    OnQuit,
}

/// The update settings, as stored and as the shell reads and writes them. Every field has a
/// default, so an older or partial file still reads; unknown fields are ignored for the same
/// reason (a newer Papote may have written them).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct UpdateSettings {
    /// The channel followed.
    pub channel: UpdateChannel,
    /// When to check.
    pub check: UpdateCheck,
    /// When to install.
    pub install: UpdateInstall,
}

/// The settings file's path in `data_dir`.
pub fn path_in(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE_NAME)
}

/// Reads the settings from a file's text. Fails with a sentence when it is not valid JSON or a
/// value is unknown (e.g. `"channel": "nightly"`).
pub fn parse(text: &str) -> Result<UpdateSettings, String> {
    // A file saved by a Windows editor may start with a byte order mark; it is still the
    // person's settings, not a damaged file.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str(text).map_err(|e| format!("{FILE_NAME} could not be read: {e}"))
}

/// Loads the settings: the defaults when the file is missing; the defaults and a warning
/// when it cannot be read or parsed.
pub fn load(path: &Path) -> (UpdateSettings, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => match parse(&text) {
            Ok(settings) => (settings, None),
            Err(why) => (UpdateSettings::default(), Some(why)),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (UpdateSettings::default(), None),
        Err(e) => (
            UpdateSettings::default(),
            Some(format!("{} could not be read: {e}", path.display())),
        ),
    }
}

/// Saves the settings: written beside, then renamed over, so a crash mid-write never leaves
/// half a file. Blocking: call it off the async threads.
pub fn save(path: &Path, settings: &UpdateSettings) -> Result<(), String> {
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("{} could not be created: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)
        .map_err(|e| format!("{} could not be written: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{} could not be written: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh, empty scratch folder for one test.
    fn scratch(what: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("papote-upd-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn an_empty_object_is_the_defaults() {
        let s = parse("{}").unwrap();
        assert_eq!(s, UpdateSettings::default());
        assert_eq!(s.channel, UpdateChannel::Stable);
        assert_eq!(s.check, UpdateCheck::StartAndDaily);
        assert_eq!(s.install, UpdateInstall::Ask);
    }

    #[test]
    fn values_are_kebab_case() {
        let s = parse(r#"{"channel":"beta","check":"manual","install":"on-quit"}"#).unwrap();
        assert_eq!(
            s,
            UpdateSettings {
                channel: UpdateChannel::Beta,
                check: UpdateCheck::Manual,
                install: UpdateInstall::OnQuit,
            }
        );
        let back = serde_json::to_value(s).unwrap();
        assert_eq!(
            back,
            serde_json::json!({"channel":"beta","check":"manual","install":"on-quit"})
        );
    }

    #[test]
    fn unknown_fields_are_ignored_and_unknown_values_refused() {
        assert!(parse(r#"{"channel":"stable","later":1}"#).is_ok());
        let err = parse(r#"{"channel":"nightly"}"#).unwrap_err();
        assert!(err.starts_with("updates.json could not be read"), "{err}");
    }

    #[test]
    fn a_missing_file_is_the_defaults_without_a_warning() {
        let dir = scratch("missing");
        let (s, warning) = load(&path_in(&dir));
        assert_eq!(s, UpdateSettings::default());
        assert!(warning.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn saved_settings_load_back_and_a_bad_file_warns() {
        let dir = scratch("save");
        let path = path_in(&dir);
        let s = UpdateSettings {
            channel: UpdateChannel::Beta,
            check: UpdateCheck::Manual,
            install: UpdateInstall::OnQuit,
        };
        save(&path, &s).unwrap();
        assert_eq!(load(&path), (s, None));

        std::fs::write(&path, "not json").unwrap();
        let (back, warning) = load(&path);
        assert_eq!(back, UpdateSettings::default());
        assert!(warning.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn hostile_channel_values_are_refused_not_guessed() {
        for bad in [
            r#"{"channel":"Beta"}"#,
            r#"{"channel":"beta "}"#,
            r#"{"channel":"../beta"}"#,
            r#"{"channel":"stable/../beta"}"#,
            r#"{"channel":1}"#,
            r#"{"channel":null}"#,
            r#"{"channel":["beta"]}"#,
            r#"{"install":"now"}"#,
            r#"{"check":"never"}"#,
            r#"{"channel":"beta","channel":"stable"}"#,
            "null",
            "",
        ] {
            assert!(parse(bad).is_err(), "{bad:?} was accepted");
        }
    }

    #[test]
    fn deep_nesting_never_overflows_the_stack() {
        let (open, close) = ("[".repeat(100_000), "]".repeat(100_000));
        // In an unknown field: skipped, as unknown fields are; the settings stay the defaults.
        let unknown = parse(&format!("{{\"x\":{open}{close}}}"));
        assert_eq!(unknown, Ok(UpdateSettings::default()));
        // In a known one: refused.
        assert!(parse(&format!("{{\"channel\":{open}{close}}}")).is_err());
    }

    #[test]
    fn a_byte_order_mark_is_not_damage() {
        assert_eq!(
            parse("\u{feff}{\"channel\":\"beta\"}").unwrap().channel,
            UpdateChannel::Beta
        );
    }

    #[test]
    fn a_file_that_is_not_text_or_not_a_file_warns_and_gives_the_defaults() {
        let dir = scratch("odd");
        let path = path_in(&dir);
        std::fs::write(&path, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        let (s, warning) = load(&path);
        assert_eq!(s, UpdateSettings::default());
        assert!(warning.is_some(), "invalid UTF-8 read silently");

        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let (s, warning) = load(&path);
        assert_eq!(s, UpdateSettings::default());
        assert!(
            warning.is_some(),
            "a folder named updates.json read silently"
        );
        assert!(
            save(&path, &s).is_err(),
            "saving over a folder must fail, not claim success"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_save_leaves_no_temporary_file_and_overwrites_a_stale_one() {
        let dir = scratch("tmp");
        let path = path_in(&dir);
        let tmp = path.with_extension("json.tmp");
        // A crash between write and rename left this behind.
        std::fs::write(&tmp, "half a fi").unwrap();
        let s = UpdateSettings {
            channel: UpdateChannel::Beta,
            ..UpdateSettings::default()
        };
        save(&path, &s).unwrap();
        assert!(!tmp.exists());
        assert_eq!(load(&path), (s, None));
        // Saving again replaces the file (rename over an existing file works on Windows).
        save(&path, &UpdateSettings::default()).unwrap();
        assert_eq!(load(&path), (UpdateSettings::default(), None));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn saving_creates_a_missing_data_folder() {
        let dir = scratch("mkdir");
        let path = path_in(&dir.join("a").join("b"));
        save(&path, &UpdateSettings::default()).unwrap();
        assert!(path.is_file());
        let _ = std::fs::remove_dir_all(dir);
    }
}
