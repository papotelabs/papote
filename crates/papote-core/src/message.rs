//! Messages of a conversation: what the person sees and, once complete, the LLM history.

use crate::attachment::{AttachmentInfo, FileAttachmentInfo, ImageMime};
use crate::ids::{AttachmentId, ConversationId, MessageId, RunId, ToolCallId};
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Who wrote a message. `tool` holds the results of the tool calls of the assistant message before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum Role {
    /// The person.
    User,
    /// The model.
    Assistant,
    /// Tool results, sent back to the model.
    Tool,
}

/// Whether a message is whole. Only `complete` messages go into the LLM history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum MessageStatus {
    /// Text is still arriving (`append` patches).
    Streaming,
    /// Whole and saved.
    Complete,
    /// Cut off: the provider failed mid-answer or Papote restarted. Shown, never sent back.
    Interrupted,
    /// The person stopped the turn while this answer streamed (`conversation.stop`). Its
    /// partial text is not kept (the blocks are emptied) and it is never sent back.
    Stopped,
    /// A person's message sent while a turn ran, waiting to be read (`conversation.send` on a
    /// working conversation). Its `turnId` is the turn it was sent during. Never in the LLM
    /// history, and kept out of what reads the conversation's record (export, learning). Once
    /// the model reads it, it is removed and saved again as a `complete` message under a new
    /// id, at the point where it was read; until then `conversation.unqueue` can take it back.
    Queued,
}

/// One part of a message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum Block {
    /// Plain text (Markdown).
    Text {
        /// The text; grows by `append` while streaming.
        text: String,
    },
    /// The model's visible reasoning. Kept so it can be sent back with its signature.
    Thinking {
        /// The reasoning text.
        text: String,
        /// The provider's signature, required to send the block back.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        signature: Option<String>,
    },
    /// Reasoning the provider encrypted; opaque, sent back as is.
    RedactedThinking {
        /// Opaque provider data.
        data: String,
    },
    /// A tool call made by the model. `name` is dotted (`papote.ask`), never the wire form.
    ToolCall {
        /// The provider's call id.
        id: ToolCallId,
        /// Dotted tool name.
        name: String,
        /// Arguments, as the model sent them.
        #[ts(type = "unknown")]
        input: serde_json::Value,
        /// When it began to run, so a view can time a running call across a reload. Set once:
        /// by the engine when it first runs the call (Papote's loop, and the Papote tools an
        /// outside agent asks for); on arrival for a call an outside agent (Claude Code) runs
        /// itself. Absent while the model still writes the call, and on calls saved before
        /// it existed. Never sent to a provider.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        started_at: Option<Timestamp>,
    },
    /// The result of one tool call.
    ToolResult {
        /// The call it answers.
        tool_call_id: ToolCallId,
        /// Text for the model.
        content: String,
        /// Marks a failure.
        is_error: bool,
        /// Set on a **command result** (`_meta["papote/command"]` of the wiki): what ran, its
        /// real exit code and where its full output is saved. Always set by
        /// `papote.run_trimmed` once a program ran; absent on any other result.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        command: Option<CommandMeta>,
        /// On a failure the core recognised, why, so the shell acts on it (offers **Unlock**)
        /// without reading `content`, which is the model's text. Absent on a success and on
        /// a failure of no known kind.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        failure: Option<ToolFailure>,
        /// The images the tool returned beside `content` (a screenshot), by reference as
        /// [`Block::Image`] is: their bytes are attachments tied to this message. A model
        /// that reads images gets them inside the result; any other gets
        /// [`crate::attachment::not_sent_at`] for each, in the text. Absent when there are
        /// none, and on every result saved before tools could return images.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(optional, as = "Option<Vec<ToolImage>>")]
        images: Vec<ToolImage>,
    },
    /// An image the person sent, by reference: its bytes stay in the store's attachments
    /// (`attachment.get`), never in the message, which every step rereads. A user message
    /// holds its images first, then its text.
    Image {
        /// The attachment holding its bytes, tied to this message.
        attachment: AttachmentId,
        /// Its type.
        mime: ImageMime,
        /// Width in pixels.
        width: u32,
        /// Height in pixels.
        height: u32,
        /// Size in bytes.
        size: u32,
    },
    /// A file of any type the person sent, by reference: never inlined, it is placed in the
    /// conversation's working folder at `path`, and a model is told that path
    /// ([`crate::attachment::file::attached_text`]) to read it with its own tools. A user
    /// message holds its images first, then its files, then its text.
    File {
        /// The attachment whose record it is, tied to this message.
        attachment: AttachmentId,
        /// The name it is placed under.
        name: String,
        /// Where it is placed, relative to the working folder, `/`-separated.
        path: String,
        /// Size in bytes.
        size: u32,
    },
}

