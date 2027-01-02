//! An outside agent's tool calls and session: each call it asks for runs through the engine's
//! own [`Engine::run_call`] (gates, grants, `permission-refused`, cards, Activity), and its
//! session is saved on the conversation before the agent starts.

use super::drive::Run;
use super::outside::{Segment, SegmentEnd};
use super::signal::Flag;
use super::tools::{CallEnd, PendingCall};
use super::{Engine, EngineError};
use crate::conversation::Conversation;
use crate::ids::ToolCallId;
use crate::link::text::mark_result;
use crate::message::{Block, Message, Role, ToolImage};
use crate::outside::{OutsideAgent, OutsideSession, SessionStart, ToolAnswer, ToolRequest};
use crate::store::ChangeSet;
use std::collections::VecDeque;

impl Engine {
    /// The session to run under: the conversation's own at this provider, resumed, else a new
    /// one saved before the start (with `notice`, when it replaces a lost one). Clears the
    /// notice of the last segment. Returns whether it is new.
    pub(super) async fn open_session(
        &self,
        run: &mut Run,
        provider: &str,
        agent: &dyn OutsideAgent,
        notice: Option<String>,
    ) -> Result<(SessionStart, bool), EngineError> {
        // A secret conversation's agent keeps no session: every segment is a new one, which
        // reads the whole record as its transcript ([`SegmentRequest::secret`]).
        let secret = run.conv.secret;
        if let Some(s) = run
            .session_mut()
            .as_mut()
            .filter(|s| s.provider == provider && !secret)
        {
            let start = SessionStart::Resume(s.session_id.clone());
            if s.notice.take().is_some() {
                self.save_header(run).await?;
            }
            return Ok((start, false));
        }
        let id = agent.new_session_id();
        // What the conversation used of a plan stays when its session is replaced.
        let (plan_micros, plan_cost_micros) = run
            .session()
            .map_or((0, 0), |s| (s.plan_micros, s.plan_cost_micros));
        *run.session_mut() = Some(Box::new(OutsideSession {
            provider: provider.to_owned(),
            session_id: id.clone(),
            model: None,
            synced: None,
            plan: None,
            plan_micros,
            plan_cost_micros,
            notice,
        }));
        self.save_header(run).await?;
        Ok((SessionStart::New(id), true))
    }

    /// Saves and publishes the conversation's header as the run holds it, with the turn (a
    /// nested run's session is on it).
    pub(super) async fn save_header(&self, run: &mut Run) -> Result<(), EngineError> {
        run.sync_choice();
        run.conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![run.conv.clone()],
            turns: vec![run.turn.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&run.conv);
        Ok(())
    }

    /// Records that the agent's session holds everything up to the last message of the run;
    /// saved with the next save of the header.
    pub(super) fn mark_synced(&self, run: &mut Run) {
        let last = run.history.last().map(|m| m.id.clone());
        if let Some(s) = run.session_mut().as_mut() {
            s.synced = last;
        }
    }

    /// The folder the agent runs in: the conversation's working folder (its own, or the one it
    /// shares with the conversation that prepared it), else the workspace's, when it has one.
    pub(super) async fn folder_of(&self, run: &Run) -> Result<Option<String>, EngineError> {
        self.outside_folder_of(&run.conv).await
    }

    /// [`Self::folder_of`] for a conversation outside a turn (a native compaction): the same
    /// folder, so the agent finds its session where the turns left it.
    pub(super) async fn outside_folder_of(
        &self,
        conv: &Conversation,
    ) -> Result<Option<String>, EngineError> {
        Ok(self
            .working_folder_of(conv)
            .await?
            .map(|p| p.to_string_lossy().into_owned()))
    }

