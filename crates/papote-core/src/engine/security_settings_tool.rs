//! `papote.get_security_settings` and `papote.set_security_settings`
//! ([`crate::security_settings_tool`]): the read, and the change, which is never applied
//! without the person but on a level that never asks. Each area the change touches is judged by
//! the turn's level as the act `settings.change:<area>`, always large: a Deny refuses the call
//! at once, and anything else, Allow included, holds it on the gate's card, at every level but
//! one that never asks, where it is applied at once.
//!
//! The approval levels read and changed are the conversation's workspace's own, or with
//! `target: "template"` the template new workspaces are given.
//!
//! A confirmed change is applied over the code Settings uses: [`Engine::save_level`],
//! [`Engine::reset_level`], [`Engine::save_always_deny`], [`Engine::save_risk_sizes`],
//! [`Engine::reset_risk_sizes`] and the secret store's `secrets.clear`
//! ([`SecretNames::remove`]). So it is saved where Settings saves it and told as Settings tells
//! it: a secret removed is published on the topic `secrets` and sent to the plugin's
//! processes; the levels, the Always deny lists and the sizes have no notification, for an agent as for Settings, and are read again when their page opens and
//! when a turn starts.

use super::Engine;
use super::core_tools::{done, failed};
use super::drive::Run;
use super::tools::ToolStep;
use crate::approval_levels::{LevelScope, all};
use crate::card::Card;
use crate::choice::ApprovalMode;
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::permission_items::{RiskSizes, State};
use crate::security_settings::{NO_SECRET_STORE, SecretNames, SecretsNow, SecurityNow};
use crate::security_settings_card as card;
use crate::security_settings_plan::{self as planning, Op, Plan};
use crate::security_settings_read as read;
use crate::security_settings_tool::{self as tool, Area, LevelsTarget, SET_SECURITY_SETTINGS};
use serde_json::Value;
use std::sync::Arc;

/// The levels' scope `target` names for a conversation in `ws`.
fn scope_of(ws: &WorkspaceSlug, target: LevelsTarget) -> LevelScope {
    match target {
        LevelsTarget::Workspace => LevelScope::Workspace(ws.clone()),
        LevelsTarget::Template => LevelScope::Template,
    }
}

impl Engine {
    /// Sets where the secrets' names are read and a value is removed: the server's secret
    /// store ([`crate::secret_store::service::SecretService`]). Without it the `secrets`
    /// section answers that the store is not available.
    pub fn with_secret_names(mut self, names: Arc<dyn SecretNames>) -> Self {
        self.secret_names = Some(names);
        self
    }

    /// `papote.get_security_settings`: read again at each call, so a change made in Settings
    /// during the conversation shows.
    pub(super) async fn get_security_settings_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> ToolStep {
        let (sections, target) = match tool::parse_get(input) {
            Ok(read) => read,
            Err(e) => return failed(e),
        };
        match self.security_now(ws, target).await {
            Ok(now) => {
                let level = run.approval_mode();
                done(read::listed(&now, level.as_str(), &sections))
            }
            Err(e) => failed(e),
        }
    }

