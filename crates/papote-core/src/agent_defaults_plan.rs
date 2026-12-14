//! A `papote.set_agent_defaults` call ([`crate::agent_defaults_tool`]) checked against the
//! workspace: the [`Plan`] of the change, the gate card that shows it and the texts that
//! answer the call. Pure: the engine reads the agents and the providers, and applies the plan
//! with [`crate::engine::Engine::set_agent_default`].

use crate::agent_default::{AgentDefault, AgentDefaultView, ResolvedChoice};
use crate::agent_defaults_tool::{DefaultsChange, SET_AGENT_DEFAULTS};
use crate::card_text::cut;
use crate::choice::{ChoiceOptions, Effort, ProviderOption};
use crate::confirm::{ACTION_MAX, ConfirmSource, ConfirmWhy, ConfirmationData};

/// One value a change sets, as the card and the result word it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    /// `provider`, `model` or `effort`.
    pub name: &'static str,
    /// The value now: the agent's own, or `inherited (<what it runs on>)`.
    pub now: String,
    /// The value after: the new one, or `inherited`.
    pub after: String,
}

/// A checked change of one agent's default: every name in it exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The agent's name.
    pub agent: String,
    /// Its display name.
    pub label: String,
    /// Its default once applied; one that sets nothing clears it. The approval mode is the
    /// one it had.
    pub after: AgentDefault,
    /// The values that differ, in the schema's order; none: the call changes nothing.
    pub changes: Vec<Changed>,
    /// What the change did besides what the call named (a model dropped with its provider).
    pub notes: Vec<String>,
}

impl Plan {
    /// Whether the agent already has these defaults.
    pub fn unchanged(&self) -> bool {
        self.changes.is_empty()
    }
}

/// Plans `change` over `rows` (the workspace's agents with their defaults) against what
/// `options` offers, as Settings › Agents edits a default: a model is kept only while its
/// provider offers it, and a model named alone takes the provider the agent runs on now when
/// it offers that model, else the one provider that does.
///
/// # Errors
/// The text for the model: an unknown agent, provider or model, each with the valid ones.
pub fn plan(
    rows: &[AgentDefaultView],
    options: &ChoiceOptions,
    change: &DefaultsChange,
) -> Result<Plan, String> {
    let row = rows
        .iter()
        .find(|r| r.name == change.agent)
        .ok_or_else(|| {
            format!(
                "unknown agent {:?}; the agents of this workspace: {}",
                change.agent,
                list(rows.iter().map(|r| r.name.clone()))
            )
        })?;
    let before = row.default.clone().unwrap_or_default();
    let mut after = before.clone();
    let mut notes = Vec::new();
    match &change.provider {
        Some(Some(id)) => {
            let provider = options.provider(id).ok_or_else(|| {
                format!(
                    "unknown provider {id:?}; the providers here: {}",
                    providers(options)
                )
            })?;
            after.provider = Some(id.clone());
            if change.model.is_none()
                && let Some(model) = after.model.take_if(|m| !offers(provider, m))
            {
                notes.push(format!(
                    "{id} has no model {model}: the model is back to inherited."
                ));
            }
        }
        Some(None) => {
            after.provider = None;
            if after.model.take().is_some() && change.model.is_none() {
                notes.push("A model needs its provider: the model is back to inherited.".into());
            }
        }
        None => {}
    }
    match &change.model {
        Some(Some(model)) => {
            let id = match &after.provider {
                Some(id) => id.clone(),
                None => provider_of(options, &row.resolved.provider, model)?,
            };
            let provider = options
                .provider(&id)
                .ok_or_else(|| stale_provider(&id, options))?;
            if !offers(provider, model) {
                return Err(format!(
                    "provider {id:?} has no model {model:?}; its models: {}",
                    models(provider)
                ));
            }
            if after.provider.is_none() {
                notes.push(format!(
                    "A model needs its provider: the provider is set to {id}."
                ));
                after.provider = Some(id);
            }
            after.model = Some(model.clone());
        }
        Some(None) => after.model = None,
        None => {}
    }
    if let Some(effort) = change.effort {
        after.effort = effort;
    }
    // What the call left of a saved default may name something gone since.
    if !after.is_empty()
        && let Err(e) = options.check_default(&row.name, &after)
    {
        let kept = after
            .provider
            .as_deref()
            .map(|id| (id, options.provider(id)));
        return Err(match (kept, &after.model) {
            (Some((id, None)), _) => stale_provider(id, options),
            (Some((id, Some(provider))), Some(model)) if change.model.is_none() => format!(
                "this agent's saved default names the model {model:?}, which {id} no longer \
                 offers: give model in the same call (one of: {}), or null",
                models(provider)
            ),
            _ => e.to_string(),
        });
    }
    let changes = changes(row, options, &before, &after);
    Ok(Plan {
        agent: row.name.clone(),
        label: row.label.clone(),
        after,
        changes,
        notes,
    })
}

/// The error for a saved default whose provider `id` is no longer configured, kept by a call
/// that does not name a provider.
fn stale_provider(id: &str, options: &ChoiceOptions) -> String {
    format!(
        "this agent's saved default names the provider {id:?}, which is no longer configured: \
         give provider in the same call (one of: {}), or null",
        providers(options)
    )
}

