//! What a segment writes on `claude`'s stdin (wiki: Claude Code provider, decision 15 as
//! amended; Conversations and agents › Images in messages): every message of the person as
//! one `--input-format stream-json` user line, its text first, then its images as base64
//! blocks. The prompt is the first line; each message the person queues while the segment runs
//! is another, which `claude` reads between two steps of the same turn ([`crate::segment`]).
//! Seen on 2.1.319 with `--session-id`, with `--resume`, and with a 6.7 MB line.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_core::outside::SegmentImage;
use serde_json::{Value, json};

/// One stream-json user line holding `text` then `images`, ending with its newline.
pub(crate) fn user_line(text: String, images: &[SegmentImage]) -> Vec<u8> {
    let mut content: Vec<Value> = Vec::with_capacity(images.len() + 1);
    // The API refuses an empty text block; a message of images alone has none.
    if !text.is_empty() || images.is_empty() {
        content.push(json!({ "type": "text", "text": text }));
    }
    content.extend(images.iter().map(|image| {
        json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": image.mime.as_str(),
                "data": STANDARD.encode(&image.data),
            },
        })
    }));
    let line = json!({
        "type": "user",
        "message": { "role": "user", "content": content },
    });
    let mut bytes = line.to_string().into_bytes();
    bytes.push(b'\n');
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::attachment::ImageMime;

    fn image(mime: ImageMime, data: &[u8]) -> SegmentImage {
        SegmentImage {
            mime,
            data: data.to_vec(),
        }
    }

    fn parsed(bytes: &[u8]) -> Value {
        let text = std::str::from_utf8(bytes).unwrap();
        assert!(text.ends_with('\n'));
        assert_eq!(text.matches('\n').count(), 1, "one line: {text}");
        serde_json::from_str(text.trim_end()).unwrap()
    }

    #[test]
    fn text_alone_is_one_user_line() {
        let line = parsed(&user_line("hello\nthere".into(), &[]));
        assert_eq!(
            line,
            json!({
                "type": "user",
                "message": { "role": "user", "content": [
                    { "type": "text", "text": "hello\nthere" },
                ] },
            })
        );
    }

    #[test]
    fn with_images_one_user_line_text_first() {
        let images = [
            image(ImageMime::Png, b"png"),
            image(ImageMime::Jpeg, b"jpg"),
        ];
        let line = parsed(&user_line("What is this?\nTwo lines.".into(), &images));
        assert_eq!(
            line,
            json!({
                "type": "user",
                "message": { "role": "user", "content": [
                    { "type": "text", "text": "What is this?\nTwo lines." },
                    { "type": "image", "source": {
                        "type": "base64", "media_type": "image/png", "data": STANDARD.encode(b"png") } },
                    { "type": "image", "source": {
                        "type": "base64", "media_type": "image/jpeg", "data": STANDARD.encode(b"jpg") } },
                ] },
            })
        );
    }

    #[test]
    fn images_alone_carry_no_empty_text_block() {
        let line = parsed(&user_line(String::new(), &[image(ImageMime::Gif, b"gif")]));
        let content = line["message"]["content"].as_array().unwrap();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0]["type"], "image");
        assert_eq!(content[0]["source"]["media_type"], "image/gif");
    }
}
