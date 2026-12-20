//! A `papote.set_global_settings` call ([`crate::global_settings_tool`]) checked against
//! Papote's settings as they stand: the [`Plan`] of the change, one [`Step`] per setting that
//! differs, the gate card that shows it and the texts that answer the call. Pure: the engine
//! reads the settings through [`crate::global_settings::GlobalSettings`] and applies each step
//! through it, in order.

use crate::agent_defaults_plan::{list, named};
use crate::agent_file::AgentModel;
use crate::card_text::cut;
use crate::choice::ProviderOption;
use crate::confirm::{ACTION_MAX, ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::experimental::ExperimentalFlag;
use crate::general::{DEFAULT_TITLE_MODEL, GeneralSetParams};
use crate::global_settings::GlobalSettingsNow;
use crate::global_settings_tool::{
    Area, GlobalChange, SET_GLOBAL_SETTINGS, TierChange, title_model_text,
};
use crate::provider_list::{ForcedBy, ProviderState, ProviderStatus};

/// What applying a [`Step`] asks of the port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// Turn a feature on or off.
    Flag(ExperimentalFlag, bool),
    /// Save the default provider; `None`: automatic.
    DefaultProvider(Option<String>),
    /// Map a tier of a provider.
    Tier(TierChange),
    /// Patch one setting of Settings › General.
    General(GeneralSetParams),
}

/// One setting a change sets, as the card and the result word it, with what applies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// The area the approval level judges it by.
    pub area: Area,
    /// The setting, dotted (`providers.tiers.anthropic.best`).
    pub name: String,
    /// The value now.
    pub now: String,
    /// The value after.
    pub after: String,
    /// What applies it.
    pub op: Op,
}

/// A checked change: every name in it exists, and every step differs from what is saved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// The settings that differ, experimental first, then providers, then general; none: the
    /// call changes nothing.
    pub steps: Vec<Step>,
    /// What the change does besides the values shown (turning MCP servers off disconnects).
    pub notes: Vec<String>,
}

impl Plan {
    /// Whether the settings are already these.
    pub fn unchanged(&self) -> bool {
        self.steps.is_empty()
    }

    /// The areas the change touches, each once, in the plan's order: one act each for the
    /// approval level.
    pub fn areas(&self) -> Vec<Area> {
        let mut areas: Vec<Area> = self.steps.iter().map(|s| s.area).collect();
        areas.dedup();
        areas
    }
}

/// Plans `change` over the settings `now`, against the providers the engine offers
/// (`options`), with the checks of the Settings pages. The folder of
/// `change.new_workspaces_folder` is taken as already checked
/// ([`crate::global_settings::GlobalSettings::checked_folder`]).
///
/// # Errors
/// The text for the model: an unknown provider or model, each with the valid ones; a default
/// provider that is forced.
pub fn plan(
    now: &GlobalSettingsNow,
    options: &[ProviderOption],
    change: &GlobalChange,
) -> Result<Plan, String> {
    let mut steps = Vec::new();
    for &(flag, enabled) in &change.flags {
        if now.flags.get(flag) != enabled {
            steps.push(Step {
                area: Area::Experimental,
                name: format!("experimental.{}", flag.as_str()),
                now: on_off(!enabled),
                after: on_off(enabled),
                op: Op::Flag(flag, enabled),
            });
        }
    }
    if let Some(wanted) = &change.default_provider {
        steps.extend(default_step(now, wanted)?);
    }
    for tier in &change.tiers {
        steps.extend(tier_step(now, options, tier)?);
    }
    general_steps(now, options, change, &mut steps)?;
    let notes = notes(&steps);
    Ok(Plan { steps, notes })
}

fn on_off(on: bool) -> String {
    if on { "on" } else { "off" }.to_owned()
}

/// The step that saves the default provider `wanted`, unless it is the saved one already.
fn default_step(now: &GlobalSettingsNow, wanted: &Option<String>) -> Result<Option<Step>, String> {
    let view = &now.providers;
    let available = |r: &&ProviderStatus| r.state == ProviderState::Available;
    let can = || list(view.providers.iter().filter(available).map(provider_name));
    if let Some(id) = wanted {
        match view.providers.iter().find(|r| &r.id == id) {
            Some(row) if available(&row) => {}
            Some(row) => {
                return Err(format!(
                    "provider {id:?} cannot be the default now ({}); those that can: {}",
                    row.detail,
                    can()
                ));
            }
            None => {
                return Err(format!(
                    "unknown provider {id:?}; the providers that can be the default now: {}",
                    can()
                ));
            }
        }
    }
    if &view.saved_default == wanted {
        return Ok(None);
    }
    if let Some(by) = view.forced_by {
        let by = match by {
            ForcedBy::PapoteProvider => "PAPOTE_PROVIDER",
            ForcedBy::ProviderFlag => "--provider",
        };
        return Err(format!(
            "the default provider is set by {by}: it cannot be changed until Papote is started \
             without it"
        ));
    }
    let automatic = || match view.providers.iter().find(|r| r.is_default) {
        Some(row) => format!("automatic ({})", row.id),
        None => "automatic".to_owned(),
    };
    Ok(Some(Step {
        area: Area::Providers,
        name: "providers.default".to_owned(),
        now: view.saved_default.clone().unwrap_or_else(automatic),
        after: wanted.clone().unwrap_or_else(|| "automatic".to_owned()),
        op: Op::DefaultProvider(wanted.clone()),
    }))
}

