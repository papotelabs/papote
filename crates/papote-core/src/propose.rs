//! `papote.propose_plugin` and its `add-plugin` card (wiki: Core tools and cards,
//! `papote.propose_plugin` and `add-plugin`): the schema, the checks on the call, the card's
//! data read from the manifest (never from the agent), the person's answer and the result
//! text the model gets.
//!
//! **Add** grants every permission the card shows, of the plugin and of the plugins its
//! `requires` adds with it; so the add, when the person answers, is refused if what the
//! plugins ask for is no longer what the card showed.

use crate::permission_items::RiskSizes;
use crate::plugin::added::{AddPlan, PlannedPlugin};
use crate::plugin::host::{HostFlag, host_flags};
use crate::plugin::large::{ProgramFlag, program_flags};
use crate::plugin::manifest::{BackendKind, Manifest};
use crate::plugin::offers::OfferedPlugin;
use crate::plugin::permissions::Permissions;
use crate::plugin::power_ui::UiClaims;
use crate::plugin::request_view::{RequestView, ToolView, requests_of, tools_of};
use crate::plugin::sources::SourceId;
use crate::plugin::unusable::{HostPlace, UnusableRoot};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

/// Dotted name of the tool.
pub const PROPOSE_PLUGIN: &str = "papote.propose_plugin";

/// The tool's description for the model.
pub const PROPOSE_PLUGIN_DESCRIPTION: &str = "Propose adding a plugin to this workspace, by \
its id, with the reason it helps with what the person asked. Take the id from \
papote__search_plugins (or the installed plugins your instructions list); never guess it. The \
person sees what it lends and the permissions it asks for, and adds it or declines; the turn \
waits, and their choice is this call's result. Once added, its tools are available from your \
next step.";

/// Longest `reason`, in characters (*proposed* in the wiki).
pub const REASON_MAX: usize = 300;

/// The `id` property's description: where the agent takes an id from, since the schema names
/// none (a plugin a source offers is proposed too, and the sources are not read per step).
pub const ID_DESCRIPTION: &str = "The plugin's id, as papote__search_plugins gives it or \
as listed under \"Plugins you can propose\" in your instructions; never a guessed one.";

/// The answer to a call whose id names no plugin the agent can propose (none found, refused, or
/// experimental and hidden), so the agent looks it up instead of guessing again. It never says
/// which of those it was: a hidden plugin is not named.
pub const UNKNOWN_PLUGIN_ID: &str = "unknown plugin: look its id up with \
papote__search_plugins and propose it by the id the search gives; never guess an id.";

/// The `inputSchema` of `papote.propose_plugin`. The `id` has no `enum`: it takes a plugin a
/// source offers as well as an installed one, and an `enum` of the installed ones only would
/// refuse the others before the call reaches the core. Its description sends the model to
/// `papote.search_plugins`; the call is always checked against what is found and offered.
pub fn propose_plugin_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["id", "reason"],
        "properties": {
            "id": { "type": "string", "minLength": 1, "description": ID_DESCRIPTION },
            "reason": { "type": "string", "minLength": 1, "maxLength": REASON_MAX,
                "description": "What it will do for what the person asked." }
        }
    })
}

/// The arguments of a `papote.propose_plugin` call.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposeArgs {
    /// The plugin's id, as the agent wrote it (checked against the plugins found).
    pub id: String,
    /// Why, in the agent's words; shown on the card.
    pub reason: String,
}

/// Reads and checks the arguments; the reason is kept trimmed. The error text goes to the
/// model.
pub fn parse_propose(input: &Value) -> Result<ProposeArgs, String> {
    let mut args: ProposeArgs =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    args.reason = args.reason.trim().to_owned();
    let len = args.reason.chars().count();
    if len == 0 || len > REASON_MAX {
        return Err(format!(
            "invalid params: reason must be 1 to {REASON_MAX} characters"
        ));
    }
    Ok(args)
}

/// One contribution the plugin lends, as the card lists it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct LentContribution {
    /// The slot id (`shell.tab`, `conversation.card`, `files.editor.gutter`…).
    pub slot: String,
    /// Its name for the person: a tab's or status item's title (else its id), a card's kind,
    /// another slot's entry `id` when it has one; `null` otherwise.
    pub name: Option<String>,
}

/// What the plugin lends, from its manifest.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct Lends {
    /// Bare tool names the manifest lists early (`tools`); the real list comes when it runs.
    pub tools: Vec<String>,
    /// Agent file globs (`agents`).
    pub agents: Vec<String>,
    /// Its contributions, slot by slot.
    pub contributions: Vec<LentContribution>,
}

