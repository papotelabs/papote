//! The person's **Compact** (wiki: Agent protocol › Compaction): on their turn only, the
//! conversation's earlier messages are replaced, in what the model is sent, by a summary. The
//! person keeps seeing every message; the shell draws a divider after the last one covered.
//!
//! **Who compacts.** On an outside agent with a session (Claude Code), the agent's own
//! compaction is tried first ([`OutsideAgent::compact_session`]): its session shrinks and
//! Papote's record is untouched. Otherwise, or when it cannot, or when the person picked
//! another model, Papote summarises: a model call on a transcript of the view (the previous
//! summary, then the messages since), with no tools. The summary then stands for the messages
//! up to the last one ([`compacted_view`]), and an outside agent's session is dropped so its
//! next segment starts afresh from it.
//!
//! Its cost counts in the conversation. The conversation is held while it runs: a message
//! sent meanwhile is refused as busy.

use super::outside_prompt::transcript_within;
use super::{Engine, EngineError};
use crate::conversation::{CompactedBy, Compaction, Conversation, ConversationState};
use crate::ids::{ConversationId, MessageId, RunId};
use crate::link::LinkId;
use crate::message::{Block, Message, MessageStatus, Role};
use crate::outside::{CompactRequest, SegmentEvent, SegmentRequest, SessionStart, ToolAnswer};
use crate::provider::{ModelRequest, Provider, ProviderEvent, Usage};
use crate::store::ChangeSet;

/// The most characters of transcript the summariser reads; the newest are kept.
const SUMMARY_INPUT_MAX: usize = 400_000;

/// What an outside agent summarising may spend, in millionths of a US dollar: its backstop.
pub(super) const SUMMARY_BUDGET_MICROS: u64 = 2_000_000;

/// The summariser's instructions.
pub(super) const SUMMARY_SYSTEM: &str = "You compact a conversation between a person and an AI \
assistant so the assistant can continue it with less context. Write a summary that lets the \
assistant carry on as if it had read everything: the person's goals and preferences, \
decisions made and why, what was done (files, commands, results), what is still open or \
pending, and any exact names, paths, identifiers or numbers that will be needed. Say which \
tool outputs were left out. Use short Markdown sections. Write only the summary.";

/// Starts the summary in the model's view.
pub(super) const SUMMARY_HEAD: &str = "[Papote] This conversation was compacted. Summary of everything \
before this point:";

/// The model the person picked to summarise with, instead of the conversation's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summariser {
    /// A provider id (`anthropic`).
    pub provider: String,
    /// A model id at it.
    pub model: String,
}

impl Engine {
    /// Compacts conversation `id` on the person's turn, with `with` when the person picked a
    /// model, else the conversation's (and its provider's own compaction first). Returns the
    /// conversation, its new compaction last in `compactions`. `Conflict` while a turn runs or
    /// waits on a card, once it has ended, or when nothing was said since the last compaction;
    /// `Busy` while another action holds it; a provider's failure as `Provider`.
    pub async fn compact(
        &self,
        id: &ConversationId,
        with: Option<Summariser>,
    ) -> Result<Conversation, EngineError> {
        let _hold = self.hold(id)?;
        let mut conv = self.conversation(id).await?;
        match conv.state {
            ConversationState::YourTurn | ConversationState::Done => {}
            ConversationState::Ended => {
                return Err(EngineError::Conflict(
                    "it has ended: reopen it to compact it".into(),
                ));
            }
            ConversationState::Working | ConversationState::NeedsYou => {
                return Err(EngineError::Conflict(
                    "it can be compacted on your turn only: not while the Assistant works or a \
                     card waits"
                        .into(),
                ));
            }
        }
        // The conversation's own thread: nested runs' messages are not the agent's history,
        // nor are the person's messages still queued.
        let messages = self.record_messages(id).await?;
        let history = self.without_nested(id, messages).await?;
        let Some(up_to) = last_complete(&history) else {
            return Err(EngineError::Conflict(
                "there is nothing to compact yet".into(),
            ));
        };
        if conv.compactions.last().is_some_and(|c| c.up_to == up_to) {
            return Err(EngineError::Conflict(
                "nothing was said since the last compaction".into(),
            ));
        }
        let own = with
            .as_ref()
            .is_none_or(|w| w.provider == conv.provider && w.model == conv.model);
        let mut record = None;
        if own {
            record = self.compact_natively(&conv, &up_to).await;
        }
        let record = match record {
            Some(r) => r,
            None => {
                let (provider, model) = match &with {
                    Some(w) => (w.provider.clone(), w.model.clone()),
                    None => (conv.provider.clone(), conv.model.clone()),
                };
                let Some(summariser) = self.ports.providers.get(&provider) else {
                    return Err(EngineError::Invalid(format!(
                        "provider {provider:?} is not configured"
                    )));
                };
                let view = compacted_view(&history, &conv);
                let (summary, cost_micros) = self
                    .summarise(&conv, summariser.as_ref(), &model, &view)
                    .await?;
                // The session holds everything: the next segment starts afresh from the summary.
                conv.outside_session = None;
                Compaction {
                    up_to: up_to.clone(),
                    by: CompactedBy::Papote,
                    summary: Some(summary),
                    model: format!("{provider}/{model}"),
                    tokens_before: Some(estimate_tokens(&view)),
                    cost_micros,
                    at: self.ports.clock.now(),
                }
            }
        };
        conv.cost_micros = conv.cost_micros.saturating_add(record.cost_micros);
        conv.compactions.push(record);
        conv.updated_at = self.ports.clock.now();
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        Ok(conv)
    }

