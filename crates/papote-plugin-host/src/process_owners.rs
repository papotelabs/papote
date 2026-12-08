//! The host's side of the server's process owners ([`ProcessOwners`]): it registers each
//! plugin's process (a wasm plugin's runner, a native plugin's program) as that plugin's in its
//! workspace, and answers a native plugin's [`PROCESSES_OWNERS`] with what the server's reader
//! gives ([`ProcessOwnersNow`]), the Monitor plugin's way to name the processes it sees.

use crate::host::{Host, Inner};
use crate::requests::Answer;
use papote_core::process_owners::{
    OwnedProcess, ProcessOwner, ProcessOwners, ProcessOwnersAnswer, Registration,
};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, RwLock, Weak};

use crate::rpc_codes::REFUSED;

/// The rows [`PROCESSES_OWNERS`] answers now. The server's reads its registry and describes
/// each conversation's process (its title and workspace) from the store.
///
/// [`PROCESSES_OWNERS`]: papote_core::process_owners::PROCESSES_OWNERS
pub type ProcessOwnersNow =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Vec<OwnedProcess>> + Send>> + Send + Sync>;

/// The rows of `owners` as they are, described no further.
pub fn snapshot_of(owners: Arc<ProcessOwners>) -> ProcessOwnersNow {
    Arc::new(move || {
        let rows = owners.snapshot();
        Box::pin(async move { rows })
    })
}

/// Where the host registers its processes and reads the rows it answers.
pub(crate) struct OwnersSource {
    registry: Arc<ProcessOwners>,
    read: ProcessOwnersNow,
}

impl Default for OwnersSource {
    /// A host the server has not bound: it records nothing and answers no row.
    fn default() -> Self {
        let registry = ProcessOwners::detached();
        let read = snapshot_of(registry.clone());
        Self { registry, read }
    }
}

impl Host {
    /// Registers the plugins' processes in `registry`, the server's, and answers a native
    /// plugin's `processes.owners` with `read`. Applies to the processes started after it.
    pub fn set_process_owners(&self, registry: Arc<ProcessOwners>, read: ProcessOwnersNow) {
        let source = OwnersSource { registry, read };
        *self.inner.owners.write().unwrap_or_else(|p| p.into_inner()) = source;
    }
}

impl Inner {
    fn owners_source(&self) -> (Arc<ProcessOwners>, ProcessOwnersNow) {
        let source = self.owners.read().unwrap_or_else(|p| p.into_inner());
        (source.registry.clone(), source.read.clone())
    }

    /// Registers `pid` as `owner`'s until the registration is dropped.
    pub(crate) fn register_process(&self, pid: Option<u32>, owner: ProcessOwner) -> Registration {
        self.owners_source().0.register(pid, owner)
    }
}

/// What answers a native process's `processes.owners`; `-32001` once the host is gone.
pub(crate) fn owners_now(inner: Weak<Inner>) -> OwnersNow {
    Arc::new(move || {
        let read = inner.upgrade().map(|inner| inner.owners_source().1);
        Box::pin(async move {
            let Some(read) = read else {
                return Err((REFUSED, "the core is stopping".into()));
            };
            let answer = ProcessOwnersAnswer {
                processes: read().await,
            };
            serde_json::to_value(answer).map_err(|e| (REFUSED, e.to_string()))
        })
    })
}

/// Answers `processes.owners` for one process.
pub(crate) type OwnersNow =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Answer> + Send>> + Send + Sync>;

/// Where [`Inner`] keeps its [`OwnersSource`].
pub(crate) type Owners = RwLock<OwnersSource>;

#[cfg(test)]
#[path = "process_owners_tests.rs"]
mod tests;
