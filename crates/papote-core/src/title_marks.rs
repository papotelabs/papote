//! A conversation's title without Markdown marks: a title is shown as plain text, so the `**`
//! a model wraps its answer in, or the `# ` a first message opens with, would show as is.
//!
//! **What goes.** Paired emphasis (`**x**`, `*x*`, `__x__`, `_x_`), by CommonMark's flanking
//! rules, simplified; a backtick code span's backticks (`` `x` ``); a leading heading's `#`s
//! (`# x`, up to six). The words stay.
//!
//! **What stays.** What is not markup: `snake_case` and `__init__.py` (an underscore inside a
//! word, or a closing mark glued to what follows: a file extension), `2 * 3`, `*.rs` and an
//! unpaired asterisk (no mark to pair with), `C#` (no heading but at the start). Escapes
//! (`\*`) are left as typed.
//!
//! **Who uses it.** What a model or an agent writes, and the first message's line: never a
//! title the person typed, which stays exactly as typed.

use crate::housekeeping::parse_title;

/// `text` without its Markdown marks, trimmed; empty when it held marks alone (`**`, `# `,
/// `` `` ``), so that the caller treats it as no title.
pub fn without_marks(text: &str) -> String {
    let text = without_heading(text.trim());
    let mut chars: Vec<Mark> = text
        .chars()
        .map(|c| Mark {
            c,
            code: false,
            gone: false,
        })
        .collect();
    code_spans(&mut chars);
    emphasis(&mut chars);
    let plain: String = chars.iter().filter(|m| !m.gone).map(|m| m.c).collect();
    let plain = plain.trim();
    if plain
        .chars()
        .all(|c| MARKS.contains(&c) || c.is_whitespace())
    {
        return String::new();
    }
    plain.to_owned()
}

/// A title an agent or a model wrote, its marks taken off ([`without_marks`]), then held to the
/// rules of `papote.rename` ([`parse_title`]). The error says which rule it breaks, prefixed
/// `invalid params: ` as `parse_title`'s.
pub fn plain_title(title: &str) -> Result<String, String> {
    parse_title(&serde_json::json!({ "title": without_marks(title) }))
}

/// The characters a title of marks alone is made of.
const MARKS: [char; 4] = ['*', '_', '`', '#'];

/// One character of the text, and what the passes found it to be.
struct Mark {
    c: char,
    /// Inside a code span: no emphasis there.
    code: bool,
    /// A mark taken off.
    gone: bool,
}

/// `text` without a leading ATX heading's `#`s and the spaces after them: 1 to 6 `#`, then a
/// space or the end.
fn without_heading(text: &str) -> &str {
    let hashes = text.chars().take_while(|&c| c == '#').count();
    if hashes == 0 || hashes > 6 {
        return text;
    }
    let rest = &text[hashes..];
    if rest.is_empty() || rest.starts_with([' ', '\t']) {
        rest.trim_start()
    } else {
        text
    }
}

/// Takes off the backticks of each code span (a run of backticks closed by the next run of the
/// same length), and the one space that pads both sides; marks its content as code.
fn code_spans(chars: &mut [Mark]) {
    let mut i = 0;
    while i < chars.len() {
        if chars[i].c != '`' || escaped(chars, i) {
            i += 1;
            continue;
        }
        let open = run_len(chars, i, '`');
        let Some(close) = closing_ticks(chars, i + open, open) else {
            i += open;
            continue;
        };
        for m in &mut chars[i..i + open] {
            m.gone = true;
        }
        for m in &mut chars[close..close + open] {
            m.gone = true;
        }
        let (start, end) = (i + open, close);
        for m in &mut chars[start..end] {
            m.code = true;
        }
        let padded = end > start + 1 && chars[start].c == ' ' && chars[end - 1].c == ' ';
        if padded {
            chars[start].gone = true;
            chars[end - 1].gone = true;
        }
        i = close + open;
    }
}

/// Where the run of exactly `len` backticks that closes a span opened before `from` starts.
fn closing_ticks(chars: &[Mark], from: usize, len: usize) -> Option<usize> {
    let mut j = from;
    while j < chars.len() {
        if chars[j].c == '`' {
            let run = run_len(chars, j, '`');
            if run == len {
                return Some(j);
            }
            j += run;
        } else {
            j += 1;
        }
    }
    None
}

/// How many `c` follow one another from `at`.
fn run_len(chars: &[Mark], at: usize, c: char) -> usize {
    chars[at..]
        .iter()
        .take_while(|m| m.c == c && !m.code)
        .count()
}

