//! `fs.watch` and `fs.unwatch`: a plugin's view asks to be told when files or folders in its
//! granted folders change (`papote:watch` for views).
//!
//! **Scope.** As `fs.list` with a plugin: the roots are the plugin's `files.read` and
//! `files.write` grant ([`papote_core::plugin::gateway::PluginGateway::granted_roots`]), a path is
//! placed among them lexically ([`place`]) and every look walks from its root refusing links
//! ([`fs_read::walk`]). A path is absolute, or relative to the plugin's first granted folder
//! (`${workspace}` for Files and Git); the exact text `.` names that folder itself, the only path
//! with a `.` segment accepted. No new grant: whoever may read a folder may watch it.
//!
//! **How.** No file-system notification crate: one task per watch looks at the paths' signatures
//! (a file's size and date; a folder's entries' names, sizes and dates, one level) every second
//! and, when one differs, sends the existing server notification `plugin.event`
//! `{ workspace, plugin, name: "fs.changed", data: { id, paths } }`, at most once a second per
//! watch. The shell hands it to the plugin's running views, which keep the ones whose `id` is
//! theirs. A path that does not exist yet may be watched: its appearing is a change. The first
//! look is silent. A watch ends with `fs.unwatch`, when it is replaced (same connection, plugin
//! and `id`), when its connection ends ([`FsWatches::release`]), and as soon as the plugin may
//! no longer read one of its paths: the grant is read again before each look, so a revoked
//! folder, a plugin removed or a workspace deleted ends it ([`still_granted`]).

use crate::fs_read;
use crate::fs_rpc::{FsErrorData, FsErrorReason};
use crate::hub::{ConnId, Hub};
use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::event::PluginEvent;
use papote_core::plugin::gateway::PluginGateway;
use papote_core::plugin::granted_roots::{GrantedRoot, MAX_REQUESTED_PATH, check_requested, place};
use papote_core::plugin::names::PluginId;
use papote_core::view::EventSink;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::task::JoinHandle;
use ts_rs::TS;

/// The event a change is told as.
pub const FS_CHANGED: &str = "fs.changed";
/// Most paths one watch names.
pub const MAX_PATHS: usize = 16;
/// Most watches one connection holds for one plugin.
pub const MAX_WATCHES: usize = 8;
/// Longest watch id.
pub const MAX_ID: usize = 64;
/// How often the paths are looked at.
pub const EVERY: Duration = Duration::from_secs(1);
/// Most entries of a folder looked at: the rest are not part of its signature.
const MAX_ENTRIES: usize = 5000;

/// `fs.watch` params. Answers `{}`; refused `-32602` for a bad `id`, a bad path, more than
/// [`MAX_PATHS`] paths or [`MAX_WATCHES`] watches, `-32007` `outside-grant` for a path outside the
/// plugin's folders and `no-roots` without any.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct FsWatchParams {
    /// The workspace the plugin is added to.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
    /// The view's name for this watch: letters, digits, `_`, `.`, `-`, 1 to 64. Watching again
    /// with the same one replaces the paths.
    pub id: String,
    /// Absolute paths, or paths relative to the plugin's first granted folder; `"."` names that
    /// folder itself.
    pub paths: Vec<String>,
}

/// `fs.unwatch` params. Answers `{}`; an unknown `id` changes nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct FsUnwatchParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
    /// The watch's id.
    pub id: String,
}

type Key = (ConnId, WorkspaceSlug, String, String);

/// The watches the connections hold.
#[derive(Default)]
pub struct FsWatches {
    held: Mutex<HashMap<Key, JoinHandle<()>>>,
}

impl FsWatches {
    /// Ends every watch of `conn`.
    pub fn release(&self, conn: ConnId) {
        let mut held = lock(&self.held);
        held.retain(|key, task| {
            let mine = key.0 == conn;
            if mine {
                task.abort();
            }
            !mine
        });
    }

    /// How many watches `conn` holds that still run.
    #[cfg(test)]
    fn count(&self, conn: ConnId) -> usize {
        lock(&self.held)
            .iter()
            .filter(|(k, task)| k.0 == conn && !task.is_finished())
            .count()
    }

