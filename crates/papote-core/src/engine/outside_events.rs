//! Reading an outside agent's segment ([`Engine::read_segment`]): each event it reports turns
//! into Papote's record (steps, calls, the session's header) until one ends the segment.

use super::drive::{Run, cap_reached};
use super::outside::{AgentResult, Segment, SegmentEnd};
use super::signal::Flag;
use super::{Engine, EngineError};
use crate::card::TurnCap;
use crate::outside::{OutsideSession, PlanWindow, SegmentEvent};
use crate::provider::{Provider, ProviderError, ProviderErrorKind, ProviderEvent, Usage};

/// The provider reported the plan's five-hour window: the turn is on a plan from now on, and
/// what the window rose since the last reading it counted (the turn's own, else `earlier`, the
/// one the session held before this report, else this first one) is added to the turn's and
/// the conversation's use of it. Across a reset only the new window's use counts
/// ([`PlanWindow::rise_micros`]). A turn that was counting dollars moves its estimate so far
/// to the part of the conversation's cost the plan covers, and counts percent from here on.
fn count_plan(run: &mut Run, earlier: Option<&PlanWindow>, window: &PlanWindow) {
    let rise = run
        .turn
        .plan_mark
        .as_ref()
        .or(earlier)
        .map_or(0, |m| m.rise_micros(window));
    if run.turn.plan_micros.is_none() {
        let estimated = run.turn.cost_micros;
        if let Some(s) = run.session_mut().as_mut() {
            s.plan_cost_micros = s.plan_cost_micros.saturating_add(estimated);
        }
    }
    run.turn.plan_micros = Some(run.turn.plan_micros.unwrap_or(0).saturating_add(rise));
    run.turn.plan_mark = Some(window.clone());
    if let Some(s) = run.session_mut().as_mut() {
        s.plan_micros = s.plan_micros.saturating_add(rise);
    }
}

impl Engine {
    /// Reads a segment's events until it ends.
    pub(super) async fn read_segment(
        &self,
        run: &mut Run,
        seg: &mut Segment,
        provider: &dyn Provider,
        stop: &Flag,
    ) -> Result<SegmentEnd, EngineError> {
        loop {
            let Some(next) = self.next_or_hand(run, seg, stop).await? else {
                // The open step's usage so far still counts; its text is dropped by the stop.
                self.count_step(run, seg, provider, None);
                return Ok(SegmentEnd::Stopped);
            };
            let event = next.unwrap_or_else(|| {
                let said = format!("{} ended without a result", provider.label());
                Err(ProviderError::new(ProviderErrorKind::Unavailable, said))
            });
            let event = match event {
                Ok(event) => event,
                Err(e) => {
                    self.cut_step(run, seg, provider, &e).await?;
                    self.fail(run, e).await?;
                    return Ok(SegmentEnd::Waiting);
                }
            };
            if let Some(end) = self
                .on_segment_event(run, seg, event, provider, stop)
                .await?
            {
                return Ok(end);
            }
        }
    }

