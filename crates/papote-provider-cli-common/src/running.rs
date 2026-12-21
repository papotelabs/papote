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

/// A segment's process while it has one, and whether its conversation was purged.
#[derive(Default)]
struct Slot {
    held: Option<Held>,
    /// Set by the purge: a process given after it is killed at once.
    ended: bool,
}

/// A segment's slot: its process is taken to be killed, by its segment or by the purge.
type Cell = Mutex<Slot>;

/// A registered segment: its conversation, its run (empty when unnamed) and its slot, held
/// weakly.
struct Entry {
    conversation: ConversationId,
    run: String,
    cell: Weak<Cell>,
}

/// Every live segment's process, by a key of its own.
pub struct Running {
    next: AtomicU64,
    segments: Mutex<HashMap<u64, Entry>>,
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
        self.add_run(conv, "")
    }

    /// Registers the segment `run` of `conv`, with no process yet ([`Tree::hold`]). Its files
    /// (`<run>.<extension>`) are then live ([`Self::owns_file`]).
    pub fn add_run(self: &Arc<Self>, conv: ConversationId, run: &str) -> Tree {
        let key = self.next.fetch_add(1, Ordering::Relaxed);
        let child = Arc::new(Mutex::new(Slot::default()));
        let entry = Entry {
            conversation: conv.clone(),
            run: run.to_owned(),
            cell: Arc::downgrade(&child),
        };
        lock(&self.segments).insert(key, entry);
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
            .filter(|e| e.conversation == *conv)
            .filter_map(|e| e.cell.upgrade())
            .collect();
        for cell in &cells {
            // Dropping a `Supervised` kills its tree; `ended` kills one still being started.
            let mut slot = lock(cell);
            slot.ended = true;
            drop(slot.held.take());
        }
        cells.len()
    }

    /// Whether the file `name` (`<run>.<extension>`) belongs to a segment registered now: a
    /// sweep of the segments' files leaves it alone.
    pub fn owns_file(&self, name: &str) -> bool {
        lock(&self.segments).values().any(|e| {
            !e.run.is_empty()
                && name
                    .strip_prefix(e.run.as_str())
                    .is_some_and(|rest| rest.starts_with('.'))
        })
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
    /// Gives the segment its process, registered as its conversation's. When the conversation
    /// was purged meanwhile, the process is killed at once instead.
    pub fn hold(&self, child: Supervised) {
        let mut slot = lock(&self.child);
        if slot.ended {
            return;
        }
        let owner = ProcessOwner::Conversation {
            id: self.conversation.clone(),
            workspace: None,
            title: None,
        };
        let registration = self.running.owners.register(child.id(), owner);
        slot.held = Some(Held {
            child,
            _owner: registration,
        });
    }

    /// Takes the process out, to kill it and wait for it; `None` once it was taken. Its row in
    /// the process owners goes with it.
    pub fn take(&self) -> Option<Supervised> {
        lock(&self.child).held.take().map(|held| held.child)
    }

    /// Kills the process tree now, if it is still held.
    pub fn kill(&self) {
        drop(self.take());
    }

    /// Whether the process is still held (not killed by the segment or the purge).
    pub fn holds(&self) -> bool {
        lock(&self.child).held.is_some()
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