impl Lends {
    /// What `m` lends.
    pub fn of(m: &Manifest) -> Self {
        let c = &m.contribute;
        let mut contributions: Vec<LentContribution> = Vec::new();
        let lent = |slot: &str, name: Option<String>| LentContribution {
            slot: slot.to_owned(),
            name,
        };
        for t in &c.tabs {
            contributions.push(lent("shell.tab", Some(t.title.clone())));
        }
        for s in &c.status {
            let name = s.title.clone().unwrap_or_else(|| s.id.clone());
            contributions.push(lent("shell.status", Some(name)));
        }
        for k in &c.cards {
            contributions.push(lent("conversation.card", Some(k.kind.clone())));
        }
        for (slot, names) in c.named() {
            contributions.extend(names.into_iter().map(|n| lent(slot, Some(n))));
        }
        for (slot, entries) in &c.other {
            for e in entries {
                let name = e.get("id").and_then(Value::as_str).map(str::to_owned);
                contributions.push(lent(slot, name));
            }
        }
        Self {
            tools: m.tools.clone(),
            agents: m.agents.clone(),
            contributions,
        }
    }
}

/// `add-plugin` data: what the card shows, written once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct AddPluginData {
    /// The plugin's id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Semver.
    pub version: String,
    /// Display text.
    pub description: String,
    /// The agent's reason.
    pub reason: String,
    /// What it lends.
    pub lends: Lends,
    /// The plugins its `requires` adds with it (not yet in the workspace), each before those
    /// that need it, with what each would be granted.
    pub requires: Vec<PlannedPlugin>,
    /// The manifest's `permissions` block in full: all of it is granted on **Add**.
    pub permissions: Permissions,
    /// The `permissions.files` roots, as written, the plugin would fail to start with here, each
    /// with why: a literal path that cannot be absolute on this OS (`os`: `/opt/tool` on
    /// Windows) or a root reaching Papote's app data folder (`appData`: a `${home}` around
    /// `%APPDATA%`), or a `${workspace}` root in a workspace with no folder (`noFolder`, as it
    /// stood when the card was proposed), or a `${home}` root on a machine with no home folder
    /// (`noHome`). Only a `wasm` backend is judged (it is the one
    /// started in the sandbox); empty for a native or backend-less plugin. Computed by the core
    /// ([`HostPlace::unusable_for`]), never read from the manifest;
    /// absent from a card written before it existed (read as none).
    #[serde(default)]
    pub unusable_here: Vec<UnusableRoot>,
    /// Every program it asks for, each once, with its large-permission class or `null`
    /// ([`crate::plugin::large`]): computed by the core from the names, never read from the
    /// manifest. Absent from a card written before it existed (read as none).
    #[serde(default)]
    pub program_flags: Vec<ProgramFlag>,
    /// Every `permissions.host` value it asks for, with whether it is large
    /// ([`crate::plugin::host`]): computed by the core, never read from the manifest; one card
    /// line each. Absent from a card written before it existed (read as none).
    #[serde(default)]
    pub host_flags: Vec<HostFlag>,
    /// Its backend's kind: `wasm` runs in the Papote sandbox; `null` without a backend, or in a
    /// card written before it existed.
    #[serde(default)]
    pub backend: Option<BackendKind>,
    /// The items it requests, in words, each with its size and whether it is optional; computed
    /// by the core ([`crate::plugin::request_view`]). Absent from a card written before it
    /// existed (read as none).
    #[serde(default)]
    pub requests: Vec<RequestView>,
    /// Its tools with the size each declares. Absent from a card written before it existed.
    #[serde(default)]
    pub tools: Vec<ToolView>,
    /// Set when the plugin is not installed yet: **Add** installs it from this source first,
    /// through the Marketplace's own install and its confirmation, then adds it. The card's
    /// manifest fields are then the source's listing (name, version, description); `lends`,
    /// `requires`, `permissions` and the flags are empty, since only the package holds the
    /// manifest: the person sees them in the install's confirmation and the add plan, and the
    /// answer carries that plan. `null` for an installed plugin, and in a card written before
    /// it existed.
    #[serde(default)]
    pub install: Option<InstallFrom>,
    /// A power plugin (`"power": true`), as [`PlannedPlugin::power`]. False for a plugin to
    /// install (its listing says nothing of it), and in a card written before it existed.
    #[serde(default)]
    pub power: bool,
    /// What it claims of Papote's interface, as [`PlannedPlugin::ui`]; absent when nothing,
    /// and for a plugin to install.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ui: Option<UiClaims>,
}

/// The source a not-installed plugin of an `add-plugin` card is installed from, as
/// `plugin.sourcePlan` takes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct InstallFrom {
    /// The source's id: `plugin.sourcePlan`'s `source`.
    pub source: SourceId,
    /// The person's name of the source, for "installed from <source>, then added".
    pub source_name: String,
}

