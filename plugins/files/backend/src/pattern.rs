//! A plain query that reads as a regular expression (wiki: Files plugin › files.search).
//!
//! An agent that writes `shiftKey|ctrlKey` and forgets `regex: true` searches that literal text,
//! finds nothing and concludes the thing is not there. The `search` tool's answer then says how
//! the query was read. A guess from the query's characters, used only when nothing matched: it
//! never changes what is searched.

use serde_json::{Value, json};

/// What the answer's `note` adds.
pub const SEARCHED_PLAIN: &str = "the query was searched as plain text: give regex: true to search it as a pattern";

/// Whether `query` holds what is usually a regex operator: an alternation (`a|b`), `.*` or `.+`,
/// a class or an escaped operator (`\b`, `\d`, `\s`, `\w`, `\.`, `\(`), `^` first or `$` last.
pub fn reads_as_pattern(query: &str) -> bool {
    let b = query.as_bytes();
    // A pipe with something on each side: not a closure's (`|x|`), `||`, a table's or a shell's.
    let side = |c: u8| c != b'|' && !c.is_ascii_whitespace();
    let alternation = b.windows(3).any(|w| w[1] == b'|' && side(w[0]) && side(w[2]));
    let escape = b.windows(2).any(|w| w[0] == b'\\' && br"bBdDsSwW.()[]{}|*+?^$".contains(&w[1]));
    let anchor = b.len() > 1 && (b[0] == b'^' || b[b.len() - 1] == b'$');
    alternation || escape || anchor || query.contains(".*") || query.contains(".+")
}

/// Adds [`SEARCHED_PLAIN`] to the `note` of a search's `answer` that found nothing, when `query`,
/// searched as plain text, reads as a pattern. The count is `total` for one file, `matches` for a
/// folder or a glob, `count` for names; an answer with none of them (a binary file) is left alone.
pub fn note_plain(answer: &mut Value, query: &str) {
    let nothing = ["total", "matches", "count"].iter().any(|k| answer[*k] == 0);
    if !nothing || !reads_as_pattern(query) {
        return;
    }
    answer["note"] = match answer["note"].as_str() {
        Some(note) if !note.is_empty() => json!(format!("{note}; {SEARCHED_PLAIN}")),
        _ => json!(SEARCHED_PLAIN),
    };
}
