//! `papote.get_global_settings` and `papote.set_global_settings`
//! ([`crate::global_settings_tool`]): the read, and the change held on the gate's card or
//! applied at once as the conversation's approval level says of each area it touches. Both go
//! through the engine's [`GlobalSettings`] port, which the server serves with the code of its
//! own `experimental.set`, `providers.setDefault`, `providers.setTier` and `general.set`: an
//! applied change is saved and told to every window as one made in Settings is. Offered in a
//! workspace and outside any: these settings belong to none.

use super::Engine;
use super::core_tools::{done, failed};
use super::drive::Run;
use super::tools::ToolStep;
use crate::card::{Card, CardBody};
use crate::confirm;
use crate::global_settings::GlobalSettings;
use crate::global_settings_plan::{self as planning, Op, Plan};
use crate::global_settings_tool::{self as tool, Area};
use crate::ids::ToolCallId;
use crate::permission_items::State;
use serde_json::Value;
use std::sync::Arc;

impl Engine {
    /// Sets where Papote's own settings are read and changed: the server's, over its
    /// experimental flags, its provider list and its Settings › General. By default
    /// [`crate::global_settings::NoGlobalSettings`]: both tools answer that the settings are
    /// not available.
    pub fn with_global_settings(mut self, settings: Arc<dyn GlobalSettings>) -> Self {
        self.global_settings = settings;
        self
    }

    /// `papote.get_global_settings`: read again at each call, so a change made in Settings
    /// during the conversation shows.
    pub(super) async fn get_global_settings_tool(&self, input: &Value) -> ToolStep {
        if let Err(e) = tool::parse_get(input) {
            return failed(e);
        }
        match self.global_settings.read().await {
            Ok(now) => done(tool::listed(&now, &self.ports.providers.options())),
            Err(e) => failed(e),
        }
    }

    /// `papote.set_global_settings`: refused with the valid names when it names something
    /// unknown, then judged by the level, one act per area the change touches
    /// ([`Area::act`]): refused when one is denied, held on the gate's card when one asks (a
    /// confirmed card runs [`Engine::apply_global_settings_call`]), else applied at once.
    pub(super) async fn set_global_settings_tool(
        &self,
        run: &Run,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let plan = match self.plan_global_settings(input).await {
            Ok(plan) => plan,
            Err(e) => return failed(e),
        };
        if plan.unchanged() {
            return done(planning::UNCHANGED);
        }
        let verdicts = match self.global_verdicts(run, &plan) {
            Ok(verdicts) => verdicts,
            Err(refused) => return refused,
        };
        if verdicts.iter().all(|state| matches!(state, State::Allow)) {
            return self.apply_global_settings(&plan, false).await;
        }
        let data = planning::confirmation(&plan);
        let text = confirm::fallback(&data);
        let card = self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            text,
        );
        ToolStep::Show(Box::new(card))
    }

    /// Runs a `papote.set_global_settings` call the person confirmed on the gate's `card`,
    /// planned again: the settings and the providers may have changed while the card waited.
    /// Each area of the fresh plan is judged again by the resumed run's level (a Deny
    /// refuses), and a plan with a line the card did not show waits on a new card
    /// ([`Engine::reconfirm`]).
    pub(super) async fn apply_global_settings_call(
        &self,
        run: &Run,
        card: &Card,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let plan = match self.plan_global_settings(input).await {
            Ok(plan) => plan,
            Err(e) => return failed(e),
        };
        if plan.unchanged() {
            return done(planning::UNCHANGED);
        }
        if let Err(refused) = self.global_verdicts(run, &plan) {
            return refused;
        }
        if let Some(again) = self.reconfirm(run, id, card, planning::confirmation(&plan)) {
            return again;
        }
        self.apply_global_settings(&plan, true).await
    }

    /// What `run`'s level says of each area the plan touches; the refusal when it denies one.
    fn global_verdicts(&self, run: &Run, plan: &Plan) -> Result<Vec<State>, ToolStep> {
        let verdicts: Vec<(Area, State)> = plan
            .areas()
            .into_iter()
            .map(|area| (area, self.judge(run, &area.act()).state))
            .collect();
        let denied: Vec<Area> = verdicts
            .iter()
            .filter(|(_, state)| matches!(state, State::Deny))
            .map(|(area, _)| *area)
            .collect();
        if !denied.is_empty() {
            return Err(failed(planning::denied_text(&denied)));
        }
        Ok(verdicts.into_iter().map(|(_, state)| state).collect())
    }

    /// The call `input` checked against the settings as they are now; the error is the call's.
    async fn plan_global_settings(&self, input: &Value) -> Result<Plan, String> {
        let mut change = tool::parse_set(input)?;
        // The disk is the server's to ask: a folder that would be refused never reaches a card.
        if let Some(Some(folder)) = &mut change.new_workspaces_folder {
            let checked = self.global_settings.checked_folder(folder.as_str()).await?;
            *folder = checked;
        }
        let now = self.global_settings.read().await?;
        planning::plan(&now, &self.ports.providers.options(), &change)
    }

    /// Applies the plan's steps in order. A step the server refuses ends the call with an
    /// error that says which settings were changed before it: they stay changed.
    async fn apply_global_settings(&self, plan: &Plan, asked: bool) -> ToolStep {
        let port = &self.global_settings;
        for (at, step) in plan.steps.iter().enumerate() {
            let applied = match &step.op {
                Op::Flag(flag, enabled) => port.set_flag(*flag, *enabled).await,
                Op::DefaultProvider(provider) => {
                    port.set_default_provider(provider.as_deref()).await
                }
                Op::Tier(tier) => {
                    port.set_tier(&tier.provider, tier.tier, tier.model.as_deref())
                        .await
                }
                Op::General(patch) => port.set_general(patch).await,
            };
            if let Err(e) = applied {
                return failed(planning::failed_text(plan, at, &e));
            }
        }
        done(planning::changed_text(plan, asked))
    }
}
