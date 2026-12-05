//! A workspace's agent files on disk (`<folder>/.papote/agents/*.md`, wiki: Agent protocol ›
//! Agents are Markdown files) and the watcher that keeps `workspace/<slug>/agents` current.
//!
//! The core parses what is read here ([`papote_core::agent_file`]). The watcher polls, like
//! the plugin settings' (`papote-plugin-host`'s `settings_watch`): every [`WATCH_EVERY`] it
//! reads the agents of each workspace whose topic someone watches and, when they differ from
//! what the subscribers hold, sets `["agents"]` again whole. Polling keeps it the same on every
//! OS without a file-notification dependency; it also catches a plugin added or removed.

use crate::hub::Hub;
use papote_core::agent_file::{AGENTS_DIR, AgentFiles, AgentText, MAX_AGENT_FILE, OVERRIDES_DIR};
use papote_core::engine::Engine;
use papote_core::learn::lesson::INSTRUCTIONS_FILE;
use papote_core::path;
use papote_core::view::{EventSink, PatchOp, Topic};
use std::path::Path;
use std::sync::{Arc, Weak};
use std::time::Duration;

/// How often the watched workspaces' agents are read again.
pub const WATCH_EVERY: Duration = Duration::from_secs(2);

/// Reads the agent files from the workspace's folder.
#[derive(Debug, Clone, Copy, Default)]
pub struct DiskAgentFiles;

#[async_trait::async_trait]
impl AgentFiles for DiskAgentFiles {
    async fn workspace_files(&self, folder: &str) -> Vec<AgentText> {
        let dir = Path::new(folder).join(AGENTS_DIR);
        tokio::task::spawn_blocking(move || read_dir(&dir))
            .await
            .unwrap_or_default()
    }

    async fn override_files(&self, folder: &str) -> Vec<AgentText> {
        let dir = Path::new(folder).join(OVERRIDES_DIR);
        tokio::task::spawn_blocking(move || read_dir_as(&dir, OVERRIDES_DIR))
            .await
            .unwrap_or_default()
    }

    async fn read_text(&self, folder: &str, path: &str) -> Result<Option<String>, String> {
        let file = lesson_path(folder, path)?;
        tokio::task::spawn_blocking(move || match std::fs::symlink_metadata(&file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
            Ok(_) => read_one(&file).map(Some),
        })
        .await
        .map_err(|e| e.to_string())?
    }

    async fn write_text(&self, folder: &str, path: &str, text: &str) -> Result<(), String> {
        let file = lesson_path(folder, path)?;
        let text = text.to_owned();
        tokio::task::spawn_blocking(move || write_whole(&file, &text))
            .await
            .map_err(|e| e.to_string())?
    }
}

/// `path` under `folder`, when it is one the core may touch: the instructions file, a file
/// directly in [`AGENTS_DIR`] (a lesson) or directly in [`OVERRIDES_DIR`] (an override seeded).
/// The core checks the target first; this keeps the server from writing anywhere else whatever
/// the core asks.
fn lesson_path(folder: &str, path: &str) -> Result<std::path::PathBuf, String> {
    let directly_in = |dir: &str| {
        path.strip_prefix(dir)
            .and_then(|rest| rest.strip_prefix('/'))
            .is_some_and(|name| {
                name.ends_with(".md")
                    && !name.starts_with('.')
                    && !name.contains(['/', '\\', ':'])
                    && !name.contains("..")
            })
    };
    if path != INSTRUCTIONS_FILE && !directly_in(AGENTS_DIR) && !directly_in(OVERRIDES_DIR) {
        return Err(format!("{path} is not a file a lesson may write"));
    }
    Ok(Path::new(folder).join(path))
}

