//! A fake [`PluginHost`] for engine and gateway tests: fixed tools, scripted outcomes,
//! recorded calls, and a tool call that hangs until dropped (cancelled).

use super::activity::Activity;
use super::added::{Found, PluginGrant};
use super::details::PluginDetails;
use super::fake_callers::Cancelled;
pub use super::fake_callers::{DuringCall, Reporter};
use super::install_package::InstalledNow;
use super::live_grant::Allowances;
use super::mcp::ToolOutcome;
use super::names::PluginId;
use super::unusable::HostPlace;
use super::view::{PluginsSnapshot, StatusValue};
use super::working_folder_runs::FolderRunsStopped;
use super::{Asset, ConversationRef, PluginError, PluginHost};

type R<T> = Result<T, PluginError>;
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::not_found::NotFoundReason;
use crate::provider::ToolSpec;
use async_trait::async_trait;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

/// One recorded call: plugin, bare tool or handler, input.
pub type FakeCall = (String, String, Value);

/// Offers `tools` and answers calls with queued outcomes, in order.
#[derive(Debug, Default)]
pub struct FakePlugins {
    tools: Mutex<Vec<ToolSpec>>,
    plugin_tools: Mutex<BTreeMap<String, Vec<ToolSpec>>>,
    restart_tools: Mutex<BTreeMap<String, Vec<ToolSpec>>>,
    settle_tools: Mutex<BTreeMap<String, Vec<ToolSpec>>>,
    settles: Mutex<Vec<BTreeSet<String>>>,
    hang_settles: AtomicBool,
    outcomes: Mutex<VecDeque<Result<ToolOutcome, PluginError>>>,
    calls: Mutex<Vec<FakeCall>>,
    handler_outcomes: Mutex<VecDeque<Result<Value, PluginError>>>,
    handler_calls: Mutex<Vec<FakeCall>>,
    handler_answers: Mutex<BTreeMap<String, Result<Value, PluginError>>>,
    method_answers: Mutex<BTreeMap<(String, String), Result<Value, PluginError>>>,
    handler_timeouts: Mutex<Vec<(String, std::time::Duration)>>,
    tool_folders: Mutex<Vec<Option<PathBuf>>>,
    tool_titles: Mutex<Vec<String>>,
    hang_next: AtomicBool,
    cancelled: AtomicUsize,
    warmed: AtomicUsize,
    details: Mutex<Vec<PluginDetails>>,
    found: Mutex<Found>,
    added: Mutex<BTreeMap<WorkspaceSlug, Vec<PluginGrant>>>,
    programs: Mutex<BTreeMap<String, PathBuf>>,
    versions: Mutex<BTreeMap<String, String>>,
    open_views: Mutex<BTreeMap<(WorkspaceSlug, String), usize>>,
    idle_stops: Mutex<Vec<(WorkspaceSlug, Option<std::time::Duration>)>>,
    located: Mutex<Vec<Vec<String>>>,
    digests: Mutex<BTreeMap<String, String>>,
    places: Mutex<BTreeMap<String, Option<super::grant_place::GrantPlace>>>,
    folders: Mutex<Vec<(WorkspaceSlug, Option<PathBuf>)>>,
    place: Mutex<Option<HostPlace>>,
    lent: Mutex<Vec<(WorkspaceSlug, PluginId, Allowances)>>,
    lent_at_calls: Mutex<Vec<Allowances>>,
    restarts: Mutex<Vec<(WorkspaceSlug, String)>>,
    reloads: Mutex<Vec<String>>,
    folder_sync: Mutex<super::local_folder::FolderSync>,
    shutdowns: std::sync::atomic::AtomicUsize,
    reports: Mutex<VecDeque<Vec<Activity>>>,
    reporter: Mutex<Option<Reporter>>,
    guides: Mutex<BTreeMap<String, Option<String>>>,
    snapshot: Mutex<PluginsSnapshot>,
    agent_files: Mutex<BTreeMap<String, Vec<crate::agent_file::AgentText>>>,
    source_folders: Mutex<BTreeMap<String, PathBuf>>,
    secrets_changed: Mutex<Vec<(PluginId, String, bool)>>,
    folder_runs: Mutex<FolderRunsStopped>,
    runs_stopped_under: Mutex<Vec<(WorkspaceSlug, String, std::time::Duration)>>,
    on_stop_runs: Mutex<Option<StopRunsHook>>,
    pub(crate) settings: super::fake_settings::FakeSettings,
    pub(crate) callers: super::fake_callers::FakeCallers,
}

