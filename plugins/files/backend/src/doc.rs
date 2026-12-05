//! A text file held whole for an edit: its BOM, its lines each with its own ending, so an edit
//! changes only the lines it names and keeps the others byte for byte.

/// A UTF-8 text file.
#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    pub bom: bool,
    /// The text after the BOM.
    pub text: String,
}

const BOM: &[u8] = b"\xef\xbb\xbf";

impl Doc {
    /// Only UTF-8 is edited in F1: a file in another encoding is refused, not re-encoded.
    pub fn parse(bytes: &[u8]) -> Result<Doc, String> {
        let (bom, body) = match bytes.strip_prefix(BOM) {
            Some(rest) => (true, rest),
            None => (false, bytes),
        };
        let text = std::str::from_utf8(body).map_err(|_| "not UTF-8: Files edits only UTF-8 text for now; nothing was changed".to_owned())?;
        Ok(Doc { bom, text: text.to_owned() })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.text.len() + 3);
        if self.bom {
            out.extend_from_slice(BOM);
        }
        out.extend_from_slice(self.text.as_bytes());
        out
    }

    /// The file's usual line ending: `\r\n` when most lines end so.
    pub fn eol(&self) -> &'static str {
        let crlf = self.text.matches("\r\n").count();
        let lf = self.text.matches('\n').count() - crlf;
        if crlf > lf { "\r\n" } else { "\n" }
    }

    /// The lines, each with its own ending (the last may have none).
    pub fn lines(&self) -> Vec<(&str, &str)> {
        let mut out = Vec::new();
        let mut rest = self.text.as_str();
        while !rest.is_empty() {
            match rest.find('\n') {
                Some(i) => {
                    let line = &rest[..i];
                    let (body, end) = match line.strip_suffix('\r') {
                        Some(b) => (b, "\r\n"),
                        None => (line, "\n"),
                    };
                    out.push((body, end));
                    rest = &rest[i + 1..];
                }
                None => {
                    out.push((rest, ""));
                    rest = "";
                }
            }
        }
        out
    }
}

/// Text the agent sent, in a file's line ending: its `\n` become `\r\n` in a CRLF file.
pub fn in_eol(text: &str, eol: &str) -> String {
    let plain = text.replace("\r\n", "\n");
    if eol == "\n" { plain } else { plain.replace('\n', eol) }
}

/// The lines a piece of text spans, counted as an editor shows them: `a\nb` and `a\nb\n` are
/// two; the empty text is none.
pub fn line_span(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    let body = text.strip_suffix('\n').unwrap_or(text);
    body.matches('\n').count() + 1
}

/// `16-17`, or `16` alone.
pub fn parse_range(s: &str) -> Result<(usize, usize), String> {
    let bad = || format!("lines {s:?}: give a range such as \"16-17\" or one line \"16\"");
    let (a, b) = match s.split_once('-') {
        Some((a, b)) => (a.trim(), b.trim()),
        None => (s.trim(), s.trim()),
    };
    let from: usize = a.parse().map_err(|_| bad())?;
    let to: usize = b.parse().map_err(|_| bad())?;
    if from == 0 || to < from {
        return Err(bad());
    }
    Ok((from, to))
}

/// `16-23`, or `16` for one line.
pub fn range_text(from: usize, to: usize) -> String {
    if from == to { from.to_string() } else { format!("{from}-{to}") }
}
