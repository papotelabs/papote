//! The handler `evidence { path }`: the `source` of a view's `ui-image` or `ui-video`. It answers an image or a WebM video kept
//! under `.papote/qa/` as `{ mime, data }`, `data` in standard base64 with padding.

use crate::model::check_evidence_path;
use crate::plugin::Qa;
use crate::store::SHOWN_DIR;
use papote_plugin_sdk::Args;
use serde_json::{Value, json};

/// The largest image or video the handler answers, in bytes (the `ui-image` and `ui-video` limit).
pub const MAX_IMAGE: u64 = 2_621_440;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `bytes` in standard base64, with `=` padding.
pub fn base64(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let sextet = |shift: u32| char::from(ALPHABET[(n >> shift & 63) as usize]);
        text.push(sextet(18));
        text.push(sextet(12));
        text.push(if chunk.len() > 1 { sextet(6) } else { '=' });
        text.push(if chunk.len() > 2 { sextet(0) } else { '=' });
    }
    text
}

/// The MIME type of an image or WebM video file name, by its extension; `None` for any other file.
pub fn mime_of(path: &str) -> Option<&'static str> {
    let (_, extension) = path.rsplit_once('.')?;
    match extension.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "webm" => Some("video/webm"),
        _ => None,
    }
}

impl Qa {
    /// `evidence { path }`: the image or video at `path`, relative to `.papote/qa/`, as
    /// `{ mime, data }`. Refuses a path that leaves the folder, a file that is not a `.png`, `.jpg`,
    /// `.jpeg`, `.webp`, `.gif` or `.webm`, a file that does not exist and one over [`MAX_IMAGE`]
    /// bytes (not read then).
    pub(crate) fn evidence(&self, args: &Value) -> Result<Value, String> {
        let a = Args::new(args);
        a.only(&["path"])?;
        let path = a.string("path")?;
        check_evidence_path(path)?;
        let mime = mime_of(path).ok_or_else(|| {
            format!("The evidence {path:?} is not an image or a WebM video: only .png, .jpg, .jpeg, .webp, .gif and .webm are shown.")
        })?;
        let too_big = |size: u64| {
            if size > MAX_IMAGE {
                Err(format!(
                    "{SHOWN_DIR}/{path} is {size} bytes: an image shown is at most {MAX_IMAGE}."
                ))
            } else {
                Ok(())
            }
        };
        let bytes = self
            .store
            .read_file(path, too_big)?
            .ok_or_else(|| format!("{SHOWN_DIR}/{path} does not exist."))?;
        Ok(json!({ "mime": mime, "data": base64(&bytes) }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_standard_and_padded() {
        let cases = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (plain, encoded) in cases {
            assert_eq!(base64(plain.as_bytes()), encoded, "{plain:?}");
        }
        assert_eq!(base64(&[0xfb, 0xff, 0xbf]), "+/+/");
    }

    #[test]
    fn only_image_extensions_have_a_mime() {
        assert_eq!(mime_of("runs/r1/a.PNG"), Some("image/png"));
        assert_eq!(mime_of("a.jpeg"), Some("image/jpeg"));
        assert_eq!(mime_of("a.jpg"), Some("image/jpeg"));
        assert_eq!(mime_of("a.webp"), Some("image/webp"));
        assert_eq!(mime_of("a.gif"), Some("image/gif"));
        assert_eq!(mime_of("runs/r1/rec.WebM"), Some("video/webm"));
        for other in ["a.svg", "a.mp4", "findings.json", "png"] {
            assert_eq!(mime_of(other), None, "{other}");
        }
    }
}