#[path = "fake_script.rs"]
mod script;

/// What the fake runs inside [`PluginHost::stop_runs_under`], before it answers: a test reads
/// the engine's state at that moment (whether the filler was called, the card answered).
#[derive(Clone)]
pub struct StopRunsHook(pub std::sync::Arc<dyn Fn() + Send + Sync>);

impl std::fmt::Debug for StopRunsHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StopRunsHook")
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn not_found<T>(reason: NotFoundReason, what: String) -> Result<T, PluginError> {
    Err(PluginError::not_found(reason, what))
}

impl FakePlugins {
    /// Each [`PluginHost::secret_changed`] told so far: plugin, secret id, set.
    pub fn secrets_changed(&self) -> Vec<(PluginId, String, bool)> {
        lock(&self.secrets_changed).clone()
    }
}

#[async_trait]
impl PluginHost for FakePlugins {
    /// The tools of [`FakePlugins::set_tools`], then those of each plugin added to `workspace`
    /// ([`FakePlugins::set_plugin_tools`]), in the order added.
    async fn tools(&self, workspace: &WorkspaceSlug) -> Vec<ToolSpec> {
        let mut tools = lock(&self.tools).clone();
        let of = lock(&self.plugin_tools);
        for grant in self.added(workspace) {
            tools.extend(of.get(grant.plugin.as_str()).cloned().unwrap_or_default());
        }
        tools
    }

    /// The plugins added to `workspace` that [`FakePlugins::tools_once_settled`] left starting.
    fn unsettled(&self, workspace: &WorkspaceSlug) -> BTreeSet<String> {
        self.unsettled_in(workspace)
    }

    /// Recorded ([`FakePlugins::settles`]); the starts of [`PluginHost::unsettled`] end, but
    /// those of `except`, unless the wait hangs ([`FakePlugins::hang_settles`]).
    async fn settle_starts(&self, workspace: &WorkspaceSlug, except: &BTreeSet<String>) {
        self.settle(workspace, except).await;
    }

    fn secret_changed(&self, plugin: &PluginId, id: &str, set: bool) {
        lock(&self.secrets_changed).push((plugin.clone(), id.to_owned(), set));
    }

