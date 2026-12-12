//! Who owns each process Papote starts: the conversation whose `claude` it is, the plugin whose
//! runner, the terminal session whose shell. The adapters that spawn (through `papote-process`)
//! register each child here, keeping the [`Registration`] with the thing that owns the process,
//! and a power plugin's backend reads the rows with [`PROCESSES_OWNERS`] (the Monitor plugin
//! names its processes with them).
//!
//! Plain data: the adapters give the pid, the registry stamps the time from its [`Clock`].
//!
//! **A row is only meaningful while its pid is a descendant of the server.** The registry drops
//! a row when its guard is dropped, which the owner does once its process is killed or has
//! exited; between the child's death and that drop, the OS may give the pid to another process.
//! A reader joins the rows by pid against the live process tree under `papote-server` and
//! ignores a row whose pid is not in it.

use crate::ids::{ConversationId, TerminalSessionId, WorkspaceSlug};
use crate::plugin::names::PluginId;
use crate::time::{Clock, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use ts_rs::TS;

/// The request a native plugin's backend sends the core for the owners of Papote's processes:
/// no params, result a [`ProcessOwnersAnswer`]. Answered to native (power) plugins only; a wasm
/// plugin's runner is answered `-32601`.
pub const PROCESSES_OWNERS: &str = "processes.owners";

/// What a process was started for. Serialised with a `kind` tag (`"conversation"`,
/// `"server-child"`), its other fields beside it; a field not known is `null`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[ts(export)]
pub enum ProcessOwner {
    /// A segment's `claude` of this conversation (the Claude Code provider).
    Conversation {
        /// The conversation.
        id: ConversationId,
        /// Its workspace; the provider does not know it, the server's answer fills it.
        workspace: Option<WorkspaceSlug>,
        /// Its title now; filled by the server's answer, never by a writer.
        title: Option<String>,
    },
    /// The process of a plugin's backend: a wasm plugin's `papote-plugin-runner`, or a
    /// native plugin's own program. One per plugin per workspace.
    Plugin {
        /// The plugin.
        id: PluginId,
        /// The workspace it runs for.
        workspace: Option<WorkspaceSlug>,
    },
    /// The Browser plugin's engine: the one headless Chromium of the server.
    Browser,
    /// The program of a core terminal session (the Terminal plugin's shells).
    Terminal {
        /// The session.
        session: TerminalSessionId,
        /// The conversation of the agent that opened it; `null` when the person did.
        conversation: Option<ConversationId>,
        /// The workspace it belongs to.
        workspace: Option<WorkspaceSlug>,
    },
    /// The `claude` of Claude Code's own compaction of this conversation's session.
    Compaction {
        /// The conversation.
        conversation: ConversationId,
        /// Its workspace; filled by the server's answer.
        workspace: Option<WorkspaceSlug>,
        /// Its title now; filled by the server's answer.
        title: Option<String>,
    },
    /// A child of the server with no better owner.
    ServerChild,
}

impl ProcessOwner {
    /// The conversation the process is for, when it is a conversation's (`claude`, a
    /// compaction): the one whose title and workspace the server's answer fills.
    pub fn conversation(&self) -> Option<&ConversationId> {
        match self {
            Self::Conversation { id, .. } => Some(id),
            Self::Compaction { conversation, .. } => Some(conversation),
            _ => None,
        }
    }

    /// Sets the conversation's `workspace` and `title` on an owner that has them
    /// ([`ProcessOwner::conversation`]); others are left as they are.
    pub fn describe(&mut self, slug: Option<WorkspaceSlug>, name: Option<String>) {
        if let Self::Conversation {
            workspace, title, ..
        }
        | Self::Compaction {
            workspace, title, ..
        } = self
        {
            *workspace = slug;
            *title = name;
        }
    }
}

/// One process and its owner, from its registration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OwnedProcess {
    /// The OS process id of the process Papote started (the tree's root: what it starts in
    /// turn is its descendant, and the reader counts it as the same owner's).
    pub pid: u32,
    /// What it was started for.
    pub owner: ProcessOwner,
    /// When it was registered, just after its spawn.
    pub since: Timestamp,
}

