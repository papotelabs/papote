//! The [`PluginHost`] trait: the core's port to plugins, implemented by `papote-plugin-host`
//! and faked in tests ([`super::fake::FakePlugins`]).

use super::added::{Found, PluginGrant};
use super::details::PluginDetails;
use super::mcp::ToolOutcome;
use super::names::PluginId;
use super::unknown;
use super::view::{PluginsSnapshot, StatusValue};
use super::{
    Asset, ConversationRef, PluginError, granted_roots, install_package, live_grant, local_folder,
    settings, unusable, view_ref,
};
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::provider::ToolSpec;
use async_trait::async_trait;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The core's port to plugins: every call the engine or the server makes on a plugin goes
/// through it. Implemented by `papote-plugin-host`; faked in tests ([`super::fake::FakePlugins`]).
///
/// The server never calls it directly: it goes through the [`super::gateway::PluginGateway`], where
/// permission checks and the Activity log will go. The engine calls [`PluginHost::tools`] and
/// [`PluginHost::call_tool`] itself, within a turn.
///
/// Calls start the plugin's process on demand. A plugin that fails is left out of
/// [`PluginHost::tools`]; its calls fail with [`PluginError::Unavailable`]. `plugin` is the
/// key the snapshot lists: a plugin's id, or `folder:<name>` for a refused manifest, which
/// never receives calls (they fail with [`PluginError::Unavailable`]).
///
/// **Per workspace:** only the plugins added to a workspace ([`PluginHost::set_added`]) run,
/// offer tools and take calls there; a call to any other is [`PluginError::NotFound`]. A
/// workspace the host was never told about has none added. [`PluginHost::details`] and
/// [`PluginHost::asset`] are instance-wide and serve every plugin found.
#[async_trait]
pub trait PluginHost: Send + Sync {
    /// Tools to offer the model for one step, with wire names (`demo__roll_dice`): those of
    /// the plugins running or whose list is known from an earlier start. A plugin never
    /// started is started (all in parallel, under one start timeout); one still starting is
    /// not waited for and is offered on a later step.
    async fn tools(&self, workspace: &WorkspaceSlug) -> Vec<ToolSpec>;

    /// The plugins added to `workspace` (keys, as the snapshot lists them) whose start is under
    /// way, its component's compile included, or due at the next [`PluginHost::tools`]: what
    /// they offer is not settled yet. None by default: a host that starts nothing.
    fn unsettled(&self, _workspace: &WorkspaceSlug) -> BTreeSet<String> {
        BTreeSet::new()
    }

    /// Waits until the plugins [`PluginHost::unsettled`] in `workspace` have started or failed
    /// to, their component's compile included, so the next [`PluginHost::tools`] lists what
    /// they offer. Those of `except` are left alone: the engine gives the plugins that were
    /// unsettled before the call it waits after, so only the starts that call caused (a plugin
    /// it added, read again from its folder or started again) hold its result back.
    ///
    /// Bounded by what bounds a start: its compile's limit, then the start timeout. Dropping
    /// the future (the person stopped the turn) ends the wait and no start. The engine calls it
    /// only after a call that may have changed the tools of an agent whose list is fixed while
    /// it runs, never before a step. Nothing by default: nothing to wait for.
    async fn settle_starts(&self, _workspace: &WorkspaceSlug, _except: &BTreeSet<String>) {}

