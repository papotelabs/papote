//! Claude Code's temporary folder, one per conversation under Papote's data folder, so what it
//! keeps there (a copy of every image sent with `--input-format stream-json`, under
//! `claude/<hash>/<session>/images/`) is purged with the conversation.
//!
//! `claude` 2.1.319 takes its temporary root from `CLAUDE_CODE_TMPDIR`, else `os.tmpdir()`
//! (`TEMP`/`TMP`), and works in `<root>/claude/`; checked on the real CLI on 2026-11-19. Only
//! what Claude Code writes through that root moves: `TEMP` and `TMP` are left alone, so the
//! processes it starts keep the person's.
//!
//! Layout: `<data dir>/claude-code/tmp/<conversation id>/`. A removal that fails (a file a
//! process still holds) is logged and left to [`sweep`] at the next start.

use papote_core::ids::ConversationId;
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

/// The variable `claude` reads its temporary root from.
pub(crate) const TMP_VAR: &str = "CLAUDE_CODE_TMPDIR";

/// The folder holding every conversation's temporary folder.
pub fn root(data_dir: &Path) -> PathBuf {
    data_dir.join("claude-code").join("tmp")
}

/// Conversation `conv`'s temporary folder, given to its segments as [`TMP_VAR`].
pub fn folder(data_dir: &Path, conv: &ConversationId) -> PathBuf {
    root(data_dir).join(conv.to_string())
}

/// Removes conversation `conv`'s temporary folder; one never made is no error.
pub async fn remove(data_dir: &Path, conv: &ConversationId) -> io::Result<()> {
    remove_dir(&folder(data_dir, conv)).await
}

async fn remove_dir(dir: &Path) -> io::Result<()> {
    match tokio::fs::remove_dir_all(dir).await {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

/// What a [`sweep`] did.
#[derive(Debug, Default)]
pub struct Swept {
    /// The folders removed.
    pub removed: usize,
    /// The folders that could not be, with why; the next start tries again.
    pub failed: Vec<(PathBuf, io::Error)>,
}

/// Removes the temporary folder of every conversation not in `live` (purged while Claude Code
/// was not configured, or whose removal failed). Call at start, before any turn runs. Entries
/// not named by a conversation id are left alone; a root never made is nothing to sweep.
pub async fn sweep(data_dir: &Path, live: &HashSet<ConversationId>) -> Swept {
    let mut swept = Swept::default();
    let root = root(data_dir);
    let mut entries = match tokio::fs::read_dir(&root).await {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return swept,
        Err(e) => {
            swept.failed.push((root, e));
            return swept;
        }
    };
    loop {
        let entry = match entries.next_entry().await {
            Ok(Some(entry)) => entry,
            Ok(None) => break,
            Err(e) => {
                swept.failed.push((root.clone(), e));
                break;
            }
        };
        let name = entry.file_name();
        let Some(conv) = name.to_str().and_then(|n| ConversationId::parse(n).ok()) else {
            continue;
        };
        if live.contains(&conv) {
            continue;
        }
        match remove_dir(&entry.path()).await {
            Ok(()) => swept.removed += 1,
            Err(e) => swept.failed.push((entry.path(), e)),
        }
    }
    swept
}

#[cfg(test)]
#[path = "tmp_tests.rs"]
mod tests;