    /// Runs the call the agent asked for and sends it the result, unless the turn must stop
    /// there: a card waits, the person stopped it, or the cap was reached at the end of the
    /// step and this is its last call (its result is held and the turn pauses); or the turn
    /// must go on in another segment: a handoff, a call that changed the tools the agent is
    /// offered ([`Engine::tools_changed`]), a move into a workspace (its result is held too).
    /// Returns how the segment ends then.
    pub(super) async fn serve_call(
        &self,
        run: &mut Run,
        seg: &mut Segment,
        request: ToolRequest,
        stop: &Flag,
    ) -> Result<Option<SegmentEnd>, EngineError> {
        let ToolRequest { call_id, reply } = request;
        let Some((a, name, input)) = find_call(&run.history, &call_id) else {
            reply.send(ToolAnswer::text(
                format!("unknown tool call {}", call_id.0),
                true,
            ));
            return Ok(None);
        };
        let mut results_at = match run.history.get(a + 1) {
            Some(m) if m.role == Role::Tool => Some(a + 1),
            None => None,
            // A later answer already follows the call's: its result has no place left.
            Some(_) => {
                reply.send(ToolAnswer::text(
                    format!("tool call {} came too late", call_id.0),
                    true,
                ));
                return Ok(None);
            }
        };
        if let Some((content, is_error, images)) =
            results_at.and_then(|i| result_of(&run.history[i], &call_id))
        {
            // A plugin's result reaches the agent marked as the plugin's words.
            let content = mark_result(&self.turn_link_ids(run).await, &name, &content);
            reply.send(
                self.tool_answer(run, &name, content, is_error, &images)
                    .await?,
            );
            return Ok(None);
        }
        let cards = self.ports.store.cards(&run.conv.id).await?;
        let added = self.added_for(run, std::iter::once(name.as_str())).await?;
        let call = PendingCall {
            id: &call_id,
            name: &name,
            input: &input,
        };
        // Read before the call: `papote.create_workspace` moves the conversation into one.
        let outside = run.conv.workspace.is_none();
        // Read before it too, for a call that may change the tools the agent is offered.
        let offered = Box::pin(self.tools_before(run, &name, stop)).await;
        // Boxed: the segment's futures above stay small ([`Engine::run_call`]).
        let ended =
            Box::pin(self.run_call(run, stop, &cards, &added, call, &mut results_at)).await?;
        self.mark_synced(run);
        // Only for a call that has its result: a card, a stop or a handoff ends the segment
        // anyway, and the next one lists the tools as they are then.
        let relisted = matches!(ended, CallEnd::Recorded { .. })
            && Box::pin(self.tools_changed(run, offered, stop)).await;
        match ended {
            CallEnd::Stopped => Ok(Some(SegmentEnd::Stopped)),
            CallEnd::Suspend => Ok(Some(SegmentEnd::Waiting)),
            // Held: the agent that handed over never gets it, so it cannot go on talking; the
            // next segment, the new agent's, reads it from Papote's record.
            CallEnd::HandedOff => {
                drop(reply);
                Ok(Some(SegmentEnd::HandedOff))
            }
            // Held the same way: the call changed the tools the agent is offered (a tool it
            // requested, a plugin it added or read again), and the segment's list is fixed. The
            // next one, which lists them, reads the result from Papote's record (wiki: Agent
            // protocol › Tools of a conversation).
            CallEnd::Recorded { .. } if relisted => {
                drop(reply);
                Ok(Some(SegmentEnd::ToolsChanged))
            }
            // Held the same way: the call moved the conversation into a workspace, and the
            // segment keeps what it started with, Home's tools, instructions and folder. The
            // next one, the workspace's, reads the result from Papote's record.
            CallEnd::Recorded { .. } if outside && run.conv.workspace.is_some() => {
                drop(reply);
                Ok(Some(SegmentEnd::Moved))
            }
            CallEnd::Recorded {
                content,
                is_error,
                images,
            } => {
                let last_of_step = results_at.is_some_and(|i| {
                    run.history[a]
                        .tool_calls()
                        .all(|(id, _, _)| run.history[i].has_result_for(id))
                });
                match seg.cap {
                    Some(cap) if last_of_step => {
                        // Held: the agent never gets it, so it cannot ask the model again.
                        drop(reply);
                        self.pause(run, cap).await?;
                        Ok(Some(SegmentEnd::Waiting))
                    }
                    _ => {
                        let content = mark_result(&self.turn_link_ids(run).await, &name, &content);
                        reply.send(
                            self.tool_answer(run, &name, content, is_error, &images)
                                .await?,
                        );
                        Ok(None)
                    }
                }
            }
        }
    }

    /// The agent finished while calls it asked for still waited for their step to end: none
    /// ran. Each gets an error result, sent back and kept, so the record holds no call
    /// without one.
    pub(super) async fn answer_unserved(
        &self,
        run: &mut Run,
        queued: VecDeque<ToolRequest>,
    ) -> Result<(), EngineError> {
        for ToolRequest { call_id, reply } in queued {
            let said = format!("the agent ended its turn before {} ran", call_id.0);
            self.record_agent_result(run, &call_id, said.clone(), true)
                .await?;
            reply.send(ToolAnswer::text(said, true));
        }
        Ok(())
    }

    /// A result the agent made itself for a call that never reached Papote (it refused the
    /// input): kept when Papote holds none for that call.
    pub(super) async fn record_agent_result(
        &self,
        run: &mut Run,
        call_id: &ToolCallId,
        content: String,
        is_error: bool,
    ) -> Result<(), EngineError> {
        let Some((a, _, _)) = find_call(&run.history, call_id) else {
            return Ok(());
        };
        let mut results_at = match run.history.get(a + 1) {
            Some(m) if m.role == Role::Tool => Some(a + 1),
            None => None,
            Some(_) => return Ok(()),
        };
        if results_at.is_some_and(|i| run.history[i].has_result_for(call_id)) {
            return Ok(());
        }
        let i = self.results_message(run, &mut results_at);
        run.history[i].blocks.push(Block::ToolResult {
            tool_call_id: call_id.clone(),
            content,
            is_error,
            command: None,
            failure: None,
            images: Vec::new(),
        });
        self.mark_synced(run);
        self.commit(ChangeSet {
            messages: vec![run.history[i].clone()],
            ..Default::default()
        })
        .await?;
        self.publish_message(&run.history[i]);
        Ok(())
    }
}

/// The answer that holds call `id`, with the call's dotted name and input.
fn find_call(history: &[Message], id: &ToolCallId) -> Option<(usize, String, serde_json::Value)> {
    history.iter().enumerate().rev().find_map(|(i, m)| {
        if m.role != Role::Assistant {
            return None;
        }
        m.tool_calls()
            .find(|(c, _, _)| *c == id)
            .map(|(_, name, input)| (i, name.to_owned(), input.clone()))
    })
}

/// The result of call `id` in a tool message, if it has one.
fn result_of(message: &Message, id: &ToolCallId) -> Option<(String, bool, Vec<ToolImage>)> {
    message.blocks.iter().find_map(|b| match b {
        Block::ToolResult {
            tool_call_id,
            content,
            is_error,
            images,
            ..
        } if tool_call_id == id => Some((content.clone(), *is_error, images.clone())),
        _ => None,
    })
}
