//! Params and results of the methods about a plugin's process and programs beyond calls:
//! `plugin.detectPrograms` (**Detect again**) and `plugin.viewOpened` / `plugin.viewClosed`
//! (the open views that keep a plugin from its idle stop). Their TypeScript twins are generated
//! by ts-rs into `bindings/`.

use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::permissions::Permissions;
use papote_core::plugin::program_check::ProgramCheck;
use papote_core::plugin::reload::PluginReload;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `plugin.detectPrograms` params: find the plugin's granted programs again in the workspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginDetectProgramsParams {
    /// The workspace it is added to.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
}

/// `plugin.detectPrograms` result: each `programs.always` entry as found now, in the manifest's
/// order, and recorded so in the plugin's grant there. A running plugin's runner gets the new
/// paths at once. The store page (`plugin.details` with the workspace) shows the same.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginDetectProgramsResult {
    /// Path, version and state (`found`, `missing`, `too-old`, `too-new`, `unknown-version`).
    pub programs: Vec<ProgramCheck>,
}

/// `plugin.viewOpened` and `plugin.viewClosed` params: one view of the plugin (a tab, a pane, a
/// card, a status item's view) opened or closed in this connection's shell. While one is open
/// the plugin is not stopped idle. Each `viewOpened` is matched by one `viewClosed`; the views
/// a connection still holds when it ends are closed then. Both answer `{}`; `viewOpened` is
/// `-32001` for an unknown workspace, `-32602` past 1000 open views on one connection; a
/// `viewClosed` that matches no open view changes nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginViewOpenParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
}

/// `plugin.reload` params: read the plugin's `plugin.json` again from its folder and put it in
/// force everywhere it is added (**Reload**). Instance-wide, like the plugins found. Answers
/// `PluginReloadResult` `{ plugin, version, ungranted }`, then every connection gets
/// `plugin.reloaded` `{ plugin }`. A manifest that no longer reads or names another id is
/// `-32602` and the plugin stays as it was; an unknown key is `-32001`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginReloadParams {
    /// The plugin's id, or a refused folder's `folder:<name>` key.
    pub plugin: String,
}

/// `plugin.grantNew` params: the person confirmed, in `workspace`, what `plugin.reload`, an
/// update or `plugin.ungranted` said the manifest asks for beyond the grant there. Answers
/// `{}`; refused `-32002` `changed` when `permissions` is no longer exactly what is new (read
/// it again and ask again), `-32003` while another change of the workspace's plugins is under
/// way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginGrantNewParams {
    /// The workspace it is added to.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
    /// `ungranted[].permissions` of that workspace, as shown.
    pub permissions: Permissions,
    /// The new items left unticked on the update card (`ungranted[].requests[].item`): not
    /// granted, and not asked again. Each must be one of the new items, else `-32602`.
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub declined: Vec<String>,
}

/// `plugin.ungranted` params: what the added plugins' manifests, as read now (at start, from
/// disk), ask for beyond their grants, which no Reload or update asked the person yet. A window
/// calls it when it connects. Answers [`PluginUngrantedResult`]; an unknown `workspace` is
/// `-32001`. Read only: it grants, starts and changes nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginUngrantedParams {
    /// Only this workspace; every workspace when left out.
    #[serde(default)]
    #[ts(optional)]
    pub workspace: Option<WorkspaceSlug>,
}

/// `plugin.ungranted` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginUngrantedResult {
    /// One entry per plugin with something to ask, in the shape `plugin.reload` answers (its
    /// `ungranted` never empty, its `heldBack` always empty: a held-back plugin shows failed on
    /// the plugins topic), the workspaces in order: confirmed per workspace with
    /// `plugin.grantNew`, or dismissed with `plugin.dismissNew`. Leaves out what a grant
    /// covers, what is blocked, and what the person left unticked, removed or dismissed; a
    /// manifest asking for something else is listed again.
    pub plugins: Vec<PluginReload>,
}

/// `plugin.dismissNew` params: the person closed the card that asked for `permissions`
/// (`ungranted[].permissions` of that workspace, from `plugin.ungranted`, `plugin.reload` or an
/// update) without granting them. Each item of it still new is recorded with the grant and not
/// asked again; one no longer new is passed over. Answers `{}`; nothing is granted or blocked.
/// A workspace or plugin unknown or not added is `-32001`; another change of the workspace's
/// plugins under way `-32003`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginDismissNewParams {
    /// The workspace it is added to.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
    /// What the card showed.
    pub permissions: Permissions,
}

/// `plugin.revoke` params: take `permissions` out of the plugin's grant in `workspace` (the
/// plugin settings page's "What it may touch"). `permissions` names the entries to take, in
/// the grant's shape and as written there (`added.permissions` of `["plugins", id]` on the
/// topic `workspace/<slug>/plugins`); a secret is matched by its id. All are taken or none:
/// one no longer in the grant is `-32002` `changed` (read the grant again and ask again),
/// naming none `-32602`, a workspace or plugin unknown or not added `-32001`, another change of
/// the workspace's plugins under way `-32003`. Answers [`PluginRevokeResult`]; the topic then
/// sets `["plugins", id]` with the reduced grant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginRevokeParams {
    /// The workspace it is added to.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
    /// The entries to take back.
    pub permissions: Permissions,
}

/// `plugin.permissions` params: the plugin's Granted and Blocked lists in `workspace` (the plugin
/// settings page's "What it may touch"). Answers [`papote_core::plugin::permissions_view::PermissionsView`];
/// a workspace or plugin unknown or not added is `-32001`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginPermissionsParams {
    /// The workspace it is added to.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
}

/// `plugin.changePermissions` params: **Remove**, **Block** and **Unblock** on the plugin's page.
/// All of it applies or none: an item not where it should be is `-32602`, another change of the
/// workspace's plugins under way `-32003`. Answers [`PluginChangePermissionsResult`]; the topic
/// then sets `["plugins", id]` with the new grant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginChangePermissionsParams {
    /// The workspace it is added to.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
    /// What to take out, block and unblock, as written.
    pub change: papote_core::plugin::permissions_view::ItemsChange,
}

/// `plugin.changePermissions` result.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginChangePermissionsResult {
    /// The two lists as they are now.
    pub permissions: papote_core::plugin::permissions_view::PermissionsView,
    /// Whether the plugin was restarted for a file root that left Granted (as `plugin.revoke`).
    pub restarted: bool,
}

/// `plugin.revoke` result. Network, programs and secrets are withdrawn from a running plugin
/// at once, host capabilities and embed origins as the shell reads the new grant. A file root
/// is fixed when the plugin starts, so when one is revoked from a plugin starting or running,
/// the server restarts it there (a call under way ends with it): nothing is left for the
/// shell to offer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginRevokeResult {
    /// Whether the plugin was restarted for a revoked file root. `false` when no file root was
    /// revoked, when it was not running (its next start has the reduced grant), or when the
    /// restart failed (the topic shows the failure; the grant is reduced all the same).
    pub restarted: bool,
}
