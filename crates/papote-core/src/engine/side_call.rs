//! A model call beside the turns: instructions and one message in, text out, no tools. What
//! Papote's compaction summarises with ([`super::compact`]) and what writes a conversation's
//! title ([`super::auto_title`]).
//!
//! On a model API it is one request. On an outside agent (Claude Code) it is a segment of its
//! own, in a new session that touches neither the conversation's session nor its record; only
//! the last step's answer counts, a tool it asks for is refused, and its cost is the agent's
//! own figure when it gives one ([`SegmentEvent::Cost`]), else the tokens at the price table.

use super::model_log::model_use;
use super::{Engine, EngineError};
use crate::choice::Effort;
use crate::conversation::Conversation;
use crate::ids::{MessageId, RunId};
use crate::message::{Block, Message, MessageStatus, Role};
use crate::outside::{SegmentEvent, SegmentRequest, SessionStart, ToolAnswer};
use crate::plugin::activity_model::ModelPurpose;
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
    /// What the call is for, in its Activity entry.
    pub purpose: ModelPurpose,
    /// What is being written, for a failure's words (`the summary`).
    pub what: &'static str,
    /// What an outside agent is answered when it asks for a tool.
    pub no_tools: &'static str,
}

/// What a side call used, kept as it goes so a failure still logs what it spent.
struct Spent {
    /// The model that ran.
    model: String,
    /// The tokens, summed over an outside agent's steps.
    usage: Usage,
    /// The cost in millionths of a US dollar.
    cost: u64,
}

impl Engine {
    /// The answer of `call` by `provider` for `conv`, as the model gave it, and its cost in
    /// millionths of a US dollar. Nothing is saved or published: the caller counts the cost.
    /// One Activity entry for the call, whatever its end (an outside agent's steps are
    /// totalled in it).
    pub(super) async fn side_call(
        &self,
        conv: &Conversation,
        provider: &dyn Provider,
        call: SideCall,
    ) -> Result<(String, u64), EngineError> {
        let purpose = call.purpose;
        let mut spent = Spent {
            model: call.model.clone(),
            usage: Usage::default(),
            cost: 0,
        };
        let result = self.side_call_run(conv, provider, call, &mut spent).await;
        let mut used = model_use(provider, conv, purpose, &spent.model, spent.usage);
        used.cost_micros = spent.cost;
        self.log_model(conv, used, result.as_ref().err().map(ToString::to_string));
        result
    }

    async fn side_call_run(
        &self,
        conv: &Conversation,
        provider: &dyn Provider,
        call: SideCall,
        spent: &mut Spent,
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
                    agent: None,
                }],
                tools: Vec::new(),
                max_tokens: call.max_tokens,
                effort: call.effort,
                attachments: Default::default(),
            };
            let mut stream = provider.stream(&request).await?;
            let mut text = String::new();
            while let Some(event) = stream.next_event().await {
                match event {
                    Ok(ProviderEvent::TextDelta(d)) => text.push_str(&d),
                    Ok(ProviderEvent::Usage(u)) => {
                        spent.usage = u;
                        spent.cost = provider.price(&call.model).cost_micros(&u);
                    }
                    Ok(_) => {}
                    Err(e) => return Err(e.into()),
                }
            }
            return Ok((text, spent.cost));
        };
        // The side call's own agent, not the conversation's: one that cannot turn its session
        // saving off must never be sent a secret conversation's history.
        if conv.secret && !agent.keeps_no_session() {
            return Err(EngineError::Invalid(format!(
                "{} cannot run a side call of a secret conversation: it cannot turn its \
                 session saving off. Pick another provider.",
                provider.label()
            )));
        }
        let request = SegmentRequest {
            run: RunId::generate(self.ports.ids.as_ref()),
            conversation: conv.id.clone(),
            agent: conv.agent.clone(),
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
            // A call beside the turn: its wait for a slot is not the conversation's.
            slot_wait: Default::default(),
            secret: conv.secret,
        };
        let mut stream = agent.start(request).await?;
        let mut text = String::new();
        // What the steps since the agent's last own cost were estimated at.
        let mut estimated = 0u64;
        while let Some(event) = stream.next_event().await {
            match event? {
                SegmentEvent::Started { model, .. } => spent.model = model,
                // Only the last step's answer counts.
                SegmentEvent::StepStarted => text.clear(),
                SegmentEvent::Model(ProviderEvent::TextDelta(d)) => text.push_str(&d),
                // The agent's own cost of those steps replaces the estimate.
                SegmentEvent::Cost { micros } => {
                    let before = spent.cost.saturating_sub(std::mem::take(&mut estimated));
                    spent.cost = before.saturating_add(micros);
                }
                SegmentEvent::Model(ProviderEvent::Usage(u)) => {
                    let cost = provider.price(&spent.model).cost_micros(&u);
                    estimated = estimated.saturating_add(cost);
                    spent.cost = spent.cost.saturating_add(cost);
                    let sum = &mut spent.usage;
                    sum.input_tokens = sum.input_tokens.saturating_add(u.input_tokens);
                    sum.output_tokens = sum.output_tokens.saturating_add(u.output_tokens);
                    sum.cache_read_tokens =
                        sum.cache_read_tokens.saturating_add(u.cache_read_tokens);
                    sum.cache_write_tokens =
                        sum.cache_write_tokens.saturating_add(u.cache_write_tokens);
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
        Ok((text, spent.cost))
    }
}
