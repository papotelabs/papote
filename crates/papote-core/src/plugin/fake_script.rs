//! What a test scripts on [`FakePlugins`] and reads back from it: the queued outcomes, the
//! state it serves, and the calls it recorded. A child of [`super`], so it reaches the fake's
//! fields.

use super::{FakeCall, FakePlugins, StopRunsHook, lock};
use crate::ids::WorkspaceSlug;
use crate::plugin::PluginError;
use crate::plugin::activity::Activity;
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::details::PluginDetails;
use crate::plugin::fake_callers::Reporter;
use crate::plugin::grant_place::GrantPlace;
use crate::plugin::live_grant::Allowances;
use crate::plugin::mcp::ToolOutcome;
use crate::plugin::names::PluginId;
use crate::plugin::unusable::HostPlace;
use crate::plugin::view::PluginsSnapshot;
use crate::plugin::working_folder_runs::FolderRunsStopped;
use crate::provider::ToolSpec;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

impl FakePlugins {
    /// What [`crate::plugin::PluginHost::stop_runs_under`] answers from now on.
    pub fn set_folder_runs(&self, runs: FolderRunsStopped) {
        *lock(&self.folder_runs) = runs;
    }

    /// Runs `hook` inside each `stop_runs_under` from now on.
    pub fn on_stop_runs(&self, hook: StopRunsHook) {
        *lock(&self.on_stop_runs) = Some(hook);
    }

    /// Each `stop_runs_under` so far: workspace, folder, bound.
    pub fn runs_stopped_under(&self) -> Vec<(WorkspaceSlug, String, std::time::Duration)> {
        lock(&self.runs_stopped_under).clone()
    }

    /// Offers `tools` to every workspace from now on.
    pub fn set_tools(&self, tools: Vec<ToolSpec>) {
        *lock(&self.tools) = tools;
    }

    /// Offers `tools` to each workspace `plugin` is added to, from now on and while it is: what
    /// its backend lists once started.
    pub fn set_plugin_tools(&self, plugin: &str, tools: Vec<ToolSpec>) {
        lock(&self.plugin_tools).insert(plugin.to_owned(), tools);
    }

    /// `plugin` has a start under way (its component compiles), with no list yet: where it is
    /// added it is [`crate::plugin::PluginHost::unsettled`] and offers nothing, until a
    /// [`crate::plugin::PluginHost::settle_starts`] that waits for it; from then on, `tools`.
    pub fn tools_once_settled(&self, plugin: &str, tools: Vec<ToolSpec>) {
        lock(&self.plugin_tools).remove(plugin);
        lock(&self.settle_tools).insert(plugin.to_owned(), tools);
    }

    /// Every [`crate::plugin::PluginHost::settle_starts`] from now on never ends, as a compile
    /// that lasts: only dropping it ends the wait.
    pub fn hang_settles(&self) {
        self.hang_settles.store(true, Ordering::SeqCst);
    }

    /// The `except` of each [`crate::plugin::PluginHost::settle_starts`] so far, in order.
    pub fn settles(&self) -> Vec<BTreeSet<String>> {
        lock(&self.settles).clone()
    }

    /// The plugins added to `workspace` that [`FakePlugins::tools_once_settled`] left starting.
    pub(super) fn unsettled_in(&self, workspace: &WorkspaceSlug) -> BTreeSet<String> {
        let added = self.added(workspace);
        let starting = lock(&self.settle_tools);
        let ids = added.iter().map(|grant| grant.plugin.to_string());
        ids.filter(|id| starting.contains_key(id)).collect()
    }

    /// [`crate::plugin::PluginHost::settle_starts`]: recorded, then the plugins starting in
    /// `workspace`, but those of `except`, offer their tools.
    pub(super) async fn settle(&self, workspace: &WorkspaceSlug, except: &BTreeSet<String>) {
        lock(&self.settles).push(except.clone());
        if self.hang_settles.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        for plugin in self.unsettled_in(workspace).difference(except) {
            let listed = lock(&self.settle_tools).remove(plugin);
            if let Some(tools) = listed {
                lock(&self.plugin_tools).insert(plugin.clone(), tools);
            }
        }
    }

    /// The next [`crate::plugin::PluginHost::restart`] of `plugin` makes `tools` what it
    /// offers ([`FakePlugins::set_plugin_tools`]): a backend that lists other tools once
    /// started again.
    pub fn tools_after_restart(&self, plugin: &str, tools: Vec<ToolSpec>) {
        lock(&self.restart_tools).insert(plugin.to_owned(), tools);
    }

