//! The kind of code a grant was given to ([`PluginGrant::backend`], `component_sha256`,
//! `power`), and whether a manifest's backend may start under it ([`PluginGrant::allows`]).
//! A child of [`super`].

use super::PluginGrant;
use crate::plugin::manifest::BackendKind;

/// Why a grant does not allow its plugin to start as its manifest stands now.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackendChanged {
    /// The manifest's kind is not the one recorded when the plugin was added.
    #[error(
        "its backend changed from {} to {} since it was added: remove it from this \
         workspace and add it again to grant the new kind",
        .recorded.as_str(), .now.as_str()
    )]
    Kind {
        /// The kind recorded in the grant.
        recorded: BackendKind,
        /// The kind the manifest says now.
        now: BackendKind,
    },
    /// The manifest has a backend now and the grant records none: the plugin was added
    /// without one, so nothing the person granted was given to that code.
    #[error(
        "it has a backend now and was added without one, so its permissions here were not \
         given to that code: remove it from this workspace and add it again to grant them to it"
    )]
    NoComponent,
    /// A native backend, which runs as the person with no sandbox, and the grant does not
    /// record a power plugin.
    #[error(
        "a native backend runs without a sandbox and only a power plugin may have one, and it \
         was added without the power grant: remove it from this workspace and add it again to \
         grant it"
    )]
    NotPower,
}

impl PluginGrant {
    /// Whether this grant allows starting its plugin as `now`, the kind its manifest says
    /// today: only the kind recorded, as `wasm` only with a component hash recorded, and as
    /// `native` only with `power` recorded. A grant given to a plugin without a backend
    /// ([`PluginGrant::added_without_backend`]) allows none.
    pub fn allows(&self, now: BackendKind) -> Result<(), BackendChanged> {
        if self.backend != now {
            return Err(BackendChanged::Kind {
                recorded: self.backend,
                now,
            });
        }
        if self.added_without_backend() {
            return Err(BackendChanged::NoComponent);
        }
        if now == BackendKind::Native && !self.power {
            return Err(BackendChanged::NotPower);
        }
        Ok(())
    }

    /// Whether this grant was given to a plugin without a backend: recorded `wasm` with no
    /// component digest. Since grants were first kept, adding a wasm plugin has always
    /// recorded its component's digest (an unreadable one refuses the add), so such a grant,
    /// whether it pins updates or not, never had a backend. Nothing Papote does records a
    /// digest in it ([`super::super::gateway::PluginGateway::record_new_files`]): a backend
    /// the plugin gains later runs only once the person adds it again.
    pub fn added_without_backend(&self) -> bool {
        self.backend == BackendKind::Wasm && self.component_sha256.is_none()
    }
}
