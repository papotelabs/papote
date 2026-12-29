//! IMAP4rev1's grammar as far as reading mail needs (RFC 3501): a response read whole from the
//! stream (its literals `{n}` included), split into tokens (atoms, strings, NIL, lists), the
//! arguments of a command written safely (quoted, or as a literal), and mailbox names in modified
//! UTF-7.

use std::io::Read;

/// The largest response taken from a server (a message read whole is capped below it).
pub const MAX_RESPONSE: usize = 48 * 1024 * 1024;

/// The largest literal a server may announce (`{n}`), refused before any byte of it is read.
pub const MAX_LITERAL: usize = MAX_RESPONSE;

/// One token of a response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tok {
    /// An atom or a number, with any `[...]` section and `<n>` origin kept in it
    /// (`BODY[HEADER.FIELDS (FROM)]`).
    Atom(String),
    /// A quoted string or a literal.
    Str(Vec<u8>),
    Nil,
    List(Vec<Tok>),
}

impl Tok {
    pub fn atom(&self) -> Option<&str> {
        match self {
            Tok::Atom(a) => Some(a),
            _ => None,
        }
    }

    /// An atom, a string or NIL as text (NIL is empty).
    pub fn text(&self) -> String {
        match self {
            Tok::Atom(a) => a.clone(),
            Tok::Str(s) => String::from_utf8_lossy(s).into_owned(),
            _ => String::new(),
        }
    }

    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            Tok::Str(s) => Some(s),
            _ => None,
        }
    }
}

/// Reads a server's responses from a stream, buffered.
pub struct Reader<R> {
    inner: R,
    buf: Vec<u8>,
    /// How much of `buf` is known to hold no CRLF.
    scanned: usize,
}

impl<R: Read> Reader<R> {
    pub fn new(inner: R) -> Self {
        Reader {
            inner,
            buf: Vec::new(),
            scanned: 0,
        }
    }

    pub fn get_mut(&mut self) -> &mut R {
        &mut self.inner
    }

    /// The place of the first CRLF in the buffer, looking only at what the last call had not yet
    /// seen (a CR at the end of it may be completed by the next read).
    fn find_crlf(&mut self) -> Option<usize> {
        let start = self.scanned.saturating_sub(1).min(self.buf.len());
        match self.buf[start..].windows(2).position(|w| w == b"\r\n") {
            Some(at) => Some(start + at),
            None => {
                self.scanned = self.buf.len();
                None
            }
        }
    }

    fn fill(&mut self) -> Result<(), String> {
        let mut chunk = [0u8; 16 * 1024];
        let n = self
            .inner
            .read(&mut chunk)
            .map_err(|e| format!("reading from the server: {e}"))?;
        if n == 0 {
            return Err("the server closed the connection".into());
        }
        self.buf.extend_from_slice(&chunk[..n]);
        Ok(())
    }

    /// One whole response: a line, and when it ends with a literal's `{n}`, the literal's bytes
    /// and the rest of the response, up to the CRLF that ends it.
    pub fn response(&mut self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        loop {
            let end = loop {
                if let Some(at) = self.find_crlf() {
                    break at;
                }
                if self.buf.len() + out.len() > MAX_RESPONSE {
                    return Err("the server's answer is too large".into());
                }
                self.fill()?;
            };
            let line: Vec<u8> = self.buf.drain(..end + 2).collect();
            self.scanned = 0;
            let literal = literal_size(&line[..end]);
            out.extend_from_slice(&line);
            let Some(n) = literal else { return Ok(out) };
            if n > MAX_LITERAL
                || out
                    .len()
                    .checked_add(n)
                    .is_none_or(|total| total > MAX_RESPONSE)
            {
                return Err("the server's answer is too large".into());
            }
            while self.buf.len() < n {
                self.fill()?;
            }
            out.extend(self.buf.drain(..n));
        }
    }
}

