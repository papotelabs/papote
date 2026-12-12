//! The files a segment writes for `claude` in `<data dir>/claude-code/mcp/`: its MCP config,
//! `<run id>.json`, and its instructions when too long for an argument, `<run id>.prompt.txt`.
//! Its drop removes them; after a crash of the server they stay, so the provider sweeps the
//! folder once, before its first segment ([`sweep`]). One server holds a data folder at a time
//! (its lock), so no file there belongs to a segment running then.

use crate::tmp::Swept;
use papote_core::ids::RunId;
use std::io;
use std::path::{Path, PathBuf};

/// The folder of the segments' files.
pub(crate) fn mcp_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("claude-code").join("mcp")
}

/// Whether `name` is one a segment gives its files: a run id, then `.json` or `.prompt.txt`.
fn segment_file(name: &str) -> bool {
    [".json", ".prompt.txt"].iter().any(|end| {
        name.strip_suffix(end)
            .is_some_and(|run| RunId::parse(run).is_ok())
    })
}

/// Removes every segment file in `dir`; other entries are left alone, and a folder never made
/// is nothing to sweep. Call before any segment starts.
pub(crate) async fn sweep(dir: &Path) -> Swept {
    let mut swept = Swept::default();
    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return swept,
        Err(e) => {
            swept.failed.push((dir.to_owned(), e));
            return swept;
        }
    };
    loop {
        let entry = match entries.next_entry().await {
            Ok(Some(entry)) => entry,
            Ok(None) => break,
            Err(e) => {
                swept.failed.push((dir.to_owned(), e));
                break;
            }
        };
        let name = entry.file_name();
        if !name.to_str().is_some_and(segment_file) {
            continue;
        }
        match tokio::fs::remove_file(entry.path()).await {
            Ok(()) => swept.removed += 1,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => swept.failed.push((entry.path(), e)),
        }
    }
    swept
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN: &str = "r_01ARZ3NDEKTSV4RRFFQ69G5FAV";

    #[tokio::test]
    async fn it_removes_the_segment_files_a_crash_left_and_nothing_else() {
        let data = tempfile::tempdir().unwrap();
        let dir = mcp_dir(data.path());
        std::fs::create_dir_all(dir.join(format!("{RUN}.json.d"))).unwrap();
        for name in [
            format!("{RUN}.json"),
            format!("{RUN}.prompt.txt"),
            "notes.json".into(),
            "r_short.json".into(),
            format!("{RUN}.txt"),
        ] {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        let swept = sweep(&dir).await;
        assert_eq!(swept.removed, 2);
        assert!(swept.failed.is_empty());
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        let kept = [
            "notes.json".to_owned(),
            format!("{RUN}.json.d"),
            format!("{RUN}.txt"),
            "r_short.json".into(),
        ];
        assert_eq!(left, kept);
    }

    #[tokio::test]
    async fn a_folder_never_made_is_nothing_to_sweep() {
        let data = tempfile::tempdir().unwrap();
        let swept = sweep(&mcp_dir(data.path())).await;
        assert_eq!((swept.removed, swept.failed.len()), (0, 0));
    }
}
