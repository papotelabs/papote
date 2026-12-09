//! What the host offers: the core's [`PluginHost`] port, every call the engine (tools) and the
//! server's plugin gateway (snapshot, warm-up, handler calls, status refreshes, view sources,
//! restarts, the plugins added to each workspace) make on plugins. Only plugins added to a
//! workspace get a slot there ([`crate::added`]).

use crate::assets::{agent_names, agent_texts, read as read_image};
use crate::calls::ViewCall;
use crate::catalog::Entry;
use crate::compile::component_of;
use crate::files::{ReadError, read_capped, sha256_file};
use crate::host::{Host, Slot, lock};
use crate::lifecycle::reset;
use crate::sandbox::{locate, path_exts};
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::not_found::NotFoundReason;
use papote_core::plugin::added::{Found, PluginGrant};
use papote_core::plugin::details::{PluginDetails, details};
use papote_core::plugin::granted_roots::GrantedRoot;
use papote_core::plugin::install_package::InstalledNow;
use papote_core::plugin::live_grant::Allowances;
use papote_core::plugin::manifest::Manifest;
use papote_core::plugin::mcp::ToolOutcome;
use papote_core::plugin::names::{PluginId, check_relative_path, check_view_path};
use papote_core::plugin::power_ui::check_style_path;
use papote_core::plugin::settings::{SettingApproval, SettingsError, SettingsPage};
use papote_core::plugin::unusable::HostPlace;
use papote_core::plugin::view::{PluginState, PluginsSnapshot, StatusValue};
use papote_core::plugin::view_ref::ViewRef;
use papote_core::plugin::{Asset, ConversationRef, PluginError, PluginHost};
use papote_core::provider::ToolSpec;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Largest view module handed to the shell.
pub const MAX_VIEW: u64 = 2 * 1024 * 1024;

/// Largest render frame module handed to the shell: a drawing library (Mermaid) is large.
pub const MAX_FRAME: u64 = 8 * 1024 * 1024;

impl Host {
    /// The entry keyed `plugin` and its valid manifest, as the catalogue holds them now.
    fn entry_of(&self, plugin: &str) -> Result<(Arc<Entry>, Manifest), PluginError> {
        let entry = self.inner.entry(plugin).ok_or_else(|| {
            PluginError::not_found(NotFoundReason::UnknownPlugin, format!("plugin {plugin}"))
        })?;
        let manifest = entry
            .manifest
            .as_ref()
            .map_err(|e| PluginError::Unavailable(e.clone()))?
            .clone();
        Ok((entry, manifest))
    }

    fn backends(&self, ws: &WorkspaceSlug) -> Vec<Arc<Slot>> {
        self.inner
            .catalog()
            .entries
            .iter()
            .filter_map(|e| e.manifest.as_ref().ok())
            .filter(|m| m.backend.is_some())
            .filter_map(|m| self.inner.slot(ws, m.id.as_str()).ok())
            .collect()
    }
}

/// Largest guide handed to the model (`papote.guide`).
pub const MAX_GUIDE: u64 = 256 * 1024;

/// The text of the plugin's file at `path`, refused when it leads outside the plugin's folder
/// (a link included) or is over `max` bytes. `what` names it in errors.
fn read_text(
    dir: &std::path::Path,
    path: &str,
    what: &str,
    max: u64,
) -> Result<String, PluginError> {
    let unavailable = |e: std::io::Error| PluginError::Unavailable(format!("{what} {path}: {e}"));
    let root = dir.canonicalize().map_err(unavailable)?;
    let file = dir.join(path).canonicalize().map_err(unavailable)?;
    if !file.starts_with(&root) {
        return Err(PluginError::Invalid(format!(
            "{what} {path:?} leads outside the plugin folder"
        )));
    }
    let bytes = read_capped(&file, max).map_err(|e| match e {
        ReadError::Io(e) => unavailable(e),
        ReadError::TooLarge(_) => {
            PluginError::Invalid(format!("{what} {path:?} is over {max} bytes"))
        }
    })?;
    String::from_utf8(bytes)
        .map_err(|_| PluginError::Invalid(format!("{what} {path:?} is not UTF-8 text")))
}

#[async_trait::async_trait]
impl PluginHost for Host {
    async fn shutdown(&self) {
        self.inner.shutdown().await;
    }