fn provider_name(row: &ProviderStatus) -> String {
    named(&row.id, &row.label)
}

/// The provider `id` among those offered, or the error that lists them.
fn offered<'a>(options: &'a [ProviderOption], id: &str) -> Result<&'a ProviderOption, String> {
    options.iter().find(|p| p.id == id).ok_or_else(|| {
        format!(
            "unknown provider {id:?}; the providers here: {}",
            list(options.iter().map(|p| named(&p.id, &p.label)))
        )
    })
}

/// Checks that `provider` offers `model`; the error lists its models.
fn check_model(provider: &ProviderOption, model: &str) -> Result<(), String> {
    if provider.models.iter().any(|m| m.id == model) {
        return Ok(());
    }
    Err(format!(
        "provider {:?} has no model {model:?}; its models: {}",
        provider.id,
        list(provider.models.iter().map(|m| named(&m.id, &m.label)))
    ))
}

/// The step that maps one tier, unless the person's choice is that already. For a provider
/// not offered now, removing a choice is planned when one is saved
/// ([`GlobalSettingsNow::saved_tiers`]), and changes nothing when none is.
fn tier_step(
    now: &GlobalSettingsNow,
    options: &[ProviderOption],
    change: &TierChange,
) -> Result<Option<Step>, String> {
    if let Some(model) = &change.model {
        check_model(offered(options, &change.provider)?, model)?;
    }
    let row = now
        .tiers
        .providers
        .iter()
        .find(|p| p.provider == change.provider)
        .and_then(|p| p.tiers.iter().find(|t| t.tier == change.tier));
    let default = |model: Option<&String>| match model {
        Some(model) => format!("Papote's default ({model})"),
        None => "Papote's default (unmapped)".to_owned(),
    };
    let (was, back) = match row {
        Some(row) if row.saved == change.model => return Ok(None),
        Some(row) => {
            let was = match &row.saved {
                Some(saved) if row.model.as_ref() == Some(saved) => saved.clone(),
                Some(saved) => format!("{saved} (not offered now)"),
                None => default(row.model.as_ref()),
            };
            (was, default(row.suggested.as_ref()))
        }
        // Not offered now, so `change.model` is `None`: a reset, planned only over a choice
        // the person saved for it.
        None => {
            let saved = now
                .saved_tiers
                .iter()
                .find(|s| s.provider == change.provider && s.tier == change.tier);
            let Some(saved) = saved else {
                return Ok(None);
            };
            (
                format!("{} (the provider is not offered now)", saved.model),
                "Papote's default".to_owned(),
            )
        }
    };
    Ok(Some(Step {
        area: Area::Providers,
        name: format!(
            "providers.tiers.{}.{}",
            change.provider,
            change.tier.as_str()
        ),
        now: was,
        after: change.model.clone().unwrap_or(back),
        op: Op::Tier(change.clone()),
    }))
}

/// The steps of Settings › General, one per setting that differs: each patches one field.
fn general_steps(
    now: &GlobalSettingsNow,
    options: &[ProviderOption],
    change: &GlobalChange,
    steps: &mut Vec<Step>,
) -> Result<(), String> {
    let view = &now.general;
    let mut step = |name: &str, now: String, after: String, patch: GeneralSetParams| {
        steps.push(Step {
            area: Area::General,
            name: format!("general.{name}"),
            now,
            after,
            op: Op::General(patch),
        });
    };
    if let Some(wanted) = &change.new_workspaces_folder
        && &view.new_workspaces_folder != wanted
    {
        let default = || match &view.default_new_workspaces_folder {
            Some(folder) => format!("the default ({folder})"),
            None => "the default".to_owned(),
        };
        let patch = GeneralSetParams {
            new_workspaces_folder: Some(wanted.clone()),
            ..Default::default()
        };
        step(
            "newWorkspacesFolder",
            view.new_workspaces_folder.clone().unwrap_or_else(default),
            wanted.clone().unwrap_or_else(default),
            patch,
        );
    }
    if let Some(on) = change.auto_title
        && view.auto_title != on
    {
        let patch = GeneralSetParams {
            auto_title: Some(Some(on)),
            ..Default::default()
        };
        step("autoTitle", on_off(!on), on_off(on), patch);
    }
    if let Some(wanted) = &change.auto_title_model {
        let after = wanted.clone().unwrap_or(DEFAULT_TITLE_MODEL);
        // A reset clears a saved choice even when it is the default's model; with none saved
        // it changes nothing. A model is set when it is not the one in force already.
        let differs = match wanted {
            None => now.saved_title_model.is_some(),
            Some(_) => after != view.auto_title_model,
        };
        if differs {
            // A tier always passes: it is mapped when a title is written.
            if let AgentModel::Exact { provider, model } = &after {
                check_model(offered(options, provider)?, model)?;
            }
            let patch = GeneralSetParams {
                auto_title_model: Some(wanted.clone()),
                ..Default::default()
            };
            let after = match wanted {
                Some(_) => title_model_text(&after),
                None => format!("Papote's default ({})", title_model_text(&after)),
            };
            step(
                "autoTitleModel",
                title_model_text(&view.auto_title_model),
                after,
                patch,
            );
        }
    }
    Ok(())
}

