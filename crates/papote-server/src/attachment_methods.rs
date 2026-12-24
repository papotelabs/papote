//! The `attachment.*` methods: one image uploaded per call, as base64 in JSON like
//! `plugin.asset`, so a frame stays under the WebSocket's limit and a refusal names its image
//! (wiki: Conversations and agents › Images in messages).
//!
//! A file of any type (up to 50 MB) goes in parts instead, each under the frame's limit:
//! `attachment.addFile` announces its name and size and answers its id, then
//! `attachment.addFilePart` sends its bytes in order, at most 4 MiB each, until `complete`.
//! `conversation.send` names it among `attachments` like an image; `attachment.remove` removes
//! either kind while unsent. `attachment.get` reads images only; `attachment.getFile` reads
//! any other file the agent showed the person (`papote.show_file`), in slices of at most 4 MiB.
//!
//! Codes: `-32602` for an image or a file refused (type by its first bytes, size, pixels,
//! corrupt or broken base64; a file over 50 MB, a part too big, past the size or out of order,
//! a workspace with no folder); `-32001` (`unknown-conversation`, `unknown-attachment`) for
//! what is not found; `-32002` for an ended conversation (`add`, `addFile`) and an attachment
//! already sent (`remove`, `addFilePart`).

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_core::attachment::file::FILE_PART_MAX_BYTES;
use papote_core::attachment::{AttachmentInfo, FileAttachmentInfo, ImageMime};
use papote_core::ids::{AttachmentId, ConversationId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

/// `attachment.add` params: one image for the next message of a conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AttachmentAddParams {
    /// The conversation, not ended.
    pub conversation: ConversationId,
    /// The type the shell believes it is. Not trusted: the type kept is the one read from the
    /// bytes, and an image whose bytes are none of PNG, JPEG, WebP and GIF is refused.
    pub mime: String,
    /// The image in standard base64, without a `data:` prefix: at most 5 MiB once decoded,
    /// at most 8000 pixels on a side.
    pub data: String,
    /// The file's name, when it had one; not kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
}

/// `attachment.add` result: the image, unsent until a `conversation.send` names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AttachmentAddResult {
    /// Its id and what was read from its bytes.
    pub attachment: AttachmentInfo,
}

/// `attachment.addFile` params: a file of any type for the next message of a conversation,
/// its bytes sent next by `attachment.addFilePart`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AttachmentAddFileParams {
    /// The conversation, not ended, in a workspace with a folder.
    pub conversation: ConversationId,
    /// The file's name on the person's system. Made safe and unique in the conversation: the
    /// result says the name kept.
    pub name: String,
    /// Its size in bytes, at most 52428800 (50 MB). Zero is a whole, empty file. Read wide, so
    /// a larger size is refused by the limit's own message.
    #[ts(type = "number")]
    pub size: u64,
}

/// `attachment.addFile` result: the file, unsent, waiting for its bytes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AttachmentAddFileResult {
    /// Its id, the name kept, its size and the path it will have in the working folder.
    pub attachment: FileAttachmentInfo,
}

/// `attachment.addFilePart` params: the next bytes of a file begun by `attachment.addFile`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AttachmentAddFilePartParams {
    /// The file, not yet sent.
    pub attachment: AttachmentId,
    /// Where the part starts: the `received` of the last part, 0 for the first.
    pub offset: u32,
    /// The part in standard base64, without a `data:` prefix: at most 4 MiB once decoded.
    pub data: String,
}

/// `attachment.remove` params; the result is `{}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AttachmentRemoveParams {
    /// An image or a file not yet sent; a file's bytes are deleted with it.
    pub attachment: AttachmentId,
}

/// `attachment.get` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AttachmentGetParams {
    /// The conversation the image belongs to.
    pub conversation: ConversationId,
    /// The image, sent or not.
    pub attachment: AttachmentId,
}

/// `attachment.get` result: the bytes to show as a `data:` URL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AttachmentGetResult {
    /// Its type, read from its bytes when it was added.
    pub mime: ImageMime,
    /// The image in standard base64.
    pub data: String,
}

/// `attachment.getFile` params: a slice of a file shown by `papote.show_file` (a `file` card)
/// that is no image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AttachmentGetFileParams {
    /// The conversation the file belongs to.
    pub conversation: ConversationId,
    /// The file: the `attachment` of a `ShownFile` whose `image` is false.
    pub attachment: AttachmentId,
    /// Where the slice starts, in bytes; 0 when absent. The next slice starts at
    /// `offset` plus the bytes received.
    #[serde(default)]
    #[ts(optional, as = "Option<u32>")]
    pub offset: u32,
}

