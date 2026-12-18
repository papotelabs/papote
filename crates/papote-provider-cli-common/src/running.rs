//! The segments running now, by conversation, so a purged conversation's CLI cannot outlive it.
//! The registry holds each segment's process weakly: the [`Tree`] in the segment owns it, and
//! dropping the tree (with its segment) kills the process and removes the entry, so the
//! registry grows with the segments running now and no further.
//!
//! Each process held is also registered in the server's [`ProcessOwners`] as its
//! conversation's, its row removed as the process is taken out to be killed.

use crate::lock;
use papote_core::ids::ConversationId;
use papote_core::process_owners::{ProcessOwner, ProcessOwners, Registration};
use papote_process::Supervised;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

/// A segment's process and its row in [`ProcessOwners`], dropped together.
struct Held {
    child: Supervised,
    _owner: Registration,
}

/// A segment's process, while it has one: taken to be killed, by its segment or by the purge.
type Cell = Mutex<Option<Held>>;

/// Every live segment's process, by a key of its own.
pub struct Running {
    next: AtomicU64,
    segments: Mutex<HashMap<u64, (ConversationId, Weak<Cell>)>>,
    /// Where each process held is registered as its conversation's.
    owners: Arc<ProcessOwners>,
}

/// One segment's process, registered while it lives.
pub struct Tree {
    running: Arc<Running>,
    key: u64,
    conversation: ConversationId,
    child: Arc<Cell>,
}

impl Running {
    /// No segment yet; each process held is registered in `owners`.
    pub fn new(owners: Arc<ProcessOwners>) -> Self {
        Self {
            next: AtomicU64::new(0),
            segments: Mutex::default(),
            owners,
        }
    }

    /// Registers a segment of `conv`, with no process yet ([`Tree::hold`]).
    pub fn add(self: &Arc<Self>, conv: ConversationId) -> Tree {
        let key = self.next.fetch_add(1, Ordering::Relaxed);
        let child = Arc::new(Mutex::new(None));
        lock(&self.segments).insert(key, (conv.clone(), Arc::downgrade(&child)));
        Tree {
            running: self.clone(),
            key,
            conversation: conv,
            child,
        }
    }

    /// Kills the process of every segment of `conv` running now; returns how many there were.
    /// Their segments then read the end of the CLI's output and fail.
    pub fn end_conversation(&self, conv: &ConversationId) -> usize {
        let cells: Vec<Arc<Cell>> = lock(&self.segments)
            .values()
            .filter(|(c, _)| c == conv)
            .filter_map(|(_, cell)| cell.upgrade())
            .collect();
        for cell in &cells {
            // Dropping a `Supervised` kills its tree.
            drop(lock(cell).take());
        }
        cells.len()
    }

    /// The segments registered now.
    pub fn count(&self) -> usize {
        lock(&self.segments).len()
    }
}

impl Default for Running {
    /// A registry whose processes are recorded in no [`ProcessOwners`] anyone reads.
    fn default() -> Self {
        Self::new(ProcessOwners::detached())
    }
}

impl Tree {
    /// Gives the segment its process, registered as its conversation's.
    pub fn hold(&self, child: Supervised) {
        let owner = ProcessOwner::Conversation {
            id: self.conversation.clone(),
            workspace: None,
            title: None,
        };
        let registration = self.running.owners.register(child.id(), owner);
        *lock(&self.child) = Some(Held {
            child,
            _owner: registration,
        });
    }

    /// Takes the process out, to kill it and wait for it; `None` once it was taken. Its row in
    /// the process owners goes with it.
    pub fn take(&self) -> Option<Supervised> {
        lock(&self.child).take().map(|held| held.child)
    }

    /// Kills the process tree now, if it is still held.
    pub fn kill(&self) {
        drop(self.take());
    }

    /// Whether the process is still held (not killed by the segment or the purge).
    pub fn holds(&self) -> bool {
        lock(&self.child).is_some()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        self.kill();
        lock(&self.running.segments).remove(&self.key);
    }
}

#[cfg(test)]
#[path = "running_tests.rs"]
mod tests;
