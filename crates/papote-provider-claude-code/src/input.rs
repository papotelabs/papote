//! What a segment writes on `claude`'s stdin (wiki: Claude Code provider, decision 15 as
//! amended; Conversations and agents › Images in messages). Without images, the prompt as plain
//! text. With some, **one** `--input-format stream-json` user line, its text first, then the
//! images as base64 blocks; stdin is closed after it, so the process still ends with the
//! segment. Seen on 2.1.319 with `--session-id`, with `--resume`, and with a 6.7 MB line.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_core::outside::SegmentImage;
use serde_json::{Value, json};

/// Whether the segment's stdin is a stream-json line (`--input-format stream-json`).
pub(crate) fn takes_stream_json(images: &[SegmentImage]) -> bool {
    !images.is_empty()
}

/// The bytes written on stdin before it is closed.
pub(crate) fn stdin_bytes(prompt: String, images: &[SegmentImage]) -> Vec<u8> {
    if !takes_stream_json(images) {
        return prompt.into_bytes();
    }
    let mut content: Vec<Value> = Vec::with_capacity(images.len() + 1);
    // The API refuses an empty text block; a message of images alone has none.
    if !prompt.is_empty() {
        content.push(json!({ "type": "text", "text": prompt }));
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

    #[test]
    fn without_images_the_prompt_is_plain_text() {
        assert_eq!(stdin_bytes("hello".into(), &[]), b"hello");
        assert!(!takes_stream_json(&[]));
    }

    #[test]
    fn with_images_one_user_line_text_first() {
        let images = [
            image(ImageMime::Png, b"png"),
            image(ImageMime::Jpeg, b"jpg"),
        ];
        assert!(takes_stream_json(&images));
        let bytes = stdin_bytes("What is this?\nTwo lines.".into(), &images);
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.ends_with('\n'));
        assert_eq!(text.matches('\n').count(), 1, "one line: {text}");
        let line: Value = serde_json::from_str(text.trim_end()).unwrap();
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
        let bytes = stdin_bytes(String::new(), &[image(ImageMime::Gif, b"gif")]);
        let line: Value = serde_json::from_slice(&bytes).unwrap();
        let content = line["message"]["content"].as_array().unwrap();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0]["type"], "image");
        assert_eq!(content[0]["source"]["media_type"], "image/gif");
    }
}
