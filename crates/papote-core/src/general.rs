//! Papote-wide settings of this computer that belong to no workspace (Settings › General):
//! today "New workspaces go in", the folder where `papote.create_workspace` makes a new or
//! cloned workspace's folder (`<it>/<slug>`) when no path is given.
//!
//! The server keeps them in `general.json` in its data folder ([`FILE_NAME`]), as the
//! experimental flags are kept, and answers `general.get` / `general.set`; every window hears
//! `general.changed` ([`GENERAL_CHANGED`]) with the whole [`GeneralSettingsView`]. Pure: the
//! file and the home folder are the server's.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The file's name in the server's data folder.
pub const FILE_NAME: &str = "general.json";

/// The server notification sent to every window when a setting changed; its params are the
/// whole [`GeneralSettingsView`] after the change.
pub const GENERAL_CHANGED: &str = "general.changed";

/// The folder under the person's home folder that new workspaces go in by default.
pub const DEFAULT_FOLDER_NAME: &str = "Papote";

/// The settings as stored. A field absent or `null` is its default; a field this build does not
/// know is ignored, so a newer build's file still reads.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct GeneralSettings {
    /// "New workspaces go in": an absolute folder; `null` for the default (the person's home
    /// folder and `Papote`).
    pub new_workspaces_folder: Option<String>,
}

/// What `general.get` and `general.set` answer and `general.changed` carries: the settings
/// saved, and the defaults they fall back on, so the shell can show both.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GeneralSettingsView {
    /// "New workspaces go in" as saved; `null`: the default applies.
    pub new_workspaces_folder: Option<String>,
    /// The default of "New workspaces go in" on this computer (home folder and `Papote`);
    /// `null` when the home folder is not known.
    pub default_new_workspaces_folder: Option<String>,
}

impl GeneralSettingsView {
    /// "New workspaces go in" in force: the saved folder, else the default.
    pub fn new_workspaces_folder_now(&self) -> Option<&str> {
        self.new_workspaces_folder
            .as_deref()
            .or(self.default_new_workspaces_folder.as_deref())
    }
}

/// The settings in `text`, or why they cannot be read.
pub fn parse(text: &str) -> Result<GeneralSettings, String> {
    serde_json::from_str(crate::text_file::without_bom(text))
        .map_err(|e| format!("{FILE_NAME} could not be read: {e}"))
}

/// `settings` as the file's text.
pub fn to_text(settings: &GeneralSettings) -> String {
    serde_json::to_string_pretty(settings).unwrap_or_else(|_| "{}".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_reads_back_and_unknown_fields_are_ignored() {
        let s = GeneralSettings {
            new_workspaces_folder: Some("/w".into()),
        };
        assert_eq!(parse(&to_text(&s)), Ok(s));
        assert_eq!(parse("{}"), Ok(GeneralSettings::default()));
        assert_eq!(
            parse(r#"{"newWorkspacesFolder":null,"later":1}"#),
            Ok(GeneralSettings::default())
        );
        assert!(
            parse("{ newWorkspacesFolder")
                .unwrap_err()
                .contains(FILE_NAME)
        );
        // Saved by Notepad, with a byte order mark.
        let marked = concat!("\u{feff}", r#"{"newWorkspacesFolder":"/w"}"#);
        assert_eq!(
            parse(marked).unwrap().new_workspaces_folder.as_deref(),
            Some("/w")
        );
    }

    #[test]
    fn the_folder_in_force_is_the_saved_one_else_the_default() {
        let mut view = GeneralSettingsView {
            new_workspaces_folder: None,
            default_new_workspaces_folder: Some("/home/me/Papote".into()),
        };
        assert_eq!(view.new_workspaces_folder_now(), Some("/home/me/Papote"));
        view.new_workspaces_folder = Some("/w".into());
        assert_eq!(view.new_workspaces_folder_now(), Some("/w"));
    }
}
