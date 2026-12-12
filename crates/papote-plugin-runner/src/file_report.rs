//! What the wrapped `wasi:filesystem` reports, and how often (wiki: Plugin sandbox ›
//! `wasi:filesystem`, "The wrapped host"). A plugin may open thousands of files in a second (a
//! `git status`, a search): one `activity` line per open would flood the channel to the core
//! and push everything else out of the Activity log. So file uses are **folded** per window of
//! [`WINDOW`]:
//!
//! - the first [`SINGLES`] distinct uses of a window **of each outcome** (allowed, refused) are
//!   reported at once, one line each, with the file's host path; a refusal therefore always
//!   gets through at once, however many allowed opens surround it;
//! - every further use of the window, repeats of a file already reported included, is counted
//!   per granted folder, access and outcome, and reported when the window closes as one line
//!   whose `target` is that folder's host path and `count` the number of uses.
//!
//! So a window sends at most `2 × SINGLES` lines plus one per folder, access and outcome used.
//! The window is closed by the runner's flush task ([`crate::broker::flush_files_every`]) and
//! when the runner ends. Only refusals the runner sees are reported: a path under no pre-open
//! name is refused by the component's own libc, which never asks the host.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use papote_core::plugin::activity::{ActivityOutcome, FileAccess};

/// How long a window of file uses lasts.
pub const WINDOW: Duration = Duration::from_secs(2);

/// Uses of each outcome reported one by one in a window; the rest are folded.
pub const SINGLES: usize = 8;

/// One file use the wrapper saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileUse {
    /// The file's host path, as shown.
    pub target: String,
    /// The granted folder it is under (its host path): the target of a folded report.
    pub folder: String,
    /// Read or write.
    pub access: FileAccess,
    /// Allowed or refused.
    pub outcome: ActivityOutcome,
    /// Why it was refused.
    pub reason: Option<String>,
    /// Refused because the folder is granted read-only: a grant would cure it.
    pub not_granted: bool,
}

/// One `activity` line to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileReport {
    /// A file's host path, or for a folded report the granted folder's.
    pub target: String,
    /// Read or write.
    pub access: FileAccess,
    /// Allowed or refused.
    pub outcome: ActivityOutcome,
    /// Why it was refused (for a folded report, the first reason of the window).
    pub reason: Option<String>,
    /// Uses it stands for.
    pub count: u64,
    /// For a use reported on its own: refused because a grant lacks it. Never set on a folded
    /// report (its target is a folder, not what was refused).
    pub not_granted: bool,
}

type Key = (String, FileAccess, ActivityOutcome);

/// The window under way.
#[derive(Debug, Default)]
pub struct Folding {
    singles: HashMap<ActivityOutcome, usize>,
    seen: HashSet<Key>,
    folded: HashMap<Key, (u64, Option<String>)>,
}

impl Folding {
    /// Takes one use: the report to send now, or `None` when it is folded into the window's.
    pub fn record(&mut self, used: FileUse) -> Option<FileReport> {
        let key = (used.target, used.access, used.outcome);
        let singles = self.singles.entry(used.outcome).or_default();
        if *singles < SINGLES && !self.seen.contains(&key) {
            *singles += 1;
            self.seen.insert(key.clone());
            return Some(FileReport {
                target: key.0,
                access: key.1,
                outcome: key.2,
                reason: used.reason,
                count: 1,
                not_granted: used.not_granted,
            });
        }
        let folded = self
            .folded
            .entry((used.folder, used.access, used.outcome))
            .or_insert((0, used.reason));
        folded.0 += 1;
        None
    }

    /// Closes the window: the folded reports, by folder, then access, then outcome.
    pub fn flush(&mut self) -> Vec<FileReport> {
        self.singles.clear();
        self.seen.clear();
        let mut reports: Vec<FileReport> = self
            .folded
            .drain()
            .map(|((target, access, outcome), (count, reason))| FileReport {
                target,
                access,
                outcome,
                reason,
                count,
                not_granted: false,
            })
            .collect();
        reports.sort_by(|a, b| {
            (&a.target, a.access as u8, a.outcome as u8).cmp(&(
                &b.target,
                b.access as u8,
                b.outcome as u8,
            ))
        });
        reports
    }
}