    /// Calls the bare `tool` of `plugin` (MCP `tools/call`).
    ///
    /// **Cancelling:** dropping the returned future before it completes cancels the call. The
    /// host then sends the plugin MCP's `notifications/cancelled` `{ requestId, reason }` for
    /// that request, best effort: the plugin may ignore it and its process is not killed. The
    /// engine drops it when the person stops the turn. A fake records the drop.
    async fn call_tool(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> Result<ToolOutcome, PluginError>;

    /// Calls `handler` on the plugin's backend with `args` (a view's `call`): a JSON object, or
    /// `null` for `{}`. Protocol methods are refused ([`super::names::check_handler`]).
    async fn call_handler(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        handler: &str,
        args: Value,
    ) -> Result<Value, PluginError>;

    /// [`PluginHost::call_handler`] with its own `timeout` in place of the host's handler
    /// timeout: for a call that is slow by nature (`<handler>.create` of a working folder, a
    /// git worktree on a big repository). The default ignores `timeout`.
    async fn call_handler_within(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        handler: &str,
        args: Value,
        timeout: std::time::Duration,
    ) -> Result<Value, PluginError> {
        let _ = timeout;
        self.call_handler(workspace, plugin, handler, args).await
    }

    /// [`PluginHost::call_handler_within`] for `<handler>.end` of a working-folder end action,
    /// made because the person pressed End on `conversation`: a host that tells callers apart lets
    /// what the plugin asks of the core while serving it attach conversation meta items to that
    /// conversation, which it learns here and never from the plugin. The default is
    /// `call_handler_within`.
    async fn call_end_handler(
        &self,
        conversation: &ConversationId,
        workspace: &WorkspaceSlug,
        plugin: &str,
        handler: &str,
        args: Value,
        timeout: std::time::Duration,
    ) -> Result<Value, PluginError> {
        let _ = conversation;
        self.call_handler_within(workspace, plugin, handler, args, timeout)
            .await
    }

    /// [`PluginHost::call_tool`] made by a turn of `conversation`: the host may let what the
    /// plugin asks of the core while serving it act for that conversation (its browser page,
    /// Browser plugin decision 14). The engine calls this one; a host that tells callers apart
    /// overrides it.
    ///
    /// `working_folder` is the conversation's working folder, absolute (the workspace folder
    /// when it has none of its own; `None` when the workspace has no folder either): a host
    /// that speaks MCP sets it as `params._meta["papote/workingFolder"]` of the `tools/call`,
    /// for the plugin to use as its root, and the workspace folder it knows, when there is one,
    /// as `params._meta["papote/workspaceFolder"]` (the same display), so the plugin can tell
    /// a worktree inside the workspace and make it relative.
    async fn call_tool_for(
        &self,
        conversation: &ConversationId,
        working_folder: Option<&std::path::Path>,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> Result<ToolOutcome, PluginError> {
        let _ = (conversation, working_folder);
        self.call_tool(workspace, plugin, tool, input).await
    }

    /// [`PluginHost::call_tool_for`] that also tells the plugin which conversation calls: a host
    /// that speaks MCP sets `params._meta["papote/conversation"] = { id, title }` (`title` is
    /// the conversation's title as it is at the call, `""` when it has none). The plugin shows
    /// it and trusts nothing of it. The engine calls this one; the default drops the title.
    async fn call_tool_titled(
        &self,
        conversation: ConversationRef<'_>,
        working_folder: Option<&std::path::Path>,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        tool: &str,
        input: &Value,
    ) -> Result<ToolOutcome, PluginError> {
        let id = conversation.id;
        self.call_tool_for(id, working_folder, workspace, plugin, tool, input)
            .await
    }

    /// [`PluginHost::call_handler`] for a plugin's **view**, the person acting in the shell
    /// (`plugin.call`), as against a slot, link or search call the core makes. `view` is the
    /// view the shell says made the call: one the plugin's manifest does not declare is
    /// refused ([`PluginError::Invalid`]); what the plugin asks of the core while serving the
    /// call acts for the person only when the manifest marks that view `actsForPerson`
    /// (Browser plugin, decisions 14 and 16). A host that tells callers apart overrides it.
    async fn call_view(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        view: Option<&view_ref::ViewRef>,
        handler: &str,
        args: Value,
    ) -> Result<Value, PluginError> {
        let _ = view;
        self.call_handler(workspace, plugin, handler, args).await
    }

    /// [`PluginHost::call_view`] for a view that asked for progress (`plugin.call`
    /// `progress: true`), whose progress reaches `progress`: a host that speaks MCP puts
    /// `params._meta.progressToken` in the call, lets each `notifications/progress` for it move
    /// the handler timeout on (within [`super::handler_progress::HANDLER_PROGRESS_CAP`]) and
    /// hands the reports to `progress`, at most 4 a second, all before the call returns. The
    /// default reports nothing.
    async fn call_view_with_progress(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        view: Option<&view_ref::ViewRef>,
        handler: &str,
        args: Value,
        progress: super::handler_progress::ProgressSink,
    ) -> Result<Value, PluginError> {
        let _ = progress;
        self.call_view(workspace, plugin, view, handler, args).await
    }

    /// Asks a handler status item for its value again; the value is also published on the
    /// `workspace/<slug>/plugins` topic.
    async fn refresh_status(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        item: &str,
    ) -> Result<StatusValue, PluginError>;

    /// The source of a view module the plugin's manifest declares, at most 2 MiB. Any other
    /// path is refused, so the shell cannot read the plugin's other files.
    async fn view_source(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        path: &str,
    ) -> Result<String, PluginError>;

    /// The full guide of `plugin`, added to `workspace`: the text of the file its manifest's
    /// `guide` names, for `papote.guide`. `Ok(None)` when the manifest names none; a plugin
    /// not added there is [`PluginError::NotFound`]. Starts nothing. The default knows none.
    async fn guide(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<Option<String>, PluginError> {
        Err(unknown(plugin))
    }

    /// Kills the plugin's process if any and starts it again; clears a failure. Its known
    /// tool list is kept until the new process answers `tools/list`.
    async fn restart(&self, workspace: &WorkspaceSlug, plugin: &str) -> Result<(), PluginError>;

    /// **Reload**, first half: reads the `plugin.json` of `plugin` (an id, or a refused
    /// folder's `folder:<name>` key) again from its folder and replaces it among the plugins
    /// found; nothing restarts yet ([`PluginHost::reloaded`]). Returns the id it has now. A
    /// manifest that no longer reads, or names another id, is refused and the plugin stays as
    /// it was (a refused folder's error is replaced by the new one).
    async fn reread(&self, plugin: &str) -> Result<PluginId, PluginError> {
        Err(unknown(plugin))
    }

    /// **Reload**, second half: puts the manifest [`PluginHost::reread`] read in force in
    /// every workspace `plugin` is added to: its process there stopped and, when it ran,
    /// started again from a new dev copy, its views and settings published again, the owners
    /// of the slots it fills told.
    fn reloaded(&self, _plugin: &PluginId) {}

    /// An installed plugin changed on disk (an install, **Undo**, a removal): its catalogue
    /// entry is replaced by the version `now` names, added when it had none, or dropped when
    /// `now` is `None`. A local plugin of its id that shadows it only has its `shadows`
    /// updated and keeps running. Returns whether what runs under that id changed: then
    /// [`PluginHost::reloaded`] puts it in force (nothing restarts before). The default knows
    /// no installed plugin and changes nothing.
    async fn swap_installed(
        &self,
        _plugin: &PluginId,
        _now: Option<install_package::InstalledNow>,
    ) -> Result<bool, PluginError> {
        Ok(false)
    }

    /// A saved local folder source came or went (build step 14): with `present`, the plugin
    /// folders of `folder` (it holds one plugin or several) not yet in the catalogue are read
    /// in place and added, a valid one hiding an installed plugin of its id, and those already
    /// there are read again (a Reload's first half); without, the entries read from it are
    /// dropped. Returns what to put in force
    /// ([`PluginHost::reloaded`]). The default knows no folder and changes nothing.
    async fn sync_local_folder(
        &self,
        _folder: &std::path::Path,
        _present: bool,
    ) -> Result<local_folder::FolderSync, PluginError> {
        Ok(local_folder::FolderSync::default())
    }

    /// The server is stopping: every plugin process is stopped (given its grace to end on its
    /// own) and none starts again. Returns once they are gone. The default has none to stop.
    async fn shutdown(&self) {}

    /// Stops every live run of `workspace`, in any plugin's table of runs, whose folder is
    /// `folder` (relative to the workspace folder: a conversation's working folder about to be
    /// ended) or lies inside it, compared as canonical paths, without case on Windows. Each
    /// record says the folder's end stopped it. Waits at most `within` for their process trees
    /// to end; one still live then is reported, its stop going on. Never fails: a folder that
    /// is not there holds no run. The default holds no runs.
    async fn stop_runs_under(
        &self,
        _workspace: &WorkspaceSlug,
        _folder: &str,
        _within: std::time::Duration,
    ) -> super::working_folder_runs::FolderRunsStopped {
        super::working_folder_runs::FolderRunsStopped::default()
    }

    /// Removes what the plugins kept on disk for `workspace` (their data and cache folders, keyed
    /// by slug): called once it is deleted, and at a creation, for what an older deletion left, so
    /// a new workspace of the same slug never inherits it. Fails with why. The default keeps none.
    async fn forget_workspace_files(&self, _workspace: &WorkspaceSlug) -> Result<(), String> {
        Ok(())
    }

    /// Every plugin found, valid or refused, for the add and remove rules. Starts nothing.
    fn found(&self) -> Found;

    /// Where Papote runs (OS, app data folder, home) and, given `workspace`, whether that
    /// workspace has a folder as the host was last told ([`PluginHost::set_workspace_folder`]),
    /// for the roots a plugin could not start with ([`unusable::HostPlace::unusable_roots`]) on
    /// the add card, the add plan, the topic's views and the store page (`None`: no workspace,
    /// no `noFolder`). The default knows only the OS: a host without wasm plugins judges no
    /// folder.
    fn place(&self, _workspace: Option<&WorkspaceSlug>) -> unusable::HostPlace {
        unusable::HostPlace::os_only()
    }

    /// Where each of `names` (granted program names, [`PluginGrant::program_names`])
    /// is found on the `PATH`, for the paths a grant records. A name not found has no entry.
    /// Called when a plugin is added and by **Detect again**, never when a plugin starts.
    async fn locate_programs(&self, names: &[String]) -> BTreeMap<String, PathBuf>;

    /// What `<path> --version` printed (standard output, then standard error), for each of
    /// `programs` (name → path, as [`PluginHost::locate_programs`] found them), run with a
    /// clean environment and a short timeout, all at once. A program that could not be run, or
    /// not in time, has no entry. The core reads the version from it
    /// ([`super::program_check::first_semver`]). Called with `locate_programs`, never at start. The
    /// default runs nothing.
    async fn version_outputs(
        &self,
        _programs: &BTreeMap<String, PathBuf>,
    ) -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    /// The SHA-256 (lowercase hex) of the wasm component of `plugin` as found now, for its
    /// grant to record ([`PluginGrant::component_sha256`]); `None` for a plugin found
    /// without a wasm component, or one that cannot be read. Called when a plugin is added and
    /// when an old record's kind is completed at start. The default knows no component.
    async fn component_digest(&self, _plugin: &str) -> Option<String> {
        None
    }

    /// Where the copy of `plugin` found now lives, a refused one included when its
    /// `plugin.json` names the id; `None` when none is found. What every grant is checked
    /// against ([`super::in_force::InForce`]). The default knows none: nothing is held back.
    fn place_of(&self, _plugin: &str) -> Option<super::grant_place::GrantPlace> {
        None
    }

    /// Sets the plugins added to `workspace` (the store holds the records; the core tells the
    /// host after each change and once at start). A plugin no longer in the list has its
    /// process stopped there at once (a start under way is stopped when it ends) and its calls
    /// refused; one new in the list starts on demand. Publishes `set ["plugins", key]` for
    /// each plugin whose view changed (`null` when the key leaves the snapshot).
    fn set_added(&self, workspace: &WorkspaceSlug, added: Vec<PluginGrant>);

    /// Sets what **Allow once** lends `plugin` in `workspace` for the turns still running
    /// ([`live_grant::Allowances`], replacing what was lent before; empty withdraws it all).
    /// A wasm plugin's runner honours it at once, with its recorded grant
    /// ([`live_grant::GRANT_UPDATE`]), and at each start while it is lent. A recorded grant
    /// changed by [`PluginHost::set_added`] is likewise sent to the running runner, so an
    /// **Always allow** of a host, program or secret applies at once; a file root waits for
    /// the next start. The default ignores it: a host without a runner lends nothing.
    fn set_allowed_once(
        &self,
        _workspace: &WorkspaceSlug,
        _plugin: &PluginId,
        _lent: live_grant::Allowances,
    ) {
    }

    /// `plugin`'s secret `id` was given a value (`set`) or cleared, through the secret store:
    /// each running process of `plugin` whose recorded grant in its workspace declares `id`
    /// is sent [`super::secrets::SECRET_CHANGED`], never the value. Nothing starts; a process
    /// not running reads the secret at its next call. The default ignores it.
    fn secret_changed(&self, _plugin: &PluginId, _id: &str, _set: bool) {}

    /// The connected account `target` (`<provider>/<key>`) changed: each running process whose
    /// recorded grant in its workspace holds `account:<target>` is sent
    /// [`super::accounts::ACCOUNT_CHANGED`] with `status` (`missing` once signed out), never a
    /// token. Nothing starts. The default ignores it.
    fn account_changed(&self, _target: &str, _status: super::accounts::PluginAccountStatus) {}

    /// Sets the folder of `workspace` (`Workspace::folder`), which `${workspace}` of a wasm
    /// plugin's grant resolves to; `None`: it has none. The core tells the host once at start
    /// for every workspace, and after each change. A change restarts the workspace's wasm
    /// plugins that are running or starting, and clears the failure of those that failed, so
    /// the next start uses the new folder; native plugins are not concerned.
    fn set_workspace_folder(&self, workspace: &WorkspaceSlug, folder: Option<PathBuf>);

    /// Sets how long a plugin process of `workspace` may stay idle before it is stopped
    /// ([`crate::conversation::WorkspaceSettings::plugin_idle_stop`]; `None`: never). The core
    /// tells the host once at start for every workspace and after each change; a workspace never
    /// told has the default (10 minutes). Idle means no call under way (tool, handler, status,
    /// slot), no view open ([`PluginHost::view_opened`]) and no program of its runner running,
    /// for that long since the last of them ended. A plugin whose manifest says
    /// `backend.keepAlive` is never stopped so. A stopped plugin shows `stopped-idle`, keeps
    /// its tool list and starts again on its next call. The default ignores it.
    fn set_idle_stop(&self, _workspace: &WorkspaceSlug, _after: Option<std::time::Duration>) {}

    /// A view of `plugin` opened in `workspace` (a tab, a pane, a card, a status view): while
    /// one is open the plugin is not idle. Each is matched by one [`PluginHost::view_closed`].
    /// The default ignores it.
    fn view_opened(&self, _workspace: &WorkspaceSlug, _plugin: &str) {}

    /// A view [`PluginHost::view_opened`] counted closed; its plugin's idle time starts again.
    /// The default ignores it.
    fn view_closed(&self, _workspace: &WorkspaceSlug, _plugin: &str) {}

    /// The snapshot of `workspace/<slug>/plugins`: every plugin found, each saying whether it
    /// is added there, plus the added ones no longer found (as failed). Starts nothing.
    fn snapshot(&self, workspace: &WorkspaceSlug) -> PluginsSnapshot;

    /// Starts, in the background, the idle plugins whose status items need a value, so the
    /// status bar fills once the shell watches the topic. Returns at once.
    fn warm(&self, workspace: &WorkspaceSlug);

    /// The store page of a plugin found (instance-wide: no workspace). Starts nothing. A
    /// refused manifest is [`PluginError::Unavailable`] with its fault.
    async fn details(&self, plugin: &str) -> Result<PluginDetails, PluginError>;

    /// The agent files `plugin`'s manifest lists under `agents`, paths relative to its folder
    /// (`crate::agent_file`). The default lends none.
    async fn agent_files(&self, _plugin: &str) -> Vec<crate::agent_file::AgentText> {
        Vec::new()
    }

    /// The folder `plugin` is read from, absolute, when that is a local folder (a debug build's
    /// `plugins/`, `--plugins-dir`, a saved folder source such as a workspace's
    /// `.papote/plugin`): the plugin's own source, read in place, to which the paths of
    /// [`PluginHost::agent_files`] are relative. `None` for an installed plugin, whose files
    /// an update overwrites, and for one not found. A lesson may edit an agent file only of a
    /// plugin whose source folder lies inside the workspace's
    /// ([`crate::learn::targets::plugin_file_target`]). Starts nothing; the default knows none.
    fn source_folder(&self, _plugin: &str) -> Option<PathBuf> {
        None
    }

    /// An image the plugin's manifest declares, by its path exactly as written there
    /// ([`super::manifest::Manifest::images`]); any other path is refused, so the shell cannot read
    /// the plugin's other files. Instance-wide, starts nothing.
    async fn asset(&self, plugin: &str, path: &str) -> Result<Asset, PluginError>;

    /// The schema and settings of `plugin`, added to `workspace`, as last read from its
    /// settings file (read now if it never was). Starts nothing. The default knows none.
    fn settings(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<settings::SettingsPage, PluginError> {
        Err(unknown(plugin))
    }

    /// Writes `key` of `plugin`'s settings file in `workspace` (`None`: back to its default;
    /// [`settings::edit::set_value`]), atomically, then reads it back as the watcher would: the
    /// running plugin gets `papote/settings.changed` and the view is published. The default
    /// knows none.
    async fn write_setting(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &str,
        _key: &str,
        _value: Option<Value>,
    ) -> Result<settings::SettingsPage, settings::SettingsError> {
        Err(unknown(plugin).into())
    }

    /// The folders `plugin`'s file selector may show in `workspace`: its recorded grant's
    /// `files.read` and `files.write` roots, resolved as its runner's pre-opens are
    /// ([`granted_roots::granted_roots`]). Empty when the grant names none or they cannot be
    /// resolved here (no workspace folder, a root this OS cannot use, one reaching Papote's
    /// data): the plugin could not reach them either. A plugin not added there is
    /// [`PluginError::NotFound`]. Starts nothing. The default knows none.
    fn granted_roots(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<Vec<granted_roots::GrantedRoot>, PluginError> {
        Err(unknown(plugin))
    }

    /// Sets the person's approvals of `sensitive` values in `workspace` (the store holds them;
    /// [`settings::service::SettingsService`] tells the host at start and after each change).
    /// The workspace's settings are resolved again with them. The default ignores them.
    fn set_setting_approvals(
        &self,
        _workspace: &WorkspaceSlug,
        _approvals: Vec<settings::SettingApproval>,
    ) {
    }

    /// Sets the settings of `workspace` kept on this computer ([`settings::local`]: the
    /// absolute folder settings), which the store holds and
    /// [`settings::service::SettingsService`] gives at start and after each change. The
    /// workspace's settings are resolved again with them; a running plugin is told what
    /// changed. The host forgets a plugin's entries when it is removed from the workspace, as the
    /// store does. The default ignores them.
    fn set_local_settings(&self, _workspace: &WorkspaceSlug, _values: Vec<settings::LocalSetting>) {
    }
}
