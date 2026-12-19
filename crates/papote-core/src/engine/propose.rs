//! `papote.propose_plugin` in the loop: the call shows an `add-plugin` card, or answers at once
//! (already added, unknown plugin, not compatible, a rule refuses it); **Add** on the card adds
//! the plugin through the plugin gateway, exactly as shown. On a level that never asks, an
//! installed plugin is added at once as **Add** would add it, unless the level or the Always
//! deny list refuses `plugin.add:<id>`. A plugin an enabled source offers
//! and that is not installed gets a card that installs it first: the shell runs the
//! Marketplace's install (`plugin.sourcePlan`, its confirmation, `plugin.install`), then
//! answers **Add** with the add plan the person confirmed.

use super::tools::ToolStep;
use super::unasked::{not_asked, tool_act};
use super::{Engine, EngineError};
use crate::card::{CardBody, CardOutcome, CardStatus};
use crate::conversation::Conversation;
use crate::ids::ToolCallId;
use crate::plugin::added::{AddPlan, ChangeError, ChangeRefusal, PluginGrant, plan_add};
use crate::plugin::gateway::GatewayError;
use crate::plugin::offers::OfferedPlugin;
use crate::propose::{
    AddChoice, AddDecision, AddPluginData, AddPluginOutcome, PROPOSE_PLUGIN, UNKNOWN_PLUGIN_ID,
    parse_propose, result_text,
};
use serde_json::Value;

/// Longest reason the person may give for a decline, in characters.
pub const DECLINE_REASON_MAX: usize = 1000;

