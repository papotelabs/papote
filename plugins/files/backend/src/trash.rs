//! The system trash, as Files uses it (decisions 8 and 28 of the Files plugin): the host
//! interface `papote:trash` behind a trait, so the handlers are tested natively, and the tokens
//! of the deletes that can still be undone.
//!
//! The host keeps an undo copy for 10 minutes (and up to 256 MB); the token it answers stands for
//! that copy. Files keeps what the toast needs to say about it: the path and whether it was a
//! folder.

use std::collections::VecDeque;

/// Why `restore` failed, as far as Files tells the cases apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreError {
    /// Something is at the original place now: nothing was restored.
    Exists,
    /// The host no longer holds the copy (unknown or expired token).
    Gone,
    /// Anything else, as a sentence for the person.
    Other(String),
}

/// What the host's trash does. `Err` is a sentence for the person.
pub trait Trash {
    /// Moves the file or folder at `guest` (its path inside the component, `/workspace/a.rs`) to
    /// the system trash. Answers the token to undo it with, or none when no undo copy was kept
    /// (the item is over the host's size cap).
    fn trash(&mut self, guest: &str) -> Result<Option<String>, String>;

    /// Puts the item of `token` back at its place.
    fn restore(&mut self, token: &str) -> Result<(), RestoreError>;
}

/// No trash: every delete is refused, nothing is deleted (a native test that gives none).
pub struct NoTrash;

impl Trash for NoTrash {
    fn trash(&mut self, _: &str) -> Result<Option<String>, String> {
        Err("there is no trash here: nothing was deleted".into())
    }

    fn restore(&mut self, _: &str) -> Result<(), RestoreError> {
        Err(RestoreError::Gone)
    }
}

/// The most deletes remembered: the host forgets them after 10 minutes anyway.
const REMEMBERED: usize = 64;

/// The deletes that can still be undone: token to path.
#[derive(Debug, Default)]
pub struct Undos {
    list: VecDeque<Undo>,
}

/// One delete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undo {
    pub token: String,
    /// Relative to the workspace.
    pub path: String,
    pub dir: bool,
}

impl Undos {
    /// Remembers a delete, the oldest forgotten past the limit.
    pub fn remember(&mut self, token: String, path: String, dir: bool) {
        self.list.retain(|u| u.token != token);
        if self.list.len() == REMEMBERED {
            self.list.pop_front();
        }
        self.list.push_back(Undo { token, path, dir });
    }

    /// What `token` deleted.
    pub fn get(&self, token: &str) -> Option<&Undo> {
        self.list.iter().find(|u| u.token == token)
    }

    /// Forgets `token`.
    pub fn forget(&mut self, token: &str) {
        self.list.retain(|u| u.token != token);
    }
}
