//! The encodings mail is written in: base64 (standard and Gmail's URL-safe form), quoted-printable,
//! a few charsets, and RFC 2047's encoded words in headers (`=?utf-8?B?…?=`). Written by hand, so
//! the component carries no crate for them; anything not understood is kept as it came, never an
//! error: a message that decodes badly is still shown.

/// The value of one base64 character, standard or URL-safe; `None` for any other.
fn sextet(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    }
}

/// `text` decoded from base64 (either alphabet), skipping whitespace and padding; a character of
/// neither alphabet ends the data.
pub fn base64(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for &c in text {
        if c.is_ascii_whitespace() || c == b'=' {
            continue;
        }
        let Some(v) = sextet(c) else { break };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

/// `text` decoded from quoted-printable; `underscore_is_space` for a `Q` encoded word.
pub fn quoted_printable(text: &[u8], underscore_is_space: bool) -> Vec<u8> {
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if c == b'=' {
            // A soft line break: `=` at the end of a line.
            let rest = &text[i + 1..];
            if rest.starts_with(b"\r\n") {
                i += 3;
                continue;
            }
            if rest.starts_with(b"\n") {
                i += 2;
                continue;
            }
            if let (Some(&a), Some(&b)) = (rest.first(), rest.get(1))
                && let (Some(a), Some(b)) = (hex(a), hex(b))
            {
                out.push(a * 16 + b);
                i += 3;
                continue;
            }
            out.push(c);
        } else if c == b'_' && underscore_is_space {
            out.push(b' ');
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

/// Windows-1252's characters for the bytes 0x80 to 0x9F (Latin-1 has control codes there).
const CP1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// `bytes` as text in `charset` (any case): UTF-8 and US-ASCII, ISO-8859-1 and Windows-1252
/// decoded; any other read as UTF-8, a bad sequence replaced.
pub fn charset_text(bytes: &[u8], charset: &str) -> String {
    match charset
        .trim()
        .trim_matches('"')
        .to_ascii_lowercase()
        .as_str()
    {
        "iso-8859-1" | "latin1" | "iso8859-1" | "l1" => bytes.iter().map(|&b| b as char).collect(),
        "windows-1252" | "cp1252" | "iso-8859-15" => bytes
            .iter()
            .map(|&b| match b {
                0x80..=0x9f => CP1252[usize::from(b - 0x80)],
                _ => b as char,
            })
            .collect(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// A header's value with its encoded words decoded (RFC 2047): `=?charset?B?…?=` and
/// `=?charset?Q?…?=`; the whitespace between two encoded words dropped, as the RFC says.
pub fn header_words(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    let mut after_word = false;
    while let Some(start) = rest.find("=?") {
        let (before, from) = rest.split_at(start);
        match encoded_word(from) {
            Some((text, used)) => {
                if !(after_word && before.trim().is_empty()) {
                    out.push_str(before);
                }
                out.push_str(&text);
                rest = &from[used..];
                after_word = true;
            }
            None => {
                out.push_str(before);
                out.push_str("=?");
                rest = &from[2..];
                after_word = false;
            }
        }
    }
    out.push_str(rest);
    out
}

/// One encoded word at the start of `text`: its decoded text and how many bytes it took.
fn encoded_word(text: &str) -> Option<(String, usize)> {
    let inner = text.strip_prefix("=?")?;
    let (charset, inner) = inner.split_once('?')?;
    let (encoding, inner) = inner.split_once('?')?;
    let end = inner.find("?=")?;
    let data = &inner[..end];
    if data.contains(' ') || charset.is_empty() || charset.contains(' ') {
        return None;
    }
    let used = 2 + charset.len() + 1 + encoding.len() + 1 + end + 2;
    // A language after `*` (RFC 2231) is dropped.
    let charset = charset.split('*').next().unwrap_or(charset);
    let bytes = match encoding {
        "B" | "b" => base64(data.as_bytes()),
        "Q" | "q" => quoted_printable(data.as_bytes(), true),
        _ => return None,
    };
    Some((charset_text(&bytes, charset), used))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_reads_both_alphabets_with_or_without_padding() {
        assert_eq!(base64(b"SGVsbG8sIHdvcmxkIQ=="), b"Hello, world!");
        assert_eq!(base64(b"SGVs\r\nbG8"), b"Hello");
        // `>>>` and `???` use the two characters the alphabets write differently.
        assert_eq!(base64(b"Pj4-"), b">>>");
        assert_eq!(base64(b"Pj4+"), b">>>");
        assert_eq!(base64(b"Pz8_"), b"???");
    }

    #[test]
    fn quoted_printable_joins_soft_breaks_and_decodes_bytes() {
        assert_eq!(
            quoted_printable(b"caf=C3=A9 =\r\nau lait", false),
            "café au lait".as_bytes()
        );
        assert_eq!(quoted_printable(b"a_b=ZZ", true), b"a b=ZZ");
        assert_eq!(quoted_printable(b"end=", false), b"end=");
    }

    #[test]
    fn charsets_decode_latin1_and_cp1252() {
        assert_eq!(
            charset_text(&[0x63, 0x61, 0x66, 0xe9], "ISO-8859-1"),
            "café"
        );
        assert_eq!(
            charset_text(&[0x80, 0x20, 0x93, 0x94], "windows-1252"),
            "€ “”"
        );
        assert_eq!(charset_text(b"ok", "\"UTF-8\""), "ok");
    }

    #[test]
    fn encoded_words_are_decoded_and_joined() {
        assert_eq!(
            header_words("=?UTF-8?B?Q2Fmw6k=?= =?utf-8?Q?_au_lait?="),
            "Café au lait"
        );
        assert_eq!(
            header_words("Re: =?iso-8859-1?q?caf=E9?= ok"),
            "Re: café ok"
        );
        assert_eq!(header_words("plain =? not a word"), "plain =? not a word");
        assert_eq!(header_words("=?x?Z?abc?= tail"), "=?x?Z?abc?= tail");
    }
}
