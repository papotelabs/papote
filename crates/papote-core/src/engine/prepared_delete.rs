//! `papote.delete_prepared` ([`crate::prepared_tools`]) in the loop. Each call is judged as
//! `tool:papote.delete_prepared` by the core gate (`engine/core_gate.rs`, large): Allow
//! deletes at once, Deny refuses, Ask shows the card of [`Engine::delete_prepared_card`].
//!
//! What each id does is read under the workspace's edit lock, with the rows the delete then
//! removes ([`Engine::plan_delete`]). The card stands for those rows ([`delete::delete_plan`]):
//! an own id is given again once the highest is deleted and another added, so a confirmed
//! call is judged again (a Deny added while the card waited refuses it), planned again, and
//! shown on a new card when a row differs from the card's ([`Engine::reconfirm`]).

use super::Engine;
use super::core_tools::{done, failed};
use super::drive::Run;
use super::prepared_tools::error_text;
use super::tools::ToolStep;
use crate::card::Card;
use crate::confirm::{ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::ids::{ToolCallId, WorkspaceSlug};
use crate::permission_items::State;
use crate::prepared_tools::delete::{self, DeleteRow};
use crate::prepared_tools::{self as tool, DELETE_PREPARED};
use crate::presets::PresetRows;
use serde_json::Value;

impl Engine {
    /// What the call `input` deletes in `ws` now, and the rows it removes; the caller holds
    /// the workspace's edit lock until it writes, or shows the card.
    async fn planned_delete(
        &self,
        ws: &WorkspaceSlug,
        input: &Value,
    ) -> Result<(Vec<DeleteRow>, PresetRows), String> {
        let ids = tool::parse_delete(input)?;
        let planned = self
            .plan_delete(ws, ids.clone())
            .await
            .map_err(error_text)?;
        let presets = self.prepared_over(ws, &planned.saved).await;
        let presets = presets.map_err(error_text)?;
        Ok((
            delete::deletions(&ids, &planned.saved, &presets),
            planned.rows,
        ))
    }

    /// `papote.delete_prepared` once the core gate let it through.
    pub(super) async fn delete_prepared_tool(&self, ws: &WorkspaceSlug, input: &Value) -> ToolStep {
        let _edit = self.edit_workspace(ws).await;
        match self.planned_delete(ws, input).await {
            Ok((rows, remove)) => self.write_delete(ws, &rows, remove).await,
            Err(e) => failed(e),
        }
    }

    /// The gate's card of a call the level asks about, naming each preset by its title; the
    /// error of a call that would be refused, or whose card could not name them all, shows no
    /// card.
    pub(super) async fn delete_prepared_card(
        &self,
        run: &Run,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let Some(ws) = &run.conv.workspace else {
            return failed(format!("unknown tool: {DELETE_PREPARED}"));
        };
        let _edit = self.edit_workspace(ws).await;
        let (rows, _) = match self.planned_delete(ws, input).await {
            Ok(planned) => planned,
            Err(e) => return failed(e),
        };
        match confirmation(&rows) {
            Ok(data) => self.show_settings_card(run, id, data, delete::delete_plan(&rows)),
            Err(e) => failed(e),
        }
    }

    /// Runs a call the person confirmed on the gate's `card`: refused when the level now
    /// denies it, shown again when a row differs from the card's, else deleted.
    pub(super) async fn apply_delete_prepared_call(
        &self,
        run: &Run,
        card: &Card,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        if let Some(v) = self.core_tool_verdict(run, DELETE_PREPARED, input).await
            && v.state == State::Deny
        {
            return failed(format!(
                "refused by the agent's approval level: {DELETE_PREPARED} is not allowed here \
                 any more (denied while the card waited)"
            ));
        }
        let Some(ws) = &run.conv.workspace else {
            return failed(format!("unknown tool: {DELETE_PREPARED}"));
        };
        let _edit = self.edit_workspace(ws).await;
        let (rows, remove) = match self.planned_delete(ws, input).await {
            Ok(planned) => planned,
            Err(e) => return failed(e),
        };
        let fresh = match confirmation(&rows) {
            Ok(data) => data,
            Err(e) => return failed(e),
        };
        if let Some(again) = self.reconfirm(run, id, card, fresh, delete::delete_plan(&rows)) {
            return again;
        }
        self.write_delete(ws, &rows, remove).await
    }

    /// Removes `remove`; the caller holds the edit lock since it planned them.
    async fn write_delete(
        &self,
        ws: &WorkspaceSlug,
        rows: &[DeleteRow],
        remove: PresetRows,
    ) -> ToolStep {
        match self.write_prepared(ws, remove).await {
            Ok(_) => done(delete::delete_result(rows)),
            Err(e) => failed(error_text(e)),
        }
    }
}

/// The gate card's data for `rows`: hard to undo, an own preset going for good.
fn confirmation(rows: &[DeleteRow]) -> Result<ConfirmationData, String> {
    let (action, details) = delete::delete_text(rows)?;
    Ok(ConfirmationData {
        tool: Some(DELETE_PREPARED.to_owned()),
        ..ConfirmationData::of(ConfirmSource::Gate, action, details, ConfirmWhy::HardToUndo)
    })
}
