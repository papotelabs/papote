//! `fs.list` and `fs.stat`, the file selector's methods (wiki: File selector › The RPC).
//!
//! **Scope.** Without `plugin` the call is the shell's own and reaches the whole machine the
//! server runs on, links followed. With `plugin` (and `workspace`) it is confined to the
//! plugin's granted folders as its runner would be: the roots come from the gateway
//! ([`papote_core::plugin::gateway::PluginGateway::granted_roots`]), the path is placed among
//! them lexically ([`place`]), then walked on the disk from its root, refusing every link and
//! junction ([`fs_read::walk`]). A path outside the roots is refused before anything is read,
//! so the answer (`outside-grant`) is the same whether it exists or not.

use crate::fs_read::{self, Links};
use crate::fs_rpc::{
    FsAccess, FsErrorData, FsErrorReason, FsListParams, FsListResult, FsStatParams, FsStatResult,
    MAX_ENTRIES,
};
use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::granted_roots::{GrantedRoot, check_requested, place};
use papote_core::plugin::sandbox::Access;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Whose call it is.
enum Scope {
    /// The shell's own: the whole machine.
    Machine,
    /// On a plugin's behalf: its granted folders, never empty.
    Plugin(Vec<GrantedRoot>),
}

/// Where a checked path lies: the root to walk from (a plugin's), and the access there.
struct Spot {
    path: PathBuf,
    root: Option<PathBuf>,
    access: FsAccess,
}

impl App {
    /// `fs.*` methods; `None` for another method.
    pub(crate) async fn call_fs_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        let result = match method {
            "fs.list" => self.fs_list(params).await.and_then(to_json),
            "fs.stat" => self.fs_stat(params).await.and_then(to_json),
            _ => return None,
        };
        Some(result)
    }

    async fn scope(
        &self,
        workspace: Option<WorkspaceSlug>,
        plugin: Option<String>,
    ) -> Result<Scope, RpcError> {
        match (workspace, plugin) {
            (None, None) => Ok(Scope::Machine),
            (Some(ws), Some(plugin)) => {
                let roots = self.plugins.granted_roots(&ws, &plugin).await?;
                if roots.is_empty() {
                    return Err(FsErrorData::of(FsErrorReason::NoRoots).into());
                }
                Ok(Scope::Plugin(roots))
            }
            _ => Err(RpcError::new(
                codes::INVALID_PARAMS,
                "`plugin` and `workspace` go together",
            )),
        }
    }

    async fn fs_list(&self, params: Value) -> Result<FsListResult, RpcError> {
        let p: FsListParams = parse_params(params)?;
        let scope = self.scope(p.workspace, p.plugin).await?;
        let text = p.path.unwrap_or_default();
        if text.is_empty() {
            return top(scope, p.hidden).await;
        }
        let spot = spot(&scope, &text)?;
        let links = links_of(&scope);
        let parent = parent_of(&scope, &spot.path);
        let Spot { path, root, access } = spot;
        let shown = path.clone();
        let (entries, more) = blocking(move || match &root {
            Some(root) => fs_read::list_within(root, &path, p.hidden, MAX_ENTRIES),
            None => fs_read::list(&path, links, p.hidden, MAX_ENTRIES),
        })
        .await?;
        Ok(FsListResult {
            path: show(&shown),
            parent,
            entries,
            more,
            access,
        })
    }

    async fn fs_stat(&self, params: Value) -> Result<FsStatResult, RpcError> {
        let p: FsStatParams = parse_params(params)?;
        let scope = self.scope(p.workspace, p.plugin).await?;
        let Spot { path, root, access } = spot(&scope, &p.path)?;
        let links = links_of(&scope);
        let shown = path.clone();
        let (kind, size, modified) = blocking(move || {
            // Stat the canonical path the walk checked, not `path` by name again.
            let checked = match &root {
                Some(root) => fs_read::walk(root, &path)?,
                None => path,
            };
            fs_read::stat(&checked, links)
        })
        .await?;
        Ok(FsStatResult {
            path: show(&shown),
            kind,
            size,
            modified,
            access,
        })
    }
}

/// The top: the drives (or `/`) in the shell's use; a plugin's one granted folder listed at
/// once, or its several folders, each named by its whole path.
async fn top(scope: Scope, hidden: bool) -> Result<FsListResult, RpcError> {
    let entries = match scope {
        Scope::Machine => blocking(|| Ok(fs_read::top())).await?,
        Scope::Plugin(mut roots) if roots.len() == 1 => {
            let only = roots.remove(0);
            let access = access_of(only.access);
            let root = only.path;
            let shown = fs_read::normalise(&root);
            let (entries, more) =
                blocking(move || fs_read::list_within(&root, &root, hidden, MAX_ENTRIES)).await?;
            return Ok(FsListResult {
                path: show(&shown),
                parent: None,
                entries,
                more,
                access,
            });
        }
        Scope::Plugin(roots) => roots
            .iter()
            .map(|r| fs_read::folder_entry(show(&fs_read::normalise(&r.path))))
            .collect(),
    };
    Ok(FsListResult {
        path: String::new(),
        parent: None,
        entries,
        more: 0,
        access: FsAccess::Read,
    })
}

/// The path checked (`-32602` when malformed) and placed in the scope (`outside-grant`).
fn spot(scope: &Scope, text: &str) -> Result<Spot, RpcError> {
    let raw =
        check_requested(text).map_err(|e| RpcError::new(codes::INVALID_PARAMS, e.to_string()))?;
    let path = fs_read::normalise(&raw);
    match scope {
        Scope::Machine => Ok(Spot {
            path,
            root: None,
            access: FsAccess::Write,
        }),
        Scope::Plugin(roots) => {
            let placed =
                place(roots, &path).ok_or_else(|| FsErrorData::of(FsErrorReason::OutsideGrant))?;
            Ok(Spot {
                root: Some(placed.root.path.clone()),
                access: access_of(placed.access),
                path,
            })
        }
    }
}

/// The folder above `path`: its parent when that is in scope; else the top (`""`) when there
/// is a list of several to go back to, or `null` at the shell's top or a plugin's only root.
fn parent_of(scope: &Scope, path: &Path) -> Option<String> {
    let up = path.parent();
    match scope {
        Scope::Machine => Some(up.map(show).unwrap_or_default()),
        Scope::Plugin(roots) => match up.filter(|up| place(roots, up).is_some()) {
            Some(up) => Some(show(up)),
            None if roots.len() > 1 => Some(String::new()),
            None => None,
        },
    }
}

fn links_of(scope: &Scope) -> Links {
    match scope {
        Scope::Machine => Links::Follow,
        Scope::Plugin(_) => Links::Refuse,
    }
}

fn access_of(access: Access) -> FsAccess {
    match access {
        Access::Read => FsAccess::Read,
        Access::ReadWrite => FsAccess::Write,
    }
}

/// A path as text; one that is not valid Unicode gets replacement characters.
fn show(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, FsErrorData> + Send + 'static,
) -> Result<T, RpcError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?
        .map_err(RpcError::from)
}