impl Block {
    /// The block of a sent image.
    pub fn image(info: &AttachmentInfo) -> Self {
        Block::Image {
            attachment: info.id.clone(),
            mime: info.mime,
            width: info.width,
            height: info.height,
            size: info.size,
        }
    }

    /// The block of a sent file.
    pub fn file(info: &FileAttachmentInfo) -> Self {
        Block::File {
            attachment: info.id.clone(),
            name: info.name.clone(),
            path: info.path.clone(),
            size: info.size,
        }
    }
}

/// An image a tool returned, kept as a person's image is: its bytes in the store's
/// attachments (`attachment.get` reads them), tied to the tool message that holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ToolImage {
    /// The attachment holding its bytes.
    pub attachment: AttachmentId,
    /// Its type, read from its bytes.
    pub mime: ImageMime,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Size in bytes.
    pub size: u32,
    /// Where the tool also saved it as a file, when it did (`_meta["papote/path"]` of the MCP
    /// image item): a model that reads no image is given this path, so it can still open the
    /// file with a tool of its own. It is the plugin's words: it reaches a model only between
    /// the plugin's output markers ([`ToolImage::not_sent`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub path: Option<String>,
}

impl ToolImage {
    /// The image of attachment `info`, saved at `path` when the tool gave one.
    pub fn new(info: &AttachmentInfo, path: Option<String>) -> Self {
        Self {
            attachment: info.id.clone(),
            mime: info.mime,
            width: info.width,
            height: info.height,
            size: info.size,
            path,
        }
    }

    /// The lines a model that reads no image gets in its place, for a result of the tool
    /// `tool` (its dotted name, when known). The saved path is named only when the tool is a
    /// plugin's, marked as that plugin's words; for a tool of no known plugin it is left out,
    /// for it could not be labelled as anyone's.
    pub fn not_sent(&self, tool: Option<&str>) -> String {
        crate::attachment::not_sent_at(self.mime, self.width, self.height, self.saved_by(tool))
    }

    /// The plugin of `tool` and the path, when both are known: what may be named of the path.
    pub fn saved_by<'a>(&'a self, tool: Option<&'a str>) -> Option<(&'a str, &'a str)> {
        let plugin = crate::plugin::plugin_text::plugin_of_tool(tool?)?;
        Some((plugin, self.path.as_deref()?))
    }
}

/// Why a tool call failed, when the core knows it: the `failure` of a tool result. The model
/// still reads the failure in the result's text; this is for the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ToolFailure {
    /// It needed a secret while the secret store was locked: `papote.show_secret`, or a
    /// plugin's tool whose secret read (`secret.read`, a `secret:` reference) was answered
    /// "locked" while the call was under way. The shell offers **Unlock**; once unlocked, the
    /// agent may be asked again.
    SecretStoreLocked,
}

/// `_meta["papote/command"]` of a command result, as the message keeps it: the panel shows the
/// call and opens the full output by `output`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CommandMeta {
    /// The program and its arguments, as run.
    pub argv: Vec<String>,
    /// The real exit code; `null` on a timeout (or when the OS gave none).
    pub exit_code: Option<i32>,
    /// The id of the saved full output (`out_<n>`), for `conversation.output` and
    /// `papote.read_output`.
    pub output: crate::command::output::OutputId,
}

/// A message, saved as soon as it starts and again when whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Message {
    /// Its id; ids sort by creation time, so they also give the order.
    pub id: MessageId,
    /// The conversation it belongs to.
    pub conversation_id: ConversationId,
    /// The turn it belongs to.
    pub turn_id: RunId,
    /// Who wrote it.
    pub role: Role,
    /// Whether it is whole.
    pub status: MessageStatus,
    /// When it started.
    pub created_at: Timestamp,
    /// Its parts, in order.
    pub blocks: Vec<Block>,
    /// On an assistant message a model call produced: which instruction files that call was
    /// given, with their fingerprints ([`crate::prompt_sources`]). For an outside agent's
    /// session, on the first message of each segment only. Absent on every other message and
    /// on those saved before it was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub prompt_sources: Option<crate::prompt_sources::PromptSources>,
    /// On an assistant message: the internal name of the agent whose step wrote it
    /// (`reviewer`, `mockups.designer`), so a view names each reply's own author after a
    /// handoff or a change of agent. Set once, when the message is created, to the agent of
    /// the run that makes it: Papote's loop, an outside agent's step, a nested run's (the called
    /// agent), the new agent after a handoff. An update or a resume keeps it. Absent on any
    /// other role and on messages saved before it was recorded (never filled in later). Never
    /// sent to a provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent: Option<String>,
}

