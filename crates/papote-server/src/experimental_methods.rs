//! `experimental.get` and `experimental.set`: the experimental flags (Settings › Experimental,
//! [`papote_core::experimental`]). Papote-wide for this computer: no workspace.
//!
//! A change is written before it is answered, then every window hears `experimental.changed`
//! with the whole [`ExperimentalFlags`], the window that made it included. A disk failure is
//! `-32603`, and nothing changed.
//!
//! **What a change starts or stops** ([`App::experimental_changed`]):
//! - `remoteMarketplace` on: the source checks run as at the server's start (a first check when
//!   `checkAtStart`, then daily); off: the schedule stops ([`crate::source_checks`]).
//! - Plugin updates (`updates` and `remoteMarketplace` both on) changing either way: the offers
//!   are worked out again, so every window hears `plugin.updatesChanged` (none while off).
//!   `updates` turned on with the marketplace already on also checks the sources, as at start.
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
        let (before, after) = self
            .experimental
            .set(p.flag, p.enabled)
            .await
            .map_err(|e| RpcError::new(codes::INTERNAL, e))?;
        if before != after {
            self.hub.experimental_changed(&after);
            self.experimental_changed(before, after);
        }
        to_json(after)
    }

    /// Starts or stops what the change of flags governs (see the module).
    fn experimental_changed(&self, before: ExperimentalFlags, after: ExperimentalFlags) {
        let Some(sources) = self.sources.clone() else {
            return;
        };
        if before.plugin_updates() == after.plugin_updates() {
            return;
        }
        // Turning the marketplace on runs the start check in its schedule; only `updates`
        // turned on under a marketplace already on checks here.
        let check = after.plugin_updates() && before.remote_marketplace;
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
