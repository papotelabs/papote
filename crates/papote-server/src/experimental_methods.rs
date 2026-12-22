//! `experimental.get` and `experimental.set`: the experimental flags (Settings › Experimental,
//! [`papote_core::experimental`]). Papote-wide for this computer: no workspace.
//!
//! A change is written before it is answered, then every window hears `experimental.changed`
//! with the whole [`ExperimentalFlags`], the window that made it included. A disk failure is
//! `-32603`, and nothing changed.
//!
//! **What a change starts or stops** ([`App::experimental_changed`]):
//! - `remoteMarketplace` or `updates` on, from both off: the source checks run as at the
//!   server's start (a first check when `checkAtStart`, then daily); both off: the schedule
//!   stops ([`crate::source_checks`]).
//! - Plugin updates (`updates`, whatever `remoteMarketplace` says) changing either way: the
//!   offers are worked out again, so every window hears `plugin.updatesChanged` (none while
//!   off). `updates` turned on with the marketplace already on also checks the sources, as at
//!   start.
//! - `mcpServers` off: every saved MCP link is disconnected (its session and sign-in end); the
//!   links stay saved, on where they were. While it is off no turn is lent a link's tool,
//!   `papote.link_mcp` is refused (the engine reads the flag at each use) and every `mcp.*`
//!   method but `mcp.list` answers `-32008` ([`crate::mcp_methods`]). On: nothing connects at
//!   once; as after a start of the server, each link is connected to again at its first use (a
//!   turn's start in a workspace it is on in, the settings page's **Test**).
//! - `connectedAccounts` off: every sign-in waiting for the browser ends, saving nothing; the
//!   accounts stay saved and every `accounts.*` method answers `-32008`
//!   ([`crate::account_methods`]).
//!
//! **The gate** ([`feature_disabled`]): a method of a feature that is off answers `-32008`
//! with [`FeatureDisabledData`], or an empty answer where that reads naturally (listed in each
//! module). The source methods are gated by source instead: folder-backed sources (local
//! folders, offline exports) stay usable while `remoteMarketplace` is off
//! ([`crate::source_gate`]).

use crate::error_data::{FeatureDisabledData, data};
use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::experimental::{ExperimentalFlag, ExperimentalFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `experimental.get` params: none. Answers [`ExperimentalFlags`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ExperimentalGetParams {}

/// `experimental.set` params: turn one flag on or off. Answers the [`ExperimentalFlags`] after
/// the change.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ExperimentalSetParams {
    /// The flag.
    pub flag: ExperimentalFlag,
    /// On or off.
    pub enabled: bool,
}

/// The `-32008` error for `flag`.
pub(crate) fn feature_disabled(flag: ExperimentalFlag) -> RpcError {
    let name = match flag {
        ExperimentalFlag::RemoteMarketplace => "the remote Marketplace",
        ExperimentalFlag::Updates => "updates",
        ExperimentalFlag::ExperimentalPlugins => "experimental plugins",
        ExperimentalFlag::McpServers => "MCP servers",
        ExperimentalFlag::ConnectedAccounts => "connected accounts",
        ExperimentalFlag::RemoteBackend => "the remote backend",
    };
    RpcError {
        code: codes::FEATURE_DISABLED,
        message: format!("{name} is an experimental feature, off in Settings › Experimental"),
        data: data(&FeatureDisabledData { flag }),
    }
}

impl App {
    /// `experimental.*` methods; `None` for another method.
    pub(crate) async fn call_experimental_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        let result = match method {
            "experimental.get" => self.experimental_get(params),
            "experimental.set" => self.experimental_set(params).await,
            _ => return None,
        };
        Some(result)
    }

    fn experimental_get(&self, params: Value) -> Result<Value, RpcError> {
        let _: ExperimentalGetParams = parse_params(params)?;
        to_json(self.experimental.now())
    }

    async fn experimental_set(&self, params: Value) -> Result<Value, RpcError> {
        let p: ExperimentalSetParams = parse_params(params)?;
        to_json(self.set_experimental_flag(p.flag, p.enabled).await?)
    }

    /// Sets one flag, for `experimental.set` and the agents' `papote.set_global_settings`
    /// ([`crate::global_settings`]) alike: saved, told to every window, and what it governs
    /// started or stopped (see the module). Answers the flags after the change.
    pub(crate) async fn set_experimental_flag(
        &self,
        flag: ExperimentalFlag,
        enabled: bool,
    ) -> Result<ExperimentalFlags, RpcError> {
        // The effects run under the save's hold, in the order the changes were saved: run
        // after it, a change overlapping another could close the MCP registry after the
        // other opened it, and leave it closed with the flag on.
        self.experimental
            .set_then(flag, enabled, |before, after| {
                if before != after {
                    self.hub.experimental_changed(&after);
                    self.experimental_changed(before, after);
                }
                after
            })
            .await
            .map_err(|e| RpcError::new(codes::INTERNAL, e))
    }

    /// Starts or stops what the change of flags governs (see the module).
    fn experimental_changed(&self, before: ExperimentalFlags, after: ExperimentalFlags) {
        if before.mcp_servers && !after.mcp_servers {
            self.disconnect_links();
        }
        if !before.mcp_servers && after.mcp_servers {
            self.links.admin.reopen();
        }
        if before.connected_accounts && !after.connected_accounts {
            self.accounts.stop_all();
        }
        self.plugin_updates_changed(before, after);
    }

    /// MCP servers turned off: the registry is closed at once (no refresh or call admitted
    /// before reaches a server again), then every saved link's session and sign-in ends, in
    /// the background (a session's end is a request to its server), unless they were turned on
    /// again before the sweep ran. Nothing saved changes. Turning them on opens the registry
    /// and starts nothing: as after a start of the server, each link is connected to again at
    /// its first use.
    fn disconnect_links(&self) {
        let admin = self.links.admin.clone();
        let closed = admin.close();
        tokio::spawn(async move {
            if let Err(e) = admin.disconnect_all(closed).await {
                eprintln!("papote-server: the MCP links were not disconnected: {e}");
            }
        });
    }

    /// Plugin updates turned on or off: the offers are worked out again (see the module).
    fn plugin_updates_changed(&self, before: ExperimentalFlags, after: ExperimentalFlags) {
        let Some(sources) = self.sources.clone() else {
            return;
        };
        if before.plugin_updates() == after.plugin_updates() {
            return;
        }
        // Sources not read before: the schedule runs the start check as they start being read
        // ([`crate::source_checks`]); only `updates` turned on under a marketplace already on
        // checks here.
        let check = after.plugin_updates() && before.reads_sources();
        let job = self.check_job(&sources);
        let installed = self.installed.clone();
        let hub = self.hub.clone();
        tokio::spawn(async move {
            let at_start = job.settings().await.is_some_and(|s| s.check_at_start);
            match check && at_start {
                // The check works the offers out again when it ends.
                true => job.run(None).await,
                false => {
                    crate::updates_methods::announce_updates(&sources, installed.as_ref(), &hub)
                        .await
                }
            }
        });
    }
}
