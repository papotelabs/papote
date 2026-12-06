//! A read of the core's ring cut into records of the stored log ([`crate::stored`]): chunks of
//! one stream that follow each other closely joined, none over what a view event carries.

use serde_json::Value;

/// The JSON size of one piece's text at most: an event's data is at most 64 KiB, and escaping
/// (an ANSI escape is six bytes as JSON) is counted before cutting.
pub const PIECE_JSON: usize = 48 * 1024;
/// Chunks of a stream read within this many milliseconds of a piece's first go in that piece:
/// fewer records in a flood, a time column still right to the tenth of a second.
const JOIN_MS: u64 = 100;

/// A run of output of one stream, cut to fit an event, and the core's cursor after its last byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub stream: String,
    pub ts: Value,
    pub text: String,
    pub end: u64,
}

/// The bytes `c` takes in a JSON string.
fn json_len(c: char) -> usize {
    match c {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        c if (c as u32) < 0x20 => 6,
        c => c.len_utf8(),
    }
}

/// The chunks of a read (`[{ stream, ts, text }]`, contiguous from `start`) as pieces: the
/// chunks of one stream that follow each other within [`JOIN_MS`] of the first joined (with its
/// time), cut where one would be over [`PIECE_JSON`] as JSON. A chunk read later keeps its own
/// time, so a log read again from its start shows the times it showed live.
pub fn pieces(chunks: &[Value], start: u64) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut size = 0;
    let mut at = start;
    for chunk in chunks {
        let stream = chunk["stream"].as_str().unwrap_or("stdout");
        let text = chunk["text"].as_str().unwrap_or_default();
        let ts = chunk["ts"].as_u64();
        let close = |p: &Piece| matches!((p.ts.as_u64(), ts), (Some(a), Some(b)) if b.saturating_sub(a) < JOIN_MS);
        let mut joinable = out.last().is_some_and(|p| p.stream == stream && close(p));
        for c in text.chars() {
            let n = json_len(c);
            if !joinable || size + n > PIECE_JSON {
                out.push(Piece { stream: stream.to_owned(), ts: chunk["ts"].clone(), text: String::new(), end: at });
                size = 0;
                joinable = true;
            }
            let last = out.last_mut().expect("a piece was pushed");
            last.text.push(c);
            size += n;
            at += c.len_utf8() as u64;
            last.end = at;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chunk(stream: &str, ts: u64, text: &str) -> Value {
        json!({ "stream": stream, "ts": ts, "text": text })
    }

    #[test]
    fn pieces_end_at_their_byte_cursor() {
        let ps = pieces(&[chunk("stdout", 1, "é\n"), chunk("stderr", 2, "x")], 10);
        assert_eq!(ps.iter().map(|p| p.end).collect::<Vec<_>>(), [13, 14]);
    }

    #[test]
    fn chunks_read_apart_keep_their_own_time() {
        let ps = pieces(&[chunk("stdout", 1000, "a\n"), chunk("stdout", 1050, "b\n"), chunk("stdout", 2000, "c\n")], 0);
        assert_eq!(ps.iter().map(|p| (p.text.as_str(), p.ts.as_u64().unwrap())).collect::<Vec<_>>(), [("a\nb\n", 1000), ("c\n", 2000)]);
    }

    #[test]
    fn a_piece_never_holds_more_json_than_an_event_takes() {
        let text = "\u{1b}".repeat(20_000);
        let ps = pieces(&[chunk("stdout", 1, &text)], 0);
        assert!(ps.len() >= 3);
        assert!(ps.iter().all(|p| serde_json::to_string(&p.text).unwrap().len() <= PIECE_JSON + 2));
        assert_eq!(ps.last().unwrap().end, 20_000);
    }
}