    /// One event of a segment. Returns how the segment ends when this event ends it.
    async fn on_segment_event(
        &self,
        run: &mut Run,
        seg: &mut Segment,
        event: SegmentEvent,
        provider: &dyn Provider,
        stop: &Flag,
    ) -> Result<Option<SegmentEnd>, EngineError> {
        match event {
            SegmentEvent::Started { session_id, model } => {
                seg.model = model.clone();
                self.change_session(run, |s| {
                    s.session_id = session_id;
                    s.model = Some(model);
                })
                .await?;
            }
            SegmentEvent::StepStarted => {
                return self.on_step_started(run, seg, provider, stop).await;
            }
            SegmentEvent::Model(ProviderEvent::Usage(u)) => seg.usage = u,
            SegmentEvent::Model(ProviderEvent::Finished(_)) => {}
            SegmentEvent::Model(event) => self.add_to_step(seg, event),
            SegmentEvent::StepEnded => return self.close_step(run, seg, provider, stop).await,
            SegmentEvent::ToolRequest(request) if seg.msg.is_some() => {
                seg.queued.push_back(request);
            }
            SegmentEvent::ToolRequest(request) => {
                return self.serve_call(run, seg, request, stop).await;
            }
            // Claude Code runs a call as soon as its block is whole, before the step ends.
            SegmentEvent::ToolResult {
                call_id,
                content,
                is_error,
            } if seg.msg.is_some() => seg.agent_results.push(AgentResult {
                call_id,
                content,
                is_error,
            }),
            SegmentEvent::ToolResult {
                call_id,
                content,
                is_error,
            } => {
                self.record_agent_result(run, &call_id, content, is_error)
                    .await?;
            }
            SegmentEvent::Notice(text) => {
                self.change_session(run, |s| s.notice = Some(text)).await?;
            }
            SegmentEvent::Plan(mut plan) => {
                plan.reported_at = Some(self.ports.clock.now());
                let old = run.session().and_then(|s| s.plan.clone());
                if let Some(old) = &old {
                    plan.fill_from(old);
                }
                if let Some(window) = &plan.five_hour {
                    let earlier = old.as_ref().and_then(|o| o.five_hour.as_ref());
                    count_plan(run, earlier, window);
                }
                self.change_session(run, |s| s.plan = Some(plan)).await?;
            }
            SegmentEvent::ContextWindow(window) if run.conv.context_window != Some(window) => {
                run.conv.context_window = Some(window);
                self.save_header(run).await?;
            }
            SegmentEvent::ContextWindow(_) => {}
            SegmentEvent::Suggestion(text) => {
                let text = text.trim();
                seg.suggestion = (!text.is_empty()).then(|| text.to_owned());
            }
            SegmentEvent::BudgetReached => {
                self.end_step(run, seg, provider).await?;
                self.pause(run, TurnCap::Cost).await?;
                return Ok(Some(SegmentEnd::Waiting));
            }
            SegmentEvent::Cost { micros } => self.take_agent_cost(run, seg, micros).await?,
            SegmentEvent::SessionLost if !seg.stepped => return Ok(Some(SegmentEnd::SessionLost)),
            SegmentEvent::SessionLost => {
                let said = format!("{} lost this conversation's session", provider.label());
                self.fail(run, ProviderError::new(ProviderErrorKind::Other, said))
                    .await?;
                return Ok(Some(SegmentEnd::Waiting));
            }
            SegmentEvent::UserMessageRead => {
                return self.on_user_read(run, seg, provider, stop).await;
            }
            SegmentEvent::Finished => {
                // Saved with the header when the turn completes.
                run.conv.next_message = seg.suggestion.take();
                self.end_step(run, seg, provider).await?;
                self.answer_unserved(run, std::mem::take(&mut seg.queued))
                    .await?;
                return Ok(Some(SegmentEnd::Done));
            }
        }
        Ok(None)
    }

    /// The agent began a step: the one still open is whole now, and a step past the cap (the
    /// agent went on without asking Papote) pauses the turn instead.
    async fn on_step_started(
        &self,
        run: &mut Run,
        seg: &mut Segment,
        provider: &dyn Provider,
        stop: &Flag,
    ) -> Result<Option<SegmentEnd>, EngineError> {
        if seg.msg.is_some()
            && let Some(end) = self.close_step(run, seg, provider, stop).await?
        {
            return Ok(Some(end));
        }
        if let Some(cap) = cap_reached(&run.turn) {
            self.pause(run, cap).await?;
            return Ok(Some(SegmentEnd::Waiting));
        }
        self.open_step(run, seg).await?;
        Ok(None)
    }

    /// The agent's own cost of what it ran since it last gave one (or since the segment
    /// started) replaces what Papote estimated those steps at, in the turn and the
    /// conversation: it may lower or raise them, and the count starts again from 0. A step
    /// still open is in the agent's figure: it keeps its usage for its Activity entry and
    /// adds nothing when it closes or is cut. Saved and published at once: the caps, the pool
    /// the turn shares and the person see the corrected cost however the segment ends.
    async fn take_agent_cost(
        &self,
        run: &mut Run,
        seg: &mut Segment,
        micros: u64,
    ) -> Result<(), EngineError> {
        let estimated = std::mem::take(&mut seg.estimated);
        let corrected = |cost: u64| cost.saturating_sub(estimated).saturating_add(micros);
        run.turn.cost_micros = corrected(run.turn.cost_micros);
        run.conv.cost_micros = corrected(run.conv.cost_micros);
        if run.turn.plan_micros.is_some()
            && let Some(s) = run.session_mut().as_mut()
        {
            s.plan_cost_micros = corrected(s.plan_cost_micros);
        }
        seg.priced = seg.msg.is_some() || seg.usage != Usage::default();
        self.save_header(run).await
    }

    /// Adds a model event to the open step's answer. A call it already holds (the agent
    /// reported it twice) is not added again; without an open step the event is dropped.
    fn add_to_step(&self, seg: &mut Segment, event: ProviderEvent) {
        let Some(msg) = seg.msg.as_mut() else {
            return;
        };
        let repeated = matches!(&event, ProviderEvent::ToolCall { id, .. }
            if msg.tool_calls().any(|(c, _, _)| &c.0 == id));
        if !repeated {
            let now = self.ports.clock.now();
            self.add_to_message(msg, event, Some(now));
        }
    }

    /// Changes the run's outside session, when it has one, and saves the header either way.
    async fn change_session(
        &self,
        run: &mut Run,
        change: impl FnOnce(&mut OutsideSession),
    ) -> Result<(), EngineError> {
        if let Some(s) = run.session_mut().as_mut() {
            change(s);
        }
        self.save_header(run).await
    }
}
