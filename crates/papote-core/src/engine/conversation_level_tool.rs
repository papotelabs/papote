//! `papote.set_conversation_level` ([`crate::conversation_level_tool`]): the change of the
//! conversation's approval level, held on the gate's card or applied at once as the turn's
//! level says, and applied through [`Engine::choose`] as the PAME panel's is, so it is saved
//! and published the same way and the running turn judges its next act by the new level.

use super::core_tools::{done, failed};
use super::drive::Run;
use super::settings_reconfirm::details_lines;
use super::tools::ToolStep;
use super::{Engine, EngineError};
use crate::approval_levels::LevelScope;
use crate::card::Card;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation_level_tool::{self as tool, LEVEL_ACT};
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::level_change::LevelMove;
use crate::permission_items::State;
use serde_json::Value;

/// The refusal of a level that denies [`LEVEL_ACT`].
pub(super) const LEVEL_DENIED: &str =
    "refused by the agent's approval level: it may not change approval levels here";

/// A checked call: the level it moves to, and the move from the conversation's level.
struct Planned {
    from: ApprovalMode,
    to: ApprovalMode,
    change: LevelMove,
}

impl Engine {
    /// `papote.set_conversation_level`: refused with the valid ids when it names no level, then
    /// judged by the level as [`LEVEL_ACT`]: refused, applied at once (an Allow, for a level
    /// that lets nothing more through, or any move on a level that never asks), or held on the
    /// gate's card (a confirmed card runs
    /// [`Engine::apply_conversation_level_call`]).
    pub(super) async fn set_conversation_level_tool(
        &self,
        run: &Run,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let planned = match self.plan_conversation_level(run, input).await {
            Ok(planned) => planned,
            Err(e) => return failed(e),
        };
        if planned.from == planned.to {
            return done(tool::unchanged_text(&planned.change));
        }
        match self.judge(run, LEVEL_ACT).state {
            State::Deny => failed(LEVEL_DENIED),
            // A level that never asks lets any move through, a looser one included.
            State::Allow if !planned.change.widens || self.never_asks(run) => {
                self.apply_conversation_level(run, &planned, false).await
            }
            // A level that lets more through asks on every level that asks at all: an agent
            // never loosens its own conversation's level without the person.
            State::Allow | State::Ask => {
                let data = tool::confirmation(&planned.change);
                let lines = details_lines(&data.details);
                self.show_settings_card(run, id, data, lines)
            }
        }
    }

    /// Runs a `papote.set_conversation_level` call the person confirmed on the gate's `card`,
    /// planned again: the conversation's level, or the levels, may have changed while the card
    /// waited. A Deny of the resumed run's level refuses it, and a move the card did not show
    /// waits on a new card ([`Engine::reconfirm`]).
    pub(super) async fn apply_conversation_level_call(
        &self,
        run: &Run,
        card: &Card,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let planned = match self.plan_conversation_level(run, input).await {
            Ok(planned) => planned,
            Err(e) => return failed(e),
        };
        if planned.from == planned.to {
            return done(tool::unchanged_text(&planned.change));
        }
        if matches!(self.judge(run, LEVEL_ACT).state, State::Deny) {
            return failed(LEVEL_DENIED);
        }
        let fresh = tool::confirmation(&planned.change);
        let lines = details_lines(&fresh.details);
        if let Some(again) = self.reconfirm(run, id, card, fresh, lines) {
            return again;
        }
        self.apply_conversation_level(run, &planned, true).await
    }

    /// The move between two levels as they stand in `ws` (its changes applied), with the
    /// person's Risk sizes: what a card and an answer say of a level change.
    pub(super) async fn level_move(
        &self,
        ws: Option<&WorkspaceSlug>,
        from: &ApprovalMode,
        to: &ApprovalMode,
    ) -> LevelMove {
        let before = self.level_for(ws, from).await;
        let after = self.level_for(ws, to).await;
        LevelMove::with_always_deny(
            &before.level,
            &after.level,
            &before.always_deny,
            &self.risk_sizes().await,
        )
    }

    /// `Ok` when `level` names a level of `ws` (the template outside any workspace); else the
    /// call's error, with the valid ids.
    pub(super) async fn known_level(
        &self,
        ws: Option<&WorkspaceSlug>,
        level: &ApprovalMode,
    ) -> Result<(), String> {
        let scope = LevelScope::of(ws);
        match self.ensure_level(&scope, level).await {
            Ok(()) => Ok(()),
            Err(EngineError::NotFound { .. }) => {
                let levels = self.levels(&scope).await.map_err(|e| e.to_string())?;
                let named: Vec<(String, String)> = levels
                    .into_iter()
                    .map(|l| (l.level.id, l.level.name))
                    .collect();
                Err(tool::unknown_level(level, &named))
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// The call `input` checked against the levels and the conversation as they are now. The
    /// level the conversation is on is its latest: a change the person made in the panel
    /// during this turn included.
    async fn plan_conversation_level(&self, run: &Run, input: &Value) -> Result<Planned, String> {
        let to = tool::parse_set(input)?;
        self.known_level(run.conv.workspace.as_ref(), &to).await?;
        let from = run
            .signals
            .choice
            .latest()
            .map_or_else(|| run.conv.approval_mode.clone(), |c| c.approval_mode);
        let change = self
            .level_move(run.conv.workspace.as_ref(), &from, &to)
            .await;
        Ok(Planned { from, to, change })
    }

    /// Changes the conversation's level as the PAME panel does: the loop that drives this turn
    /// carries it to the conversation, and its next gate decision (this turn's and its nested
    /// runs') judges by it.
    async fn apply_conversation_level(
        &self,
        run: &Run,
        planned: &Planned,
        asked: bool,
    ) -> ToolStep {
        let patch = ChoicePatch {
            approval_mode: Some(planned.to.clone()),
            ..Default::default()
        };
        match self.choose(&run.conv.id, &patch).await {
            Ok(_) => done(tool::changed_text(&planned.change, asked)),
            Err(e) => failed(e.to_string()),
        }
    }
}
