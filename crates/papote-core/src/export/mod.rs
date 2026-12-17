//! A conversation as a file (`conversation.export`): what a reviewer needs to follow the work
//! that produced a change, such as a pull request, without what is local or secret.
//!
//! The document is built from Papote's own record (the `conversation/<id>` snapshot), so it
//! reads the same whichever provider ran the conversation. It reuses the stored types
//! ([`Conversation`], [`Turn`], [`Message`]) and leaves out, by construction, the provider's
//! session ids (`outsideSession`), the provider's thinking signatures and encrypted
//! reasoning, and the predicted next message; then every free text and free-form JSON goes
//! through [`redact`] (secret-looking keys, environment values, token-shaped strings), and
//! very long tool results are cut. Pure: the engine reads the snapshot and the clock.

mod redact;
#[cfg(test)]
mod tests;

pub use redact::{REDACTED, RESULT_MAX_CHARS};

use crate::card::{Card, CardStatus};
use crate::conversation::{Conversation, Turn};
use crate::ids::{CardId, RunId, ToolCallId};
use crate::message::{Block, Message, MessageStatus};
use crate::time::Timestamp;
use crate::view::ConversationSnapshot;
use redact::{redact_value, scrub_text, truncate_result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use ts_rs::TS;

/// `format` of every exported conversation: how a reader recognises the file.
pub const FORMAT: &str = "papote-conversation";
/// `version` of the document this module writes. Raised when a field changes meaning or goes;
/// a new optional field keeps it.
pub const VERSION: u32 = 1;
/// The end of a suggested file name, after the slugified title.
pub const FILE_SUFFIX: &str = ".papote-conversation.json";
/// Longest slug of a title in a suggested file name, in characters.
const SLUG_MAX_CHARS: usize = 60;

/// An exported conversation: a versioned JSON document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConversationExport {
    /// Always `papote-conversation`.
    #[ts(type = "\"papote-conversation\"")]
    pub format: String,
    /// The document's version, [`VERSION`].
    pub version: u32,
    /// The version of Papote that wrote it.
    pub papote_version: String,
    /// When it was written.
    pub exported_at: Timestamp,
    /// The header: title, tags, agent, provider, model, effort, cost, created and updated
    /// times, compactions (with their summaries). Without `outsideSession` and `nextMessage`.
    pub conversation: Conversation,
    /// Every agent that worked in it: the conversation's own first, then each agent a nested
    /// `papote.call_agent` ran, in the order first called.
    pub agents: Vec<String>,
    /// Its turns in the order they started; a nested run is a turn of its own whose `parent`
    /// names the calling turn, its `papote.call_agent` call and the agent.
    pub turns: Vec<ExportedTurn>,
    /// Messages and cards whose turn is not on record; absent when there are none (every
    /// conversation since turns were recorded).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unattached: Option<Unattached>,
}

/// One turn with what it holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportedTurn {
    /// The turn as stored (`parent` without the called agent's `outsideSession`).
    #[serde(flatten)]
    pub turn: Turn,
    /// Its messages in order: the person's, the agent's (text, thinking, tool calls with their
    /// input) and the tool results (paired with their call by `toolCallId`).
    pub messages: Vec<Message>,
    /// Its cards in the order shown.
    pub cards: Vec<ExportedCard>,
}

/// Messages and cards of no recorded turn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Unattached {
    /// The messages, in order.
    pub messages: Vec<Message>,
    /// The cards, in order.
    pub cards: Vec<ExportedCard>,
}

/// A card as exported: the stored [`Card`] with its `data` and `outcome` as JSON, so they can
/// be redacted like any free-form value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportedCard {
    /// Its id.
    pub id: CardId,
    /// `papote` for the core's cards, else the plugin whose tool result carried it.
    pub owner: String,
    /// The tool call that made it; `null` when the core raised it.
    pub tool_call_id: Option<ToolCallId>,
    /// When it was shown.
    pub created_at: Timestamp,
    /// When it left `pending`; `null` while pending or for a card that waits for nobody.
    pub settled_at: Option<Timestamp>,
    /// Its kind, read within `owner` (`question`, `agent-call`, a plugin's own).
    pub kind: String,
    /// What it showed, as stored, redacted.
    #[ts(type = "unknown")]
    pub data: Value,
    /// Its plain text.
    pub fallback: String,
    /// `pending`, `answered`, `declined`, `expired`; `null` for a card that waits for nobody.
    pub status: Option<CardStatus>,
    /// What the person chose, as stored, redacted; `null` until then.
    #[ts(type = "unknown")]
    pub outcome: Option<Value>,
}