/// `path` (as the component wrote it, relative to a folder at `base` on the host) as a host
/// path, for display only: `.` and `..` resolved by the text, never on the disk, so that a
/// refused `../../x` shows where it pointed. An absolute or drive path replaces `base`, as it
/// would read.
pub fn host_path(base: &Path, path: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for part in base.join(path).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                // At the root (or a bare prefix), `..` stays there.
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn read(target: &str) -> FileUse {
        FileUse {
            target: target.into(),
            folder: "W".into(),
            access: FileAccess::Read,
            outcome: ActivityOutcome::Allowed,
            reason: None,
            not_granted: false,
        }
    }

    #[test]
    fn the_first_uses_go_at_once_and_the_rest_fold_per_folder() {
        let mut f = Folding::default();
        let sent: Vec<_> = (0..20)
            .filter_map(|i| f.record(read(&format!("W/{i}"))))
            .collect();
        assert_eq!(sent.len(), SINGLES);
        assert!(sent.iter().all(|r| r.count == 1));
        let folded = f.flush();
        assert_eq!(
            folded,
            vec![FileReport {
                target: "W".into(),
                access: FileAccess::Read,
                outcome: ActivityOutcome::Allowed,
                reason: None,
                count: 20 - SINGLES as u64,
                not_granted: false,
            }]
        );
        // A new window: singles again, nothing folded left.
        assert!(f.record(read("W/0")).is_some());
        assert!(f.flush().is_empty());
    }

    #[test]
    fn a_repeat_is_folded_and_refusals_have_their_own_singles() {
        let mut f = Folding::default();
        assert!(f.record(read("W/a")).is_some());
        assert!(f.record(read("W/a")).is_none(), "a repeat is folded");
        for i in 0..SINGLES {
            f.record(read(&format!("W/{i}")));
        }
        let refused = FileUse {
            access: FileAccess::Write,
            outcome: ActivityOutcome::Refused,
            reason: Some("read-only".into()),
            not_granted: true,
            ..read("W/x")
        };
        let sent = f.record(refused.clone()).unwrap();
        assert_eq!(sent.outcome, ActivityOutcome::Refused);
        assert!(
            sent.not_granted,
            "a single report says a grant would cure it"
        );
        assert_eq!(sent.reason.as_deref(), Some("read-only"));
        assert!(f.record(refused).is_none());
        let folded = f.flush();
        assert_eq!(folded.len(), 2, "{folded:?}");
        assert_eq!((folded[0].access, folded[0].count), (FileAccess::Read, 2));
        assert_eq!(
            (
                folded[1].outcome,
                folded[1].count,
                folded[1].reason.as_deref()
            ),
            (ActivityOutcome::Refused, 1, Some("read-only"))
        );
        assert!(
            !folded[1].not_granted,
            "a folded report names a folder, not what was refused"
        );
    }

    #[test]
    fn host_paths_resolve_dots_by_the_text() {
        let base = Path::new("/lab/ws");
        assert_eq!(host_path(base, "a/./b.txt"), Path::new("/lab/ws/a/b.txt"));
        assert_eq!(host_path(base, "a/../b.txt"), Path::new("/lab/ws/b.txt"));
        assert_eq!(
            host_path(base, "../outside.txt"),
            Path::new("/lab/outside.txt")
        );
        assert_eq!(host_path(base, "../../../../x"), Path::new("/x"));
        assert_eq!(host_path(base, ""), Path::new("/lab/ws"));
        assert_eq!(host_path(base, "."), Path::new("/lab/ws"));
    }

    #[cfg(windows)]
    #[test]
    fn host_paths_on_windows() {
        let base = Path::new(r"C:\lab\ws");
        assert_eq!(host_path(base, "a/b.txt"), Path::new(r"C:\lab\ws\a\b.txt"));
        assert_eq!(host_path(base, r"..\x"), Path::new(r"C:\lab\x"));
        assert_eq!(host_path(base, "D:/x"), Path::new(r"D:\x"));
    }
}