/// A run of `*` or `_` that may open or close emphasis, and how many of its marks are left to
/// pair.
struct Run {
    c: char,
    at: usize,
    len: usize,
    left: usize,
    opens: bool,
    closes: bool,
}

/// Takes off the marks of paired emphasis: each closing run pairs with the nearest opening run
/// of the same mark before it, as many marks as both have; the runs between can no longer pair.
fn emphasis(chars: &mut [Mark]) {
    let runs = delimiter_runs(chars);
    let mut openers: Vec<Run> = Vec::new();
    for mut run in runs {
        if run.closes {
            while run.left > 0 {
                let Some(k) = openers.iter().rposition(|o| o.c == run.c && o.left > 0) else {
                    break;
                };
                let n = openers[k].left.min(run.left);
                let opener = &mut openers[k];
                // The opener's innermost marks (its last), the closer's innermost (its first).
                let from = opener.at + opener.left - n;
                for m in &mut chars[from..from + n] {
                    m.gone = true;
                }
                let used = run.len - run.left;
                for m in &mut chars[run.at + used..run.at + used + n] {
                    m.gone = true;
                }
                opener.left -= n;
                run.left -= n;
                openers.truncate(k + 1);
            }
        }
        if run.opens && run.left > 0 {
            openers.push(run);
        }
    }
}

/// The runs of `*` and `_` outside code spans, each with whether it may open or close.
fn delimiter_runs(chars: &[Mark]) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i].c;
        if chars[i].code || (c != '*' && c != '_') || escaped(chars, i) {
            i += 1;
            continue;
        }
        let len = run_len(chars, i, c);
        let before = neighbour(chars, i.checked_sub(1));
        let after = neighbour(chars, Some(i + len));
        let left = flanks(before, after);
        let right = flanks(after, before);
        // A mark glued to a word through a punctuation mark (`__init__.py`) is not markup.
        let glued_after = glued(chars, i + len);
        let glued_before = i.checked_sub(1).is_some_and(|b| glued_back(chars, b));
        let (opens, closes) = if c == '*' {
            (left, right)
        } else {
            (
                left && (!right || is_punct(before)),
                right && (!left || is_punct(after)),
            )
        };
        runs.push(Run {
            c,
            at: i,
            len,
            left: len,
            opens: opens && !glued_before,
            closes: closes && !glued_after,
        });
        i += len;
    }
    runs
}

/// Whether the mark at `at` follows a backslash outside a code span: it is literal.
fn escaped(chars: &[Mark], at: usize) -> bool {
    at.checked_sub(1)
        .and_then(|b| chars.get(b))
        .is_some_and(|m| m.c == '\\' && !m.code)
}

/// The character at `at`, `None` past either end.
fn neighbour(chars: &[Mark], at: Option<usize>) -> Option<char> {
    at.and_then(|a| chars.get(a)).map(|m| m.c)
}

/// Whether a run with `inner` on its inner side and `outer` on its outer side flanks the
/// text inside: `inner` is not a space, and it is no punctuation unless `outer` is a space or
/// punctuation (CommonMark's left- and right-flanking, seen from either side).
fn flanks(outer: Option<char>, inner: Option<char>) -> bool {
    match inner {
        None => false,
        Some(c) if c.is_whitespace() => false,
        Some(c) if is_punct(Some(c)) => {
            outer.is_none_or(|o| o.is_whitespace() || is_punct(Some(o)))
        }
        Some(_) => true,
    }
}

/// Whether `c` is punctuation or a symbol, as CommonMark counts them for flanking.
fn is_punct(c: Option<char>) -> bool {
    c.is_some_and(|c| !c.is_alphanumeric() && !c.is_whitespace())
}

/// The marks that join the parts of a file name or a path: a mark of emphasis glued to a word
/// through one of them is part of the name.
const JOINERS: [char; 3] = ['.', '/', '\\'];

/// Whether a joiner at `at` is followed by a letter or a digit: the word goes on after a run.
fn glued(chars: &[Mark], at: usize) -> bool {
    let joiner = neighbour(chars, Some(at)).is_some_and(|c| JOINERS.contains(&c));
    joiner && neighbour(chars, Some(at + 1)).is_some_and(char::is_alphanumeric)
}

/// Whether a joiner at `at` follows a letter or a digit: the word began before a run.
fn glued_back(chars: &[Mark], at: usize) -> bool {
    let joiner = neighbour(chars, Some(at)).is_some_and(|c| JOINERS.contains(&c));
    joiner && neighbour(chars, at.checked_sub(1)).is_some_and(char::is_alphanumeric)
}

#[cfg(test)]
#[path = "title_marks_tests.rs"]
mod tests;
