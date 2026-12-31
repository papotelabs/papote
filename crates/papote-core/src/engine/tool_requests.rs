//! `papote.request_tool` from the engine's side, and the named error of a call to a tool that
//! exists here but is not offered (wiki: Core tools and cards › `papote.request_tool`, A missing
//! tool is named). Both word what a request would come to from
//! [`crate::permission_outcome::tool_outcome`], so a result never promises what the request
//! then refuses.
//!
//! A request is checked in order: its parameters, that the tool exists here and is not offered
//! (both read from the split that makes the list a step is served, [`Engine::tools_split`], so
//! "already available" is never said of a tool that list lacks), the caller's bound (a called
//! or handed-over agent never gets more than its caller), the person's removal, then the level,
//! which judges `tool.add:<tool>` and `tool:<tool>` at the tool's size: Allow adds it at once,
//! Ask holds the call on the gate's card (Confirm runs [`Engine::apply_request_tool_call`]), a
//! Deny of either refuses. The add is a [`ToolChange`] on the conversation, saved with the
//! call's result; the next step's list holds the tool.

use super::Engine;
use super::drive::Run;
use super::tool_list::ToolStanding;
use super::tools::{ToolStep, unknown};
use crate::automation::unattended::{withheld, withheld_text};
use crate::card::CardBody;
use crate::confirm;
use crate::conversation_tools::{ToolAction, ToolChange, ToolChanger, ToolScope, standing_removal};
use crate::ids::ToolCallId;
use crate::permission_outcome::{ToolOutcome, tool_outcome};
use crate::provider::ToolSpec;
use crate::request_tool::{
    NOT_REQUESTABLE, REQUEST_TOOL, ToolAbout, ToolRequest, added_text, already_text, confirmation,
    parse_request,
};
use crate::time::format_rfc3339;
use crate::tools::{dotted_name, offered_to};
use serde_json::Value;

/// A request judged as things stand, before the level's say is acted on.
struct Judged {
    outcome: ToolOutcome,
    about: ToolAbout,
}

impl Engine {
    /// What asking for `name`, a tool of this place that `run` is not offered, comes to:
    /// `can_request` is whether the agent has `papote.request_tool`.
    /// Also what the level answers for the tool.
    fn missing_outcome(
        &self,
        run: &Run,
        name: &str,
        can_request: bool,
    ) -> (ToolOutcome, ToolStanding) {
        let mut changes = run.conv.tool_changes.clone();
        changes.extend(run.signals.pending_tools());
        let removed = standing_removal(&changes, name).map(|c| format_rfc3339(c.at.0));
        let within = run.agent.within_bounds(&run.live_tools(), name);
        let standing = self.run_tool_standing(run, name);
        (
            tool_outcome(removed, within, standing.add, standing.call, can_request),
            standing,
        )
    }

    /// The error a call of `name` answers when `run` is not offered it: named, with the way to
    /// get it, when the tool exists here and can be requested; `unknown tool` otherwise.
    pub(super) async fn missing_tool(&self, run: &Run, name: &str) -> ToolStep {
        // Withheld from an unattended run: said so, never offered for request.
        if let Some(step) = self.withheld_step(run, name) {
            return step;
        }
        if NOT_REQUESTABLE.contains(&name) || !self.exists_here(run, name).await {
            return unknown(name);
        }
        let can_request =
            run.conv.workspace.is_some() && offered_to(&run.tool_filter(), REQUEST_TOOL);
        let (outcome, _) = self.missing_outcome(run, name, can_request);
        ToolStep::error(outcome.missing_text(name))
    }

    /// Whether the place `run` runs in has a tool named `name`.
    async fn exists_here(&self, run: &Run, name: &str) -> bool {
        let here = self.tools_here(run).await;
        here.iter().any(|t| dotted_name(&t.name) == name)
    }

