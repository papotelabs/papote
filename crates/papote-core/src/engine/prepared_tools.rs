//! `papote.list_prepared`, `papote.set_prepared` and `papote.delete_prepared`
//! ([`crate::prepared_tools`]) in the loop, always on the calling conversation's workspace.
//!
//! A `set_prepared` call is planned with the very checks of `prepared.set`
//! ([`Engine::plan_prepared`]) before the level is asked, so a refused edit answers the same
//! `presets[i]: …` message, shows no card and writes nothing. It is then judged as
//! [`tool::CHANGE_ACT`]: a Deny refuses it, and it waits on the gate's card where the level
//! asks, or wherever a card can be shown when a prompt names `env.*` ([`tool::must_ask`]).
//! Confirmed, it is judged and planned again (a Deny added while the card waited refuses it; a
//! plan the card did not show waits on a new card, [`Engine::reconfirm`]) and written as
//! `prepared.set` writes, published at `["prepared", id]` on the workspace's topic.
//!
//! A card whose env names and edits alone would not fit is refused, never shown cut
//! ([`card::TOO_LONG`]). A `delete_prepared` call is in `engine/prepared_delete.rs`.

use super::core_tools::{done, failed};
use super::drive::Run;
use super::settings_reconfirm::details_lines;
use super::tools::ToolStep;
use super::{Engine, EngineError};
use crate::card::Card;
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::permission_items::State;
use crate::prepared_tools::describe::Described;
use crate::prepared_tools::{self as tool, card, list};
use crate::presets::PresetRows;
use serde_json::Value;

/// The refusal of a level that denies [`tool::CHANGE_ACT`].
const DENIED: &str = "refused by the agent's approval level: it may not change this \
workspace's prepared conversations here";

/// A `papote.set_prepared` call checked against the workspace as it is now.
struct Checked {
    described: Vec<Described>,
    rows: PresetRows,
}

/// An engine error as the call's result: a refused edit as `prepared.set` words it
/// (`presets[1]: …`), without the `invalid:` of the error's kind.
pub(super) fn error_text(e: EngineError) -> String {
    match e {
        EngineError::Invalid(m) => m,
        e => e.to_string(),
    }
}

impl Engine {
    /// The three tools, in the workspace `ws`.
    pub(super) async fn prepared_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        id: &ToolCallId,
        name: &str,
        input: &Value,
    ) -> ToolStep {
        match name {
            tool::LIST_PREPARED => self.list_prepared_tool(ws, input).await,
            tool::SET_PREPARED => self.set_prepared_tool(run, ws, id, input).await,
            _ => self.delete_prepared_tool(ws, input).await,
        }
    }

    /// `papote.list_prepared`: read again at each call; not judged by the level.
    async fn list_prepared_tool(&self, ws: &WorkspaceSlug, input: &Value) -> ToolStep {
        let offset = match tool::parse_list(input) {
            Ok(offset) => offset,
            Err(e) => return failed(e),
        };
        match self.prepared_list(ws).await {
            Ok(presets) => done(list::render(&presets, offset)),
            Err(e) => failed(error_text(e)),
        }
    }

    /// The call `input` planned over the workspace's rows now; the caller holds the
    /// workspace's edit lock until it writes, or shows the card.
    async fn check_prepared(&self, ws: &WorkspaceSlug, input: &Value) -> Result<Checked, String> {
        let edits = tool::parse_set(input)?;
        let planned = self
            .plan_prepared(ws, edits.clone())
            .await
            .map_err(error_text)?;
        let before = self.prepared_over(ws, &planned.saved).await;
        let (after_saved, added) = tool::applied(&planned.saved, &planned.rows);
        let after = self.prepared_over(ws, &after_saved).await;
        let (before, after) = (before.map_err(error_text)?, after.map_err(error_text)?);
        Ok(Checked {
            described: card::describe(&edits, &added, &before, &after, &after_saved),
            rows: planned.rows,
        })
    }

    /// `papote.set_prepared`: checked, then refused, applied at once or held on the gate's
    /// card as [`tool::must_ask`] says. A confirmed card runs [`Engine::apply_prepared_call`].
    async fn set_prepared_tool(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let _edit = self.edit_workspace(ws).await;
        let checked = match self.check_prepared(ws, input).await {
            Ok(checked) => checked,
            Err(e) => return failed(e),
        };
        let state = self.judge(run, tool::CHANGE_ACT).state;
        if state == State::Deny {
            return failed(DENIED);
        }
        let env = card::env_names(&checked.described);
        if !tool::must_ask(state, &env, self.never_asks(run)) {
            return self.write_checked(ws, checked, false).await;
        }
        match card::set_confirmation(&checked.described) {
            Ok((data, whole)) => self.show_settings_card(run, id, data, details_lines(&whole)),
            Err(too_long) => failed(too_long),
        }
    }

    /// Runs a `papote.set_prepared` call the person confirmed on the gate's `card`: refused
    /// when the level now denies the act, shown again when its fresh plan differs from the one
    /// on the card, else written.
    pub(super) async fn apply_prepared_call(
        &self,
        run: &Run,
        card: &Card,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let Some(ws) = &run.conv.workspace else {
            return failed(format!("unknown tool: {}", tool::SET_PREPARED));
        };
        if self.judge(run, tool::CHANGE_ACT).state == State::Deny {
            return failed(format!("{DENIED} any more (denied while the card waited)"));
        }
        let _edit = self.edit_workspace(ws).await;
        let checked = match self.check_prepared(ws, input).await {
            Ok(checked) => checked,
            Err(e) => return failed(e),
        };
        let (fresh, whole) = match card::set_confirmation(&checked.described) {
            Ok(shown) => shown,
            Err(too_long) => return failed(too_long),
        };
        if let Some(again) = self.reconfirm(run, id, card, fresh, details_lines(&whole)) {
            return again;
        }
        self.write_checked(ws, checked, true).await
    }

    /// Writes a checked call; the caller holds the edit lock since it checked it.
    async fn write_checked(&self, ws: &WorkspaceSlug, checked: Checked, asked: bool) -> ToolStep {
        match self.write_prepared(ws, checked.rows).await {
            Ok((_, added)) => done(card::set_result(&checked.described, &added, asked)),
            Err(e) => failed(error_text(e)),
        }
    }
}
