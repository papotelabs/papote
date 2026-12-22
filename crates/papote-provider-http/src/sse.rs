//! A server-sent events decoder: bytes in, [`RawFrame`]s out. Messages and chat-completions
//! streams are both `data:` lines (the latter ending in `data: [DONE]`).

use papote_core::provider::RawFrame;

/// The most bytes one event may take before its blank line. The decoder buffers an event until
/// it ends, and the read timeout restarts with every chunk, so without a cap an endpoint (or a
/// proxy) that never sends the blank line grows the buffer without end. A large legitimate event
/// (a big tool-call argument or text delta) is far below this.
pub const MAX_EVENT: usize = 4 * 1024 * 1024;

/// An event longer than [`MAX_EVENT`]: the stream is dropped, not the process's memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventTooLong;

impl std::fmt::Display for EventTooLong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the API sent an event of more than {} MiB with no end",
            MAX_EVENT / (1024 * 1024)
        )
    }
}

/// Buffers bytes until a blank line ends an event. A line ends with `\r\n`, `\n` or `\r`, as
/// the SSE format allows, in any mix (a proxy may rewrite them).
///
/// `start` is where the unread bytes begin and `scanned` how far the search for a blank line
/// has got, so a chunk is scanned once (not the whole buffer again) and an event taken costs no
/// shifting of the rest; the consumed front is dropped once per [`push`](Self::push).
#[derive(Debug, Default)]
pub struct SseDecoder {
    buf: Vec<u8>,
    start: usize,
    scanned: usize,
}

impl SseDecoder {
    /// Adds received bytes.
    pub fn push(&mut self, bytes: &[u8]) {
        if self.start > 0 {
            self.buf.drain(..self.start);
            self.scanned -= self.start;
            self.start = 0;
        }
        self.buf.extend_from_slice(bytes);
    }

    /// The next whole event, if one has arrived. Events without `data` are skipped. Fails when
    /// an event, whole or pending, is over [`MAX_EVENT`]; the buffer is then emptied and the
    /// decoder is of no further use.
    pub fn next_frame(&mut self) -> Result<Option<RawFrame>, EventTooLong> {
        loop {
            let Some((end, sep)) = self.find_blank_line() else {
                if self.buf.len() - self.start > MAX_EVENT {
                    return Err(self.discard());
                }
                return Ok(None);
            };
            if end > MAX_EVENT {
                return Err(self.discard());
            }
            let raw = &self.buf[self.start..self.start + end];
            let frame = parse(&String::from_utf8_lossy(raw));
            self.start += end + sep;
            self.scanned = self.start;
            if let Some(frame) = frame {
                return Ok(Some(frame));
            }
        }
    }

    /// Drops everything buffered, freeing its memory.
    fn discard(&mut self) -> EventTooLong {
        self.buf = Vec::new();
        self.start = 0;
        self.scanned = 0;
        EventTooLong
    }

    /// At the end of the body: the last event if it was not followed by a blank line.
    pub fn finish(&mut self) -> Option<RawFrame> {
        let raw = std::mem::take(&mut self.buf);
        let rest = raw.get(self.start..).unwrap_or_default();
        self.start = 0;
        self.scanned = 0;
        parse(&String::from_utf8_lossy(rest))
    }

    /// Position, relative to `start`, of the first blank line (two line ends in a row) and
    /// the length of its separator, searching only what an earlier call has not. The search
    /// resumes three bytes back: the `\r\n\r\n` it did not see whole may have had its first
    /// bytes in the last chunk.
    fn find_blank_line(&mut self) -> Option<(usize, usize)> {
        let from = self.scanned.saturating_sub(3).max(self.start);
        let buf = &self.buf;
        let found = (from..buf.len()).find_map(|i| {
            let first = line_end(buf, i)?;
            let second = line_end(buf, i + first)?;
            Some((i - self.start, first + second))
        });
        if found.is_none() {
            self.scanned = self.buf.len();
        }
        found
    }
}

/// The length of the line end at `i` in `buf` (`\r\n` 2, `\n` or `\r` 1); `None` when there is
/// none, or a `\r` ends the bytes so far and the next one may be its `\n`.
fn line_end(buf: &[u8], i: usize) -> Option<usize> {
    match buf.get(i)? {
        b'\n' => Some(1),
        b'\r' => match buf.get(i + 1)? {
            b'\n' => Some(2),
            _ => Some(1),
        },
        _ => None,
    }
}