    async fn call_tool(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> Result<ToolOutcome, PluginError> {
        lock(&self.calls).push((plugin.to_string(), tool.to_owned(), input.clone()));
        let lent_now = lock(&self.lent)
            .iter()
            .rev()
            .find(|(w, p, _)| w == workspace && p == plugin)
            .map(|(_, _, lent)| lent.clone())
            .unwrap_or_default();
        lock(&self.lent_at_calls).push(lent_now);
        let reports = lock(&self.reports).pop_front().unwrap_or_default();
        let reporter = lock(&self.reporter).clone();
        if let Some(Reporter(report)) = reporter {
            for activity in &reports {
                report(activity);
            }
        }
        if self.hang_next.swap(false, Ordering::SeqCst) {
            let _cancelled = Cancelled(&self.cancelled);
            std::future::pending::<()>().await;
        }
        lock(&self.outcomes)
            .pop_front()
            .unwrap_or_else(|| not_found(NotFoundReason::Undeclared, format!("{plugin}.{tool}")))
    }

    async fn call_tool_for(
        &self,
        conversation: &ConversationId,
        working_folder: Option<&std::path::Path>,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> R<ToolOutcome> {
        lock(&self.tool_folders).push(working_folder.map(std::path::Path::to_path_buf));
        self.callers.tool(conversation, plugin, tool);
        self.callers.ask(workspace, conversation, plugin).await;
        self.callers.confirm(workspace, conversation, plugin).await;
        self.call_tool(workspace, plugin, tool, input).await
    }

    async fn call_tool_titled(
        &self,
        conversation: ConversationRef<'_>,
        working_folder: Option<&std::path::Path>,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> R<ToolOutcome> {
        lock(&self.tool_titles).push(conversation.title.to_owned());
        self.call_tool_for(
            conversation.id,
            working_folder,
            workspace,
            plugin,
            tool,
            input,
        )
        .await
    }

    async fn call_handler(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &str,
        handler: &str,
        args: Value,
    ) -> Result<Value, PluginError> {
        lock(&self.handler_calls).push((plugin.to_owned(), handler.to_owned(), args));
        let key = (plugin.to_owned(), handler.to_owned());
        if let Some(outcome) = lock(&self.method_answers).get(&key) {
            return outcome.clone();
        }
        if let Some(outcome) = lock(&self.handler_answers).get(plugin) {
            return outcome.clone();
        }
        lock(&self.handler_outcomes)
            .pop_front()
            .unwrap_or_else(|| not_found(NotFoundReason::Undeclared, format!("{plugin}.{handler}")))
    }

    async fn call_handler_within(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        handler: &str,
        args: Value,
        timeout: std::time::Duration,
    ) -> Result<Value, PluginError> {
        lock(&self.handler_timeouts).push((handler.to_owned(), timeout));
        self.call_handler(workspace, plugin, handler, args).await
    }

    async fn refresh_status(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &str,
        item: &str,
    ) -> Result<StatusValue, PluginError> {
        not_found(
            NotFoundReason::Undeclared,
            format!("status item {plugin}.{item}"),
        )
    }

    async fn view_source(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &str,
        path: &str,
    ) -> Result<String, PluginError> {
        not_found(
            NotFoundReason::Undeclared,
            format!("view {path:?} of {plugin}"),
        )
    }

    /// Recorded; refused for a plugin not added to the workspace, as the host does.
    async fn restart(&self, workspace: &WorkspaceSlug, plugin: &str) -> Result<(), PluginError> {
        let added = self
            .added(workspace)
            .iter()
            .any(|g| g.plugin.as_str() == plugin);
        if !added {
            return not_found(NotFoundReason::UnknownPlugin, format!("plugin {plugin}"));
        }
        lock(&self.restarts).push((workspace.clone(), plugin.to_owned()));
        if let Some(tools) = lock(&self.restart_tools).remove(plugin) {
            lock(&self.plugin_tools).insert(plugin.to_owned(), tools);
        }
        Ok(())
    }

    /// Recorded; the id of the valid plugin found under `plugin` (set the new manifest with
    /// [`FakePlugins::set_found`] first), else not found.
    async fn reread(&self, plugin: &str) -> Result<PluginId, PluginError> {
        lock(&self.reloads).push(format!("reread {plugin}"));
        match self.found().get(plugin) {
            Some(m) => Ok(m.id.clone()),
            None => not_found(NotFoundReason::UnknownPlugin, format!("plugin {plugin}")),
        }
    }

    fn reloaded(&self, plugin: &PluginId) {
        lock(&self.reloads).push(format!("reloaded {plugin}"));
    }

    /// Recorded in [`FakePlugins::reloads`] as `sync <folder> <present>`; answers what
    /// [`FakePlugins::set_folder_sync`] set (nothing changed by default).
    async fn sync_local_folder(
        &self,
        folder: &std::path::Path,
        present: bool,
    ) -> Result<super::local_folder::FolderSync, PluginError> {
        lock(&self.reloads).push(format!("sync {} {present}", folder.display()));
        Ok(lock(&self.folder_sync).clone())
    }

    /// Recorded in [`FakePlugins::reloads`] as `swap <id> <active version or none>`.
    async fn swap_installed(&self, plugin: &PluginId, now: Option<InstalledNow>) -> R<bool> {
        let version = now.map_or_else(|| "none".to_owned(), |n| n.record.active);
        lock(&self.reloads).push(format!("swap {plugin} {version}"));
        Ok(true)
    }

    async fn shutdown(&self) {
        self.shutdowns
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    /// Recorded ([`FakePlugins::runs_stopped_under`]); runs the hook set, then answers what
    /// [`FakePlugins::set_folder_runs`] set (no run by default).
    async fn stop_runs_under(
        &self,
        workspace: &WorkspaceSlug,
        folder: &str,
        within: std::time::Duration,
    ) -> FolderRunsStopped {
        lock(&self.runs_stopped_under).push((workspace.clone(), folder.to_owned(), within));
        let hook = lock(&self.on_stop_runs).clone();
        if let Some(StopRunsHook(hook)) = hook {
            hook();
        }
        lock(&self.folder_runs).clone()
    }

    fn found(&self) -> Found {
        lock(&self.found).clone()
    }

    /// The place set ([`FakeHost::set_place`]); for a workspace, whether the last folder it
    /// was told for it is one (none told: no folder, as in the real host).
    fn place(&self, workspace: Option<&WorkspaceSlug>) -> HostPlace {
        let place = lock(&self.place).clone().unwrap_or_else(HostPlace::os_only);
        match workspace {
            Some(ws) => {
                let has = lock(&self.folders)
                    .iter()
                    .rev()
                    .find(|(w, _)| w == ws)
                    .is_some_and(|(_, f)| f.is_some());
                place.in_workspace(has)
            }
            None => place,
        }
    }

    async fn locate_programs(&self, names: &[String]) -> BTreeMap<String, PathBuf> {
        lock(&self.located).push(names.to_vec());
        let programs = lock(&self.programs);
        names
            .iter()
            .filter_map(|n| Some((n.clone(), programs.get(n)?.clone())))
            .collect()
    }

    fn set_idle_stop(&self, workspace: &WorkspaceSlug, after: Option<std::time::Duration>) {
        lock(&self.idle_stops).push((workspace.clone(), after));
    }

    fn view_opened(&self, workspace: &WorkspaceSlug, plugin: &str) {
        *lock(&self.open_views)
            .entry((workspace.clone(), plugin.to_owned()))
            .or_default() += 1;
    }

    fn view_closed(&self, workspace: &WorkspaceSlug, plugin: &str) {
        if let Some(n) = lock(&self.open_views).get_mut(&(workspace.clone(), plugin.to_owned())) {
            *n = n.saturating_sub(1);
        }
    }

    async fn version_outputs(
        &self,
        programs: &BTreeMap<String, PathBuf>,
    ) -> BTreeMap<String, String> {
        let versions = lock(&self.versions);
        programs
            .keys()
            .filter_map(|n| Some((n.clone(), versions.get(n)?.clone())))
            .collect()
    }

    async fn component_digest(&self, plugin: &str) -> Option<String> {
        lock(&self.digests).get(plugin).cloned()
    }

    fn place_of(&self, plugin: &str) -> Option<super::grant_place::GrantPlace> {
        self.fake_place_of(plugin)
    }

    fn set_added(&self, workspace: &WorkspaceSlug, added: Vec<PluginGrant>) {
        lock(&self.added).insert(workspace.clone(), added);
    }

    fn set_allowed_once(&self, workspace: &WorkspaceSlug, plugin: &PluginId, lent: Allowances) {
        lock(&self.lent).push((workspace.clone(), plugin.clone(), lent));
    }

    fn set_workspace_folder(&self, workspace: &WorkspaceSlug, folder: Option<PathBuf>) {
        lock(&self.folders).push((workspace.clone(), folder));
    }

    fn snapshot(&self, _workspace: &WorkspaceSlug) -> PluginsSnapshot {
        lock(&self.snapshot).clone()
    }

    fn warm(&self, _workspace: &WorkspaceSlug) {
        self.warmed.fetch_add(1, Ordering::SeqCst);
    }

    async fn agent_files(&self, plugin: &str) -> Vec<crate::agent_file::AgentText> {
        lock(&self.agent_files)
            .get(plugin)
            .cloned()
            .unwrap_or_default()
    }

    fn source_folder(&self, plugin: &str) -> Option<PathBuf> {
        lock(&self.source_folders).get(plugin).cloned()
    }

    async fn details(&self, plugin: &str) -> Result<PluginDetails, PluginError> {
        lock(&self.details)
            .iter()
            .find(|d| d.id == plugin)
            .cloned()
            .map_or_else(
                || not_found(NotFoundReason::UnknownPlugin, format!("plugin {plugin}")),
                Ok,
            )
    }

    async fn guide(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<Option<String>, PluginError> {
        match lock(&self.guides).get(plugin) {
            Some(guide) => Ok(guide.clone()),
            None => not_found(NotFoundReason::UnknownPlugin, format!("plugin {plugin}")),
        }
    }

    async fn asset(&self, plugin: &str, path: &str) -> Result<Asset, PluginError> {
        not_found(
            NotFoundReason::Undeclared,
            format!("image {path:?} of {plugin}"),
        )
    }

    fn settings(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<super::settings::SettingsPage, PluginError> {
        self.fake_settings(workspace, plugin)
    }

    async fn write_setting(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<Value>,
    ) -> Result<super::settings::SettingsPage, super::settings::SettingsError> {
        self.fake_write_setting(workspace, plugin, key, value)
    }

    fn set_setting_approvals(
        &self,
        workspace: &WorkspaceSlug,
        approvals: Vec<super::settings::SettingApproval>,
    ) {
        self.fake_set_approvals(workspace, approvals);
    }

    fn set_local_settings(
        &self,
        workspace: &WorkspaceSlug,
        values: Vec<super::settings::LocalSetting>,
    ) {
        self.fake_set_local(workspace, values);
    }
}
