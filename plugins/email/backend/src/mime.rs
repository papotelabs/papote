//! A raw message (RFC 5322 with MIME), as IMAP gives it: its headers, its text body (the first
//! `text/plain` part, else the first `text/html` made plain) and its attachments by name and size.
//! Attachment content is never kept.

use crate::decode::{base64, charset_text, header_words, quoted_printable};
use crate::model::{Attachment, Message};
use crate::text::html_to_text;

/// How deep multiparts nest before the rest is left unread.
const MAX_DEPTH: usize = 12;

/// A part's headers, unfolded, names in lowercase, values as they came (encoded words kept).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Headers(Vec<(String, String)>);

impl Headers {
    /// The headers at the start of `raw` and where the body starts.
    pub fn parse(raw: &[u8]) -> (Headers, usize) {
        let (head, body_at) = split_head(raw);
        let text = String::from_utf8_lossy(head);
        let mut list: Vec<(String, String)> = Vec::new();
        for line in text.split('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.starts_with([' ', '\t']) {
                if let Some((_, v)) = list.last_mut() {
                    v.push(' ');
                    v.push_str(line.trim());
                }
            } else if let Some((name, value)) = line.split_once(':') {
                list.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
            }
        }
        (Headers(list), body_at)
    }

    /// The first value of `name` as it came.
    pub fn raw(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// The first value of `name`, encoded words decoded; empty when absent.
    pub fn text(&self, name: &str) -> String {
        self.raw(name).map(header_words).unwrap_or_default()
    }
}

/// The head of `raw` (up to the first blank line) and where the body starts.
fn split_head(raw: &[u8]) -> (&[u8], usize) {
    for (i, w) in raw.windows(2).enumerate() {
        if w == b"\n\n" {
            return (&raw[..i + 1], i + 2);
        }
        if w == b"\n\r" && raw.get(i + 2) == Some(&b'\n') {
            return (&raw[..i + 1], i + 3);
        }
    }
    (raw, raw.len())
}

/// A header value's main token (`text/plain`) in lowercase and its parameters, names in
/// lowercase, values unquoted, RFC 2231 continuations (`name*0=`, `name*=utf-8''…`) joined.
pub fn params(value: &str) -> (String, Vec<(String, String)>) {
    let mut parts = split_params(value).into_iter();
    let main = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
    let mut list: Vec<(String, String)> = Vec::new();
    for p in parts {
        let Some((name, v)) = p.split_once('=') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let v = v.trim().trim_matches('"').replace("\\\"", "\"");
        let (base, extended) = match name.split_once('*') {
            Some((b, _)) => (b.to_owned(), name.ends_with('*')),
            None => (name.clone(), false),
        };
        let v = if extended { rfc2231(&v) } else { v };
        let single = name.len() == base.len() + 1;
        match list.iter_mut().find(|(n, _)| *n == base) {
            // `name*=` alone wins over a plain `name=`; numbered pieces join.
            Some((_, old)) if single => *old = v,
            Some((_, old)) if name.contains('*') => old.push_str(&v),
            Some(_) => {}
            None => list.push((base, v)),
        }
    }
    (main, list)
}

/// `value` split at the `;` outside quotes.
fn split_params(value: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    for c in value.chars() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => {
                out.push(String::new());
                continue;
            }
            _ => {}
        }
        if let Some(last) = out.last_mut() {
            last.push(c);
        }
    }
    out
}