/// The answer of [`PROCESSES_OWNERS`]: every process registered now, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProcessOwnersAnswer {
    /// The rows; at most one per pid.
    pub processes: Vec<OwnedProcess>,
}

/// The registry of the processes running now and their owners. One per server, shared by
/// every adapter that spawns; a writer not handed one gets a [`ProcessOwners::detached`] one.
pub struct ProcessOwners {
    /// `None`: the registry records nothing ([`ProcessOwners::detached`]).
    clock: Option<Arc<dyn Clock>>,
    next: AtomicU64,
    /// By registration order, so a snapshot is oldest first.
    rows: Mutex<BTreeMap<u64, OwnedProcess>>,
}

impl fmt::Debug for ProcessOwners {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProcessOwners")
            .field("recording", &self.clock.is_some())
            .field("rows", &self.lock().len())
            .finish()
    }
}

impl ProcessOwners {
    /// A registry that stamps each row with `clock`'s time.
    pub fn new(clock: Arc<dyn Clock>) -> Arc<Self> {
        Arc::new(Self {
            clock: Some(clock),
            next: AtomicU64::new(0),
            rows: Mutex::default(),
        })
    }

    /// A registry that records nothing: what a writer uses when the server handed it none
    /// (its tests, a tool built without a server). Its snapshot is always empty.
    pub fn detached() -> Arc<Self> {
        Arc::new(Self {
            clock: None,
            next: AtomicU64::new(0),
            rows: Mutex::default(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<u64, OwnedProcess>> {
        self.rows.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Records that `pid` runs for `owner` until the returned guard is dropped. A `None` pid
    /// (the child had already ended when asked) records nothing, and neither does a detached
    /// registry; the guard is then empty.
    pub fn register(self: &Arc<Self>, pid: Option<u32>, owner: ProcessOwner) -> Registration {
        let (Some(pid), Some(clock)) = (pid, &self.clock) else {
            return Registration::empty();
        };
        let key = self.next.fetch_add(1, Ordering::Relaxed);
        let row = OwnedProcess {
            pid,
            owner,
            since: clock.now(),
        };
        self.lock().insert(key, row);
        Registration {
            owners: Arc::downgrade(self),
            key: Some(key),
        }
    }

    /// The processes registered now, oldest first. When two live rows share a pid (the OS
    /// reused it before the older guard was dropped), only the newer is given.
    pub fn snapshot(&self) -> Vec<OwnedProcess> {
        let rows = self.lock();
        let mut newest: BTreeMap<u32, u64> = BTreeMap::new();
        for (key, row) in rows.iter() {
            newest.insert(row.pid, *key);
        }
        rows.iter()
            .filter(|(key, row)| newest.get(&row.pid) == Some(key))
            .map(|(_, row)| row.clone())
            .collect()
    }
}

/// A process's row in [`ProcessOwners`], removed when this is dropped: kept with what owns the
/// process (its segment, its engine, its supervisor task), so a path that ends early or panics
/// leaves no row behind.
#[must_use = "dropping the registration removes the row at once"]
pub struct Registration {
    owners: Weak<ProcessOwners>,
    key: Option<u64>,
}

impl Registration {
    /// A registration of nothing.
    pub fn empty() -> Self {
        Self {
            owners: Weak::new(),
            key: None,
        }
    }
}

impl fmt::Debug for Registration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registration")
            .field("key", &self.key)
            .finish()
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        if let (Some(key), Some(owners)) = (self.key, self.owners.upgrade()) {
            owners.lock().remove(&key);
        }
    }
}

#[cfg(test)]
#[path = "process_owners_tests.rs"]
mod tests;
