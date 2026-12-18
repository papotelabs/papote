//! What an outside agent reads as the person's message for one segment (wiki: Claude Code
//! provider › What the prompt holds): a transcript of Papote's record when the agent's session
//! lacks it, a resume note for the calls whose results its session never got, then the
//! person's text when the agent has not seen it yet. Pure. The images of that message go
//! beside the prompt ([`crate::outside::SegmentRequest::images`]); a transcript names earlier
//! ones in text.

use crate::attachment::file::attached_text;
use crate::attachment::{SAVED_BELOW, describe};
use crate::ids::{MessageId, RunId, ToolCallId};
use crate::link::{LinkId, text::mark_result};
use crate::message::{Block, Message, MessageStatus, Role, ToolImage};
use crate::plugin::plugin_text::mark_output;

/// The most characters of transcript sent; the newest are kept.
pub(super) const TRANSCRIPT_MAX: usize = 40_000;

/// The most characters of one result in a resume note.
const RESULT_MAX: usize = 20_000;

/// The most characters of one line of a transcript.
const LINE_MAX: usize = 2_000;

/// Where the segment starts from.
pub(super) struct PromptPlan<'a> {
    /// The turn being run.
    pub turn: &'a RunId,
    /// A new session: the agent knows nothing of the conversation.
    pub fresh: bool,
    /// The last message the session has seen, for a session resumed.
    pub synced: Option<&'a MessageId>,
    /// Notes for the next step (answers to `permission-refused` cards), sent once.
    pub notes: Option<String>,
    /// The ids of the turn's MCP links: their results are marked as an outside server's.
    pub links: &'a [LinkId],
}

/// The indices of the person's messages of `turn` the agent has not seen yet: those that end
/// the history, after its last answer and after `synced`, the last message its session holds
/// (`None` for a session that holds nothing of the conversation). The turn's first message,
/// then each one the person queued and Papote read since (wiki: queued messages). The
/// segment hands over their text and their images, in order.
pub(super) fn new_messages(
    history: &[Message],
    turn: &RunId,
    synced: Option<&MessageId>,
) -> Vec<usize> {
    let floor = synced
        .and_then(|s| history.iter().position(|m| &m.id == s))
        .map_or(0, |at| at + 1);
    let mut start = history.len();
    while start > floor
        && history[start - 1].role == Role::User
        && &history[start - 1].turn_id == turn
    {
        start -= 1;
    }
    (start..history.len()).collect()
}

/// [`new_messages`] as a segment of `plan` sees them: a new session has seen nothing.
pub(super) fn new_messages_of(history: &[Message], plan: &PromptPlan<'_>) -> Vec<usize> {
    let synced = if plan.fresh { None } else { plan.synced };
    new_messages(history, plan.turn, synced)
}

/// The prompt of a segment. Empty only for new messages of images alone, which go beside it.
pub(super) fn segment_prompt(history: &[Message], plan: &PromptPlan<'_>) -> String {
    let users = new_messages_of(history, plan);
    let mut parts: Vec<String> = Vec::new();
    parts.extend(missed_record(history, plan, users.first().copied()));
    parts.extend(plan.notes.clone());
    if users.is_empty() {
        parts
            .push("[Papote] The turn goes on from where it stopped: continue the task.".to_owned());
    }
    parts.extend(
        users
            .iter()
            .map(|&u| text_of(&history[u]))
            .filter(|t| !t.is_empty()),
    );
    not_a_command(parts.join("\n\n"))
}

/// `text` as a person's message to the agent: a first `/` would be read as a Claude Code
/// command, even with them disabled, so it is pushed to the second line.
pub(super) fn not_a_command(text: String) -> String {
    if text.starts_with('/') {
        format!("\n{text}")
    } else {
        text
    }
}

/// What the session lacks of Papote's record. A new session gets everything before the
/// turn's message (`user`), and the turn so far once the agent saw it; a resumed one gets the
/// turns run elsewhere meanwhile, else the note on the calls whose results it never got.
fn missed_record(
    history: &[Message],
    plan: &PromptPlan<'_>,
    user: Option<usize>,
) -> Option<String> {
    if plan.fresh {
        let end = user.unwrap_or(history.len());
        return transcript(&history[..end], plan.links);
    }
    let meanwhile = meanwhile(history, plan);
    if meanwhile.is_empty() {
        resume_note(history, plan.links)
    } else {
        transcript(&meanwhile, plan.links)
    }
}

/// The messages a resumed session has not seen: those after `synced` of turns other than the
/// synced one and the current one (turns run on another provider meanwhile).
fn meanwhile(history: &[Message], plan: &PromptPlan<'_>) -> Vec<Message> {
    let Some(synced) = plan.synced else {
        return Vec::new();
    };
    let Some(at) = history.iter().position(|m| &m.id == synced) else {
        return Vec::new();
    };
    let synced_turn = &history[at].turn_id;
    history[at + 1..]
        .iter()
        .filter(|m| &m.turn_id != synced_turn && &m.turn_id != plan.turn)
        .cloned()
        .collect()
}