impl Engine {
    /// What a `papote.propose_plugin` call does, given the plugins added to the conversation's
    /// workspace. An installed plugin's card is read from the manifests found; one the enabled
    /// sources offer and that is not installed gets a card to install it from its source first
    /// ([`AddPluginData::to_install`]). Never from the agent: only `reason` is its own.
    pub(super) async fn propose(
        &self,
        run: &super::drive::Run,
        id: &ToolCallId,
        input: &Value,
        added: &[PluginGrant],
    ) -> ToolStep {
        if run.conv.workspace.is_none() {
            // Not offered outside a workspace; a call anyway is an unknown tool.
            return ToolStep::error(format!("unknown tool: {PROPOSE_PLUGIN}"));
        }
        let args = match parse_propose(input) {
            Ok(args) => args,
            Err(e) => return ToolStep::error(e),
        };
        let found = self.ports.plugins.found();
        // An experimental plugin is as unknown to the agent as to the Marketplace while the
        // setting is off, and is not named, so the answer does not tell it exists. Already
        // added ones still answer "Already added.".
        let hidden = !self.experimental_plugins()
            && found.get(&args.id).is_some_and(|m| m.experimental)
            && !added.iter().any(|g| g.plugin.as_str() == args.id);
        if hidden {
            return ToolStep::error(UNKNOWN_PLUGIN_ID);
        }
        let data = match plan_add(&found, added, &args.id) {
            Ok(plan) => {
                let place = self.ports.plugins.place(run.conv.workspace.as_ref());
                AddPluginData::of(&plan, &args.reason, &place, &run.sizes)
            }
            Err(ChangeError::Refused(ChangeRefusal::AlreadyAdded(_))) => {
                // Proposed again after its manifest changed, most likely: adding it again
                // grants nothing, so say how what it now asks for is granted.
                let mut text = "Already added.".to_owned();
                if let Some(ws) = &run.conv.workspace
                    && let Some(note) = self.gaps_note(run, ws, &args.id).await
                {
                    text.push('\n');
                    text.push_str(&note);
                }
                return ToolStep::ok(text);
            }
            // Not found, or a refused folder (whose key is never a plugin id): a source may
            // offer it.
            Err(ChangeError::Plugin(_)) => match self.offered(&args.id).await {
                Ok(offer) => Some(AddPluginData::to_install(&offer, args.reason.trim())),
                Err(step) => return step,
            },
            Err(ChangeError::Refused(r)) => return ToolStep::error(format!("install failed: {r}")),
        };
        let Some(data) = data else {
            return ToolStep::error(UNKNOWN_PLUGIN_ID);
        };
        // On a level that never asks, an installed plugin is added as if **Add** were pressed.
        // One to install first keeps its card: the install is the shell's Marketplace's.
        if data.install.is_none() {
            let acts = [format!("plugin.add:{}", data.id), tool_act(PROPOSE_PLUGIN)];
            match self.unasked(run, &acts) {
                Some(Ok(())) => return self.add_unasked(run, &data).await,
                Some(Err(refused)) => return ToolStep::error(refused),
                None => {}
            }
        }
        let fallback = data.fallback();
        ToolStep::Show(Box::new(self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::AddPlugin(Box::new(data)),
            fallback,
        )))
    }

    /// `data`'s plugin added as **Add** on its card would add it, in a conversation that never
    /// asks; the result says it was not asked.
    async fn add_unasked(&self, run: &super::drive::Run, data: &AddPluginData) -> ToolStep {
        let none = std::collections::BTreeMap::new();
        let answered = self
            .answer_add_plugin(&run.conv, data, AddChoice::Add, None, None, &none)
            .await;
        match answered {
            Ok((_, Some(CardOutcome::AddPlugin(outcome)))) => {
                let (content, is_error) = result_text(data, &outcome);
                not_asked(ToolStep::Done { content, is_error })
            }
            Ok(_) => ToolStep::error(format!("{} was not added", data.id)),
            Err(EngineError::Busy) => ToolStep::error(format!(
                "{} was not added: another change of this workspace's plugins is under way. \
                 Try again.",
                data.id
            )),
            Err(e) => ToolStep::error(format!("install failed: {e}")),
        }
    }

    /// The plugin `id` as an enabled source offers it, when it may be installed from there;
    /// else the call's answer. A plugin too new or too old for this Papote is said so; one
    /// listed only as installed from a source with a problem (`stale`) is unknown, as the
    /// search leaves it out.
    async fn offered(&self, id: &str) -> Result<OfferedPlugin, ToolStep> {
        let offered = self.offers.offered().await.map_err(|why| {
            ToolStep::error(format!(
                "{UNKNOWN_PLUGIN_ID} (The marketplace sources could not be read: {why}.)"
            ))
        })?;
        let offer = offered
            .into_iter()
            .find(|o| o.plugin.id.as_str() == id && !o.plugin.stale)
            .ok_or_else(|| ToolStep::error(UNKNOWN_PLUGIN_ID))?;
        // As unknown as to the Marketplace while the setting is off (it is not installed here,
        // so it cannot be added already).
        if offer.plugin.card.experimental && !self.experimental_plugins() {
            return Err(ToolStep::error(UNKNOWN_PLUGIN_ID));
        }
        if !offer.plugin.compatible {
            let needs = match &offer.plugin.papote {
                Some(range) => format!(": it needs Papote {range}"),
                None => String::new(),
            };
            return Err(ToolStep::error(format!(
                "not compatible with this Papote version: {id} {}{needs}. Do not propose it.",
                offer.plugin.version
            )));
        }
        Ok(offer)
    }

    /// The person's choice on an `add-plugin` card: its status and outcome. **Add** adds the
    /// plugins as the card showed them, or, for a plugin the card installs first, as `plan`
    /// (the add plan the person confirmed after the install) says; a rule's refusal is a `failed` outcome (the turn goes
    /// on and the model is told), another change of the workspace's plugins under way is
    /// [`EngineError::Busy`] (the card stays pending; try again).
    pub(super) async fn answer_add_plugin(
        &self,
        conv: &Conversation,
        data: &AddPluginData,
        choice: AddChoice,
        reason: Option<&str>,
        plan: Option<&AddPlan>,
        declined: &std::collections::BTreeMap<String, Vec<String>>,
    ) -> Result<(CardStatus, Option<CardOutcome>), EngineError> {
        let outcome = |decision, reason: Option<String>, also_added| {
            Some(CardOutcome::AddPlugin(AddPluginOutcome {
                decision,
                reason,
                also_added,
            }))
        };
        if choice == AddChoice::Decline {
            let reason = reason.map(str::trim).filter(|r| !r.is_empty());
            if reason.is_some_and(|r| r.chars().count() > DECLINE_REASON_MAX) {
                return Err(EngineError::Invalid(format!(
                    "the reason must be at most {DECLINE_REASON_MAX} characters"
                )));
            }
            let reason = reason.map(str::to_owned);
            return Ok((
                CardStatus::Declined,
                outcome(AddDecision::Declined, reason, Vec::new()),
            ));
        }
        let Some(workspace) = &conv.workspace else {
            let why = "this conversation is in no workspace".to_owned();
            return Ok((
                CardStatus::Answered,
                outcome(AddDecision::Failed, Some(why), Vec::new()),
            ));
        };
        let shown = match &data.install {
            None => data.shown_plan(),
            Some(from) => self.installed_plan(data, &from.source_name, plan)?,
        }
        .declining(declined);
        let added = match self.gateway.add(workspace, &data.id, &shown).await {
            Ok(ids) => ids.into_iter().filter(|i| *i != data.id).collect(),
            // Added meanwhile (by the person, or by this answer before a failed save).
            Err(GatewayError::Refused(ChangeRefusal::AlreadyAdded(p))) if p.id == data.id => {
                Vec::new()
            }
            Err(GatewayError::Busy) => return Err(EngineError::Busy),
            Err(GatewayError::Store(e)) => return Err(e.into()),
            Err(e) => {
                return Ok((
                    CardStatus::Answered,
                    outcome(AddDecision::Failed, Some(e.to_string()), Vec::new()),
                ));
            }
        };
        Ok((
            CardStatus::Answered,
            outcome(AddDecision::Added, None, added),
        ))
    }

    /// What **Add** grants on a card whose plugin it installs first: the `plan` the answer
    /// carries. The install is the Marketplace's, run by the shell with its own confirmation,
    /// so the plugin must be installed by now; until it is, or without a plan, the answer is
    /// refused and the card stays pending.
    fn installed_plan(
        &self,
        data: &AddPluginData,
        source_name: &str,
        plan: Option<&AddPlan>,
    ) -> Result<AddPlan, EngineError> {
        if self.ports.plugins.found().get(&data.id).is_none() {
            return Err(EngineError::Invalid(format!(
                "{} is not installed yet: install it from {source_name} first",
                data.id
            )));
        }
        plan.cloned().ok_or_else(|| {
            EngineError::Invalid(format!(
                "adding {} needs the add plan the person confirmed after its install",
                data.id
            ))
        })
    }
}
