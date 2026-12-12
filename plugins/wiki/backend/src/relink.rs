//! What a rename does to the links pointing at the renamed doc: [`relink`] (wiki: Wiki plugin ›
//! A rename carries the links along). Pure, no IO. Code is left as written: a fenced block runs to
//! a bare fence of the same character at least as long, and an inline code span to the next run
//! of as many backticks.

/// `documentation` with every `[[Doc name]]` link to the doc named `from` turned into a link to
/// `to`: what a rename does to the links pointing at the renamed doc.
///
/// A link matches as the Wiki tab resolves it: by name, ignoring case and the spaces inside the
/// brackets. What follows the name from a `#` (a heading) or a `|` (a label) is kept. Code is left
/// as written (fenced blocks and inline code spans), since `[[...]]` there is an example, not a link.
pub fn relink(documentation: &str, from: &str, to: &str) -> String {
    let from = from.trim().to_lowercase();
    let mut relinked = String::with_capacity(documentation.len());
    // The fence that opened the code block we are in: its character and length.
    let mut fence: Option<(char, usize)> = None;
    for line in documentation.split_inclusive('\n') {
        let marker = fence_marker(line);
        match (fence, marker) {
            (None, Some((c, run, _))) => {
                fence = Some((c, run));
                relinked.push_str(line);
            }
            // A closing fence carries no info string: "```rust" inside a block is its text.
            (Some((open, length)), Some((close, run, bare))) if open == close && run >= length && bare => {
                fence = None;
                relinked.push_str(line);
            }
            (Some(_), _) => relinked.push_str(line),
            (None, None) => relink_line(line, &from, to, &mut relinked),
        }
    }
    relinked
}

/// The fence a line opens or closes a code block with (up to three spaces, then three or more
/// backticks or tildes) as its character and length, and whether nothing but blanks follows the
/// run (only such a line closes a block).
fn fence_marker(line: &str) -> Option<(char, usize, bool)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let rest = &line[indent..];
    let fence = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let run = rest.chars().take_while(|c| *c == fence).count();
    // The fence characters are ASCII: `run` characters are `run` bytes.
    let bare = rest[run..].trim().is_empty();
    (indent <= 3 && run >= 3).then_some((fence, run, bare))
}

/// One line outside a code block, relinked into `out`. `from` is lowercased and trimmed.
fn relink_line(line: &str, from: &str, to: &str, out: &mut String) {
    let mut rest = line;
    while let Some(start) = rest.find(['`', '[']) {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        if rest.starts_with('`') {
            // An inline code span runs to the next run of as many backticks; without one, the
            // backticks are plain text.
            let run = rest.chars().take_while(|c| *c == '`').count();
            let end = closing_ticks(&rest[run..], run).map_or(run, |close| run + close);
            out.push_str(&rest[..end]);
            rest = &rest[end..];
        } else if let Some((suffix, after)) = link_to(rest, from) {
            out.push_str("[[");
            out.push_str(to);
            out.push_str(suffix);
            out.push_str("]]");
            rest = after;
        } else {
            out.push_str(&rest[..1]);
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
}

/// When `text` starts with a `[[…]]` link to the page `from` (lowercased and trimmed): what
/// follows the name inside the brackets (`#Heading`, `|label`, or nothing), and the text after
/// the link.
fn link_to<'a>(text: &'a str, from: &str) -> Option<(&'a str, &'a str)> {
    let inner = text.strip_prefix("[[")?;
    // The first bracket or line end ends the search: a target holds none, so a long run of `[` is
    // not read to its end from each of them.
    let close = inner.find(['[', ']', '\n'])?;
    if !inner[close..].starts_with("]]") {
        return None;
    }
    let target = &inner[..close];
    let (name, suffix) = target.split_at(target.find(['#', '|']).unwrap_or(close));
    (name.trim().to_lowercase() == from).then(|| (suffix, &inner[close + 2..]))
}

/// Where the run of exactly `length` backticks that closes a code span ends in `text`, if there
/// is one: a run of another length neither closes it nor counts.
fn closing_ticks(text: &str, length: usize) -> Option<usize> {
    let mut offset = 0;
    while let Some(found) = text[offset..].find('`') {
        let at = offset + found;
        let run = text[at..].chars().take_while(|c| *c == '`').count();
        if run == length {
            return Some(at + run);
        }
        offset = at + run;
    }
    None
}