/// The note for the calls of the last answer, when that answer asked for tools: the session
/// ended before the agent saw their results (a card, the cap, Stop, a failure, a restart).
fn resume_note(history: &[Message], links: &[LinkId]) -> Option<String> {
    let a = history.iter().rposition(|m| {
        m.role == Role::Assistant && m.status == MessageStatus::Complete && !m.blocks.is_empty()
    })?;
    let calls: Vec<_> = history[a].tool_calls().collect();
    if calls.is_empty() {
        return None;
    }
    let results = history.get(a + 1).filter(|m| m.role == Role::Tool);
    let mut lines = vec![
        "[Papote] The run ended before these tool calls got their results in your session. \
         Do not run them again."
            .to_owned(),
    ];
    for (id, name, _) in calls {
        let result = results.and_then(|m| {
            m.blocks.iter().find_map(|b| match b {
                Block::ToolResult {
                    tool_call_id,
                    content,
                    is_error,
                    ..
                } if tool_call_id == id => Some((content.as_str(), *is_error)),
                _ => None,
            })
        });
        // A plugin's result is marked as its words, after the cut so the markers stay whole.
        let mark = |content: &str| mark_result(links, name, &cut(content, RESULT_MAX));
        let said = match result {
            Some((content, false)) => format!("result: {}", mark(content)),
            Some((content, true)) => format!("error: {}", mark(content)),
            None => "no result".to_owned(),
        };
        lines.push(format!("- {name} (call {}): {said}", id.0));
    }
    Some(lines.join("\n"))
}

/// A plain-text transcript of `messages`, newest kept within [`TRANSCRIPT_MAX`]; `None` when
/// there is nothing to say.
pub(super) fn transcript(messages: &[Message], links: &[LinkId]) -> Option<String> {
    transcript_within(messages, TRANSCRIPT_MAX, links)
}

/// A plain-text transcript of `messages`, newest kept within `max` characters.
pub(super) fn transcript_within(
    messages: &[Message],
    max: usize,
    links: &[LinkId],
) -> Option<String> {
    // Each call's dotted name, so that a plugin's result is marked as the plugin's words.
    let names: CallNames<'_> = messages
        .iter()
        .flat_map(|m| m.tool_calls())
        .map(|(id, name, _)| (id, name))
        .collect();
    let lines: Vec<String> = messages
        .iter()
        .flat_map(|m| m.blocks.iter().map(move |b| (m.role, b)))
        .filter_map(|(role, block)| transcript_line(role, block, &names, links))
        .map(|line| cut(&line, LINE_MAX))
        .collect();
    if lines.is_empty() {
        return None;
    }
    Some(format!(
        "[Papote] Earlier messages of this conversation, from Papote's record (the newest, \
         at most {max} characters):\n{}\n[Papote] End of the record.",
        newest_within(lines, max).join("\n")
    ))
}

/// The dotted name of each call of a transcript, by its id.
type CallNames<'a> = std::collections::HashMap<&'a ToolCallId, &'a str>;

/// One block of a transcript as a line; `None` for a block it does not show.
fn transcript_line(
    role: Role,
    block: &Block,
    names: &CallNames<'_>,
    links: &[LinkId],
) -> Option<String> {
    let line = match (role, block) {
        (Role::User, Block::Text { text }) => format!("Person: {text}"),
        (Role::Assistant, Block::Text { text }) => format!("Assistant: {text}"),
        (
            Role::User,
            Block::Image {
                mime,
                width,
                height,
                ..
            },
        ) => format!("Person: [{}]", describe(*mime, *width, *height)),
        (
            Role::User,
            Block::File {
                name, path, size, ..
            },
        ) => format!("Person: {}", attached_text(name, *size, path)),
        (_, Block::ToolCall { name, input, .. }) => format!("Assistant called {name} {input}"),
        (
            _,
            Block::ToolResult {
                tool_call_id,
                content,
                is_error,
                images,
                ..
            },
        ) => {
            let kind = if *is_error { "Error" } else { "Result" };
            let content = result_text(names.get(tool_call_id).copied(), content, links);
            let tool = names.get(tool_call_id).copied();
            format!("{kind}: {content}{}", named_images(images, tool))
        }
        _ => return None,
    };
    Some(line)
}

/// A result's content on one line; a plugin's (`name` known) marked as its words, cut before
/// it is marked so the line's own cut never takes the end marker.
fn result_text(name: Option<&str>, content: &str, links: &[LinkId]) -> String {
    match name {
        Some(name) => one_line(&mark_result(
            links,
            name,
            &cut(&one_line(content), LINE_MAX / 2),
        )),
        None => one_line(content),
    }
}

/// The transcript carries no picture: each image of a result of `tool` is named, with its
/// saved file when the tool is a plugin's. The path is the plugin's words: it follows the
/// core's bracket between the plugin's output markers, on the result's one line.
fn named_images(images: &[ToolImage], tool: Option<&str>) -> String {
    images
        .iter()
        .map(|i| {
            let what = describe(i.mime, i.width, i.height);
            match i.saved_by(tool) {
                Some((plugin, path)) => format!(
                    " [{what}, {SAVED_BELOW}] {}",
                    one_line(&mark_output(plugin, path))
                ),
                None => format!(" [{what}]"),
            }
        })
        .collect()
}

/// The newest of `lines` whose lengths in characters, each with its line break, fit in `max`,
/// in order.
fn newest_within(lines: Vec<String>, max: usize) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    let mut size = 0;
    for line in lines.into_iter().rev() {
        size += line.chars().count() + 1;
        if size > max {
            break;
        }
        kept.push(line);
    }
    kept.reverse();
    kept
}

/// The text blocks of `message`, after a line naming each of its files where it is placed;
/// its images go beside the prompt.
pub(super) fn text_of(message: &Message) -> String {
    message
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Text { text } => Some(text.clone()),
            Block::File {
                name, path, size, ..
            } => Some(attached_text(name, *size, path)),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// At most `max` characters of `text`, saying so when cut.
fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        None => text.to_owned(),
        Some((end, _)) => format!("{}… (cut)", &text[..end]),
    }
}

#[cfg(test)]
#[path = "outside_prompt_tests.rs"]
mod tests;