/// Writes through a file beside it, then renames it over, so a reader never sees half a file.
fn write_whole(file: &Path, text: &str) -> Result<(), String> {
    let dir = file.parent().ok_or("the file has no folder")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = file.with_extension("md.papote-tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, file).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// The `.md` files directly in `dir` (the workspace's [`AGENTS_DIR`]), sorted by path. Blocking.
fn read_dir(dir: &Path) -> Vec<AgentText> {
    read_dir_as(dir, AGENTS_DIR)
}

/// The `.md` files directly in `dir`, their paths under `rel`, sorted by path. Blocking.
fn read_dir_as(dir: &Path, rel: &str) -> Vec<AgentText> {
    let Ok(list) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<AgentText> = list
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_owned();
            name.ends_with(".md").then(|| AgentText {
                path: format!("{rel}/{name}"),
                text: read_one(&e.path()),
            })
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// Reads one agent or instructions file, at most [`MAX_AGENT_FILE`] bytes.
///
/// A cloned repository chooses these files, so a symlink (to `/proc/self/environ`, whose
/// content would enter the prompt) is refused, and so is anything that is not a regular file
/// (`/dev/zero`). The size is checked before reading and the read is cut at the cap plus one
/// byte, so a file that grows or lies about its length is never loaded whole.
fn read_one(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let too_large = || format!("it is larger than {} KiB", MAX_AGENT_FILE / 1024);
    let linked = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if linked.file_type().is_symlink() {
        return Err("it is a symbolic link".to_owned());
    }
    if !linked.is_file() {
        return Err("it is not a regular file".to_owned());
    }
    if linked.len() > MAX_AGENT_FILE as u64 {
        return Err(too_large());
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    // The opened file again: a link swapped in after the check above must still be a file.
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err("it is not a regular file".to_owned());
    }
    let mut bytes = Vec::new();
    file.take(MAX_AGENT_FILE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_AGENT_FILE {
        return Err(too_large());
    }
    String::from_utf8(bytes).map_err(|_| "it is not UTF-8 text".to_owned())
}

/// Starts the watcher within the current tokio runtime; it ends once the engine or the hub is
/// dropped. Outside a runtime nothing is watched.
pub fn start(engine: Weak<Engine>, hub: Weak<Hub>) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    runtime.spawn(async move {
        let mut tick = tokio::time::interval(WATCH_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let (Some(engine), Some(hub)) = (engine.upgrade(), hub.upgrade()) else {
                return;
            };
            look_once(&engine, &hub).await;
        }
    });
}

/// One look at every watched `workspace/<slug>/agents`, publishing those that changed.
pub async fn look_once(engine: &Engine, hub: &Arc<Hub>) {
    let watched = hub.watched_views(|t| matches!(t, Topic::Agents(_)));
    for (topic, held) in watched {
        let Topic::Agents(slug) = &topic else {
            continue;
        };
        // A workspace deleted meanwhile: its topic stays as last read.
        let Ok(now) = engine.agents_snapshot(slug).await else {
            continue;
        };
        let Ok(now) = serde_json::to_value(&now) else {
            continue;
        };
        if now != held {
            let agents = now.get("agents").cloned().unwrap_or_default();
            hub.publish(&topic, vec![PatchOp::set(path!["agents"], &agents)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_the_md_files_and_says_why_one_is_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let agents = dir.path().join(AGENTS_DIR);
        std::fs::create_dir_all(agents.join("sub.md")).unwrap();
        std::fs::write(agents.join("b.md"), "---\nname: b\n---\n").unwrap();
        std::fs::write(agents.join("a.md"), [0xff, 0xfe]).unwrap();
        std::fs::write(agents.join("notes.txt"), "x").unwrap();
        let read = read_dir(&agents);
        let paths: Vec<&str> = read.iter().map(|t| t.path.as_str()).collect();
        assert_eq!(paths, vec![".papote/agents/a.md", ".papote/agents/b.md"]);
        assert_eq!(read[0].text, Err("it is not UTF-8 text".into()));
        assert!(read[1].text.is_ok());
        assert!(read_dir(&dir.path().join("missing")).is_empty());
    }

    #[test]
    fn a_file_over_the_cap_is_refused_whether_or_not_it_fits_in_memory() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("big.md");
        std::fs::write(&big, vec![b'a'; MAX_AGENT_FILE + 1]).unwrap();
        let err = read_one(&big).unwrap_err();
        assert!(err.starts_with("it is larger than"), "{err}");
        let fits = dir.path().join("fits.md");
        std::fs::write(&fits, vec![b'a'; MAX_AGENT_FILE]).unwrap();
        assert_eq!(read_one(&fits).unwrap().len(), MAX_AGENT_FILE);
        // A folder is not read as a file.
        assert!(read_one(dir.path()).is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_symbolic_link_is_never_read_as_instructions_or_an_agent() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_str().unwrap();
        let secret = dir.path().join("secret.txt");
        std::fs::write(&secret, "API_KEY=x").unwrap();
        std::fs::create_dir_all(dir.path().join(AGENTS_DIR)).unwrap();
        for target in [secret.as_path(), Path::new("/dev/zero")] {
            let instructions = dir.path().join(INSTRUCTIONS_FILE);
            let _ = std::fs::remove_file(&instructions);
            std::os::unix::fs::symlink(target, &instructions).unwrap();
            let read = DiskAgentFiles.read_text(folder, INSTRUCTIONS_FILE).await;
            assert_eq!(read, Err("it is a symbolic link".to_owned()));
        }
        let agent = dir.path().join(AGENTS_DIR).join("linked.md");
        std::os::unix::fs::symlink(&secret, &agent).unwrap();
        // A link is not listed as an agent at all.
        assert!(read_dir(&dir.path().join(AGENTS_DIR)).is_empty());
        assert!(read_one(&agent).is_err());
    }

    #[tokio::test]
    async fn lessons_read_and_write_only_their_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_str().unwrap();
        let files = DiskAgentFiles;
        assert_eq!(files.read_text(folder, INSTRUCTIONS_FILE).await, Ok(None));
        files
            .write_text(folder, INSTRUCTIONS_FILE, "Rule.\n")
            .await
            .unwrap();
        assert_eq!(
            files.read_text(folder, INSTRUCTIONS_FILE).await,
            Ok(Some("Rule.\n".into()))
        );
        files
            .write_text(folder, ".papote/agents/r.md", "x")
            .await
            .unwrap();
        files
            .write_text(folder, ".papote/agents/overrides/assistant.md", "y")
            .await
            .unwrap();
        let overrides = files.override_files(folder).await;
        assert_eq!(overrides.len(), 1);
        assert_eq!(overrides[0].path, ".papote/agents/overrides/assistant.md");
        // The overrides folder is not read as workspace agents.
        let own = files.workspace_files(folder).await;
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].path, ".papote/agents/r.md");
        for bad in [
            ".papote/agents/overrides/sub/x.md",
            ".papote/agents/overrides/../../x.md",
            "AGENTS.md",
            ".papote/agents/../settings.json",
            ".papote/agents/sub/x.md",
            ".papote/agents/x.txt",
            "../instructions.md",
        ] {
            assert!(files.write_text(folder, bad, "x").await.is_err(), "{bad}");
            assert!(files.read_text(folder, bad).await.is_err(), "{bad}");
        }
    }
}