/// The size of the literal a line ends with (`{123}` or `{123+}`), if it does.
fn literal_size(line: &[u8]) -> Option<usize> {
    let inner = line.strip_suffix(b"}")?;
    let open = inner.iter().rposition(|&b| b == b'{')?;
    let digits = inner[open + 1..]
        .strip_suffix(b"+")
        .unwrap_or(&inner[open + 1..]);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// The tokens of one response, read as a list (its CRLF ends it).
pub fn tokens(raw: &[u8]) -> Vec<Tok> {
    let mut at = 0;
    list(raw, &mut at, false)
}

fn list(raw: &[u8], at: &mut usize, nested: bool) -> Vec<Tok> {
    let mut out = Vec::new();
    while *at < raw.len() {
        match raw[*at] {
            b' ' | b'\r' | b'\n' => *at += 1,
            b'(' => {
                *at += 1;
                out.push(Tok::List(list(raw, at, true)));
            }
            b')' => {
                *at += 1;
                if nested {
                    return out;
                }
            }
            b'"' => out.push(Tok::Str(quoted(raw, at))),
            b'{' => match literal(raw, at) {
                Some(bytes) => out.push(Tok::Str(bytes)),
                None => out.push(Tok::Atom(atom(raw, at))),
            },
            _ => {
                let a = atom(raw, at);
                out.push(if a.eq_ignore_ascii_case("NIL") {
                    Tok::Nil
                } else {
                    Tok::Atom(a)
                });
            }
        }
    }
    out
}

fn quoted(raw: &[u8], at: &mut usize) -> Vec<u8> {
    let mut out = Vec::new();
    *at += 1;
    while *at < raw.len() {
        let c = raw[*at];
        *at += 1;
        match c {
            b'\\' if *at < raw.len() => {
                out.push(raw[*at]);
                *at += 1;
            }
            b'"' => break,
            _ => out.push(c),
        }
    }
    out
}

fn literal(raw: &[u8], at: &mut usize) -> Option<Vec<u8>> {
    let close = raw[*at..].iter().position(|&b| b == b'}')? + *at;
    let n = literal_size(&raw[*at..=close])?;
    let start = close
        + 1
        + raw
            .get(close + 1..close + 3)
            .filter(|s| *s == b"\r\n")
            .map_or(0, |_| 2);
    let start = start.min(raw.len());
    let end = start.saturating_add(n).min(raw.len());
    *at = end;
    Some(raw[start..end].to_vec())
}

/// An atom, with a `[...]` section (which may hold spaces and lists) and a `<...>` kept whole.
fn atom(raw: &[u8], at: &mut usize) -> String {
    let start = *at;
    let mut depth = 0usize;
    while *at < raw.len() {
        let c = raw[*at];
        match c {
            b'[' | b'<' => depth += 1,
            b']' | b'>' => depth = depth.saturating_sub(1),
            b' ' | b'(' | b')' | b'\r' | b'\n' if depth == 0 => break,
            _ => {}
        }
        *at += 1;
    }
    if *at == start {
        *at += 1;
    }
    String::from_utf8_lossy(&raw[start..*at]).into_owned()
}

/// One piece of a command: text sent as it is, or a literal sent after the server's `+`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Text(String),
    Literal(Vec<u8>),
}

/// `value` as an argument: a quoted string when it is printable ASCII, else a literal. Never
/// an atom, so nothing in it reads as syntax.
pub fn astring(value: &str) -> Part {
    if value.bytes().all(|b| (0x20..0x7f).contains(&b)) {
        Part::Text(format!(
            "\"{}\"",
            value.replace('\\', "\\\\").replace('"', "\\\"")
        ))
    } else {
        Part::Literal(value.as_bytes().to_vec())
    }
}

/// A mailbox name in modified UTF-7 (RFC 3501 § 5.1.3) as text: `&AOk-` is `é`, `&-` is `&`.
pub fn mutf7(name: &str) -> String {
    let mut out = String::new();
    let mut rest = name;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let Some(end) = after.find('-') else {
            out.push_str(&rest[at..]);
            return out;
        };
        let coded = &after[..end];
        if coded.is_empty() {
            out.push('&');
        } else {
            let bytes = crate::decode::base64(coded.replace(',', "/").as_bytes());
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .collect();
            out.push_str(&String::from_utf16_lossy(&units));
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
#[path = "imap_parse_tests.rs"]
mod tests;
