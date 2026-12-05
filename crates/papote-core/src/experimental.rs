//! Papote's experimental features (Settings › Experimental): switches, all off by default, for
//! features not ready to be on for everyone. Papote-wide for this computer, not per workspace.
//!
//! The server keeps them in `experimental.json` in its data folder ([`FILE_NAME`]) and answers
//! `experimental.get` / `experimental.set`; every window hears `experimental.changed`
//! ([`EXPERIMENTAL_CHANGED`]) with the whole value. The app reads the same file (it hands the
//! server that data folder), for Papote's own updates. Pure: the reading and writing of the file
//! are the server's and the app's.
//!
//! **Defaults** ([`ExperimentalFlags::default`]): `updates` on, the others off. A fresh install
//! has no file, and Papote must still look for its own updates. A missing file, a field missing
//! from the file, and a file that cannot be read (with a warning, by the reader) all read as the
//! defaults; an explicit `"updates": false` is the person's choice and stays off. Unknown fields
//! are ignored (a newer Papote may have written them).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The file's name, in the server's data folder (beside `papote.db` and the app's
/// `updates.json`).
pub const FILE_NAME: &str = "experimental.json";

/// The server notification sent to every window when a flag changed; its params are the whole
/// [`ExperimentalFlags`] after the change.
pub const EXPERIMENTAL_CHANGED: &str = "experimental.changed";

/// One experimental feature, as `experimental.set` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ExperimentalFlag {
    /// Plugin sources and their remote listings: the remote Marketplace, installing from a
    /// source, and the source checks that fetch their indexes. Installed plugins and local
    /// folders do not depend on it.
    RemoteMarketplace,
    /// Updates: Papote's own (the app's), and plugin updates when [`Self::RemoteMarketplace`]
    /// is on too (they are offered by the sources).
    Updates,
    /// Plugins whose manifest says `"experimental": true`: the Marketplace lists them, marked,
    /// only while this is on. A plugin already added to a workspace stays added and runs.
    ExperimentalPlugins,
}

/// Every flag, as stored, as `experimental.get` answers and as `experimental.changed` carries.
///
/// `serde(default)` fills a missing field from [`Default`], so a file without `updates` reads
/// it on, the same answer as no file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct ExperimentalFlags {
    /// [`ExperimentalFlag::RemoteMarketplace`].
    pub remote_marketplace: bool,
    /// [`ExperimentalFlag::Updates`].
    pub updates: bool,
    /// [`ExperimentalFlag::ExperimentalPlugins`]. Optional in TypeScript, absent reading as off.
    #[ts(as = "Option<bool>", optional)]
    pub experimental_plugins: bool,
}

impl Default for ExperimentalFlags {
    /// `updates` on, so a fresh install checks for Papote's own updates; the rest off.
    fn default() -> Self {
        Self {
            remote_marketplace: false,
            updates: true,
            experimental_plugins: false,
        }
    }
}

impl ExperimentalFlags {
    /// Every flag on: what the features did before they were put behind flags.
    pub const ALL_ON: Self = Self {
        remote_marketplace: true,
        updates: true,
        experimental_plugins: true,
    };

    /// Whether `flag` is on.
    pub fn get(self, flag: ExperimentalFlag) -> bool {
        match flag {
            ExperimentalFlag::RemoteMarketplace => self.remote_marketplace,
            ExperimentalFlag::Updates => self.updates,
            ExperimentalFlag::ExperimentalPlugins => self.experimental_plugins,
        }
    }

    /// These flags with `flag` set to `enabled`.
    pub fn with(mut self, flag: ExperimentalFlag, enabled: bool) -> Self {
        match flag {
            ExperimentalFlag::RemoteMarketplace => self.remote_marketplace = enabled,
            ExperimentalFlag::Updates => self.updates = enabled,
            ExperimentalFlag::ExperimentalPlugins => self.experimental_plugins = enabled,
        }
        self
    }

    /// Whether plugin updates are checked and offered: both flags on, for the updates come from
    /// the sources. `updates` alone is Papote's own updates only.
    pub fn plugin_updates(self) -> bool {
        self.updates && self.remote_marketplace
    }
}

/// Where the engine reads the flags as they stand now, at each use, so a change in Settings
/// counts from the next step. The server's holder implements it; the core does no file IO.
pub trait FlagSource: Send + Sync {
    /// The flags now.
    fn flags(&self) -> ExperimentalFlags;
}

/// Fixed flags: the engine's default (the defaults, so experimental plugins off) and tests.
impl FlagSource for ExperimentalFlags {
    fn flags(&self) -> ExperimentalFlags {
        *self
    }
}

/// Reads the flags from the file's text; a sentence when it is not valid JSON or a value is not
/// a boolean.
pub fn parse(text: &str) -> Result<ExperimentalFlags, String> {
    // A file saved by a Windows editor may start with a byte order mark.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str(text).map_err(|e| format!("{FILE_NAME} could not be read: {e}"))
}

/// The file's text for `flags`.
pub fn to_text(flags: ExperimentalFlags) -> String {
    // Two bools always serialize; the fallback is never taken.
    serde_json::to_string_pretty(&flags).unwrap_or_else(|_| "{}".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_updates_is_on_by_default() {
        let flags = ExperimentalFlags::default();
        assert!(flags.updates && !flags.remote_marketplace && !flags.experimental_plugins);
        assert_eq!(parse("{}"), Ok(flags));
    }

    #[test]
    fn a_missing_updates_field_is_on_and_an_explicit_false_stays_off() {
        let flags = parse("{\"remoteMarketplace\":true}").unwrap();
        assert!(flags.updates && flags.remote_marketplace && !flags.experimental_plugins);
        let off = parse("{\"updates\":false}").unwrap();
        assert!(!off.updates);
        assert_eq!(parse(&to_text(off)), Ok(off));
    }

    #[test]
    fn the_file_round_trips_and_ignores_what_it_does_not_know() {
        let on = ExperimentalFlags::default().with(ExperimentalFlag::Updates, true);
        assert_eq!(parse(&to_text(on)), Ok(on));
        let newer = "\u{feff}{\"updates\":true,\"teleport\":true}";
        assert_eq!(parse(newer), Ok(on));
    }

    #[test]
    fn a_damaged_file_is_a_sentence() {
        assert!(parse("{\"updates\":\"yes\"}").is_err());
        assert!(parse("not json").is_err());
    }

    #[test]
    fn the_wire_names_are_camel_case() {
        let text = serde_json::to_string(&ExperimentalFlags::ALL_ON).unwrap();
        assert_eq!(
            text,
            r#"{"remoteMarketplace":true,"updates":true,"experimentalPlugins":true}"#
        );
        let flag: ExperimentalFlag = serde_json::from_str("\"experimentalPlugins\"").unwrap();
        assert_eq!(flag, ExperimentalFlag::ExperimentalPlugins);
        let flag: ExperimentalFlag = serde_json::from_str("\"remoteMarketplace\"").unwrap();
        assert_eq!(flag, ExperimentalFlag::RemoteMarketplace);
    }

    #[test]
    fn plugin_updates_need_both_flags() {
        let updates = ExperimentalFlags::default().with(ExperimentalFlag::Updates, true);
        assert!(!updates.plugin_updates());
        assert!(
            updates
                .with(ExperimentalFlag::RemoteMarketplace, true)
                .plugin_updates()
        );
        assert!(
            !ExperimentalFlags::ALL_ON
                .with(ExperimentalFlag::Updates, false)
                .plugin_updates()
        );
    }
}
