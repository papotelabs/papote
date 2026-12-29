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
    /// source, adding one, and the source checks that fetch their indexes. Installed plugins,
    /// local folders and plugin updates ([`Self::Updates`]) do not depend on it.
    RemoteMarketplace,
    /// Updates: Papote's own (the app's), and the installed plugins' updates, which their
    /// sources offer: while it is on the enabled sources are checked whatever
    /// [`Self::RemoteMarketplace`] says ([`ExperimentalFlags::reads_sources`]).
    Updates,
    /// Plugins whose manifest says `"experimental": true`: the Marketplace lists them, marked,
    /// only while this is on. A plugin already added to a workspace stays added and runs.
    ExperimentalPlugins,
    /// MCP servers: the links to outside MCP servers (Settings › MCP servers, `mcp.*`,
    /// `papote.link_mcp`, the tools lent as `<id>__<tool>`). While off the links stay saved,
    /// but none is connected to, none lends a tool, and none can be made or changed.
    McpServers,
    /// Connected accounts: signing in to outside services (Google, Microsoft, Meta) for plugins
    /// to use (Settings › Connected accounts, `accounts.*`). While off the accounts stay saved,
    /// but every `accounts.*` method is refused and no sign-in starts.
    ConnectedAccounts,
    /// The remote backend: the server in remote mode (a non-loopback listen address, a public
    /// origin, TLS, a proxy, the shell folder) and the app connecting to a remote server. While
    /// off the server refuses to start in remote mode and the app starts its local sidecar.
    /// Read at start: turning it off does not stop a server already running in remote mode.
    RemoteBackend,
}

impl ExperimentalFlag {
    /// Every flag, in the order Settings › Experimental lists them.
    pub const ALL: [ExperimentalFlag; 6] = [
        ExperimentalFlag::RemoteMarketplace,
        ExperimentalFlag::Updates,
        ExperimentalFlag::ExperimentalPlugins,
        ExperimentalFlag::McpServers,
        ExperimentalFlag::ConnectedAccounts,
        ExperimentalFlag::RemoteBackend,
    ];

    /// Its wire name (`mcpServers`), also its field in [`ExperimentalFlags`].
    pub fn as_str(self) -> &'static str {
        match self {
            ExperimentalFlag::RemoteMarketplace => "remoteMarketplace",
            ExperimentalFlag::Updates => "updates",
            ExperimentalFlag::ExperimentalPlugins => "experimentalPlugins",
            ExperimentalFlag::McpServers => "mcpServers",
            ExperimentalFlag::ConnectedAccounts => "connectedAccounts",
            ExperimentalFlag::RemoteBackend => "remoteBackend",
        }
    }

    /// The flag named `name` (`mcpServers`); `None` for another word.
    pub fn parse(name: &str) -> Option<ExperimentalFlag> {
        Self::ALL.into_iter().find(|f| f.as_str() == name)
    }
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
    /// [`ExperimentalFlag::McpServers`]. Optional in TypeScript, absent reading as off.
    #[ts(as = "Option<bool>", optional)]
    pub mcp_servers: bool,
    /// [`ExperimentalFlag::ConnectedAccounts`]. Optional in TypeScript, absent reading as off.
    #[ts(as = "Option<bool>", optional)]
    pub connected_accounts: bool,
    /// [`ExperimentalFlag::RemoteBackend`]. Optional in TypeScript, absent reading as off.
    #[ts(as = "Option<bool>", optional)]
    pub remote_backend: bool,
}

impl Default for ExperimentalFlags {
    /// `updates` on, so a fresh install checks for Papote's own updates; the rest off.
    fn default() -> Self {
        Self {
            remote_marketplace: false,
            updates: true,
            experimental_plugins: false,
            mcp_servers: false,
            connected_accounts: false,
            remote_backend: false,
        }
    }
}

impl ExperimentalFlags {
    /// Every flag on: what the features did before they were put behind flags.
    pub const ALL_ON: Self = Self {
        remote_marketplace: true,
        updates: true,
        experimental_plugins: true,
        mcp_servers: true,
        connected_accounts: true,
        remote_backend: true,
    };

    /// Whether `flag` is on.
    pub fn get(self, flag: ExperimentalFlag) -> bool {
        match flag {
            ExperimentalFlag::RemoteMarketplace => self.remote_marketplace,
            ExperimentalFlag::Updates => self.updates,
            ExperimentalFlag::ExperimentalPlugins => self.experimental_plugins,
            ExperimentalFlag::McpServers => self.mcp_servers,
            ExperimentalFlag::ConnectedAccounts => self.connected_accounts,
            ExperimentalFlag::RemoteBackend => self.remote_backend,
        }
    }