    /// Checks 2 to 6 of a request ([module doc](self)): `Err` with the call's error result.
    ///
    /// "Already available" is read from the list the next step is served
    /// ([`Engine::tools_split`]), never from the agent's filter alone: the filter of an agent
    /// with every tool passes any name, and a file may name a tool the place does not serve
    /// (`papote.send_message` without a turn starter), so the filter would say of a tool the
    /// agent will never be listed that it has it. Nor from the list alone: a tool served only
    /// for the conversations this one started is refused, at call time, on any other
    /// ([`Engine::started_only_call`]), so it is "already available" only where the filter
    /// offers it too, as the call-time check reads it.
    async fn judge_tool_request(&self, run: &Run, request: &ToolRequest) -> Result<Judged, String> {
        let tool = request.tool.as_str();
        // Withheld from an unattended run whatever is added: an add would promise a tool its
        // next step still lacks.
        if run.turn.unattended && withheld(tool) {
            return Err(withheld_text(tool));
        }
        let named = |t: &ToolSpec| dotted_name(&t.name) == tool;
        let (offered, rest) = self.tools_split(run).await;
        // Served but not offered by the filter: `papote.send_message` or
        // `papote.read_conversation`, served for the conversations this one started only
        // ([`crate::tools::STARTED_ONLY`]). A call naming any other is refused with the way to
        // ask for it, so the request adds it by name rather than call it offered.
        if offered.iter().any(named) && offered_to(&run.tool_filter(), tool) {
            return Err(already_text(tool));
        }
        let description = match offered.into_iter().chain(rest).find(named) {
            Some(spec) if !NOT_REQUESTABLE.contains(&tool) => spec.description,
            _ => return Err(format!("unknown tool: {tool}")),
        };
        let (outcome, standing) = self.missing_outcome(run, tool, true);
        let about = ToolAbout {
            description,
            foreign: !tool.starts_with("papote."),
            size: standing.size,
            call: standing.call,
            gate: standing.gate,
            denied_by_file: run.agent.own.denies(tool),
        };
        Ok(Judged { outcome, about })
    }

    /// `papote.request_tool`.
    pub(super) async fn request_tool_tool(
        &self,
        run: &Run,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        let request = match parse_request(input) {
            Ok(r) => r,
            Err(e) => return ToolStep::error(e),
        };
        let judged = match self.judge_tool_request(run, &request).await {
            Ok(j) => j,
            Err(e) => return ToolStep::error(e),
        };
        if let Some(refused) = judged.outcome.refusal(&request.tool) {
            return ToolStep::error(refused);
        }
        if judged.outcome == ToolOutcome::AtOnce {
            return self.add_requested(run, id, &request, false);
        }
        let data = confirmation(&request, &judged.about);
        let text = confirm::fallback(&data);
        let card = self.new_card(
            &run.turn,
            Some(id.clone()),
            CardBody::Confirmation(data),
            text,
        );
        ToolStep::Show(Box::new(card))
    }

    /// Runs a `papote.request_tool` call the person confirmed on the gate's card: checks 2 to
    /// 5 again, since the lists may have changed while the card waited. The level has no more
    /// say: it asked, and the person answered.
    pub(super) async fn apply_request_tool_call(
        &self,
        run: &Run,
        id: &ToolCallId,
        input: &Value,
    ) -> ToolStep {
        if run.conv.workspace.is_none() {
            return unknown(REQUEST_TOOL);
        }
        let request = match parse_request(input) {
            Ok(r) => r,
            Err(e) => return ToolStep::error(e),
        };
        match self.judge_tool_request(run, &request).await {
            Err(e) => ToolStep::error(e),
            Ok(Judged {
                outcome: outcome @ (ToolOutcome::Removed(_) | ToolOutcome::OutsideCaller),
                ..
            }) => ToolStep::error(outcome.refusal(&request.tool).unwrap_or_default()),
            Ok(_) => self.add_requested(run, id, &request, true),
        }
    }

    /// Records the agent's add on the conversation, saved with the call's result: for the
    /// conversation, or for a called agent's turn only.
    fn add_requested(
        &self,
        run: &Run,
        id: &ToolCallId,
        request: &ToolRequest,
        asked: bool,
    ) -> ToolStep {
        let nested = run.turn.is_nested();
        let mut conv = run.conv.clone();
        conv.tool_changes.push(ToolChange {
            tool: request.tool.clone(),
            action: ToolAction::Add,
            by: ToolChanger::Agent,
            agent: Some(run.choice.agent.clone()),
            tool_call: Some(id.clone()),
            turn: Some(run.turn.id.clone()),
            reason: Some(request.reason.clone()),
            in_file: false,
            scope: if nested {
                ToolScope::Turn
            } else {
                ToolScope::Conversation
            },
            at: self.ports.clock.now(),
        });
        conv.updated_at = self.ports.clock.now();
        ToolStep::Header {
            content: added_text(&request.tool, asked),
            conv: Box::new(conv),
        }
    }
}
