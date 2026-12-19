//! Images in the Files tab: which files the tab previews with `ui-image`, and `file.image { path }`,
//! the handler the shell calls for the bytes (packages/plugin/src/image.ts, `ImageAnswer`). The
//! agent's `read` is unchanged: metadata only, never bytes (decision 5).
//!
//! A file's type comes from its first bytes, as [`binary_type`](crate::workspace::binary_type)
//! does, never from its name: a `.txt` that is a PNG is an image, a `.png` that is text is not. An
//! SVG is text: it is recognised by its root `<svg` tag after what may come before one (a BOM, an
//! XML declaration or other processing instruction, comments, a DOCTYPE without an internal
//! subset, white space). The shell shows an SVG only as an `<img>`, so its scripts never run.
//!
//! The pixel size is read from the header (PNG, GIF, WebP, JPEG) without decoding anything, and
//! answered only when the header gives one within its format's limits: a header that lies is
//! never trusted for an allocation, only shown as a number.

use crate::workspace::{Workspace, io_error};
use papote_plugin_sdk::{Args, RpcError, version_of};
use serde_json::{Value, json};
use std::io::Read;

/// The largest image previewed, in bytes: the SDK's `MAX_IMAGE_BYTES` (2.5 MiB), whose base64
/// keeps the answer under the plugin channel's 4 MiB line.
pub const MAX_IMAGE_BYTES: u64 = 2_621_440;

/// `image/png` and the four others `ui-image` draws, from a file's first bytes; `None` for
/// anything else.
pub fn mime_of(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if head.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        Some("image/webp")
    } else if is_svg(head) {
        Some("image/svg+xml")
    } else {
        None
    }
}

/// Whether `head` starts an SVG document: its first element is `<svg`, after what an XML file may
/// hold before it. A DOCTYPE with an internal subset (`[`) is refused: entity tricks are not worth
/// a preview.
pub fn is_svg(head: &[u8]) -> bool {
    let mut rest = head.strip_prefix(b"\xef\xbb\xbf").unwrap_or(head);
    loop {
        rest = rest.trim_ascii_start();
        if let Some(after) = rest.strip_prefix(b"<?") {
            let Some(end) = find(after, b"?>") else { return false };
            rest = &after[end + 2..];
        } else if let Some(after) = rest.strip_prefix(b"<!--") {
            let Some(end) = find(after, b"-->") else { return false };
            rest = &after[end + 3..];
        } else if rest.len() >= 9 && rest[..9].eq_ignore_ascii_case(b"<!DOCTYPE") {
            let Some(end) = rest.iter().position(|&b| b == b'>') else { return false };
            if rest[..end].contains(&b'[') {
                return false;
            }
            rest = &rest[end + 1..];
        } else {
            return rest
                .strip_prefix(b"<svg")
                .is_some_and(|after| after.first().is_some_and(|&b| b.is_ascii_whitespace() || b == b'>' || b == b'/'));
        }
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn be16(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?])))
}

fn le16(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?])))
}

fn le24(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*b.get(at)?, *b.get(at + 1)?, *b.get(at + 2)?, 0]))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The pixel width and height the header of an image of `mime` declares; `None` when it gives
/// none (an SVG, a header cut short, a zero, a size past the format's own limit).
pub fn dimensions(bytes: &[u8], mime: &str) -> Option<(u32, u32)> {
    let (w, h, max) = match mime {
        // The signature, then the first chunk, which must be IHDR: width, height (big-endian).
        "image/png" if bytes.get(12..16) == Some(b"IHDR") => (be32(bytes, 16)?, be32(bytes, 20)?, i32::MAX as u32),
        "image/gif" => (le16(bytes, 6)?, le16(bytes, 8)?, u32::from(u16::MAX)),
        "image/webp" => webp(bytes)?,
        "image/jpeg" => jpeg(bytes)?,
        _ => return None,
    };
    (w > 0 && h > 0 && w <= max && h <= max).then_some((w, h))
}