/// What the steps do besides the values they show.
fn notes(steps: &[Step]) -> Vec<String> {
    let sets = |flag, enabled| steps.iter().any(|s| s.op == Op::Flag(flag, enabled));
    let mut notes = Vec::new();
    if sets(ExperimentalFlag::RemoteMarketplace, true) {
        notes.push(
            "With the remote Marketplace on, Papote fetches the plugin sources' listings over \
             the network."
                .to_owned(),
        );
    }
    if sets(ExperimentalFlag::Updates, false) {
        notes.push(
            "With updates off, Papote no longer looks for its own updates nor its plugins'."
                .to_owned(),
        );
    }
    if sets(ExperimentalFlag::McpServers, false) {
        notes.push(
            "Turning MCP servers off disconnects every MCP link; the links stay saved.".to_owned(),
        );
    }
    if sets(ExperimentalFlag::ConnectedAccounts, false) {
        notes.push(
            "Turning connected accounts off ends any sign-in under way; the accounts stay saved."
                .to_owned(),
        );
    }
    if steps.iter().any(|s| s.area == Area::Providers) {
        notes.push(
            "New conversations start with the provider changes; those already started keep \
             what they run on."
                .to_owned(),
        );
    }
    notes
}

/// A value as a table cell: on one line, a `|` kept from ending the cell.
fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace(['\r', '\n'], " ")
}

/// The gate card's data for a change: the settings, now and after, in a table.
pub fn confirmation(plan: &Plan) -> ConfirmationData {
    let mut details = String::from(
        "Papote's own settings, the same in every workspace of this computer.\n\n\
         | Setting | Now | After |\n|---|---|---|\n",
    );
    for s in &plan.steps {
        details.push_str(&format!(
            "| {} | {} | {} |\n",
            cell(&s.name),
            cell(&s.now),
            cell(&s.after)
        ));
    }
    for note in &plan.notes {
        details.push_str(&format!("\n{note}\n"));
    }
    let mut data = ConfirmationData::of(
        ConfirmSource::Gate,
        cut("Change Papote's settings", ACTION_MAX),
        details,
        ConfirmWhy::OutsideWorkspace,
    );
    data.tool = Some(SET_GLOBAL_SETTINGS.into());
    data
}

/// The result of a call that changes nothing.
pub const UNCHANGED: &str = "Nothing to change: Papote's settings are already these.";

/// The words of the areas `denied`, for the refusal of a level that denies them.
pub fn denied_text(denied: &[Area]) -> String {
    let areas: Vec<&str> = denied.iter().map(|a| a.as_str()).collect();
    format!(
        "refused by the agent's approval level: it may not change Papote's {} settings",
        areas.join(" and ")
    )
}

fn worded(steps: &[Step]) -> String {
    let list: Vec<String> = steps
        .iter()
        .map(|s| format!("{} {} → {}", s.name, s.now, s.after))
        .collect();
    list.join(", ")
}

/// The result of an applied change: what changed.
pub fn changed_text(plan: &Plan, asked: bool) -> String {
    let mut text = format!("Papote's settings changed: {}.", worded(&plan.steps));
    for note in &plan.notes {
        text.push(' ');
        text.push_str(note);
    }
    if !asked {
        text.push_str(" (Not asked: your approval level lets this through.)");
    }
    text
}

/// The error result of a change whose step `failed` (an index of `plan.steps`) was refused
/// with `why`: the steps before it were applied and stay, the rest were not tried.
pub fn failed_text(plan: &Plan, failed: usize, why: &str) -> String {
    let (applied, rest) = plan.steps.split_at(failed.min(plan.steps.len()));
    let name = rest.first().map_or("the change", |s| s.name.as_str());
    let why = why.trim_end_matches('.');
    let mut text = format!("{name} was not changed: {why}.");
    if applied.is_empty() {
        text.push_str(" Nothing was changed.");
    } else {
        text.push_str(&format!(" Changed before it: {}.", worded(applied)));
    }
    if rest.len() > 1 {
        let names: Vec<&str> = rest.iter().skip(1).map(|s| s.name.as_str()).collect();
        text.push_str(&format!(" Not tried: {}.", names.join(", ")));
    }
    text
}

#[cfg(test)]
#[path = "global_settings_plan_tests.rs"]
mod tests;
