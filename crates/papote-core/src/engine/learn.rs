//! `conversation.learn` and its estimate (wiki: Learning from conversations › What the person
//! does): the person selects conversations of a workspace, sees the model and an estimate, and
//! starts the teacher on them in a new conversation tagged `learning`, which holds the ids it
//! may read ([`Conversation::learning_from`]).

use super::agents::file_choice_in;
use super::{Engine, EngineError};
use crate::choice::ChoicePatch;
use crate::conversation::{Conversation, ConversationState};
use crate::ids::{ConversationId, RunId, WorkspaceSlug};
use crate::learn::transcript::{page, tokens_of};
use crate::learn::{LEARNING_TAG, TEACHER};
use crate::provider::Usage;
use crate::store::ChangeSet;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use ts_rs::TS;

/// What a learning run is likely to read and cost, shown before it starts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LearnEstimate {
    /// The provider it would run on.
    pub provider: String,
    /// The model it would run on.
    pub model: String,
    /// About how many tokens the selected conversations are, as the teacher reads them.
    #[ts(type = "number")]
    pub tokens: u64,
    /// About what the run would cost, in US dollars; `None` when the model's price is unknown.
    #[serde(default)]
    pub cost_usd: Option<f64>,
}

/// A run reads every page about twice over its steps (each step sends the history again,
/// mostly from the prompt cache), plus its instructions and tools; it writes far less.
const READ_FACTOR: u64 = 2;
/// The teacher's instructions, tools and report, roughly, in tokens.
const OVERHEAD_TOKENS: u64 = 12_000;

impl Engine {
    /// The model a learning run in `slug` would use with `choice` (only its provider, model
    /// and effort count), and about how much the conversations `ids` are to read and cost.
    pub async fn learn_estimate(
        &self,
        slug: &WorkspaceSlug,
        ids: &[ConversationId],
        choice: &ChoicePatch,
    ) -> Result<LearnEstimate, EngineError> {
        let selected = self.selected(slug, ids).await?;
        let chosen = self.teacher_choice(slug, choice).await?;
        let mut tokens = 0;
        for conv in &selected {
            let turns = self.ports.store.turns(&conv.id).await?;
            let messages = self.record_messages(&conv.id).await?;
            let cards = self.ports.store.cards(&conv.id).await?;
            let feedback = self.ports.store.feedback(&conv.id).await?;
            tokens += tokens_of(&page(conv, &turns, &messages, &cards, &feedback, 0, None).text);
        }
        let instructions = self.teacher_instructions(Some(slug)).await;
        let usage = Usage {
            input_tokens: tokens * READ_FACTOR + OVERHEAD_TOKENS + tokens_of(&instructions),
            output_tokens: 3_000 + tokens / 20,
            ..Usage::default()
        };
        let cost = self
            .ports
            .providers
            .get(&chosen.provider)
            .map(|p| p.price(&chosen.model).cost_micros(&usage))
            .filter(|c| *c > 0);
        Ok(LearnEstimate {
            provider: chosen.provider,
            model: chosen.model,
            tokens,
            cost_usd: cost.map(crate::conversation::micros_to_usd),
        })
    }

    /// Starts the teacher on the conversations `ids` of `slug`: a new conversation of
    /// `papote.teacher`, tagged `learning`, on `choice`'s provider, model and effort (else the
    /// teacher's default in the workspace, else the `best` tier), whose first message names
    /// them. Returns it and the turn to [`Engine::drive`]. Each conversation must be of `slug`
    /// and not running or waiting on a card; at least one, each once, with no upper limit.
    pub async fn learn(
        &self,
        slug: &WorkspaceSlug,
        ids: &[ConversationId],
        choice: &ChoicePatch,
    ) -> Result<(Conversation, RunId), EngineError> {
        let selected = self.selected(slug, ids).await?;
        let chosen = self.teacher_choice(slug, choice).await?;
        let mut conv = self.blank_conversation(Some(slug));
        conv.set_choice(chosen);
        conv.tags = vec![LEARNING_TAG.to_owned()];
        conv.learning_from = selected.iter().map(|c| c.id.clone()).collect();
        conv.title = match selected.as_slice() {
            [one] => format!("Lessons from \"{}\"", one.title),
            many => format!("Lessons from {} conversations", many.len()),
        };
        self.commit(ChangeSet {
            conversations: vec![conv.clone()],
            ..Default::default()
        })
        .await?;
        self.publish_conversation(&conv);
        let text = first_message(&selected);
        let turn = self
            .send_now(&conv.id, &text, crate::tool_bound::SentBy::Papote)
            .await?;
        let conv = self.conversation(&conv.id).await?;
        Ok((conv, turn))
    }

    /// The conversations `ids`, checked.
    async fn selected(
        &self,
        slug: &WorkspaceSlug,
        ids: &[ConversationId],
    ) -> Result<Vec<Conversation>, EngineError> {
        if ids.is_empty() {
            return Err(EngineError::Invalid(
                "select at least one conversation to learn from".to_owned(),
            ));
        }
        let mut seen = HashSet::new();
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if !seen.insert(id) {
                return Err(EngineError::Invalid(format!(
                    "conversation {id} is named twice"
                )));
            }
            let conv = self.conversation(id).await?;
            // The Teacher draws no lesson from a secret conversation.
            if conv.secret {
                return Err(EngineError::Invalid(format!(
                    "conversation {id} is secret: the Teacher does not learn from it"
                )));
            }
            if conv.workspace.as_ref() != Some(slug) {
                return Err(EngineError::Invalid(format!(
                    "conversation {id} is not in this workspace"
                )));
            }
            if matches!(
                conv.state,
                ConversationState::Working
                    | ConversationState::NeedsYou
                    | ConversationState::Interrupted
            ) {
                return Err(EngineError::Conflict(format!(
                    "\"{}\" is still running or waiting on a card: learn from it once its turn ends",
                    conv.title
                )));
            }
            out.push(conv);
        }
        Ok(out)
    }

    /// The teacher's provider, model and effort: `choice`, else its default in the workspace
    /// (Settings › Agents), else what its shipped file names (the `best` tier).
    async fn teacher_choice(
        &self,
        slug: &WorkspaceSlug,
        choice: &ChoicePatch,
    ) -> Result<crate::choice::Choice, EngineError> {
        let file = file_choice_in(&[], TEACHER);
        let default = self.ports.store.agent_defaults(slug).await?.remove(TEACHER);
        let general = self.ports.store.general_agent_default(slug).await?;
        let patch = ChoicePatch {
            agent: None,
            ..choice.clone()
        };
        let mut chosen = self.choice_options_in(Some(slug)).await?.resolve_new(
            &file,
            default.as_ref(),
            general.as_ref(),
            &patch,
            &self.ports.providers.tiers(),
        )?;
        chosen.agent = TEACHER.to_owned();
        Ok(chosen)
    }
}

/// The teacher's first message: the conversations to read.
fn first_message(selected: &[Conversation]) -> String {
    let mut text = String::from("Learn from these conversations:");
    for c in selected {
        text.push_str(&format!(
            "\n- {} \"{}\" ({} messages)",
            c.id, c.title, c.message_count
        ));
    }
    text
}