/// An RFC 2231 extended value: `charset'lang'percent-encoded`, or percent-encoded alone.
fn rfc2231(value: &str) -> String {
    let (charset, data) = match value.splitn(3, '\'').collect::<Vec<_>>()[..] {
        [c, _, d] => (c, d),
        _ => ("utf-8", value),
    };
    let bytes = data.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        match (bytes[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    charset_text(&out, if charset.is_empty() { "utf-8" } else { charset })
}

fn param<'a>(list: &'a [(String, String)], name: &str) -> Option<&'a str> {
    list.iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

/// What walking the parts found.
#[derive(Default)]
struct Found {
    plain: Option<String>,
    html: Option<String>,
    attachments: Vec<Attachment>,
}

/// `raw` read as a message whose id is `id`.
pub fn message(id: &str, raw: &[u8]) -> Message {
    let (headers, body_at) = Headers::parse(raw);
    let mut found = Found::default();
    walk(&headers, &raw[body_at.min(raw.len())..], 0, &mut found);
    let text = match (found.plain, found.html) {
        (Some(p), _) if !p.trim().is_empty() => crate::text::squeeze(&p),
        (_, Some(h)) => html_to_text(&h),
        (Some(p), None) => p,
        (None, None) => String::new(),
    };
    Message {
        id: id.to_owned(),
        from: headers.text("from"),
        to: headers.text("to"),
        cc: headers.text("cc"),
        subject: headers.text("subject"),
        date: headers.text("date"),
        text,
        attachments: found.attachments,
    }
}

/// One part, with its headers and body.
fn walk(headers: &Headers, body: &[u8], depth: usize, found: &mut Found) {
    let (kind, ct) = params(headers.raw("content-type").unwrap_or("text/plain"));
    let (disposition, cd) = params(headers.raw("content-disposition").unwrap_or(""));
    if kind.starts_with("multipart/") && depth < MAX_DEPTH {
        if let Some(boundary) = param(&ct, "boundary") {
            for part in split_parts(body, boundary) {
                let (h, at) = Headers::parse(part);
                walk(&h, &part[at.min(part.len())..], depth + 1, found);
            }
        }
        return;
    }
    let name = param(&cd, "filename")
        .or_else(|| param(&ct, "name"))
        .map(header_words);
    let encoding = headers
        .raw("content-transfer-encoding")
        .unwrap_or("")
        .to_ascii_lowercase();
    let decoded = match encoding.trim() {
        "base64" => base64(body),
        "quoted-printable" => quoted_printable(body, false),
        _ => body.to_vec(),
    };
    let is_text = kind == "text/plain" || kind == "text/html";
    if is_text && disposition != "attachment" && name.is_none() {
        let text = charset_text(&decoded, param(&ct, "charset").unwrap_or("utf-8"));
        let slot = if kind == "text/plain" {
            &mut found.plain
        } else {
            &mut found.html
        };
        if slot.is_none() {
            *slot = Some(text);
            return;
        }
    }
    let fallback = if kind == "message/rfc822" {
        "message.eml"
    } else {
        "unnamed"
    };
    found.attachments.push(Attachment {
        name: name.unwrap_or_else(|| fallback.to_owned()),
        mime: kind,
        size: decoded.len() as u64,
    });
}

/// The parts of a multipart body between its `--boundary` lines.
fn split_parts<'a>(body: &'a [u8], boundary: &str) -> Vec<&'a [u8]> {
    let marker = format!("--{boundary}");
    let marker = marker.as_bytes();
    let mut starts: Vec<(usize, usize, bool)> = Vec::new();
    let mut line_start = 0;
    while line_start < body.len() {
        let end = body[line_start..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(body.len(), |p| line_start + p + 1);
        let line = &body[line_start..end];
        if line.starts_with(marker) {
            let closing = line[marker.len()..].starts_with(b"--");
            starts.push((line_start, end, closing));
        }
        line_start = end;
    }
    let mut parts = Vec::new();
    for pair in starts.windows(2) {
        let (_, content_start, closing) = pair[0];
        if closing {
            break;
        }
        let mut content_end = pair[1].0;
        // The line end before a boundary belongs to the boundary.
        if body[..content_end].ends_with(b"\r\n") {
            content_end -= 2;
        } else if body[..content_end].ends_with(b"\n") {
            content_end -= 1;
        }
        parts.push(&body[content_start..content_end.max(content_start)]);
    }
    parts
}

#[cfg(test)]
#[path = "mime_tests.rs"]
mod tests;