/// The provider a model named alone belongs to: `current` (what the agent runs on) when it
/// offers `model`, else the only provider that does.
fn provider_of(options: &ChoiceOptions, current: &str, model: &str) -> Result<String, String> {
    if options.provider(current).is_some_and(|p| offers(p, model)) {
        return Ok(current.to_owned());
    }
    let owners: Vec<&ProviderOption> = options
        .providers
        .iter()
        .filter(|p| offers(p, model))
        .collect();
    match owners.as_slice() {
        [one] => Ok(one.id.clone()),
        [] => Err(format!(
            "unknown model {model:?}; the models here: {}",
            list(options.providers.iter().flat_map(|p| {
                p.models
                    .iter()
                    .map(move |m| format!("{}/{}", p.id, named(&m.id, &m.label)))
            }))
        )),
        several => Err(format!(
            "several providers offer the model {model:?}: give provider too (one of: {})",
            list(several.iter().map(|p| p.id.clone()))
        )),
    }
}

fn offers(provider: &ProviderOption, model: &str) -> bool {
    provider.models.iter().any(|m| m.id == model)
}

fn providers(options: &ChoiceOptions) -> String {
    list(options.providers.iter().map(|p| named(&p.id, &p.label)))
}

fn models(provider: &ProviderOption) -> String {
    list(provider.models.iter().map(|m| named(&m.id, &m.label)))
}

/// `id (label)`, or the id alone when its label says nothing more.
pub(crate) fn named(id: &str, label: &str) -> String {
    if label == id || label.is_empty() {
        id.to_owned()
    } else {
        format!("{id} ({label})")
    }
}

/// The names joined by commas; `none` when there is none.
pub(crate) fn list(names: impl Iterator<Item = String>) -> String {
    let names: Vec<String> = names.collect();
    if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(", ")
    }
}

/// The values that differ between `before` and `after`, worded.
fn changes(
    row: &AgentDefaultView,
    options: &ChoiceOptions,
    before: &AgentDefault,
    after: &AgentDefault,
) -> Vec<Changed> {
    let model = |default: &AgentDefault| {
        default.model.as_ref().map(|id| {
            let label = default
                .provider
                .as_deref()
                .and_then(|p| options.provider(p))
                .and_then(|p| p.models.iter().find(|m| &m.id == id))
                .map_or(id.as_str(), |m| m.label.as_str());
            named(id, label)
        })
    };
    let effort = |default: &AgentDefault| default.effort.map(|e| e.as_str().to_owned());
    let runs_on = &row.resolved;
    let fields = [
        (
            "provider",
            before.provider.clone(),
            after.provider.clone(),
            runs_on.provider.clone(),
        ),
        ("model", model(before), model(after), runs_on.model.clone()),
        (
            "effort",
            effort(before),
            effort(after),
            runs_on
                .effort
                .map_or("the provider's default", Effort::as_str)
                .to_owned(),
        ),
    ];
    fields
        .into_iter()
        .filter(|(_, before, after, _)| before != after)
        .map(|(name, before, after, runs_on)| Changed {
            name,
            now: match before {
                // Saved, but skipped with the rest of a default gone stale.
                Some(own) if row.default_unavailable => format!("{own} (not available)"),
                Some(own) => own,
                None => format!("inherited ({runs_on})"),
            },
            after: after.unwrap_or_else(|| "inherited".to_owned()),
        })
        .collect()
}

/// The gate card's data for a change: the values, now and after, in a table.
pub fn confirmation(plan: &Plan) -> ConfirmationData {
    let mut details = format!("Agent `{}`", plan.agent);
    if plan.label != plan.agent {
        details.push_str(&format!(" ({})", plan.label));
    }
    details.push_str(", in this workspace.\n\n| Default | Now | After |\n|---|---|---|\n");
    for c in &plan.changes {
        details.push_str(&format!("| {} | {} | {} |\n", c.name, c.now, c.after));
    }
    for note in &plan.notes {
        details.push_str(&format!("\n{note}\n"));
    }
    details.push_str(
        "\nNew conversations of this agent start with it; those already started keep what they \
         run on.",
    );
    let action = format!("Change the defaults of the agent {}", plan.agent);
    let mut data = ConfirmationData::of(
        ConfirmSource::Gate,
        cut(&action, ACTION_MAX),
        details,
        ConfirmWhy::ChangesWorkspace,
    );
    data.tool = Some(SET_AGENT_DEFAULTS.into());
    data
}

/// The result of a call that changes nothing.
pub fn unchanged_text(plan: &Plan) -> String {
    format!(
        "Nothing to change: the defaults of {} are already these.",
        plan.agent
    )
}

/// The result of an applied change: what changed, and what a new conversation of the agent
/// runs on from now (`runs_on`).
pub fn changed_text(plan: &Plan, runs_on: &ResolvedChoice, asked: bool) -> String {
    let list: Vec<String> = plan
        .changes
        .iter()
        .map(|c| format!("{} {} → {}", c.name, c.now, c.after))
        .collect();
    let mut text = format!("Defaults of {} changed: {}.", plan.agent, list.join(", "));
    for note in &plan.notes {
        text.push(' ');
        text.push_str(note);
    }
    let effort = match runs_on.effort {
        Some(effort) => format!("effort {}", effort.as_str()),
        None => "the provider's default effort".to_owned(),
    };
    text.push_str(&format!(
        " A new conversation of it now runs on {}/{}, {effort}.",
        runs_on.provider, runs_on.model
    ));
    if !asked {
        text.push_str(" (Not asked: your approval level lets this through.)");
    }
    text
}

#[cfg(test)]
#[path = "agent_defaults_plan_tests.rs"]
mod tests;
