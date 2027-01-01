//! A workspace's agent files on disk (`<folder>/.papote/agents/*.md`, wiki: Agent protocol ›
//! Agents are Markdown files) and the watcher that keeps `workspace/<slug>/agents` current.
//!
//! The core parses what is read here ([`papote_core::agent_file`]). The watcher polls, like
//! the plugin settings' (`papote-plugin-host`'s `settings_watch`): every [`WATCH_EVERY`] it
//! reads the agents of each workspace whose topic someone watches and, when they differ from
//! what the subscribers hold, sets `["agents"]` again whole. Polling keeps it the same on every
//! OS without a file-notification dependency; it also catches a plugin added or removed.
//!
//! **What may be read and written by path** ([`DiskAgentFiles::place`]), whatever the core
//! asks: the files under `.papote` ([`papote_place`]), and the source files a lesson may edit
//! (wiki: Learning from conversations › What it may write): Papote's own shipped files at their
//! repository paths, and the agent files of a plugin the host reads from a local folder inside
//! the workspace's. A source file is only ever replaced, never created; no folder on the way
//! may be a link, and the file itself may not be one.

use crate::hub::Hub;
use papote_core::agent_file::{AGENTS_DIR, AgentFiles, AgentText, MAX_AGENT_FILE, OVERRIDES_DIR};
use papote_core::agents::SOURCES;
use papote_core::engine::Engine;
use papote_core::learn::lesson::INSTRUCTIONS_FILE;
use papote_core::learn::targets::{plugin_file_target, plugin_folder_in};
use papote_core::path;
use papote_core::plugin::PluginHost;
use papote_core::plugin::names::check_relative_path;
use papote_core::view::{EventSink, PatchOp, Topic};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::Duration;

/// How often the watched workspaces' agents are read again.
pub const WATCH_EVERY: Duration = Duration::from_secs(2);

/// Reads the agent files from the workspace's folder.
#[derive(Clone, Default)]
pub struct DiskAgentFiles {
    /// The plugins found, asked which are read from a local folder and what agent files they
    /// lend; without them (the default) no plugin's file is ever read or written here.
    plugins: Option<Arc<dyn PluginHost>>,
}

impl std::fmt::Debug for DiskAgentFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DiskAgentFiles")
            .field("plugins", &self.plugins.is_some())
            .finish()
    }
}

impl DiskAgentFiles {
    /// Reads and writes the workspace's files and, for the agent files `plugins` lends from a
    /// local folder inside a workspace's, those too.
    pub fn new(plugins: Arc<dyn PluginHost>) -> Self {
        Self {
            plugins: Some(plugins),
        }
    }

    /// Where `path` under `folder` is, when it is one the core may touch: a file under
    /// `.papote` ([`papote_place`]), or a source file a lesson may edit, never created. The
    /// core checks the target first; this keeps the server from reading or writing anywhere
    /// else whatever the core asks.
    async fn place(&self, folder: &str, path: &str) -> Result<LessonPlace, String> {
        if let Some(place) = papote_place(folder, path) {
            return Ok(place);
        }
        let named = check_relative_path(path).is_ok() && path.ends_with(".md");
        if named && (SOURCES.contains(&path) || self.lent_from_here(folder, path).await) {
            let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
            return Ok(LessonPlace {
                folder: PathBuf::from(folder),
                dir: dir.to_owned(),
                file: Path::new(folder).join(path),
                create: false,
            });
        }
        Err(format!("{path} is not a file a lesson may write"))
    }

    /// Whether `path` (relative to the workspace `folder`) is an agent file a plugin lends
    /// from its source: the host reads the plugin from a local folder that is `folder` or lies
    /// inside it, and lists that very file among the plugin's agent files. An installed
    /// plugin's file never is: its folder is Papote's copy.
    async fn lent_from_here(&self, folder: &str, path: &str) -> bool {
        let Some(host) = &self.plugins else {
            return false;
        };
        let folder = Path::new(folder);
        for manifest in host.found().valid {
            let id = manifest.id.as_str();
            let Some(dir) = host.source_folder(id) else {
                continue;
            };
            // Only the plugin whose folder holds `path` has its agent files read.
            let holds = plugin_folder_in(folder, &dir).is_some_and(|root| {
                root.is_empty()
                    || path
                        .strip_prefix(root.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
            });
            if !holds {
                continue;
            }
            let lent = host.agent_files(id).await;
            let target = |file: &AgentText| plugin_file_target(folder, &dir, &file.path);
            if lent.iter().any(|f| target(f).as_deref() == Some(path)) {
                return true;
            }
        }
        false
    }
}

#[async_trait::async_trait]
impl AgentFiles for DiskAgentFiles {
    async fn workspace_files(&self, folder: &str) -> Vec<AgentText> {
        let folder = PathBuf::from(folder);
        tokio::task::spawn_blocking(move || read_dir_in(&folder, AGENTS_DIR))
            .await
            .unwrap_or_default()
    }

    async fn override_files(&self, folder: &str) -> Vec<AgentText> {
        let folder = PathBuf::from(folder);
        tokio::task::spawn_blocking(move || read_dir_in(&folder, OVERRIDES_DIR))
            .await
            .unwrap_or_default()
    }

