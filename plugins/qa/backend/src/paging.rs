//! Tool answers held under what the core keeps of a plugin tool's answer (30,000 characters,
//! `MAX_TOOL_CONTENT_CHARS` in crates/papote-core/src/plugin/mcp.rs; past it the middle is cut):
//! a list goes in pages ([`crate::batch_read`]), a long text in parts ([`text_part`]). A tool's
//! answer is its value as compact JSON (`ToolResult::json`), so sizes are counted on that.

use serde_json::{Value, json};

/// The most characters of a page or a part's answer: well under the core's 30,000.
pub const PAGE: usize = 20_000;

/// The characters `value` takes as the compact JSON a tool answers.
pub fn json_len(value: &Value) -> usize {
    value.to_string().chars().count()
}

/// A short version of `text`, 16 hex digits of its FNV-1a hash: the same text gives the same
/// version, so a text read in parts and edited between two of them shows it by another one.
pub fn version(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// The characters `c` takes inside a JSON string, as serde_json writes it.
fn escaped_len(c: char) -> usize {
    match c {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        c if (c as u32) < 0x20 => 6,
        _ => 1,
    }
}

/// The part of `text` from character `from` that `shape` holds within [`PAGE`]: `shape(part,
/// next)` is the answer around it (`next` the character after it, or null at the end). The
/// part is cut on character boundaries, at least one character long; parts joined give `text`
/// back exactly.
pub fn text_part(
    text: &str,
    from: usize,
    shape: impl Fn(&str, Value) -> Value,
) -> Result<Value, String> {
    let length = text.chars().count();
    if from > length || (from == length && length > 0) {
        return Err(format!(
            "from {from} is past the end: the text has {length} characters (from 0 to {})",
            length.saturating_sub(1)
        ));
    }
    // The answer around an empty part, `next` at its widest.
    let room = PAGE.saturating_sub(json_len(&shape("", json!(length))));
    let start = text
        .char_indices()
        .nth(from)
        .map_or(text.len(), |(at, _)| at);
    let (mut end, mut used, mut taken) = (start, 0, 0);
    for (at, c) in text[start..].char_indices() {
        let cost = escaped_len(c);
        if taken > 0 && used + cost > room {
            break;
        }
        used += cost;
        taken += 1;
        end = start + at + c.len_utf8();
    }
    let next = if from + taken < length {
        json!(from + taken)
    } else {
        Value::Null
    };
    let answer = shape(&text[start..end], next);
    if json_len(&answer) > PAGE {
        return Err(format!(
            "A part of this text would not fit an answer of {PAGE} characters."
        ));
    }
    Ok(answer)
}

#[cfg(test)]
#[path = "paging_tests.rs"]
mod tests;
