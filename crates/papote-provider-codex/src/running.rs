//! The segments running now, by conversation, so a purged conversation's `codex` cannot
//! outlive it ([`crate::CodexProvider`]'s `forget_conversation`). The registry holds each
//! segment's process weakly: the [`Tree`] in the segment owns it, and dropping the tree (with
//! its segment) kills the process and removes the entry. Each process held is also registered
//! in the server's [`ProcessOwners`] as its conversation's, for the Monitor plugin.

use papote_core::ids::ConversationId;
use papote_core::process_owners::{ProcessOwner, ProcessOwners, Registration};
use papote_process::Supervised;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

/// A segment's process and its row in [`ProcessOwners`], dropped together: dropping the
/// process kills its tree.
struct Held {
    _child: Supervised,
    _owner: Registration,
}

/// A segment's process, while it has one.
type Cell = Mutex<Option<Held>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Every live segment's process, by a key of its own.
pub(crate) struct Running {
    next: AtomicU64,
    segments: Mutex<HashMap<u64, (ConversationId, Weak<Cell>)>>,
    owners: Arc<ProcessOwners>,
}

/// One segment's process, registered while it lives.
pub(crate) struct Tree {
    running: Arc<Running>,
    key: u64,
    conversation: ConversationId,
    child: Arc<Cell>,
}

impl Running {
    /// No segment yet; each process held is registered in `owners`.
    pub(crate) fn new(owners: Arc<ProcessOwners>) -> Self {
        Self {
            next: AtomicU64::new(0),
            segments: Mutex::default(),
            owners,
        }
    }

    /// Registers a segment of `conv`, with no process yet ([`Tree::hold`]).
    pub(crate) fn add(self: &Arc<Self>, conv: ConversationId) -> Tree {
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
    pub(crate) fn end_conversation(&self, conv: &ConversationId) -> usize {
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
}

impl Tree {
    /// Gives the segment its process, registered as its conversation's.
    pub(crate) fn hold(&self, child: Supervised) {
        let owner = ProcessOwner::Conversation {
            id: self.conversation.clone(),
            workspace: None,
            title: None,
        };
        let registration = self.running.owners.register(child.id(), owner);
        *lock(&self.child) = Some(Held {
            _child: child,
            _owner: registration,
        });
    }

    /// Whether the process is still held (not killed yet).
    #[cfg(test)]
    pub(crate) fn holds(&self) -> bool {
        lock(&self.child).is_some()
    }

    /// Kills the process tree now, if it is still held.
    pub(crate) fn kill(&self) {
        drop(lock(&self.child).take());
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        self.kill();
        lock(&self.running.segments).remove(&self.key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ending_a_conversation_kills_its_segments_process() {
        let owners = ProcessOwners::new(Arc::new(papote_core::fakes::FakeClock::default()));
        let running = Arc::new(Running::new(owners.clone()));
        let conv = ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap();
        let spec = if cfg!(windows) {
            papote_process::Spec::new("cmd").args(["/D", "/C", "ping -n 60 127.0.0.1 > NUL"])
        } else {
            papote_process::Spec::new("sh").args(["-c", "sleep 60"])
        };
        let tree = running.add(conv.clone());
        tree.hold(papote_process::spawn(&spec).unwrap());
        assert_eq!(owners.snapshot().len(), 1);
        assert_eq!(running.end_conversation(&conv), 1);
        assert!(!tree.holds());
        assert!(owners.snapshot().is_empty());
        drop(tree);
        assert!(lock(&running.segments).is_empty());
    }
}