    async fn read_text(&self, folder: &str, path: &str) -> Result<Option<String>, String> {
        let place = self.place(folder, path).await?;
        tokio::task::spawn_blocking(move || {
            no_linked_folder(&place.folder, &place.dir)?;
            match std::fs::symlink_metadata(&place.file) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.to_string()),
                Ok(_) => read_one(&place.file).map(Some),
            }
        })
        .await
        .map_err(|e| e.to_string())?
    }

    async fn is_git_repository(&self, folder: &str) -> bool {
        // `.git` is a folder, or a file in a worktree; only whether it is there is read.
        let dot_git = Path::new(folder).join(".git");
        tokio::task::spawn_blocking(move || std::fs::symlink_metadata(dot_git).is_ok())
            .await
            .unwrap_or(false)
    }

    async fn write_text(&self, folder: &str, path: &str, text: &str) -> Result<(), String> {
        let place = self.place(folder, path).await?;
        let text = text.to_owned();
        tokio::task::spawn_blocking(move || write_whole(&place, &text))
            .await
            .map_err(|e| e.to_string())?
    }
}

/// Where a lesson or an override goes: the workspace folder, the folder under it that holds
/// the file (`.papote`, [`AGENTS_DIR`], [`OVERRIDES_DIR`] or a source file's, `/`-separated;
/// empty for the workspace folder itself) and the file.
struct LessonPlace {
    folder: PathBuf,
    dir: String,
    file: PathBuf,
    /// Whether a write may make the file and its folders: so for the files under `.papote`,
    /// never for a source file, which a lesson only edits.
    create: bool,
}

/// `path` under `folder`, when it is one of the workspace's own under `.papote`: the
/// instructions file, a file directly in [`AGENTS_DIR`] (a lesson) or directly in
/// [`OVERRIDES_DIR`] (an override seeded).
fn papote_place(folder: &str, path: &str) -> Option<LessonPlace> {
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
        return None;
    }
    let (dir, _) = path.rsplit_once('/')?;
    Some(LessonPlace {
        folder: PathBuf::from(folder),
        dir: dir.to_owned(),
        file: Path::new(folder).join(path),
        create: true,
    })
}

/// Refuses `rel` (`/`-separated, under the workspace `folder`) when one of its folders is a
/// symbolic link or a junction, or not a folder: a cloned repository whose `.papote` or
/// `.papote/agents` leads elsewhere (`~/notes`, `~/.ssh`) would otherwise have files read into
/// prompts from there and lessons written there (wiki: Threat model, Path traversal). A folder
/// that does not exist yet is fine: [`write_whole`] makes it, as a real one, where it may. An
/// empty `rel` is the workspace folder itself. Blocking.
fn no_linked_folder(folder: &Path, rel: &str) -> Result<(), String> {
    let mut at = folder.to_path_buf();
    let mut shown = String::new();
    for part in rel.split('/').filter(|part| !part.is_empty()) {
        at.push(part);
        shown = if shown.is_empty() {
            part.to_owned()
        } else {
            format!("{shown}/{part}")
        };
        match std::fs::symlink_metadata(&at) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.to_string()),
            Ok(m) if m.file_type().is_symlink() => {
                return Err(format!("{shown} is a symbolic link"));
            }
            Ok(m) if !m.is_dir() => return Err(format!("{shown} is not a folder")),
            Ok(_) => {}
        }
    }
    Ok(())
}

/// Writes the file whole ([`crate::atomic_file::write`]), never through a link: not through a
/// linked folder on the way, checked before its missing folders are made and again after (a
/// link could have come meanwhile), nor over a file that is itself a link. A place that may not
/// be created ([`LessonPlace::create`]) is written only over the regular file already there.
fn write_whole(place: &LessonPlace, text: &str) -> Result<(), String> {
    no_linked_folder(&place.folder, &place.dir)?;
    if place.create {
        let dir = place.file.parent().ok_or("the file has no folder")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        no_linked_folder(&place.folder, &place.dir)?;
    }
    match std::fs::symlink_metadata(&place.file) {
        Ok(m) if m.file_type().is_symlink() => return Err("it is a symbolic link".to_owned()),
        Ok(m) if !m.is_file() => return Err("it is not a regular file".to_owned()),
        Ok(_) => {}
        Err(_) if place.create => {}
        Err(_) => {
            return Err("it is not there: a lesson edits a source file, never creates one".into());
        }
    }
    crate::atomic_file::write(&place.file, text.as_bytes()).map_err(|e| e.to_string())
}

/// The `.md` files directly in `rel` under the workspace `folder`, their paths under `rel`,
/// sorted by path; none when a folder on the way is a link ([`no_linked_folder`]). Blocking.
fn read_dir_in(folder: &Path, rel: &str) -> Vec<AgentText> {
    if no_linked_folder(folder, rel).is_err() {
        return Vec::new();
    }
    let Ok(list) = std::fs::read_dir(folder.join(rel)) else {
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
#[path = "agent_files_tests.rs"]
mod tests;

#[cfg(test)]
mod git_tests {
    // Test helpers panic on a broken setup: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[tokio::test]
    async fn a_folder_is_a_git_repository_when_it_holds_a_dot_git_folder_or_file() {
        let (dir, files) = (tempfile::tempdir().unwrap(), DiskAgentFiles::default());
        let folder = dir.path().to_str().unwrap();
        assert!(!files.is_git_repository(folder).await);
        let worktree = "gitdir: ../main/.git/worktrees/w\n";
        std::fs::write(dir.path().join(".git"), worktree).unwrap();
        assert!(files.is_git_repository(folder).await, "a worktree's file");
    }
}
