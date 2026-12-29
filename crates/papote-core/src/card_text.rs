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

use crate::confirm::{ACTION_MAX, ConfirmationData, DETAILS_MAX};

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

/// `text` to read as written in Markdown prose (inside `**…**` too): every ASCII punctuation
/// character escaped with a backslash, as CommonMark allows, so a name cannot close the bold
/// around it, open a link or write HTML. For one line: a line break is kept as it is.
pub fn markdown_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Whether `c` changes how text around it reads without showing itself: a bidirectional
/// control, a zero-width or other format character, a tag character, or a control character
/// other than a line break or a tab.
pub(crate) fn is_hidden(c: char) -> bool {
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

/// The first character of `text` that cannot be in a line a plugin wrote for the person to
/// read (a name, a title, a heading): a hidden one ([`is_hidden`]), a line break or a tab.
pub(crate) fn first_hidden_in_line(text: &str) -> Option<char> {
    text.chars().find(|&c| c.is_control() || is_hidden(c))
}

/// Whether `text` can stand as one line the person reads, from an agent (a title, a workspace
/// name, a card's action): no line break, tab or hidden character ([`first_hidden_in_line`]),
/// so `"a\rb"` or a `U+202E` cannot make it read as something else in a list.
pub(crate) fn is_one_line(text: &str) -> bool {
    first_hidden_in_line(text).is_none()
}

/// Whether `c` shows as blank or as nothing on a card, though it is a letter, a symbol or a
/// selector: the Hangul and Braille fillers, and the variation selectors but U+FE0E and
/// U+FE0F, which only pick text or emoji style (`⚠️`) and stay as they are. A word hidden in
/// them, or a gap that looks like a separator, must not pass for plain text.
fn is_filler(c: char) -> bool {
    matches!(c,
        '\u{115F}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{FFA0}'
        | '\u{FE00}'..='\u{FE0D}'
        | '\u{E0100}'..='\u{E01EF}')
}

/// `text` with every hidden character ([`is_hidden`]) and every blank filler
/// ([`is_filler`]) written as its escape, `\u{202E}`.
pub fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if is_hidden(c) || is_filler(c) {
            out.push_str(&format!("\\u{{{:04X}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// `data` as the person may see it: its `action` and `details` [`visible`], then cut to
/// [`ACTION_MAX`] and [`DETAILS_MAX`] (an escape is longer than the character it shows), so no
/// card stored and published to every window is larger. A plugin's own fields (`target`,
/// `warnings`, `typeToConfirm`, the titles of `choices`) are made visible and cut to their
/// bounds too
/// ([`crate::plugin::confirm_ask`]). The engine applies it to every `confirmation` card it
/// raises, whichever gate built it.
pub fn shown(mut data: ConfirmationData) -> ConfirmationData {
    use crate::plugin::confirm_ask::{
        CHOICE_TITLE_MAX, CHOICES_MAX, TARGET_MAX, TYPE_TO_CONFIRM_MAX, WARNING_MAX, WARNINGS_MAX,
    };
    data.action = cut(&visible(&data.action), ACTION_MAX);
    data.details = cut(&visible(&data.details), DETAILS_MAX);
    data.target = data.target.map(|t| cut(&visible(&t), TARGET_MAX));
    data.warnings.truncate(WARNINGS_MAX);
    for warning in &mut data.warnings {
        *warning = cut(&visible(warning), WARNING_MAX);
    }
    // Checked visible when asked, so this changes nothing the person must type.
    data.type_to_confirm = data
        .type_to_confirm
        .map(|t| cut(&visible(&t), TYPE_TO_CONFIRM_MAX));
    data.choices.truncate(CHOICES_MAX);
    for choice in &mut data.choices {
        choice.title = cut(&visible(&choice.title), CHOICE_TITLE_MAX);
    }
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
    fn markdown_text_escapes_every_ascii_punctuation() {
        assert_eq!(markdown_text("Rust debugger"), "Rust debugger");
        assert_eq!(
            markdown_text("a**b [x](y) <i> `c` é"),
            "a\\*\\*b \\[x\\]\\(y\\) \\<i\\> \\`c\\` é"
        );
        assert_eq!(markdown_text("C:\\x"), "C\\:\\\\x");
    }

    #[test]
    fn hidden_characters_are_shown_as_escapes() {
        assert_eq!(visible("rm \u{202E}fdp.exe"), "rm \\u{202E}fdp.exe");
        assert_eq!(
            visible("a\u{200B}b\u{FEFF}c\u{2066}d\u{1B}e"),
            "a\\u{200B}b\\u{FEFF}c\\u{2066}d\\u{001B}e"
        );
        assert_eq!(visible("two\nlines\tand é"), "two\nlines\tand é");
        assert_eq!(
            visible("a\u{3164}b\u{2800}c\u{115F}\u{1160}d\u{FFA0}e\u{FE00}f\u{E0100}"),
            "a\\u{3164}b\\u{2800}c\\u{115F}\\u{1160}d\\u{FFA0}e\\u{FE00}f\\u{E0100}"
        );
        // The emoji and text style selectors show as the emoji they style.
        assert_eq!(
            visible("\u{26A0}\u{FE0F} \u{2764}\u{FE0E}"),
            "\u{26A0}\u{FE0F} \u{2764}\u{FE0E}"
        );
    }

    #[test]
    fn one_line_refuses_breaks_and_hidden_characters() {
        assert!(is_one_line("Fix the parser · é"));
        for bad in [
            "a\rb",
            "a\nb",
            "a\tb",
            "\u{202E}gnp.exe",
            "a\u{200B}b",
            "a\u{200E}b",
        ] {
            assert!(!is_one_line(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_cards_details_are_cut_to_their_bound() {
        use crate::confirm::{ConfirmSource, ConfirmWhy};
        let data = ConfirmationData::of(
            ConfirmSource::Agent,
            "Do it".into(),
            "x".repeat(5 * DETAILS_MAX),
            ConfirmWhy::HardToUndo,
        );
        assert_eq!(shown(data).details.chars().count(), DETAILS_MAX);
    }
}