    /// Idle plugins are started in parallel, each in its own task. Those whose tool list is
    /// unknown are waited for, all under one start timeout; those with a known list (from a
    /// start before a restart) are offered it at once. A plugin already starting is not
    /// waited for; a failed one offers nothing.
    async fn tools(&self, ws: &WorkspaceSlug) -> Vec<ToolSpec> {
        let slots = self.backends(ws);
        let mut starts = Vec::new();
        for slot in &slots {
            let (phase, known) = {
                let st = lock(&slot.state);
                (st.phase, st.tools.is_some())
            };
            // A plugin stopped idle offers the list it gave and starts on its next call; one
            // never started is started now.
            let start = match phase {
                PluginState::Idle => true,
                PluginState::StoppedIdle => !known,
                _ => false,
            };
            if start {
                let start = self.inner.start_in_background(slot.clone());
                if !known {
                    starts.push(start);
                }
            }
        }
        if !starts.is_empty() {
            let all = async {
                for start in starts {
                    // A start that failed shows on the topic.
                    let _ = start.await;
                }
            };
            // Past the timeout the starts go on in their tasks: offered on a later step.
            let _ = tokio::time::timeout(self.inner.timeouts.start, all).await;
        }
        slots
            .iter()
            .filter_map(|slot| {
                let st = lock(&slot.state);
                match st.phase {
                    PluginState::Failed | PluginState::NoBackend => None,
                    _ => st.tools.clone(),
                }
            })
            .flatten()
            .collect()
    }