    fn start(&self, key: Key, task: JoinHandle<()>) -> Result<(), JoinHandle<()>> {
        let mut held = lock(&self.held);
        // A watch that ended by itself (its grant gone) holds no place.
        held.retain(|_, task| !task.is_finished());
        let mine = held
            .keys()
            .filter(|k| k.0 == key.0 && k.1 == key.1 && k.2 == key.2 && k.3 != key.3)
            .count();
        if mine >= MAX_WATCHES {
            return Err(task);
        }
        if let Some(old) = held.insert(key, task) {
            old.abort();
        }
        Ok(())
    }

    fn stop(&self, key: &Key) {
        if let Some(task) = lock(&self.held).remove(key) {
            task.abort();
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// One path watched: where it is, the root it is walked from, and its name as the view gave it.
#[derive(Clone)]
struct Target {
    path: PathBuf,
    root: PathBuf,
    named: String,
}

impl App {
    /// `fs.watch` and `fs.unwatch`; `None` for another method.
    pub(crate) async fn call_fs_watch_method(
        &self,
        method: &str,
        conn: ConnId,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        let result = match method {
            "fs.watch" => self.fs_watch(conn, params).await,
            "fs.unwatch" => self.fs_unwatch(conn, params),
            _ => return None,
        };
        Some(result)
    }

    async fn fs_watch(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        let p: FsWatchParams = parse_params(params)?;
        check_id(&p.id)?;
        if p.paths.len() > MAX_PATHS {
            return Err(invalid(format!("at most {MAX_PATHS} paths")));
        }
        let plugin = PluginId::parse(&p.plugin).map_err(|e| invalid(e.to_string()))?;
        let roots = self.plugins.granted_roots(&p.workspace, &p.plugin).await?;
        if roots.is_empty() {
            return Err(FsErrorData::of(FsErrorReason::NoRoots).into());
        }
        let targets = p
            .paths
            .iter()
            .map(|text| target_of(&roots, text))
            .collect::<Result<Vec<_>, _>>()?;
        let key = (conn, p.workspace.clone(), p.plugin.clone(), p.id.clone());
        let event = Event {
            workspace: p.workspace,
            plugin,
            id: p.id,
        };
        let task = tokio::spawn(watch(
            self.hub.clone(),
            self.plugins.clone(),
            event,
            targets,
        ));
        if let Err(task) = self.watches.start(key, task) {
            task.abort();
            return Err(invalid(format!("at most {MAX_WATCHES} watches a plugin")));
        }
        Ok(json!({}))
    }

    fn fs_unwatch(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        let p: FsUnwatchParams = parse_params(params)?;
        self.watches.stop(&(conn, p.workspace, p.plugin, p.id));
        Ok(json!({}))
    }
}

fn invalid(message: impl Into<String>) -> RpcError {
    RpcError::new(codes::INVALID_PARAMS, message.into())
}

/// `id`: 1 to [`MAX_ID`] letters, digits, `_`, `.` and `-`.
fn check_id(id: &str) -> Result<(), RpcError> {
    let fine = !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
    if fine {
        Ok(())
    } else {
        Err(invalid("`id` is 1 to 64 letters, digits, `_`, `.` or `-`"))
    }
}

/// `text` placed among the roots: absolute, `.` for the first root itself, or under the first
/// root. Lexical; the walk at each look refuses links.
fn target_of(roots: &[GrantedRoot], text: &str) -> Result<Target, RpcError> {
    let path = if Path::new(text).is_absolute() || text.starts_with(['/', '\\']) {
        fs_read::normalise(&check_requested(text).map_err(|e| invalid(e.to_string()))?)
    } else if text == "." {
        fs_read::normalise(&roots[0].path)
    } else {
        let relative = relative(text)?;
        fs_read::normalise(&roots[0].path.join(relative))
    };
    let placed = place(roots, &path).ok_or_else(|| FsErrorData::of(FsErrorReason::OutsideGrant))?;
    Ok(Target {
        root: placed.root.path.clone(),
        path,
        named: text.to_owned(),
    })
}

/// A relative path as a plain `PathBuf`: no `..`, no empty or `.` segment, no NUL, no drive.
fn relative(text: &str) -> Result<PathBuf, RpcError> {
    if text.len() > MAX_REQUESTED_PATH || text.contains('\0') || text.contains(':') {
        return Err(invalid("a watched path is short, without NUL or `:`"));
    }
    let mut out = PathBuf::new();
    for part in text.trim_end_matches(['/', '\\']).split(['/', '\\']) {
        if part.is_empty() || part == "." || part == ".." {
            return Err(invalid("a watched path has no empty, `.` or `..` segment"));
        }
        out.push(part);
    }
    if out.as_os_str().is_empty() {
        return Err(invalid("a watched path is not empty"));
    }
    Ok(out)
}

struct Event {
    workspace: WorkspaceSlug,
    plugin: PluginId,
    id: String,
}

/// Looks at the targets every second, and tells the views which changed; ends once the plugin
/// may no longer read one of them.
async fn watch(hub: Arc<Hub>, plugins: PluginGateway, event: Event, mut targets: Vec<Target>) {
    let mut before = looked_at(&targets).await;
    loop {
        tokio::time::sleep(EVERY).await;
        let roots = plugins
            .granted_roots(&event.workspace, event.plugin.as_str())
            .await;
        let Some(granted) = roots.ok().and_then(|r| still_granted(&r, &targets)) else {
            return;
        };
        targets = granted;
        let now = looked_at(&targets).await;
        let changed: Vec<&str> = targets
            .iter()
            .zip(before.iter().zip(&now))
            .filter(|(_, (a, b))| a != b)
            .map(|(t, _)| t.named.as_str())
            .collect();
        if !changed.is_empty() {
            hub.plugin_event(PluginEvent {
                workspace: event.workspace.clone(),
                plugin: event.plugin.clone(),
                name: FS_CHANGED.to_owned(),
                data: json!({ "id": event.id, "paths": changed }),
            });
        }
        before = now;
    }
}

/// `targets` placed again among the plugin's `roots` as they are now, each walked from the root
/// that holds it now; `None` when one is no longer under any (a folder revoked, no folder left).
fn still_granted(roots: &[GrantedRoot], targets: &[Target]) -> Option<Vec<Target>> {
    targets
        .iter()
        .map(|t| {
            let placed = place(roots, &t.path)?;
            Some(Target {
                root: placed.root.path.clone(),
                ..t.clone()
            })
        })
        .collect()
}

async fn looked_at(targets: &[Target]) -> Vec<u64> {
    let targets = targets.to_vec();
    tokio::task::spawn_blocking(move || {
        targets
            .iter()
            .map(|t| signature(&t.root, &t.path))
            .collect()
    })
    .await
    .unwrap_or_default()
}

/// What a path looks like now, as one number: 0 when it is not there or not reachable without a
/// link; a file's size and date; a folder's entries' names, sizes and dates.
fn signature(root: &Path, path: &Path) -> u64 {
    signature_capped(root, path, MAX_ENTRIES)
}

/// [`signature`], a folder's first `cap` entries by name looked at.
fn signature_capped(root: &Path, path: &Path, cap: usize) -> u64 {
    let Ok(real) = fs_read::walk(root, path) else {
        return 0;
    };
    let Ok(meta) = std::fs::metadata(&real) else {
        return 0;
    };
    let mut hasher = DefaultHasher::new();
    meta.is_dir().hash(&mut hasher);
    if meta.is_dir() {
        let Ok(entries) = std::fs::read_dir(&real) else {
            return 0;
        };
        // The names sorted before the cap: which ones are looked at must not hang on the order
        // the system lists them in. Those past it count only by their number.
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        entries.len().hash(&mut hasher);
        let rows: Vec<(String, u64, Option<std::time::SystemTime>)> = entries
            .iter()
            .take(cap)
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                Some((
                    e.file_name().to_string_lossy().into_owned(),
                    m.len(),
                    m.modified().ok(),
                ))
            })
            .collect();
        rows.hash(&mut hasher);
    } else {
        meta.len().hash(&mut hasher);
        meta.modified().ok().hash(&mut hasher);
    }
    hasher.finish().max(1)
}

#[cfg(test)]
#[path = "fs_watch_tests.rs"]
mod tests;