/// WebP's three headers: lossy `VP8 `, lossless `VP8L`, extended `VP8X`.
fn webp(b: &[u8]) -> Option<(u32, u32, u32)> {
    match b.get(12..16)? {
        b"VP8 " if b.get(23..26) == Some(b"\x9d\x01\x2a") => Some((le16(b, 26)? & 0x3fff, le16(b, 28)? & 0x3fff, 0x3fff)),
        b"VP8L" if b.get(20) == Some(&0x2f) => {
            let bits = u32::from_le_bytes(b.get(21..25)?.try_into().ok()?);
            Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1, 0x4000))
        }
        b"VP8X" => Some((le24(b, 24)? + 1, le24(b, 27)? + 1, 1 << 24)),
        _ => None,
    }
}

/// JPEG: the markers walked from the start to the first frame header (SOF0 to SOF15, but DHT,
/// JPG and DAC), whose height and width it reads. Each step moves forward, so it ends.
fn jpeg(b: &[u8]) -> Option<(u32, u32, u32)> {
    let mut at = 2;
    loop {
        if *b.get(at)? != 0xff {
            return None;
        }
        while *b.get(at)? == 0xff {
            at += 1;
        }
        let marker = *b.get(at)?;
        at += 1;
        match marker {
            // Standalone markers: no length.
            0x01 | 0xd0..=0xd7 => continue,
            // The end of the image or the scan's start: no frame header before it.
            0xd9 | 0xda => return None,
            0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => {
                return Some((be16(b, at + 5)?, be16(b, at + 3)?, u32::from(u16::MAX)));
            }
            _ => {
                let len = be16(b, at)? as usize;
                if len < 2 {
                    return None;
                }
                at += len;
            }
        }
    }
}

/// Standard base64 with its `=` padding.
pub fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        let sextet = |shift: u32| char::from(ABC[((n >> shift) & 63) as usize]);
        out.push(sextet(18));
        out.push(sextet(12));
        out.push(if chunk.len() > 1 { sextet(6) } else { '=' });
        out.push(if chunk.len() > 2 { sextet(0) } else { '=' });
    }
    out
}

/// A refusal of `file.image` the view can act on: the message for the person, and `data.reason`
/// (`too-large`, `not-image`), the convention of a handler's own error (wiki: Remote rendering ›
/// Calls and errors). A JSON-RPC code is a number, so the reason cannot be the code itself.
pub(crate) fn refused(reason: &str, message: String) -> RpcError {
    RpcError::failed(message).with_data(json!({ "reason": reason }))
}

/// `bytes` in megabytes for a message: `2.5`, `64`.
pub(crate) fn mb(bytes: u64) -> String {
    let v = bytes as f64 / (1024.0 * 1024.0);
    format!("{v:.1}").trim_end_matches(".0").to_owned()
}

/// `file.image { path }`: `{ path, mime, data, size, version, width?, height? }`, `data` the
/// file's bytes in base64, `version` the one `editor.version` answers for it. Refuses a folder, a
/// file over [`MAX_IMAGE_BYTES`] (`too-large`, before reading it, and again when it grew while
/// read) and one whose first bytes are no image of the five (`not-image`).
pub fn image(ws: &Workspace, params: &Value) -> Result<Value, RpcError> {
    let args = Args::new(params);
    args.only_for(&["path"], "this handler").map_err(RpcError::invalid_params)?;
    let t = ws.resolve(args.string("path").map_err(RpcError::invalid_params)?)?;
    let rel = t.rel.as_str();
    let meta = std::fs::metadata(&t.abs).map_err(|e| io_error(rel, &e))?;
    if !meta.is_file() {
        return Err(refused("not-image", format!("{rel} is not a file")));
    }
    let too_large = || refused("too-large", format!("{rel} is over {} MB, too large to preview", mb(MAX_IMAGE_BYTES)));
    if meta.len() > MAX_IMAGE_BYTES {
        return Err(too_large());
    }
    // One byte past the cap tells a file that grew since its size was read, without holding more.
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    std::fs::File::open(&t.abs)
        .and_then(|f| f.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| io_error(rel, &e))?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(too_large());
    }
    let Some(mime) = mime_of(&bytes) else {
        return Err(refused("not-image", format!("{rel} is not a PNG, JPEG, GIF, WebP or SVG image")));
    };
    let mut answer = json!({
        "path": rel,
        "mime": mime,
        "data": base64(&bytes),
        "size": bytes.len(),
        "version": version_of(&bytes),
    });
    if let Some((width, height)) = dimensions(&bytes, mime) {
        answer["width"] = json!(width);
        answer["height"] = json!(height);
    }
    Ok(answer)
}