/// The document of `snapshot`, written at `exported_at` by Papote `papote_version`.
pub fn document(
    snapshot: ConversationSnapshot,
    exported_at: Timestamp,
    papote_version: &str,
) -> ConversationExport {
    let ConversationSnapshot {
        conversation,
        messages,
        cards,
        turns,
        feedback: _,
    } = snapshot;
    let mut turns: Vec<Turn> = turns.into_values().map(clean_turn).collect();
    turns.sort_by(|a, b| (a.started_at, &a.id).cmp(&(b.started_at, &b.id)));
    let agents = agents_of(&conversation, &turns);

    let mut by_turn: BTreeMap<RunId, (Vec<Message>, Vec<ExportedCard>)> = BTreeMap::new();
    // A message still queued was never read: not part of the record yet.
    let read = messages
        .into_values()
        .filter(|m| m.status != MessageStatus::Queued);
    for m in read {
        by_turn
            .entry(m.turn_id.clone())
            .or_default()
            .0
            .push(clean_message(m));
    }
    for c in cards.into_values() {
        by_turn
            .entry(c.turn_id.clone())
            .or_default()
            .1
            .push(clean_card(c));
    }
    let turns: Vec<ExportedTurn> = turns
        .into_iter()
        .map(|turn| {
            let (messages, cards) = by_turn.remove(&turn.id).unwrap_or_default();
            ExportedTurn {
                turn,
                messages,
                cards,
            }
        })
        .collect();
    let unattached = (!by_turn.is_empty()).then(|| {
        let (messages, cards) =
            by_turn
                .into_values()
                .fold((Vec::new(), Vec::new()), |(mut ms, mut cs), (m, c)| {
                    ms.extend(m);
                    cs.extend(c);
                    (ms, cs)
                });
        Unattached { messages, cards }
    });

    ConversationExport {
        format: FORMAT.to_owned(),
        version: VERSION,
        papote_version: papote_version.to_owned(),
        exported_at,
        conversation: clean_conversation(conversation),
        agents,
        turns,
        unattached,
    }
}

/// The file name offered for the document of a conversation titled `title`: the title in
/// lower case, each run of other than letters and digits made one `-`, at most
/// [`SLUG_MAX_CHARS`] characters, then [`FILE_SUFFIX`]; `conversation` for a title with none.
pub fn suggested_file_name(title: &str) -> String {
    let mut slug = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let mut slug: String = slug.chars().take(SLUG_MAX_CHARS).collect();
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        slug.push_str("conversation");
    }
    format!("{slug}{FILE_SUFFIX}")
}

fn agents_of(conversation: &Conversation, turns: &[Turn]) -> Vec<String> {
    let mut agents = vec![conversation.agent.clone()];
    for parent in turns.iter().filter_map(|t| t.parent.as_ref()) {
        if !agents.contains(&parent.agent) {
            agents.push(parent.agent.clone());
        }
    }
    agents
}

fn clean_conversation(mut conversation: Conversation) -> Conversation {
    conversation.outside_session = None;
    conversation.next_message = None;
    conversation.title = scrub_text(&conversation.title);
    for compaction in &mut conversation.compactions {
        compaction.summary = compaction.summary.as_deref().map(scrub_text);
    }
    conversation
}

fn clean_turn(mut turn: Turn) -> Turn {
    if let Some(parent) = &mut turn.parent {
        parent.outside_session = None;
    }
    turn
}

fn clean_message(mut message: Message) -> Message {
    message.blocks = message.blocks.into_iter().filter_map(clean_block).collect();
    message
}

/// The block as exported; `None` for one left out (encrypted reasoning, opaque to a reader).
fn clean_block(block: Block) -> Option<Block> {
    Some(match block {
        Block::Text { text } => Block::Text {
            text: scrub_text(&text),
        },
        Block::Thinking { text, .. } => Block::Thinking {
            text: scrub_text(&text),
            signature: None,
        },
        Block::RedactedThinking { .. } => return None,
        Block::ToolCall {
            id,
            name,
            input,
            started_at,
        } => Block::ToolCall {
            id,
            name,
            input: redact_value(&input),
            started_at,
        },
        Block::ToolResult {
            tool_call_id,
            content,
            is_error,
            command,
            failure,
            images,
        } => Block::ToolResult {
            tool_call_id,
            content: truncate_result(&scrub_text(&content)),
            is_error,
            command: command.map(|mut c| {
                c.argv = c.argv.iter().map(|a| scrub_text(a)).collect();
                c
            }),
            failure,
            images,
        },
        image @ Block::Image { .. } => image,
        Block::File {
            attachment,
            name,
            path,
            size,
        } => Block::File {
            attachment,
            name: scrub_text(&name),
            path: scrub_text(&path),
            size,
        },
    })
}

fn clean_card(card: Card) -> ExportedCard {
    // `kind` and `data`, as the card is stored; a body that would not serialize (none does)
    // leaves both empty rather than failing the export.
    let body = serde_json::to_value(&card.body).unwrap_or(Value::Null);
    let kind = body
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let data = body.get("data").map_or(Value::Null, redact_value);
    let outcome = card
        .outcome
        .as_ref()
        .and_then(|o| serde_json::to_value(o).ok())
        .map(|o| redact_value(&o));
    ExportedCard {
        id: card.id,
        owner: card.owner,
        tool_call_id: card.tool_call_id,
        created_at: card.created_at,
        settled_at: card.settled_at,
        kind,
        data,
        fallback: scrub_text(&card.fallback),
        status: card.status,
        outcome,
    }
}
