//! The auto-update policy's rules (wiki: Updates and distribution › Updates and the policy,
//! row 203 step 11): which offers the policy applies by itself, which plans it must leave for
//! the person, and what the person is told after. Pure: the server makes the plan, checks the
//! turns and installs; this module only decides.
//!
//! An offer is applied by itself only when **all** hold:
//! - the policy takes it ([`policy_applies`]): **Patch and security only** a patch or a
//!   security fix, **All compatible** every offer, **Ask** and **Never** none;
//! - its plan is a plain update with no `problems`, no `conflicts`, no added permission and no
//!   power gained beyond its permissions (a new agent, a changed `note`, a dropped or lowered
//!   `confirm` mark, a new contribution to another plugin's slot, …) ([`left_for_the_person`]): "added
//!   permissions always ask", even under All compatible. This also bounds the `security` flag,
//!   which the source sets on its own word: a version taken because it is flagged can gain
//!   nothing the person did not grant (wiki: Plugin abuse review, finding 5);
//! - no agent turn is in progress in a workspace where the plugin is added (row 203 D11), which
//!   the server checks through the engine.
//!
//! Anything else stays an offer, for **Update** or **Review update**.

use super::install_plan::{InstallKind, InstallPlan};
use super::names::PluginId;
use super::sources::{PluginUpdatePolicy, SourceId};
use super::updates::{UpdateChange, UpdateOffer};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The server notification sent to every window after an update applied by the policy, before
/// `plugin.installedChanged` (and `plugin.reloaded` when what runs changed). The bell entry
/// raised with it carries the same [`PluginAutoUpdated`].
pub const PLUGIN_AUTO_UPDATED: &str = "plugin.autoUpdated";

/// An update the policy applied by itself: `plugin.autoUpdated` params, and the
/// `pluginUpdated` of its bell entry. **Undo** is `plugin.undoInstall { plugin }`, which puts
/// `from` back while it is still the version kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PluginAutoUpdatedParams")]
pub struct PluginAutoUpdated {
    /// The plugin.
    pub plugin: PluginId,
    /// Its display name, from the new version's manifest.
    pub name: String,
    /// The version it had: what Undo puts back.
    pub from: String,
    /// The version it has now.
    pub to: String,
    /// The source it came from (its own source).
    pub source: SourceId,
    /// How far it moved.
    pub change: UpdateChange,
    /// A version it took is a security fix.
    pub security: bool,
}

/// Whether `policy` applies `offer` by itself (before the plan and the turns are looked at).
pub fn policy_applies(policy: PluginUpdatePolicy, offer: &UpdateOffer) -> bool {
    match policy {
        PluginUpdatePolicy::Ask | PluginUpdatePolicy::Never => false,
        PluginUpdatePolicy::PatchSecurity => offer.change == UpdateChange::Patch || offer.security,
        PluginUpdatePolicy::AllCompatible => true,
    }
}

/// Marks the offers the server will apply itself ([`UpdateOffer::automatic`], row 203 D22):
/// those `policy` takes and `left` (a plan already found to need the person) does not name.
/// Every other offer is marked not automatic. Whether the plan adds a permission is known only
/// after the download, so until then the flag means "the policy allows it".
pub fn mark_automatic(
    offers: &mut [UpdateOffer],
    policy: PluginUpdatePolicy,
    left: impl Fn(&UpdateOffer) -> bool,
) {
    for offer in offers {
        offer.automatic = policy_applies(policy, offer) && !left(offer);
    }
}

/// Why a plan the policy would apply is left for the person instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftForThePerson {
    /// It cannot be installed as it is (a range, a requirement, a dependent).
    Problems,
    /// It asks for a permission the installed version did not: in the block the cards draw, or
    /// a requested item the block cannot say (a glob).
    AddsPermissions,
    /// It can do more beyond its permissions: it lends a new agent, changes its `note`, drops
    /// or lowers a `confirm` mark, contributes to another plugin's slot, drops a setting's
    /// `sensitive`, marks a view `actsForPerson`, claims a link scheme or fence language, binds
    /// a global key, or claims more of Papote's interface (a page view, a `ui` entry, a hook or
    /// its write access, a frame origin) ([`super::install_plan::PowerChanges`]).
    GainsPowers,
    /// It conflicts with a plugin found.
    Conflicts,
    /// It is not an update of the installed version (the record changed meanwhile).
    NotAnUpdate,
}

/// `None` when `plan` may be applied without asking; else why it may not.
pub fn left_for_the_person(plan: &InstallPlan) -> Option<LeftForThePerson> {
    if !plan.problems.is_empty() {
        Some(LeftForThePerson::Problems)
    } else if plan.permissions.adds_any() {
        Some(LeftForThePerson::AddsPermissions)
    } else if !plan.powers.is_empty() {
        Some(LeftForThePerson::GainsPowers)
    } else if !plan.conflicts.is_empty() {
        Some(LeftForThePerson::Conflicts)
    } else if plan.kind != InstallKind::Update {
        Some(LeftForThePerson::NotAnUpdate)
    } else {
        None
    }
}

/// The bell entry's title: "Files updated to 1.2.1 (patch)", with ", security fix" when it
/// took one.
pub fn bell_title(name: &str, offer: &UpdateOffer) -> String {
    let change = match offer.change {
        UpdateChange::Patch => "patch",
        UpdateChange::Minor => "minor",
        UpdateChange::Major => "major",
    };
    let security = if offer.security { ", security fix" } else { "" };
    format!("{name} updated to {} ({change}{security})", offer.offered)
}

#[cfg(test)]
#[path = "auto_update_tests.rs"]
mod tests;