impl AddPluginData {
    /// The card for `offer`, a plugin a source offers that is not installed: what its listing
    /// says, nothing of a manifest (see [`Self::install`]).
    pub fn to_install(offer: &OfferedPlugin, reason: &str) -> Self {
        let (p, card) = (&offer.plugin, &offer.plugin.card);
        let id = p.id.to_string();
        Self {
            name: card
                .name
                .clone()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| id.clone()),
            id,
            version: p.version.clone(),
            description: card.description.clone().unwrap_or_default(),
            reason: reason.to_owned(),
            lends: Lends::default(),
            requires: Vec::new(),
            permissions: Permissions::default(),
            unusable_here: Vec::new(),
            program_flags: Vec::new(),
            host_flags: Vec::new(),
            backend: None,
            requests: Vec::new(),
            tools: Vec::new(),
            install: Some(InstallFrom {
                source: p.source.clone(),
                source_name: offer.source_name.clone(),
            }),
            power: false,
            ui: None,
        }
    }

    /// The card for `plan` (its last entry is the plugin proposed), as `target` describes it,
    /// judged for `place` (`unusableHere`), every request sized by `sizes` (the person's Risk
    /// sizes table: the card grants on **Add** what it shows).
    pub fn of(
        plan: &[&Manifest],
        reason: &str,
        place: &HostPlace,
        sizes: &RiskSizes,
    ) -> Option<Self> {
        let (target, requires) = plan.split_last()?;
        Some(Self {
            id: target.id.to_string(),
            name: target.name.clone(),
            version: target.version.clone(),
            description: target.description.clone(),
            reason: reason.to_owned(),
            lends: Lends::of(target),
            requires: AddPlan::of(requires, place).with_sizes(sizes).plugins,
            permissions: target.permissions.clone(),
            unusable_here: place.unusable_for(target.backend.as_ref(), &target.permissions),
            program_flags: program_flags(&target.permissions),
            host_flags: host_flags(&target.permissions.host),
            backend: target.backend_kind(),
            requests: requests_of(target, sizes),
            tools: tools_of(target),
            install: None,
            power: target.power,
            ui: target.ui_claims(),
        })
    }

    /// The plan the card showed: what one **Add** grants, in order.
    pub fn shown_plan(&self) -> AddPlan {
        let mut plugins = self.requires.clone();
        plugins.push(PlannedPlugin {
            id: self.id.clone(),
            name: self.name.clone(),
            version: self.version.clone(),
            description: self.description.clone(),
            permissions: self.permissions.clone(),
            unusable_here: self.unusable_here.clone(),
            program_flags: self.program_flags.clone(),
            host_flags: self.host_flags.clone(),
            backend: self.backend,
            program_checks: Vec::new(),
            requests: self.requests.clone(),
            tools: self.tools.clone(),
            declined: Vec::new(),
            power: self.power,
            ui: self.ui.clone(),
            component_sha256: None,
            place: None,
        });
        AddPlan { plugins }
    }

    /// The card's plain text.
    pub fn fallback(&self) -> String {
        let from = match &self.install {
            Some(i) => format!(" (installed from {} first)", i.source_name),
            None => String::new(),
        };
        format!(
            "Proposal to add {} {}{from}: {}",
            self.name, self.version, self.reason
        )
    }
}

/// The person's choice on an `add-plugin` card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum AddChoice {
    /// **Add**: grants everything shown.
    Add,
    /// **Decline**.
    Decline,
}

/// What became of an `add-plugin` card, recorded in its outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum AddDecision {
    /// Added, with what `requires` needed.
    Added,
    /// The person declined.
    Declined,
    /// The person pressed **Add** but it could not be done (`reason` says why).
    Failed,
}

/// `add-plugin` outcome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct AddPluginOutcome {
    /// What became of it.
    pub decision: AddDecision,
    /// The person's reason for a decline, or why it failed; `null` when none.
    pub reason: Option<String>,
    /// The plugins added with it (its requirements).
    pub also_added: Vec<String>,
}

/// The result text the model gets, and whether it is an error.
pub fn result_text(data: &AddPluginData, outcome: &AddPluginOutcome) -> (String, bool) {
    match outcome.decision {
        AddDecision::Added => {
            let mut text = format!(
                "Added: {} {}. Its tools are available from your next step.",
                data.id, data.version
            );
            if !outcome.also_added.is_empty() {
                text.push_str(&format!(
                    " Also added, as it requires them: {}.",
                    outcome.also_added.join(", ")
                ));
            }
            (text, false)
        }
        AddDecision::Declined => {
            let reason = match outcome.reason.as_deref().map(str::trim) {
                Some(r) if !r.is_empty() => r.to_owned(),
                _ => "no reason given".to_owned(),
            };
            (format!("Declined by the person: {reason}."), false)
        }
        AddDecision::Failed => {
            let reason = outcome.reason.as_deref().unwrap_or("unknown error");
            (format!("install failed: {reason}"), true)
        }
    }
}

#[cfg(test)]
#[path = "propose_tests.rs"]
mod tests;
