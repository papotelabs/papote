//! The block a template leaves open, for an error the person can act on (wiki: Prepared
//! conversations, mockup 3b): MiniJinja says only that the input ended, so the tags are read
//! here and the innermost block still open is named, with the line it opens on and its end tag.
//! The caller names it only once the template parses with that end tag added: a guess the
//! engine does not confirm is never shown.

/// A block left open: its tag as written, the line it opens on (from 1) and the end tag that
/// closes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Unclosed {
    pub tag: String,
    pub line: usize,
    pub end: String,
}

/// Longest tag quoted in the message; a longer one is cut.
const MAX_TAG_CHARS: usize = 80;

/// The keywords that open a block closed by `end<keyword>`.
const BLOCKS: [&str; 9] = [
    "if",
    "for",
    "macro",
    "call",
    "filter",
    "with",
    "block",
    "autoescape",
    "raw",
];

/// The innermost block `template` leaves open, when the tags say so plainly; `None` when every
/// block is closed or the tags do not nest (an end tag that closes another block).
pub(super) fn unclosed(template: &str) -> Option<Unclosed> {
    let mut open: Vec<(String, usize, usize)> = Vec::new();
    let mut at = 0;
    while let Some(found) = template[at..].find('{') {
        let start = at + found;
        let rest = &template[start..];
        let closing = if rest.starts_with("{%") {
            "%}"
        } else if rest.starts_with("{#") {
            "#}"
        } else if rest.starts_with("{{") {
            "}}"
        } else {
            at = start + 1;
            continue;
        };
        let end = start + 2 + rest[2..].find(closing)? + 2;
        at = end;
        if closing != "%}" {
            continue;
        }
        let inner = template[start + 2..end - 2]
            .trim_start_matches(['-', '+'])
            .trim_end_matches(['-', '+'])
            .trim();
        let keyword = inner.split_whitespace().next().unwrap_or_default();
        if let Some(closed) = keyword.strip_prefix("end") {
            match open.pop() {
                Some((name, _, _)) if name == closed => {}
                _ => return None,
            }
        } else if BLOCKS.contains(&keyword) || (keyword == "set" && !inner.contains('=')) {
            open.push((keyword.to_owned(), start, end));
            if keyword == "raw" {
                let Some(after) = end_of_raw(template, end) else {
                    break;
                };
                open.pop();
                at = after;
            }
        }
    }
    let (name, start, end) = open.pop()?;
    Some(Unclosed {
        tag: quoted(&template[start..end]),
        line: 1 + template[..start].matches('\n').count(),
        end: format!("{{% end{name} %}}"),
    })
}

/// Where the `{% endraw %}` after `from` ends; `None` when there is none (the raw block is then
/// the one left open).
fn end_of_raw(template: &str, from: usize) -> Option<usize> {
    let mut at = from;
    while let Some(found) = template[at..].find("{%") {
        let start = at + found;
        let end = start + 2 + template[start + 2..].find("%}")? + 2;
        let inner = template[start + 2..end - 2]
            .trim_start_matches(['-', '+'])
            .trim_end_matches(['-', '+'])
            .trim();
        if inner == "endraw" {
            return Some(end);
        }
        at = end;
    }
    None
}

/// The tag on one line, cut past [`MAX_TAG_CHARS`] characters.
fn quoted(tag: &str) -> String {
    let one_line = tag.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= MAX_TAG_CHARS {
        return one_line;
    }
    let cut: String = one_line.chars().take(MAX_TAG_CHARS - 1).collect();
    format!("{cut}…")
}