    /// These flags with `flag` set to `enabled`.
    pub fn with(mut self, flag: ExperimentalFlag, enabled: bool) -> Self {
        match flag {
            ExperimentalFlag::RemoteMarketplace => self.remote_marketplace = enabled,
            ExperimentalFlag::Updates => self.updates = enabled,
            ExperimentalFlag::ExperimentalPlugins => self.experimental_plugins = enabled,
            ExperimentalFlag::McpServers => self.mcp_servers = enabled,
            ExperimentalFlag::ConnectedAccounts => self.connected_accounts = enabled,
            ExperimentalFlag::RemoteBackend => self.remote_backend = enabled,
        }
        self
    }

    /// Whether plugin updates are checked and offered: `updates` on, whatever
    /// `remoteMarketplace` says (browsing and installing other plugins stays behind it).
    pub fn plugin_updates(self) -> bool {
        self.updates
    }

    /// Whether the enabled sources are checked over the network (at start, daily, Check now):
    /// for the remote Marketplace's listings, or for plugin updates.
    pub fn reads_sources(self) -> bool {
        self.remote_marketplace || self.plugin_updates()
    }
}

/// Where the engine reads the flags as they stand now, at each use, so a change in Settings
/// counts from the next step. The server's holder implements it; the core does no file IO.
pub trait FlagSource: Send + Sync {
    /// The flags now.
    fn flags(&self) -> ExperimentalFlags;
}

/// Fixed flags: the engine's default (the defaults, so experimental plugins and MCP servers
/// off) and tests.
impl FlagSource for ExperimentalFlags {
    fn flags(&self) -> ExperimentalFlags {
        *self
    }
}

/// Reads the flags from the file's text; a sentence when it is not valid JSON or a value is not
/// a boolean.
pub fn parse(text: &str) -> Result<ExperimentalFlags, String> {
    let text = crate::text_file::without_bom(text);
    serde_json::from_str(text).map_err(|e| format!("{FILE_NAME} could not be read: {e}"))
}

/// The file's text for `flags`.
pub fn to_text(flags: ExperimentalFlags) -> String {
    // Bools always serialize; the fallback is never taken.
    serde_json::to_string_pretty(&flags).unwrap_or_else(|_| "{}".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_updates_is_on_by_default() {
        let flags = ExperimentalFlags::default();
        assert!(flags.updates && !flags.remote_marketplace && !flags.experimental_plugins);
        assert!(!flags.mcp_servers);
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
            r#"{"remoteMarketplace":true,"updates":true,"experimentalPlugins":true,"mcpServers":true,"connectedAccounts":true,"remoteBackend":true}"#
        );
        let flag: ExperimentalFlag = serde_json::from_str("\"remoteBackend\"").unwrap();
        assert_eq!(flag, ExperimentalFlag::RemoteBackend);
        assert!(!ExperimentalFlags::default().remote_backend);
        assert!(parse("{\"remoteBackend\":true}").unwrap().remote_backend);
        let flag: ExperimentalFlag = serde_json::from_str("\"mcpServers\"").unwrap();
        assert_eq!(flag, ExperimentalFlag::McpServers);
        let on = ExperimentalFlags::default().with(flag, true);
        assert!(on.mcp_servers && on.get(flag));
        assert_eq!(parse(&to_text(on)), Ok(on));
        let flag: ExperimentalFlag = serde_json::from_str("\"experimentalPlugins\"").unwrap();
        assert_eq!(flag, ExperimentalFlag::ExperimentalPlugins);
        let flag: ExperimentalFlag = serde_json::from_str("\"remoteMarketplace\"").unwrap();
        assert_eq!(flag, ExperimentalFlag::RemoteMarketplace);
        // The names written by hand are serde's, and every flag has one.
        for flag in ExperimentalFlag::ALL {
            assert_eq!(serde_json::to_value(flag).unwrap(), flag.as_str());
            assert_eq!(ExperimentalFlag::parse(flag.as_str()), Some(flag));
        }
        assert_eq!(ExperimentalFlag::parse("teleport"), None);
    }

    #[test]
    fn plugin_updates_need_only_the_updates_flag() {
        let updates = ExperimentalFlags::default().with(ExperimentalFlag::Updates, true);
        assert!(!updates.remote_marketplace);
        assert!(updates.plugin_updates() && updates.reads_sources());
        let remote_only = ExperimentalFlags::ALL_ON.with(ExperimentalFlag::Updates, false);
        assert!(!remote_only.plugin_updates() && remote_only.reads_sources());
        let none = updates.with(ExperimentalFlag::Updates, false);
        assert!(!none.plugin_updates() && !none.reads_sources());
    }
}