impl Message {
    /// A message with no instruction record and no author: what code outside papote-core
    /// builds, so a field added here breaks none of it. Set the others on the value.
    pub fn new(
        id: MessageId,
        conversation_id: ConversationId,
        turn_id: RunId,
        role: Role,
        status: MessageStatus,
        created_at: Timestamp,
        blocks: Vec<Block>,
    ) -> Self {
        Self {
            id,
            conversation_id,
            turn_id,
            role,
            status,
            created_at,
            blocks,
            prompt_sources: None,
            agent: None,
        }
    }

    /// The tool calls in this message, in order.
    pub fn tool_calls(&self) -> impl Iterator<Item = (&ToolCallId, &str, &serde_json::Value)> {
        self.blocks.iter().filter_map(|b| match b {
            Block::ToolCall {
                id, name, input, ..
            } => Some((id, name.as_str(), input)),
            _ => None,
        })
    }

    /// Whether this message holds a result for `call`.
    pub fn has_result_for(&self, call: &ToolCallId) -> bool {
        self.blocks
            .iter()
            .any(|b| matches!(b, Block::ToolResult { tool_call_id, .. } if tool_call_id == call))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_tool_result_saved_before_images_still_loads_and_saves_alike() {
        let old = json!({
            "type": "toolResult", "toolCallId": "toolu_1",
            "content": "Rolled 8.", "isError": false,
        });
        let block: Block = serde_json::from_value(old.clone()).unwrap();
        let Block::ToolResult {
            content, images, ..
        } = &block
        else {
            panic!("{block:?}");
        };
        assert_eq!((content.as_str(), images.len()), ("Rolled 8.", 0));
        // No images: the row is written as it was.
        assert_eq!(serde_json::to_value(&block).unwrap(), old);
    }

    /// A row saved before the author was recorded loads with none and is written back byte for
    /// byte: no key appears, nothing is filled in.
    #[test]
    fn a_message_saved_before_its_author_round_trips_unchanged() {
        let old = json!({
            "id": format!("m_{:026}", 1), "conversationId": format!("c_{:026}", 1),
            "turnId": format!("r_{:026}", 1), "role": "assistant", "status": "complete",
            "createdAt": 1, "blocks": [{ "type": "text", "text": "Hi" }],
        });
        let message: Message = serde_json::from_str(&old.to_string()).unwrap();
        assert_eq!(message.agent, None);
        let saved = serde_json::to_string(&message).unwrap();
        assert!(!saved.contains("agent"), "{saved}");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&saved).unwrap(),
            old
        );
    }

    #[test]
    fn an_author_is_saved_as_agent() {
        let mut message: Message = serde_json::from_value(json!({
            "id": format!("m_{:026}", 1), "conversationId": format!("c_{:026}", 1),
            "turnId": format!("r_{:026}", 1), "role": "assistant", "status": "complete",
            "createdAt": 1, "blocks": [],
        }))
        .unwrap();
        message.agent = Some("mockups.designer".into());
        let value = serde_json::to_value(&message).unwrap();
        assert_eq!(value["agent"], "mockups.designer");
        assert_eq!(serde_json::from_value::<Message>(value).unwrap(), message);
    }

    #[test]
    fn a_tool_results_images_are_saved_by_reference() {
        let block = Block::ToolResult {
            tool_call_id: ToolCallId("toolu_1".into()),
            content: "The page.".into(),
            is_error: false,
            command: None,
            failure: None,
            images: vec![ToolImage {
                attachment: AttachmentId::parse(&format!("a_{:026}", 1)).unwrap(),
                mime: ImageMime::Png,
                width: 1280,
                height: 720,
                size: 2048,
                path: Some("C:/shots/page.png".into()),
            }],
        };
        let value = serde_json::to_value(&block).unwrap();
        assert_eq!(
            value["images"],
            json!([{
                "attachment": format!("a_{:026}", 1), "mime": "image/png",
                "width": 1280, "height": 720, "size": 2048, "path": "C:/shots/page.png",
            }])
        );
        assert_eq!(serde_json::from_value::<Block>(value).unwrap(), block);
    }
}
