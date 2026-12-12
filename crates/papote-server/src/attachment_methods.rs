//! The `attachment.*` methods: one image uploaded per call, as base64 in JSON like
//! `plugin.asset`, so a frame stays under the WebSocket's limit and a refusal names its image
//! (wiki: Conversations and agents › Images in messages).
//!
//! Codes: `-32602` for an image refused (type by its first bytes, size, pixels, corrupt or
//! broken base64); `-32001` (`unknown-conversation`, `unknown-attachment`) for what is not
//! found; `-32002` for an ended conversation (`add`) and an image already sent (`remove`).

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_core::attachment::{AttachmentInfo, ImageMime};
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

/// `attachment.remove` params; the result is `{}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AttachmentRemoveParams {
    /// An image not yet sent.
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

impl App {
    /// The `attachment.*` methods; `None` for another method.
    pub(crate) async fn call_attachment_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "attachment.add" => self.attachment_add(params).await,
            "attachment.remove" => self.attachment_remove(params).await,
            "attachment.get" => self.attachment_get(params).await,
            _ => return None,
        })
    }

    async fn attachment_add(&self, params: Value) -> Result<Value, RpcError> {
        let p: AttachmentAddParams = parse_params(params)?;
        let bytes = decode(&p.data, self.engine.image_limits().max_bytes)?;
        let attachment = self.engine.add_attachment(&p.conversation, bytes).await?;
        to_json(&AttachmentAddResult { attachment })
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
}

/// The bytes of `data`, refused before decoding when the text is longer than `max_bytes`
/// could encode to; the engine checks the decoded size again.
fn decode(data: &str, max_bytes: usize) -> Result<Vec<u8>, RpcError> {
    let longest = max_bytes.div_ceil(3).saturating_mul(4);
    if data.len() > longest {
        return Err(RpcError::new(
            codes::INVALID_PARAMS,
            format!("invalid: the image is over the limit of {max_bytes} bytes"),
        ));
    }
    STANDARD.decode(data).map_err(|_| {
        RpcError::new(
            codes::INVALID_PARAMS,
            "invalid: the image is corrupt: its base64 is broken",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_bounded_before_it_is_decoded() {
        assert_eq!(decode("aGk=", 2).unwrap(), b"hi");
        assert_eq!(decode("aGk=", 3).unwrap(), b"hi");
        let over = decode("aGVsbG8=", 3).unwrap_err();
        assert_eq!(over.code, codes::INVALID_PARAMS);
        let broken = decode("not base64!", 100).unwrap_err();
        assert_eq!(broken.code, codes::INVALID_PARAMS);
        assert!(broken.message.contains("corrupt"));
        let data_url = decode("data:image/png;base64,aGk=", 100).unwrap_err();
        assert_eq!(data_url.code, codes::INVALID_PARAMS);
    }
}
