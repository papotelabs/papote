//! `papote.get_security_settings` and `papote.set_security_settings`
//! ([`crate::security_settings_tool`]): the read, and the change, which is never applied
//! without the person. Each area the change touches is judged by the turn's level as the act
//! `settings.change:<area>`, always large: a Deny refuses the call at once, and anything else,
//! Allow included, holds it on the gate's card, at every level.
//!
//! A confirmed change is applied over the code Settings uses: [`Engine::save_level`],
//! [`Engine::reset_level`], [`Engine::save_level_override`],
//! [`Engine::delete_level_override`], [`Engine::save_risk_sizes`],
//! [`Engine::reset_risk_sizes`], [`Engine::change_core_grant`] and the secret store's
//! `secrets.clear` ([`SecretNames::remove`]). So it is saved where Settings saves it and told
//! as Settings tells it: a secret removed is published on the topic `secrets` and sent to the
//! plugin's processes; the levels, the sizes and Papote's own permissions have no
//! notification, for an agent as for Settings, and are read again when their page opens and
//! when a turn starts.

use super::Engine;
use super::core_tools::{done, failed};
use super::drive::Run;
use super::tools::ToolStep;
use crate::approval_levels::all;
use crate::card::Card;
use crate::choice::ApprovalMode;
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::permission_items::{RiskSizes, State};
use crate::security_settings::{NO_SECRET_STORE, SecretNames, SecretsNow, SecurityNow};
use crate::security_settings_card as card;
use crate::security_settings_plan::{self as planning, Op, Plan};
use crate::security_settings_read as read;
use crate::security_settings_tool::{self as tool, Area, SET_SECURITY_SETTINGS};
use serde_json::Value;
use std::sync::Arc;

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
        let sections = match tool::parse_get(input) {
            Ok(sections) => sections,
            Err(e) => return failed(e),
        };
        match self.security_now(ws).await {
            Ok(now) => {
                let level = run.choice.approval_mode.as_str();
                done(read::listed(&now, level, &sections))
            }
            Err(e) => failed(e),
        }
    }

    /// `papote.set_security_settings`: refused with the valid names when it names something
    /// unknown, then judged by the level, one act per area the change touches
    /// ([`Area::act`]): refused when one is denied, else held on the gate's card whatever the
    /// level answers (a confirmed card runs [`Engine::apply_security_settings_call`]).
    pub(super) async fn set_security_settings_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let plan = match self.plan_security_settings(ws, input).await {
            Ok(plan) => plan,
            Err(e) => return failed(e),
        };
        if plan.unchanged() {
            return done(card::UNCHANGED);
        }
        if let Some(refused) = self.security_denied(run, &plan) {
            return refused;
        }
        // Allow asks too: no level lets an agent change these without the person.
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
        let plan = match self.plan_security_settings(ws, input).await {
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
        self.apply_security_settings(ws, &plan).await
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

    /// The call `input` checked against the settings as they are now; the error is the call's.
    async fn plan_security_settings(
        &self,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> Result<Plan, String> {
        let change = tool::parse_set(input)?;
        let now = self.security_now(ws).await?;
        planning::plan(&now, &change)
    }

    /// The security settings as they stand for `ws`. A store that cannot be read fails the
    /// call rather than reading as Papote's: a plan built over Papote's rows would save them
    /// over the person's.
    async fn security_now(&self, ws: &WorkspaceSlug) -> Result<SecurityNow, String> {
        let stored = self.levels.levels().await.map_err(|e| e.to_string())?;
        let sizes = self.levels.risk_sizes().await.map_err(|e| e.to_string())?;
        let overrides = self.levels.overrides(ws).await;
        let found = self.ports.plugins.found();
        let mut declared = std::collections::BTreeMap::new();
        for manifest in &found.valid {
            for (name, size) in &manifest.tool_sizes {
                declared.insert(format!("{}.{name}", manifest.id.as_str()), *size);
            }
        }
        let grant = match &self.commands {
            Some(ports) => {
                let grant = ports.grants.core_grant(ws).await;
                Some(grant.map_err(|e| e.to_string())?)
            }
            None => None,
        };
        let secrets = match &self.secret_names {
            Some(names) => Some(SecretsNow::of(&names.kept().await, &found.valid)),
            None => None,
        };
        Ok(SecurityNow {
            levels: all(&stored),
            overrides: overrides.map_err(|e| e.to_string())?,
            sizes: sizes.unwrap_or_else(RiskSizes::shipped),
            declared,
            grant,
            secrets,
        })
    }

    /// Applies the plan's steps in order. A step that is refused ends the call with an error
    /// that says what was changed before it: that stays changed.
    async fn apply_security_settings(&self, ws: &WorkspaceSlug, plan: &Plan) -> ToolStep {
        for (at, step) in plan.steps.iter().enumerate() {
            if let Err(e) = self.apply_security_step(ws, &step.op).await {
                return failed(card::failed_text(plan, at, &e));
            }
        }
        done(card::changed_text(plan))
    }

    /// One step, the security settings held by the caller ([`super::security_hold`]).
    async fn apply_security_step(&self, ws: &WorkspaceSlug, op: &Op) -> Result<(), String> {
        let mode = |id: &str| ApprovalMode::new(id).map_err(|e| e.to_string());
        let said = |e: super::EngineError| e.to_string();
        match op {
            Op::SaveLevel(level) => {
                let saved = self.save_level_held(level.clone()).await;
                saved.map(drop).map_err(said)
            }
            Op::ResetLevel(id) => {
                let reset = self.reset_level_held(&mode(id)?).await;
                reset.map(drop).map_err(said)
            }
            Op::SaveOverride(change) => {
                let saved = self.save_level_override_held(ws, change.clone()).await;
                saved.map(drop).map_err(said)
            }
            Op::RevertOverride(id) => {
                let reverted = self.delete_level_override_held(ws, &mode(id)?).await;
                reverted.map(drop).map_err(said)
            }
            Op::SaveSizes(rows) => {
                let saved = self.save_risk_sizes_held(rows.clone()).await;
                saved.map(drop).map_err(said)
            }
            Op::ResetSizes => self.reset_risk_sizes_held().await.map(drop).map_err(said),
            Op::CoreGrant(change) => {
                let changed = self.change_core_grant(ws, change).await;
                changed.map(drop).map_err(said)
            }
            Op::RemoveSecret { plugin, id } => match &self.secret_names {
                Some(names) => names.remove(plugin, id).await,
                None => Err(NO_SECRET_STORE.to_owned()),
            },
        }
    }
}