    /// Queues the next tool call's outcome.
    pub fn push(&self, outcome: Result<ToolOutcome, PluginError>) {
        lock(&self.outcomes).push_back(outcome);
    }

    /// The next tool call never answers; dropping it counts in [`FakePlugins::cancelled`].
    pub fn hang_next(&self) {
        self.hang_next.store(true, Ordering::SeqCst);
    }

    /// Tool calls dropped before they answered.
    pub fn cancelled(&self) -> usize {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// The tool calls so far.
    pub fn calls(&self) -> Vec<FakeCall> {
        lock(&self.calls).clone()
    }

    /// Queues the next handler call's outcome.
    pub fn push_handler(&self, outcome: Result<Value, PluginError>) {
        lock(&self.handler_outcomes).push_back(outcome);
    }

    /// Every handler call to `plugin` answers `outcome` from now on, before the queue of
    /// [`FakePlugins::push_handler`]: for calls made at once, whose order is not fixed.
    pub fn answer_handler(&self, plugin: &str, outcome: Result<Value, PluginError>) {
        lock(&self.handler_answers).insert(plugin.to_owned(), outcome);
    }

    /// Every call of `method` (`worktree.end`) to `plugin` answers `outcome` from now on, before
    /// [`FakePlugins::answer_handler`] and the queue: a plugin whose methods answer differently.
    pub fn answer_method(&self, plugin: &str, method: &str, outcome: Result<Value, PluginError>) {
        lock(&self.method_answers).insert((plugin.to_owned(), method.to_owned()), outcome);
    }

    /// The handler calls so far.
    pub fn handler_calls(&self) -> Vec<FakeCall> {
        lock(&self.handler_calls).clone()
    }

    /// The conversation title each [`PluginHost::call_tool_titled`] was given, in order.
    pub fn tool_titles(&self) -> Vec<String> {
        lock(&self.tool_titles).clone()
    }

    /// The working folder each [`PluginHost::call_tool_for`] was given, in order.
    pub fn tool_folders(&self) -> Vec<Option<PathBuf>> {
        lock(&self.tool_folders).clone()
    }

    /// The handler and timeout of each [`PluginHost::call_handler_within`] so far.
    pub fn handler_timeouts(&self) -> Vec<(String, std::time::Duration)> {
        lock(&self.handler_timeouts).clone()
    }

    /// How many times [`PluginHost::warm`] was called.
    pub fn warmed(&self) -> usize {
        self.warmed.load(Ordering::SeqCst)
    }

    /// Answers [`PluginHost::place`] with `place` from now on (by default, the OS only).
    pub fn set_place(&self, place: HostPlace) {
        *lock(&self.place) = Some(place);
    }

    /// Answers [`PluginHost::snapshot`] with `snapshot` from now on, whatever the workspace
    /// (by default, no plugin).
    pub fn set_snapshot(&self, snapshot: PluginsSnapshot) {
        *lock(&self.snapshot) = snapshot;
    }

    /// Lends `files` as `plugin`'s agent files ([`PluginHost::agent_files`]).
    pub fn set_agent_files(&self, plugin: &str, files: Vec<crate::agent_file::AgentText>) {
        lock(&self.agent_files).insert(plugin.to_owned(), files);
    }

    /// Reads `plugin` from the local folder `dir` from now on ([`PluginHost::source_folder`]);
    /// by default every plugin is installed (no source folder).
    pub fn set_source_folder(&self, plugin: &str, dir: impl Into<PathBuf>) {
        lock(&self.source_folders).insert(plugin.to_owned(), dir.into());
    }

    /// Answers [`PluginHost::sync_local_folder`] with `sync` from now on.
    pub fn set_folder_sync(&self, sync: crate::plugin::local_folder::FolderSync) {
        *lock(&self.folder_sync) = sync;
    }

    /// Answers [`PluginHost::found`] with `found` from now on.
    pub fn set_found(&self, found: Found) {
        *lock(&self.found) = found;
    }

    /// Each [`PluginHost::set_workspace_folder`] so far, in order.
    pub fn folders(&self) -> Vec<(WorkspaceSlug, Option<PathBuf>)> {
        lock(&self.folders).clone()
    }

    /// What [`PluginHost::set_added`] last set for `workspace` (empty if never).
    pub fn added(&self, workspace: &WorkspaceSlug) -> Vec<PluginGrant> {
        lock(&self.added)
            .get(workspace)
            .cloned()
            .unwrap_or_default()
    }

    /// Answers [`PluginHost::locate_programs`] from `programs`: a name not in it is not found.
    pub fn set_programs(&self, programs: BTreeMap<String, PathBuf>) {
        *lock(&self.programs) = programs;
    }

    /// Answers [`PluginHost::version_outputs`] from `versions` (name → `--version` output).
    pub fn set_versions(&self, versions: BTreeMap<String, String>) {
        *lock(&self.versions) = versions;
    }

    /// How many views of `plugin` are open in `workspace`, as [`PluginHost::view_opened`] and
    /// [`PluginHost::view_closed`] counted them.
    pub fn open_views(&self, workspace: &WorkspaceSlug, plugin: &str) -> usize {
        lock(&self.open_views)
            .get(&(workspace.clone(), plugin.to_owned()))
            .copied()
            .unwrap_or(0)
    }

    /// Each [`PluginHost::set_idle_stop`] so far, in order.
    pub fn idle_stops(&self) -> Vec<(WorkspaceSlug, Option<std::time::Duration>)> {
        lock(&self.idle_stops).clone()
    }

    /// The names of each [`PluginHost::locate_programs`] call so far.
    pub fn located(&self) -> Vec<Vec<String>> {
        lock(&self.located).clone()
    }

    /// Answers [`PluginHost::component_digest`] for `plugin` with `digest` from now on.
    pub fn set_digest(&self, plugin: &str, digest: &str) {
        lock(&self.digests).insert(plugin.to_owned(), digest.to_owned());
    }

    /// Answers [`PluginHost::place_of`] for `plugin` with `place` from now on (`None`: no copy
    /// found). A plugin never set is given at start from a folder named by its id when it is
    /// found, as the dev loop's plugins are, so every grant fits it.
    pub fn set_plugin_place(&self, plugin: &str, place: Option<GrantPlace>) {
        lock(&self.places).insert(plugin.to_owned(), place);
    }

    /// [`PluginHost::place_of`]: see [`FakePlugins::set_plugin_place`].
    pub(super) fn fake_place_of(&self, plugin: &str) -> Option<GrantPlace> {
        if let Some(place) = lock(&self.places).get(plugin) {
            return place.clone();
        }
        let found = lock(&self.found);
        let there = found.get(plugin).is_some() || found.refused.contains_key(plugin);
        there.then(|| GrantPlace::Given {
            path: plugin.to_owned(),
        })
    }

    /// Each [`PluginHost::set_allowed_once`] so far, in order.
    pub fn lent(&self) -> Vec<(WorkspaceSlug, PluginId, Allowances)> {
        lock(&self.lent).clone()
    }

    /// What the plugin's runner was lent when each tool call reached it, in order: the last
    /// [`PluginHost::set_allowed_once`] for its workspace and plugin before the call.
    pub fn lent_at_calls(&self) -> Vec<Allowances> {
        lock(&self.lent_at_calls).clone()
    }

    /// Each `reread <key>`, `reloaded <id>` and `swap <id> <version>` so far, in order.
    pub fn reloads(&self) -> Vec<String> {
        lock(&self.reloads).clone()
    }

    /// How many times [`PluginHost::shutdown`] was called.
    pub fn shutdowns(&self) -> usize {
        self.shutdowns.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Each [`PluginHost::restart`] so far, in order.
    pub fn restarts(&self) -> Vec<(WorkspaceSlug, String)> {
        lock(&self.restarts).clone()
    }

    /// Tool calls report their activities to `reporter` from now on, as a runner's reach the
    /// server's sink while the call runs.
    pub fn set_reporter(&self, reporter: Reporter) {
        *lock(&self.reporter) = Some(reporter);
    }

    /// The next tool call reports `activities` (to the reporter) before it answers.
    pub fn report_next(&self, activities: Vec<Activity>) {
        lock(&self.reports).push_back(activities);
    }

    /// Answers [`PluginHost::details`] for `details.id` from now on.
    pub fn add_details(&self, details: PluginDetails) {
        lock(&self.details).push(details);
    }

    /// Answers [`PluginHost::guide`] for `plugin`, in every workspace, with `guide` from now
    /// on (`None`: its manifest names none). Any other plugin is not found.
    pub fn set_guide(&self, plugin: &str, guide: Option<&str>) {
        lock(&self.guides).insert(plugin.to_owned(), guide.map(str::to_owned));
    }
}
