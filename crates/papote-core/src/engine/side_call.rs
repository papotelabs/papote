//! A model call beside the turns: instructions and one message in, text out, no tools. What
//! Papote's compaction summarises with ([`super::compact`]) and what writes a conversation's
//! title ([`super::auto_title`]).
//!
//! On a model API it is one request. On an outside agent (Claude Code) it is a segment of its
//! own, in a new session that touches neither the conversation's session nor its record; only
//! the last step's answer counts, and a tool it asks for is refused.

use super::{Engine, EngineError};
use crate::choice::Effort;
use crate::conversation::Conversation;
use crate::ids::{MessageId, RunId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::outside::{SegmentEvent, SegmentRequest, SessionStart, ToolAnswer};
use crate::provider::{ModelRequest, Provider, ProviderEvent, Usage};

/// One call beside the turns.
pub(super) struct SideCall {
    /// The model id at the provider.
    pub model: String,
    /// The effort, already dropped for a model that takes none.
    pub effort: Option<Effort>,
    /// The instructions.
    pub system: &'static str,
    /// The one message.
    pub prompt: String,
    /// The cap on output tokens, for a model API.
    pub max_tokens: u32,
    /// What an outside agent may spend, in millionths of a US dollar: its backstop.
    pub budget_micros: u64,
    /// The turn the message is filed under; it is never saved.
    pub turn: RunId,
    /// What is being written, for a failure's words (`the summary`).
    pub what: &'static str,
    /// What an outside agent is answered when it asks for a tool.
    pub no_tools: &'static str,
}

impl Engine {
    /// The answer of `call` by `provider` for `conv`, as the model gave it, and its cost in
    /// millionths of a US dollar. Nothing is saved or published: the caller counts the cost.
    pub(super) async fn side_call(
        &self,
        conv: &Conversation,
        provider: &dyn Provider,
        call: SideCall,
    ) -> Result<(String, u64), EngineError> {
        let Some(agent) = provider.outside() else {
            let request = ModelRequest {
                model: call.model.clone(),
                system: call.system.to_owned(),
                messages: vec![Message {
                    id: MessageId::generate(self.ports.ids.as_ref()),
                    conversation_id: conv.id.clone(),
                    turn_id: call.turn,
                    role: Role::User,
                    status: MessageStatus::Complete,
                    created_at: self.ports.clock.now(),
                    blocks: vec![Block::Text { text: call.prompt }],
                    prompt_sources: None,
                }],
                tools: Vec::new(),
                max_tokens: call.max_tokens,
                effort: call.effort,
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
            return Ok((text, provider.price(&call.model).cost_micros(&usage)));
        };
        let request = SegmentRequest {
            run: RunId::generate(self.ports.ids.as_ref()),
            conversation: conv.id.clone(),
            model: call.model.clone(),
            effort: call.effort,
            system: call.system.to_owned(),
            prompt: call.prompt,
            images: Vec::new(),
            session: SessionStart::New(agent.new_session_id()),
            working_folder: None,
            tools: Vec::new(),
            budget_micros: Some(call.budget_micros),
            limits: self.segment_limits(conv).await?,
        };
        let mut stream = agent.start(request).await?;
        let mut text = String::new();
        let mut ran = call.model;
        let mut cost = 0u64;
        while let Some(event) = stream.next_event().await {
            match event? {
                SegmentEvent::Started { model, .. } => ran = model,
                // Only the last step's answer counts.
                SegmentEvent::StepStarted => text.clear(),
                SegmentEvent::Model(ProviderEvent::TextDelta(d)) => text.push_str(&d),
                SegmentEvent::Model(ProviderEvent::Usage(u)) => {
                    cost = cost.saturating_add(provider.price(&ran).cost_micros(&u));
                }
                SegmentEvent::ToolRequest(r) => {
                    r.reply.send(ToolAnswer::text(call.no_tools, true));
                }
                SegmentEvent::BudgetReached => {
                    return Err(EngineError::Provider(format!(
                        "{} went over its cost allowance",
                        call.what
                    )));
                }
                SegmentEvent::SessionLost => {
                    return Err(EngineError::Provider(format!(
                        "the agent writing {} lost its session",
                        call.what
                    )));
                }
                SegmentEvent::Finished => break,
                _ => {}
            }
        }
        Ok((text, cost))
    }
}