fn parse(text: &str) -> Option<RawFrame> {
    let mut event = None;
    let mut data: Vec<&str> = Vec::new();
    // Each of `\r\n`, `\n` and `\r` ends a line; the empty piece between `\r` and `\n` is
    // skipped, as no field has an empty name.
    for line in text.split(['\r', '\n']).filter(|l| !l.is_empty()) {
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => event = Some(value.to_owned()),
            "data" => data.push(value),
            _ => {} // comments (`:`), `id`, `retry`
        }
    }
    (!data.is_empty()).then(|| RawFrame {
        event,
        data: data.join("\n"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_events_across_chunks() {
        let mut d = SseDecoder::default();
        d.push(b"event: ping\ndata: {\"type\":");
        assert_eq!(d.next_frame(), Ok(None));
        d.push(b"\"ping\"}\n\n: comment\n\nevent: a\r\ndata: 1\r\ndata: 2\r\n\r\ndata: tail");
        let first = d.next_frame().unwrap().unwrap();
        assert_eq!(first.event.as_deref(), Some("ping"));
        assert_eq!(first.data, "{\"type\":\"ping\"}");
        let second = d.next_frame().unwrap().unwrap();
        assert_eq!(second.data, "1\n2");
        assert_eq!(d.next_frame(), Ok(None));
        assert_eq!(d.finish().unwrap().data, "tail");
    }

    #[test]
    fn a_separator_split_at_every_byte_is_found() {
        for sep in ["\n\n", "\r\n\r\n"] {
            let wire = format!("data: one{sep}data: two{sep}");
            for cut in 0..=wire.len() {
                let mut d = SseDecoder::default();
                let mut got = Vec::new();
                for part in [&wire[..cut], &wire[cut..]] {
                    d.push(part.as_bytes());
                    while let Some(f) = d.next_frame().unwrap() {
                        got.push(f.data);
                    }
                }
                assert_eq!(got, ["one", "two"], "cut at {cut} of {sep:?}");
            }
        }
    }

    #[test]
    fn a_lone_cr_or_mixed_line_ends_end_events_too() {
        for sep in ["\r\r", "\r\n\n", "\n\r\n", "\n\r", "\r\r\n"] {
            let wire = format!("event: a\rdata: one{sep}data: two\r\ndata: 3{sep}");
            for cut in 0..=wire.len() {
                let mut d = SseDecoder::default();
                let mut got = Vec::new();
                for part in [&wire[..cut], &wire[cut..]] {
                    d.push(part.as_bytes());
                    while let Some(f) = d.next_frame().unwrap() {
                        got.push((f.event, f.data));
                    }
                }
                got.extend(d.finish().map(|f| (f.event, f.data)));
                let a = Some("a".to_owned());
                assert_eq!(
                    got,
                    [(a, "one".into()), (None, "two\n3".into())],
                    "cut at {cut} of {sep:?}"
                );
            }
        }
    }

    #[test]
    fn a_stream_fed_a_byte_at_a_time_gives_the_same_events() {
        let wire = b"event: a\r\ndata: 1\r\n\r\n: c\n\ndata: 2\n\ndata: 3\r\n\r\n";
        let mut d = SseDecoder::default();
        let mut got = Vec::new();
        for byte in wire {
            d.push(&[*byte]);
            while let Some(f) = d.next_frame().unwrap() {
                got.push(f.data);
            }
        }
        assert_eq!(got, ["1", "2", "3"]);
        assert_eq!(d.finish(), None);
    }

    #[test]
    fn a_pending_event_over_the_cap_fails_and_frees_the_buffer() {
        let mut d = SseDecoder::default();
        d.push(b"data: ");
        let chunk = vec![b'x'; 64 * 1024];
        let mut failed = false;
        for _ in 0..(MAX_EVENT / chunk.len() + 2) {
            d.push(&chunk);
            if d.next_frame().is_err() {
                failed = true;
                break;
            }
        }
        assert!(failed, "an event with no end must fail");
        assert!(d.buf.is_empty(), "the buffer is released");
        assert_eq!(d.next_frame(), Ok(None));
        assert_eq!(d.finish(), None);
    }

    #[test]
    fn an_event_just_under_the_cap_is_read_and_one_over_it_is_not() {
        let event = |len: usize| {
            let mut v = b"data: ".to_vec();
            v.resize(len, b'x');
            v.extend_from_slice(b"\n\n");
            v
        };
        let mut d = SseDecoder::default();
        d.push(&event(MAX_EVENT));
        assert_eq!(d.next_frame().unwrap().unwrap().data.len(), MAX_EVENT - 6);
        let mut d = SseDecoder::default();
        d.push(&event(MAX_EVENT + 1));
        assert_eq!(d.next_frame(), Err(EventTooLong));
    }

    #[test]
    fn events_read_before_a_huge_pending_one_are_still_given() {
        let mut d = SseDecoder::default();
        let mut wire = b"data: first\n\ndata: ".to_vec();
        wire.resize(wire.len() + MAX_EVENT + 1, b'x');
        d.push(&wire);
        assert_eq!(d.next_frame().unwrap().unwrap().data, "first");
        assert_eq!(d.next_frame(), Err(EventTooLong));
    }
}
