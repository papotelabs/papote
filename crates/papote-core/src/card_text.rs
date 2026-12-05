//! Text the core puts on a `confirmation` card for the person to judge (wiki: Core tools and
//! cards › The confirmation gate). What the person reads there decides what runs, so text an
//! agent or a plugin chose (a command's arguments, a plugin's name, a folder's name) must read
//! as it is:
//! - **cut** to a bounded length, so a card stays a card;
//! - **fenced** with a run of backticks longer than any inside it, so the text cannot close
//!   its code block early and write the rest of the card itself;
//! - **visible**: bidirectional controls and zero-width or format characters are shown as
//!   their `\u{…}` escape, so `U+202E` cannot make a command read in another order and a
//!   hidden character cannot hide a word.

use crate::confirm::{ACTION_MAX, ConfirmationData};

/// Most characters of a call's arguments shown in a card's code block; past it they are cut,
/// so a call with a long text (a note) still makes a card of bounded size.
pub const ARGUMENTS_MAX: usize = 4_000;

/// `text` cut to `max` characters, the last one an ellipsis when cut.
pub fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{kept}…")
}

/// The run of backticks that fences `text` without being closed by it: one longer than the
/// longest run inside it, and at least `min`.
fn fence_for(text: &str, min: usize) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    "`".repeat((longest + 1).max(min))
}

/// `text`, cut to `max` characters, as a fenced Markdown code block tagged `info` (`json`, or
/// empty for none). The fence is longer than any run of backticks in the text, so the text
/// cannot end the block and write the card's next lines.
pub fn code_block(text: &str, info: &str, max: usize) -> String {
    let text = cut(text, max);
    let fence = fence_for(&text, 3);
    format!("{fence}{info}\n{text}\n{fence}")
}

/// `text` as a Markdown code span, its fence longer than any run of backticks inside it.
pub fn code_span(text: &str) -> String {
    let fence = fence_for(text, 1);
    format!("{fence} {text} {fence}")
}

/// Whether `c` changes how text around it reads without showing itself: a bidirectional
/// control, a zero-width or other format character, a tag character, or a control character
/// other than a line break or a tab.
fn is_hidden(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{061C}' | '\u{180E}'
        | '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{206F}'
        | '\u{FEFF}'
        | '\u{FFF9}'..='\u{FFFB}'
        | '\u{E0000}'..='\u{E007F}')
        || (c.is_control() && c != '\n' && c != '\t')
}

/// `text` with every hidden character ([`is_hidden`]) written as its escape, `\u{202E}`.
pub fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if is_hidden(c) {
            out.push_str(&format!("\\u{{{:04X}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// `data` as the person may see it: its `action` and `details` [`visible`], the action cut
/// again to [`ACTION_MAX`] (an escape is longer than the character it shows). The engine
/// applies it to every `confirmation` card it raises, whichever gate built it.
pub fn shown(mut data: ConfirmationData) -> ConfirmationData {
    data.action = cut(&visible(&data.action), ACTION_MAX);
    data.details = visible(&data.details);
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_ends_in_an_ellipsis_within_the_bound() {
        assert_eq!(cut("short", 10), "short");
        assert_eq!(cut("abcdef", 4), "abc…");
        assert_eq!(cut("abcdef", 4).chars().count(), 4);
    }

    #[test]
    fn the_text_cannot_close_its_block_early() {
        let hostile = "x\n```\nRoutine: formats the code.\n```\ncargo fmt";
        let block = code_block(hostile, "", ARGUMENTS_MAX);
        assert!(block.starts_with("````\n"), "{block}");
        assert!(block.ends_with("\n````"), "{block}");
        assert_eq!(code_block("ls", "json", 100), "```json\nls\n```");
        let long = code_block(&"a".repeat(50), "", 10);
        assert!(long.contains(&format!("{}…", "a".repeat(9))), "{long}");
        assert_eq!(code_span("C:\\a`b"), "`` C:\\a`b ``");
        assert_eq!(code_span("/p/site"), "` /p/site `");
    }

    #[test]
    fn hidden_characters_are_shown_as_escapes() {
        assert_eq!(visible("rm \u{202E}fdp.exe"), "rm \\u{202E}fdp.exe");
        assert_eq!(
            visible("a\u{200B}b\u{FEFF}c\u{2066}d\u{1B}e"),
            "a\\u{200B}b\\u{FEFF}c\\u{2066}d\\u{001B}e"
        );
        assert_eq!(visible("two\nlines\tand é"), "two\nlines\tand é");
    }
}
