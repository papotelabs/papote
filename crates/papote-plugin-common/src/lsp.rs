//! LSP's base protocol: each message is a `Content-Length` header, a blank line and that many
//! bytes of JSON. [`encode`] makes a frame; [`Decoder`] cuts a byte stream back into messages,
//! however the reads split it.

use serde_json::Value;

/// A message larger than this is refused: the stream is out of step, or the server misbehaves.
/// Parsed into a `serde_json::Value`, a message takes several times its size, inside a
/// component capped at 256 MiB; and an answer the plugin gives must fit the 4 MiB line anyway.
const MAX_MESSAGE: usize = 16 * 1024 * 1024;
/// A header longer than this is refused: a server that writes without ever ending a header
/// would otherwise grow the buffer without bound.
const MAX_HEADER: usize = 8 * 1024;

/// The frame of `message`.
pub fn encode(message: &Value) -> Vec<u8> {
    let body = message.to_string();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

/// The bytes read so far, cut into messages as they complete.
#[derive(Debug, Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

impl Decoder {
    /// Adds bytes read from the server.
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// The next whole message, when one is in. An `Err` is a frame that cannot be read: the
    /// stream is out of step from there, so the caller stops the server.
    pub fn take_message(&mut self) -> Option<Result<Value, String>> {
        let Some(end) = find(&self.buf, b"\r\n\r\n") else {
            return (self.buf.len() > MAX_HEADER).then(|| {
                Err(format!(
                    "over {MAX_HEADER} bytes without the end of a header"
                ))
            });
        };
        if end > MAX_HEADER {
            return Some(Err(format!(
                "a header of {end} bytes, over the {MAX_HEADER} allowed"
            )));
        }
        let Ok(head) = std::str::from_utf8(&self.buf[..end]) else {
            return Some(Err("a header that is not UTF-8".into()));
        };
        let length = head.split("\r\n").find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())?
        });
        let Some(length) = length else {
            return Some(Err(format!("a header without a Content-Length: {head:?}")));
        };
        if length > MAX_MESSAGE {
            return Some(Err(format!(
                "a message of {length} bytes, over the {MAX_MESSAGE} bytes allowed"
            )));
        }
        let start = end + 4;
        if self.buf.len() < start + length {
            return None;
        }
        let parsed = serde_json::from_slice(&self.buf[start..start + length])
            .map_err(|error| format!("a message that is not JSON: {error}"));
        self.buf.drain(..start + length);
        Some(parsed)
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn frames_survive_any_split_and_back_to_back_messages() {
        let mut bytes = encode(&json!({ "a": "é" }));
        bytes.extend(encode(&json!({ "b": 2 })));
        let mut decoder = Decoder::default();
        let mut got = Vec::new();
        for chunk in bytes.chunks(3) {
            decoder.push(chunk);
            while let Some(message) = decoder.take_message() {
                got.push(message.expect("JSON"));
            }
        }
        assert_eq!(got, vec![json!({ "a": "é" }), json!({ "b": 2 })]);
    }

    #[test]
    fn a_header_without_length_is_an_error() {
        let mut decoder = Decoder::default();
        decoder.push(b"Content-Type: x\r\n\r\n{}");
        assert!(decoder.take_message().expect("a result").is_err());
    }

    #[test]
    fn a_body_that_is_not_json_is_an_error() {
        let mut decoder = Decoder::default();
        decoder.push(b"Content-Length: 3\r\n\r\nabc");
        assert!(decoder.take_message().expect("a result").is_err());
        assert!(decoder.take_message().is_none());
    }

    #[test]
    fn a_flood_without_a_header_end_is_an_error_not_a_growing_buffer() {
        let mut decoder = Decoder::default();
        decoder.push(&[b'x'; MAX_HEADER]);
        assert!(decoder.take_message().is_none(), "still a header, maybe");
        decoder.push(b"x");
        assert!(decoder.take_message().expect("a result").is_err());
    }

    #[test]
    fn a_long_header_that_ends_is_refused_and_so_are_bad_lengths() {
        let mut long = vec![b'X'; MAX_HEADER + 1];
        long.extend_from_slice(b"\r\n\r\n{}");
        for bytes in [
            long,
            format!("Content-Length: {}\r\n\r\n", MAX_MESSAGE + 1).into_bytes(),
            // 20 MiB: parsed, it would not stay well inside the component's 256 MiB.
            format!("Content-Length: {}\r\n\r\n", 20 * 1024 * 1024).into_bytes(),
            b"Content-Length: -1\r\n\r\n{}".to_vec(),
            b"Content-Length: 99999999999999999999999\r\n\r\n{}".to_vec(),
        ] {
            let mut decoder = Decoder::default();
            decoder.push(&bytes);
            assert!(decoder.take_message().expect("a result").is_err());
        }
    }

    #[test]
    fn a_header_that_is_not_utf8_is_an_error_and_case_is_ignored() {
        let mut decoder = Decoder::default();
        decoder.push(b"\xff\xfe\r\n\r\n");
        assert!(decoder.take_message().expect("a result").is_err());
        let mut decoder = Decoder::default();
        decoder.push(b"content-length: 2\r\nContent-Type: x\r\n\r\n{}");
        assert_eq!(decoder.take_message(), Some(Ok(json!({}))));
    }
}