    /// The outside agent's own compaction of the conversation's session, when it runs on one
    /// that has it; `None` to fall back on Papote's. A failure is logged, never raised.
    async fn compact_natively(&self, conv: &Conversation, up_to: &MessageId) -> Option<Compaction> {
        let provider = self.ports.providers.get(&conv.provider)?;
        let agent = provider.outside()?;
        let session = conv
            .outside_session
            .as_ref()
            .filter(|s| s.provider == conv.provider)?;
        let request = CompactRequest {
            conversation: conv.id.clone(),
            session: session.session_id.clone(),
            model: conv.model.clone(),
            working_folder: self.folder_of_conv(conv).await.ok().flatten(),
            limits: self.segment_limits(conv).await.unwrap_or_default(),
        };
        match agent.compact_session(request).await {
            Ok(Some(done)) => Some(Compaction {
                up_to: up_to.clone(),
                by: CompactedBy::Provider,
                summary: None,
                model: format!("{}/{}", conv.provider, conv.model),
                tokens_before: done.tokens_before,
                cost_micros: done.cost_micros,
                at: self.ports.clock.now(),
            }),
            Ok(None) => None,
            Err(e) => {
                eprintln!(
                    "papote-server: {}'s own compaction of {} failed ({}); Papote summarises",
                    provider.label(),
                    conv.id,
                    e.message
                );
                None
            }
        }
    }

    /// The folder an outside agent runs the conversation in: its workspace's, when it has one.
    async fn folder_of_conv(&self, conv: &Conversation) -> Result<Option<String>, EngineError> {
        let Some(slug) = &conv.workspace else {
            return Ok(None);
        };
        Ok(self
            .ports
            .store
            .workspace(slug)
            .await?
            .and_then(|w| w.folder))
    }

    /// The ids of the MCP links on in the conversation's workspace, so the transcript marks
    /// their results as an outside server's words, not a plugin's. Compaction runs outside a
    /// turn, so there is no snapshot to ask: the link store is read. Empty without a
    /// workspace or link ports; a store that fails is logged and reads as none.
    async fn links_on_in(&self, conv: &Conversation) -> Vec<LinkId> {
        let (Some(ports), Some(ws)) = (self.link_ports(), &conv.workspace) else {
            return Vec::new();
        };
        match ports.store.enabled(ws).await {
            Ok(rows) => rows.into_iter().map(|r| r.link).collect(),
            Err(e) => {
                eprintln!(
                    "papote-core: compacting {}: the MCP links were not read: {e}",
                    conv.id
                );
                Vec::new()
            }
        }
    }

