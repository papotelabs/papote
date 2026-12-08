//! Reading a `text/event-stream` reply (the WHATWG event-stream format), the part both eras
//! share. Only the `data` of `message` events matters to MCP; `id`, `retry` and comments are
//! skipped. One event is held to a size, so a server cannot fill memory with an endless line.

/// An event's data was over the limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TooLarge;

/// Turns the bytes of a stream, as they come, into the data of its events.
#[derive(Debug)]
pub(crate) struct SseParser {
    max: usize,
    line: Vec<u8>,
    data: Vec<u8>,
    has_data: bool,
    event: Vec<u8>,
    after_cr: bool,
}

impl SseParser {
    /// A parser whose events (their data and the line being read) are at most `max` bytes.
    pub(crate) fn new(max: usize) -> Self {
        Self {
            max,
            line: Vec::new(),
            data: Vec::new(),
            has_data: false,
            event: Vec::new(),
            after_cr: false,
        }
    }

    /// Reads `bytes` and pushes the data of each `message` event they complete onto `out`.
    pub(crate) fn feed(&mut self, bytes: &[u8], out: &mut Vec<String>) -> Result<(), TooLarge> {
        for &byte in bytes {
            match byte {
                b'\n' if self.after_cr => self.after_cr = false,
                b'\n' | b'\r' => {
                    self.after_cr = byte == b'\r';
                    self.end_line(out)?;
                }
                _ => {
                    self.after_cr = false;
                    if self.line.len() + self.data.len() >= self.max {
                        return Err(TooLarge);
                    }
                    self.line.push(byte);
                }
            }
        }
        Ok(())
    }

    fn end_line(&mut self, out: &mut Vec<String>) -> Result<(), TooLarge> {
        let line = std::mem::take(&mut self.line);
        if line.is_empty() {
            self.dispatch(out);
            return Ok(());
        }
        let (field, value) = match line.iter().position(|&b| b == b':') {
            Some(0) => return Ok(()),
            Some(at) => {
                let value = &line[at + 1..];
                (&line[..at], value.strip_prefix(b" ").unwrap_or(value))
            }
            None => (&line[..], &[][..]),
        };
        match field {
            b"data" => {
                if self.data.len() + value.len() + 1 > self.max {
                    return Err(TooLarge);
                }
                if self.has_data {
                    self.data.push(b'\n');
                }
                self.data.extend_from_slice(value);
                self.has_data = true;
            }
            b"event" => self.event = value.to_vec(),
            _ => {}
        }
        Ok(())
    }

    fn dispatch(&mut self, out: &mut Vec<String>) {
        let data = std::mem::take(&mut self.data);
        let event = std::mem::take(&mut self.event);
        let has_data = std::mem::replace(&mut self.has_data, false);
        if has_data && (event.is_empty() || event == b"message") {
            out.push(String::from_utf8_lossy(&data).into_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(chunks: &[&[u8]]) -> Vec<String> {
        let mut parser = SseParser::new(1024);
        let mut out = Vec::new();
        for chunk in chunks {
            parser.feed(chunk, &mut out).unwrap();
        }
        out
    }

    #[test]
    fn events_are_read_across_chunks_and_line_endings() {
        let got = events(&[
            b": hi\r\nid: 1\r\nda",
            b"ta: {\"a\":1}\r",
            b"\n\r\ndata:x\n",
            b"\n",
        ]);
        assert_eq!(got, ["{\"a\":1}", "x"]);
        assert_eq!(events(&[b"data: a\rdata: b\r\r"]), ["a\nb"]);
    }

    #[test]
    fn other_events_and_empty_ones_are_skipped() {
        let got = events(&[b"event: endpoint\ndata: /x\n\nevent: message\ndata: y\n\n\n"]);
        assert_eq!(got, ["y"]);
        assert!(events(&[b"data: unfinished"]).is_empty());
    }

    #[test]
    fn an_event_over_the_limit_fails() {
        let mut parser = SseParser::new(8);
        let mut out = Vec::new();
        assert_eq!(parser.feed(b"data: 1234567", &mut out), Err(TooLarge));
        let mut parser = SseParser::new(12);
        parser.feed(b"data: 12345\n", &mut out).unwrap();
        assert_eq!(parser.feed(b"data: 12345\n", &mut out), Err(TooLarge));
    }
}