/// `attachment.getFile` result: a slice of at most 4 MiB.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AttachmentGetFileResult {
    /// The file's name.
    pub name: String,
    /// The file's whole size in bytes.
    pub size: u32,
    /// Where this slice starts.
    pub offset: u32,
    /// The slice in standard base64.
    pub data: String,
    /// Whether it reaches the end of the file; otherwise ask again from `offset` plus the
    /// bytes of `data`.
    pub complete: bool,
}

impl App {
    /// The `attachment.*` methods; `None` for another method.
    pub(crate) async fn call_attachment_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "attachment.add" => self.attachment_add(params).await,
            "attachment.addFile" => self.attachment_add_file(params).await,
            "attachment.addFilePart" => self.attachment_add_file_part(params).await,
            "attachment.remove" => self.attachment_remove(params).await,
            "attachment.get" => self.attachment_get(params).await,
            "attachment.getFile" => self.attachment_get_file(params).await,
            _ => return None,
        })
    }

    async fn attachment_add(&self, params: Value) -> Result<Value, RpcError> {
        let p: AttachmentAddParams = parse_params(params)?;
        let bytes = decode(&p.data, self.engine.image_limits().max_bytes, "image")?;
        let attachment = self.engine.add_attachment(&p.conversation, bytes).await?;
        to_json(&AttachmentAddResult { attachment })
    }

    async fn attachment_add_file(&self, params: Value) -> Result<Value, RpcError> {
        let p: AttachmentAddFileParams = parse_params(params)?;
        let attachment = self
            .engine
            .add_file_attachment(&p.conversation, &p.name, p.size)
            .await?;
        to_json(&AttachmentAddFileResult { attachment })
    }

    async fn attachment_add_file_part(&self, params: Value) -> Result<Value, RpcError> {
        let p: AttachmentAddFilePartParams = parse_params(params)?;
        let bytes = decode(&p.data, FILE_PART_MAX_BYTES, "part")?;
        let upload = self
            .engine
            .add_file_part(&p.attachment, u64::from(p.offset), bytes)
            .await?;
        to_json(upload)
    }

    async fn attachment_remove(&self, params: Value) -> Result<Value, RpcError> {
        let p: AttachmentRemoveParams = parse_params(params)?;
        self.engine.remove_attachment(&p.attachment).await?;
        Ok(json!({}))
    }

    async fn attachment_get(&self, params: Value) -> Result<Value, RpcError> {
        let p: AttachmentGetParams = parse_params(params)?;
        let (mime, bytes) = self
            .engine
            .attachment_data(&p.conversation, &p.attachment)
            .await?;
        let data = STANDARD.encode(bytes);
        to_json(&AttachmentGetResult { mime, data })
    }

    async fn attachment_get_file(&self, params: Value) -> Result<Value, RpcError> {
        let p: AttachmentGetFileParams = parse_params(params)?;
        let part = self
            .engine
            .file_data(&p.conversation, &p.attachment, u64::from(p.offset))
            .await?;
        let end = part.offset + part.bytes.len() as u64;
        let narrow = |n: u64| u32::try_from(n).unwrap_or(u32::MAX);
        to_json(&AttachmentGetFileResult {
            name: part.name,
            size: narrow(part.size),
            offset: p.offset,
            complete: end >= part.size,
            data: STANDARD.encode(part.bytes),
        })
    }
}

/// The bytes of `data`, refused before decoding when the text is longer than `max_bytes`
/// could encode to; the engine checks the decoded size again. `what` names it in a refusal
/// (`image`, `part`).
fn decode(data: &str, max_bytes: usize, what: &str) -> Result<Vec<u8>, RpcError> {
    let longest = max_bytes.div_ceil(3).saturating_mul(4);
    if data.len() > longest {
        return Err(RpcError::new(
            codes::INVALID_PARAMS,
            format!("invalid: the {what} is over the limit of {max_bytes} bytes"),
        ));
    }
    STANDARD.decode(data).map_err(|_| {
        RpcError::new(
            codes::INVALID_PARAMS,
            format!("invalid: the {what} is corrupt: its base64 is broken"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_bounded_before_it_is_decoded() {
        assert_eq!(decode("aGk=", 2, "image").unwrap(), b"hi");
        assert_eq!(decode("aGk=", 3, "image").unwrap(), b"hi");
        let over = decode("aGVsbG8=", 3, "part").unwrap_err();
        assert_eq!(over.code, codes::INVALID_PARAMS);
        assert!(over.message.contains("the part is over"));
        let broken = decode("not base64!", 100, "image").unwrap_err();
        assert_eq!(broken.code, codes::INVALID_PARAMS);
        assert!(broken.message.contains("corrupt"));
        let data_url = decode("data:image/png;base64,aGk=", 100, "image").unwrap_err();
        assert_eq!(data_url.code, codes::INVALID_PARAMS);
    }
}