    /// A summary of `view` by `model` at `provider`, and its cost.
    async fn summarise(
        &self,
        conv: &Conversation,
        provider: &dyn Provider,
        model: &str,
        view: &[Message],
    ) -> Result<(String, u64), EngineError> {
        let links = self.links_on_in(conv).await;
        let Some(text) = transcript_within(view, SUMMARY_INPUT_MAX, &links) else {
            return Err(EngineError::Conflict(
                "there is nothing to compact yet".into(),
            ));
        };
        let prompt = format!(
            "{text}\n\nSummarise the conversation above as your instructions say. Do not \
             continue it."
        );
        let (summary, cost) = match provider.outside() {
            Some(agent) => {
                let request = SegmentRequest {
                    run: RunId::generate(self.ports.ids.as_ref()),
                    conversation: conv.id.clone(),
                    model: model.to_owned(),
                    effort: None,
                    system: SUMMARY_SYSTEM.to_owned(),
                    prompt,
                    images: Vec::new(),
                    session: SessionStart::New(agent.new_session_id()),
                    working_folder: None,
                    tools: Vec::new(),
                    budget_micros: SUMMARY_BUDGET_MICROS,
                    limits: self.segment_limits(conv).await?,
                };
                let mut stream = agent.start(request).await?;
                let mut text = String::new();
                let mut ran = model.to_owned();
                let mut cost = 0u64;
                while let Some(event) = stream.next_event().await {
                    match event? {
                        SegmentEvent::Started { model, .. } => ran = model,
                        // Only the last step's answer is the summary.
                        SegmentEvent::StepStarted => text.clear(),
                        SegmentEvent::Model(ProviderEvent::TextDelta(d)) => text.push_str(&d),
                        SegmentEvent::Model(ProviderEvent::Usage(u)) => {
                            cost = cost.saturating_add(provider.price(&ran).cost_micros(&u));
                        }
                        SegmentEvent::ToolRequest(r) => {
                            r.reply
                                .send(ToolAnswer::text("no tools while compacting", true));
                        }
                        SegmentEvent::BudgetReached => {
                            return Err(failed("the summary went over its cost allowance"));
                        }
                        SegmentEvent::SessionLost => {
                            return Err(failed("the summariser lost its session"));
                        }
                        SegmentEvent::Finished => break,
                        _ => {}
                    }
                }
                (text, cost)
            }
            None => {
                let request = ModelRequest {
                    model: model.to_owned(),
                    system: SUMMARY_SYSTEM.to_owned(),
                    messages: vec![Message {
                        id: MessageId::generate(self.ports.ids.as_ref()),
                        conversation_id: conv.id.clone(),
                        turn_id: view
                            .last()
                            .map(|m| m.turn_id.clone())
                            .unwrap_or_else(|| RunId::generate(self.ports.ids.as_ref())),
                        role: Role::User,
                        status: MessageStatus::Complete,
                        created_at: self.ports.clock.now(),
                        blocks: vec![Block::Text { text: prompt }],
                    }],
                    tools: Vec::new(),
                    max_tokens: self.config.max_tokens,
                    effort: None,
                    attachments: Default::default(),
                };
                let mut stream = provider.stream(&request).await?;
                let mut text = String::new();
                let mut usage = Usage::default();
                while let Some(event) = stream.next_event().await {
                    match event? {
                        ProviderEvent::TextDelta(d) => text.push_str(&d),
                        ProviderEvent::Usage(u) => usage = u,
                        _ => {}
                    }
                }
                (text, provider.price(model).cost_micros(&usage))
            }
        };
        let summary = summary.trim().to_owned();
        if summary.is_empty() {
            return Err(failed("the summariser gave an empty summary"));
        }
        Ok((summary, cost))
    }
}

fn failed(message: &str) -> EngineError {
    EngineError::Provider(message.to_owned())
}

/// The last complete message with something in it: where a compaction made now ends.
fn last_complete(history: &[Message]) -> Option<MessageId> {
    history
        .iter()
        .rev()
        .find(|m| m.status == MessageStatus::Complete && !m.blocks.is_empty())
        .map(|m| m.id.clone())
}

/// A rough size of `view` in tokens (about four characters a token), for the record.
fn estimate_tokens(view: &[Message]) -> u64 {
    let chars: usize = view
        .iter()
        .flat_map(|m| &m.blocks)
        .map(|b| match b {
            Block::Text { text } => text.len(),
            Block::ToolCall { input, .. } => input.to_string().len(),
            Block::ToolResult { content, .. } => content.len(),
            _ => 0,
        })
        .sum();
    (chars / 4) as u64
}

/// The history as the model is sent it: after the latest compaction that has a summary, that
/// summary as one message, then the messages after the last one it covers. The whole
/// history when there is none, or when the message it ends at is gone.
pub(super) fn compacted_view(history: &[Message], conv: &Conversation) -> Vec<Message> {
    let latest = conv
        .compactions
        .iter()
        .rev()
        .find_map(|c| c.summary.as_ref().map(|s| (c, s)));
    let Some((c, summary)) = latest else {
        return history.to_vec();
    };
    let Some(at) = history.iter().position(|m| m.id == c.up_to) else {
        return history.to_vec();
    };
    let mut view = Vec::with_capacity(history.len() - at);
    view.push(Message {
        // Never saved nor shown: it stands for the message it ends at.
        id: c.up_to.clone(),
        conversation_id: conv.id.clone(),
        turn_id: history[at].turn_id.clone(),
        role: Role::User,
        status: MessageStatus::Complete,
        created_at: c.at,
        blocks: vec![Block::Text {
            text: format!("{SUMMARY_HEAD}\n\n{summary}"),
        }],
    });
    view.extend(history[at + 1..].iter().cloned());
    view
}

#[cfg(test)]
#[path = "compact_tests.rs"]
mod tests;