    async fn call_tool(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> Result<ToolOutcome, PluginError> {
        self.tool_call(None, None, ws, plugin, tool, input).await
    }

    async fn call_tool_for(
        &self,
        conversation: &ConversationId,
        working_folder: Option<&Path>,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> Result<ToolOutcome, PluginError> {
        let conversation = ConversationRef {
            id: conversation,
            title: "",
        };
        self.call_tool_titled(conversation, working_folder, ws, plugin, tool, input)
            .await
    }

    async fn call_tool_titled(
        &self,
        conversation: ConversationRef<'_>,
        working_folder: Option<&Path>,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> Result<ToolOutcome, PluginError> {
        self.tool_call(Some(conversation), working_folder, ws, plugin, tool, input)
            .await
    }

    async fn call_handler_within(
        &self,
        ws: &WorkspaceSlug,
        plugin: &str,
        handler: &str,
        args: Value,
        timeout: Duration,
    ) -> Result<Value, PluginError> {
        self.handler_call_within(None, ws, plugin, handler, args, timeout)
            .await
    }

    async fn call_handler(
        &self,
        ws: &WorkspaceSlug,
        plugin: &str,
        handler: &str,
        args: Value,
    ) -> Result<Value, PluginError> {
        self.handler_call(None, ws, plugin, handler, args).await
    }

    async fn call_view(
        &self,
        ws: &WorkspaceSlug,
        plugin: &str,
        view: Option<&ViewRef>,
        handler: &str,
        args: Value,
    ) -> Result<Value, PluginError> {
        let from = Some(ViewCall(view));
        self.handler_call(from, ws, plugin, handler, args).await
    }

    async fn refresh_status(
        &self,
        ws: &WorkspaceSlug,
        plugin: &str,
        item: &str,
    ) -> Result<StatusValue, PluginError> {
        let slot = self.inner.slot(ws, plugin)?;
        let index = slot
            .manifest
            .contribute
            .status
            .iter()
            .position(|s| s.id == item)
            .ok_or_else(|| {
                PluginError::not_found(
                    NotFoundReason::Undeclared,
                    format!("status item {plugin}.{item}"),
                )
            })?;
        crate::status::refresh(&self.inner, &slot, index).await
    }

    async fn view_source(
        &self,
        ws: &WorkspaceSlug,
        plugin: &str,
        path: &str,
    ) -> Result<String, PluginError> {
        // A style sheet of `ui` is a `.css` file; everything else served here is a module.
        if path.ends_with(".css") {
            check_style_path(path)
        } else {
            check_view_path(path)
        }
        .map_err(PluginError::Invalid)?;
        let slot = self.inner.slot(ws, plugin)?;
        let contribute = &slot.manifest.contribute;
        // A view or a file of `ui` (a power plugin's page module, view or style sheet), or a
        // render frame (a `shell.fence` entry's `frame`), which may be larger.
        let max = if contribute.views().contains(path) || slot.manifest.ui_files().contains(path) {
            MAX_VIEW
        } else if contribute.frames().contains(path) {
            MAX_FRAME
        } else {
            return Err(PluginError::not_found(
                NotFoundReason::Undeclared,
                format!("view {path:?} of {plugin}: not declared in its manifest"),
            ));
        };
        let dir = self.inner.views_dir(&slot);
        let path = path.to_owned();
        tokio::task::spawn_blocking(move || read_text(&dir, &path, "view", max))
            .await
            .map_err(|e| PluginError::Unavailable(e.to_string()))?
    }

    /// Reads the file the manifest's `guide` names, inside the plugin's folder, at most
    /// [`MAX_GUIDE`] bytes. Only for a plugin added to `ws`.
    async fn guide(&self, ws: &WorkspaceSlug, plugin: &str) -> Result<Option<String>, PluginError> {
        let slot = self.inner.slot(ws, plugin)?;
        let Some(path) = slot.manifest.guide.clone() else {
            return Ok(None);
        };
        check_relative_path(&path).map_err(PluginError::Invalid)?;
        let dir = slot.dir.clone();
        tokio::task::spawn_blocking(move || read_text(&dir, &path, "guide", MAX_GUIDE))
            .await
            .map_err(|e| PluginError::Unavailable(e.to_string()))?
            .map(Some)
    }

    /// Returns once the new start is under way when its component is still compiling (which
    /// may take minutes): that start, in a task of its own, waits for the compile and shows on
    /// the topic. Otherwise waits for the start, as before, and returns its failure.
    async fn restart(&self, ws: &WorkspaceSlug, plugin: &str) -> Result<(), PluginError> {
        let slot = self.inner.slot(ws, plugin)?;
        reset(&self.inner, &slot).await;
        if let Some(compile) = self.inner.compile_of(&slot).await
            && compile.borrow().is_none()
        {
            self.inner.start_in_background(slot);
            return Ok(());
        }
        self.inner.ensure_running(&slot).await.map(|_| ())
    }

    fn found(&self) -> Found {
        self.found_plugins()
    }

    async fn reread(&self, plugin: &str) -> Result<PluginId, PluginError> {
        self.reread_entry(plugin).await
    }

    fn reloaded(&self, plugin: &PluginId) {
        self.put_in_force(plugin);
    }

    async fn swap_installed(
        &self,
        plugin: &PluginId,
        now: Option<InstalledNow>,
    ) -> Result<bool, PluginError> {
        self.swap_installed_entry(plugin, now).await
    }

    async fn sync_local_folder(
        &self,
        folder: &std::path::Path,
        present: bool,
    ) -> Result<papote_core::plugin::local_folder::FolderSync, PluginError> {
        self.sync_folder_entries(folder, present).await
    }

    /// The sandbox's app data and home when wasm plugins can start, else only the OS (no
    /// folder is judged); for a workspace, whether it has a folder as last set.
    fn place(&self, ws: Option<&WorkspaceSlug>) -> HostPlace {
        self.place_in(ws)
    }

    /// Looks on the server's own `PATH` (and `PATHEXT` on Windows), off the async threads.
    async fn locate_programs(&self, names: &[String]) -> BTreeMap<String, PathBuf> {
        let names = names.to_vec();
        let path = std::env::var_os("PATH");
        tokio::task::spawn_blocking(move || locate(&names, path, &path_exts()))
            .await
            .unwrap_or_default()
    }

    /// Runs each program's `--version` at once, with a clean environment and a short timeout
    /// ([`crate::versions`]).
    async fn version_outputs(
        &self,
        programs: &BTreeMap<String, PathBuf>,
    ) -> BTreeMap<String, String> {
        crate::versions::version_outputs(programs, crate::versions::VERSION_TIMEOUT).await
    }

    /// Reads the component off the async threads.
    async fn component_digest(&self, plugin: &str) -> Option<String> {
        let (entry, m) = self.entry_of(plugin).ok()?;
        let path = component_of(&entry.dir, &m)?;
        tokio::task::spawn_blocking(move || sha256_file(&path).ok())
            .await
            .ok()
            .flatten()
    }

    fn set_added(&self, ws: &WorkspaceSlug, added: Vec<PluginGrant>) {
        self.apply_added(ws, added);
    }

    fn set_idle_stop(&self, ws: &WorkspaceSlug, after: Option<std::time::Duration>) {
        self.inner.idle.set(ws, after);
    }

    fn view_opened(&self, ws: &WorkspaceSlug, plugin: &str) {
        self.inner.view_opened(ws, plugin);
    }

    fn view_closed(&self, ws: &WorkspaceSlug, plugin: &str) {
        self.inner.view_closed(ws, plugin);
    }

    fn set_allowed_once(&self, ws: &WorkspaceSlug, plugin: &PluginId, lent: Allowances) {
        self.inner.set_lent(ws, plugin, lent);
    }

    fn set_workspace_folder(&self, ws: &WorkspaceSlug, folder: Option<PathBuf>) {
        self.apply_folder(ws, folder);
    }

    fn snapshot(&self, ws: &WorkspaceSlug) -> PluginsSnapshot {
        self.snapshot_of(ws)
    }

    fn warm(&self, ws: &WorkspaceSlug) {
        for entry in &self.inner.catalog().entries {
            let Ok(m) = &entry.manifest else { continue };
            if !m.contribute.status.iter().any(|s| s.handler.is_some()) {
                continue;
            }
            let Ok(slot) = self.inner.slot(ws, m.id.as_str()) else {
                continue;
            };
            if lock(&slot.state).phase == PluginState::Idle {
                // Each in its own task: they start in parallel.
                self.inner.start_in_background(slot);
            }
        }
    }

    async fn details(&self, plugin: &str) -> Result<PluginDetails, PluginError> {
        let (entry, m) = self.entry_of(plugin)?;
        let (dir, patterns) = (entry.dir.clone(), m.agents.clone());
        let agents = tokio::task::spawn_blocking(move || agent_names(&dir, &patterns))
            .await
            .map_err(|e| PluginError::Unavailable(e.to_string()))?;
        let catalog = self.inner.catalog();
        let found: Vec<&Manifest> = catalog
            .entries
            .iter()
            .filter_map(|e| e.manifest.as_ref().ok())
            .collect();
        Ok(details(&m, &found, agents, &self.place_in(None)))
    }

    async fn agent_files(&self, plugin: &str) -> Vec<papote_core::agent_file::AgentText> {
        let Ok((entry, m)) = self.entry_of(plugin) else {
            return Vec::new();
        };
        let (dir, patterns) = (entry.dir.clone(), m.agents.clone());
        tokio::task::spawn_blocking(move || agent_texts(&dir, &patterns))
            .await
            .unwrap_or_default()
    }

    fn source_folder(&self, plugin: &str) -> Option<PathBuf> {
        let (entry, _) = self.entry_of(plugin).ok()?;
        // An installed version's folder is Papote's copy, which an update replaces.
        matches!(
            entry.origin,
            papote_core::plugin::install::PluginOrigin::Local { .. }
        )
        .then(|| entry.dir.clone())
    }

    async fn asset(&self, plugin: &str, path: &str) -> Result<Asset, PluginError> {
        let (entry, m) = self.entry_of(plugin)?;
        let kind = m.image_kind(path).ok_or_else(|| {
            PluginError::not_found(
                NotFoundReason::Undeclared,
                format!("image {path:?} of {plugin}: not declared in its manifest"),
            )
        })?;
        let (dir, path) = (entry.dir.clone(), path.to_owned());
        let bytes = tokio::task::spawn_blocking(move || read_image(&dir, &path, kind))
            .await
            .map_err(|e| PluginError::Unavailable(e.to_string()))?
            .map_err(PluginError::Unavailable)?;
        Ok(Asset {
            mime: kind.mime(),
            bytes,
        })
    }

    fn settings(&self, ws: &WorkspaceSlug, plugin: &str) -> Result<SettingsPage, PluginError> {
        self.inner.settings_page(ws, plugin)
    }

    async fn write_setting(
        &self,
        ws: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<Value>,
    ) -> Result<SettingsPage, SettingsError> {
        self.inner.write_setting(ws, plugin, key, value).await
    }

    fn granted_roots(
        &self,
        ws: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<Vec<GrantedRoot>, PluginError> {
        self.roots_of(ws, plugin)
    }

    fn set_setting_approvals(&self, ws: &WorkspaceSlug, approvals: Vec<SettingApproval>) {
        self.inner.apply_approvals(ws, approvals);
    }
}