    /// `papote.set_security_settings`: refused with the valid names when it names something
    /// unknown, then judged by the level, one act per area the change touches
    /// ([`Area::act`]): refused when one is denied, else held on the gate's card whatever the
    /// level answers (a confirmed card runs [`Engine::apply_security_settings_call`]), but on a
    /// level that never asks, where it is applied at once.
    pub(super) async fn set_security_settings_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        // Held from the read to the last write when it is applied now, as a confirmed card's.
        let held = if self.never_asks(run) {
            Some(self.edit_security().await)
        } else {
            None
        };
        let (plan, target) = match self.plan_security_settings(ws, input).await {
            Ok(plan) => plan,
            Err(e) => return failed(e),
        };
        if plan.unchanged() {
            return done(card::UNCHANGED);
        }
        if let Some(refused) = self.security_denied(run, &plan) {
            return refused;
        }
        if held.is_some() {
            let scope = scope_of(ws, target);
            return self.apply_security_settings(&scope, &plan, false).await;
        }
        // Allow asks too: no level that asks at all lets an agent change these without the
        // person.
        let data = card::confirmation(&plan);
        self.show_settings_card(run, id, data, card::plan_lines(&plan))
    }

    /// Runs a `papote.set_security_settings` call the person confirmed on the gate's `card`,
    /// planned again: the settings may have changed while the card waited. Each area of the
    /// fresh plan is judged again by the resumed run's level (a Deny refuses), and a plan with
    /// a line the card did not show waits on a new card ([`Engine::reconfirm`]).
    pub(super) async fn apply_security_settings_call(
        &self,
        run: &Run,
        card: &Card,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let Some(ws) = &run.conv.workspace else {
            return failed(format!("unknown tool: {SET_SECURITY_SETTINGS}"));
        };
        // From the read to the last write: the plan saves whole records built over the one
        // read, so a change saved in between would be written over ([`super::security_hold`]).
        let _edit = self.edit_security().await;
        let (plan, target) = match self.plan_security_settings(ws, input).await {
            Ok(plan) => plan,
            Err(e) => return failed(e),
        };
        if plan.unchanged() {
            return done(card::UNCHANGED);
        }
        if let Some(refused) = self.security_denied(run, &plan) {
            return refused;
        }
        let fresh = card::confirmation(&plan);
        if let Some(again) = self.reconfirm(run, id, card, fresh, card::plan_lines(&plan)) {
            return again;
        }
        self.apply_security_settings(&scope_of(ws, target), &plan, true)
            .await
    }

    /// The refusal of a plan one of whose areas `run`'s level denies.
    fn security_denied(&self, run: &Run, plan: &Plan) -> Option<ToolStep> {
        let denied: Vec<Area> = plan
            .areas()
            .into_iter()
            .filter(|area| matches!(self.judge(run, &area.act()).state, State::Deny))
            .collect();
        (!denied.is_empty()).then(|| failed(card::denied_text(&denied)))
    }

    /// The call `input` checked against the settings as they are now, with the target of its
    /// levels; the error is the call's.
    async fn plan_security_settings(
        &self,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> Result<(Plan, LevelsTarget), String> {
        let change = tool::parse_set(input)?;
        let now = self.security_now(ws, change.target).await?;
        Ok((planning::plan(&now, &change)?, change.target))
    }

    /// The security settings as they stand for `ws`, its levels or the template's as `target`
    /// says. A store that cannot be read fails the call rather than reading as Papote's: a plan
    /// built over Papote's rows would save them over the person's.
    async fn security_now(
        &self,
        ws: &WorkspaceSlug,
        target: LevelsTarget,
    ) -> Result<SecurityNow, String> {
        let scope = scope_of(ws, target);
        let stored = self
            .levels
            .levels(&scope)
            .await
            .map_err(|e| e.to_string())?;
        let always_deny = self.levels.always_deny(&scope).await;
        let sizes = self.levels.risk_sizes().await.map_err(|e| e.to_string())?;
        let found = self.ports.plugins.found();
        let mut declared = std::collections::BTreeMap::new();
        for manifest in &found.valid {
            for (name, size) in &manifest.tool_sizes {
                declared.insert(format!("{}.{name}", manifest.id.as_str()), *size);
            }
        }
        let secrets = match &self.secret_names {
            Some(names) => Some(SecretsNow::of(&names.kept().await, &found.valid)),
            None => None,
        };
        Ok(SecurityNow {
            target,
            levels: all(&stored),
            always_deny: always_deny.map_err(|e| e.to_string())?,
            sizes: sizes.unwrap_or_else(RiskSizes::shipped),
            declared,
            secrets,
        })
    }

    /// Applies the plan's steps in order, a level's to `scope`. A step that is refused ends the
    /// call with an error that says what was changed before it: that stays changed. A step
    /// applied but not yet sure to survive a power cut counts as changed, its doubt added to
    /// the result. `asked`: the person confirmed it on the card (else the conversation never
    /// asks).
    async fn apply_security_settings(
        &self,
        scope: &LevelScope,
        plan: &Plan,
        asked: bool,
    ) -> ToolStep {
        let mut doubts = String::new();
        for (at, step) in plan.steps.iter().enumerate() {
            match self.apply_security_step(scope, &step.op).await {
                Ok(None) => {}
                Ok(Some(doubt)) => doubts.push_str(&format!(" {}: {doubt}.", step.title)),
                Err(e) => return failed(card::failed_text(plan, at, &e) + &doubts),
            }
        }
        done(card::changed_text(plan, asked) + &doubts)
    }

    /// One step, the security settings held by the caller ([`super::security_hold`]): `Ok`
    /// with the words of a doubt when it was applied but may not survive a power cut.
    async fn apply_security_step(
        &self,
        scope: &LevelScope,
        op: &Op,
    ) -> Result<Option<String>, String> {
        let mode = |id: &str| ApprovalMode::new(id).map_err(|e| e.to_string());
        let said = |e: super::EngineError| e.to_string();
        let applied = match op {
            Op::SaveLevel(level) => {
                let saved = self.save_level_held(scope, level.clone()).await;
                saved.map(drop).map_err(said)
            }
            Op::ResetLevel(id) => {
                let reset = self.reset_level_held(scope, &mode(id)?).await;
                reset.map(drop).map_err(said)
            }
            Op::SaveAlwaysDeny(items) => {
                let saved = self.save_always_deny_held(scope, items.clone()).await;
                saved.map(drop).map_err(said)
            }
            Op::SaveSizes(rows) => {
                let saved = self.save_risk_sizes_held(rows.clone()).await;
                saved.map(drop).map_err(said)
            }
            Op::ResetSizes => self.reset_risk_sizes_held().await.map(drop).map_err(said),
            Op::RemoveSecret { plugin, id } => {
                return match &self.secret_names {
                    Some(names) => names.remove(plugin, id).await,
                    None => Err(NO_SECRET_STORE.to_owned()),
                };
            }
        };
        applied.map(|()| None)
    }
}
