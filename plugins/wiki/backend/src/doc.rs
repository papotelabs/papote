//! The domain of a workspace's wiki: a [`Doc`] and the rules it keeps, and [`relink`], what a
//! rename does to the links pointing at the renamed doc. No IO: the store reads and writes the
//! files. The messages are worded in the wiki page (wiki: Wiki plugin ›
//! Errors).
//!
//! Two departures: the page's and the sources' limits are [`Limits`], settings checked when
//! writing and never when reading (wiki: Wiki plugin › Limits); and a rename carries
//! `[[Name#Heading]]` links too, keeping the heading (decided 5).

use std::fmt;

use serde::{Deserialize, Serialize};

/// Why the details of a doc were refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidDoc {
    /// A name that is empty once surrounding whitespace is removed.
    EmptyName,
    /// A name, description, folder or documentation longer than its limit.
    TooLong {
        /// Which part of the doc: `name`, `description`, `folder` or `documentation`.
        field: &'static str,
        limit: usize,
    },
    /// A source that breaks a rule of its kind: its place in the list (from 1), what it holds,
    /// shortened, and why.
    InvalidSource { number: usize, shown: String, reason: String },
    /// A folder with a `..` segment, which names no folder in particular.
    InvalidDir { dir: String },
    /// More sources than a doc may list.
    TooManySources { limit: usize },
}

impl fmt::Display for InvalidDoc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => f.write_str("doc name must not be empty"),
            Self::TooLong { field, limit } => write!(f, "a doc's {field} must be at most {limit} characters"),
            Self::InvalidSource { number, shown, reason } => write!(f, "source {number} ({shown}) is not valid: {reason}"),
            Self::InvalidDir { dir } => write!(f, "a doc's folder must be a path like backend/api, without .., got {dir:?}"),
            Self::TooManySources { limit } => write!(f, "a doc may list at most {limit} sources"),
        }
    }
}

impl std::error::Error for InvalidDoc {}

/// Where a doc's content comes from: a file of the workspace, a web page, or a piece of text
/// pasted in. Stored in the index as `{"kind": "file", "path": …}`, `{"kind": "url", "url": …,
/// "title": …}` or `{"kind": "text", "text": …}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Source {
    /// A path relative to the workspace folder.
    File { path: String },
    /// An http(s) URL, with the title to show for it; empty when it has none.
    Url {
        url: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        title: String,
    },
    /// A note, a quote or a requirement.
    Text { text: String },
}

impl Source {
    /// `kind` and the value, shortened, for an error to name the source by.
    fn shown(&self) -> String {
        let (kind, value) = match self {
            Self::File { path } => ("file", path),
            Self::Url { url, .. } => ("url", url),
            Self::Text { text } => ("text", text),
        };
        let mut chars = value.chars();
        let head: String = chars.by_ref().take(40).collect();
        let ellipsis = if chars.next().is_some() { "…" } else { "" };
        format!("{kind} {head:?}{ellipsis}")
    }

    /// The source checked and normalised: a file's path made `/`-separated, text and titles
    /// trimmed.
    fn checked(&self, number: usize) -> Result<Self, InvalidDoc> {
        let invalid = |reason: String| InvalidDoc::InvalidSource {
            number,
            shown: self.shown(),
            reason,
        };
        match self {
            Self::File { path } => normalise_path(path).map(|path| Self::File { path }).map_err(invalid),
            Self::Url { url, title } => {
                let url = url.trim();
                if url.chars().count() > Doc::MAX_URL_LENGTH {
                    return Err(invalid(format!("a URL must be at most {} characters", Doc::MAX_URL_LENGTH)));
                }
                if !is_web_url(url) {
                    return Err(invalid("a URL must start with http:// or https:// and name a host".to_owned()));
                }
                let title = title.trim();
                if title.chars().count() > Doc::MAX_SOURCE_TITLE_LENGTH {
                    return Err(invalid(format!("a title must be at most {} characters", Doc::MAX_SOURCE_TITLE_LENGTH)));
                }
                Ok(Self::Url {
                    url: url.to_owned(),
                    title: title.to_owned(),
                })
            }
            Self::Text { text } => {
                let text = text.trim();
                if text.is_empty() {
                    return Err(invalid("a text must not be empty".to_owned()));
                }
                if text.chars().count() > Doc::MAX_SOURCE_TEXT_LENGTH {
                    return Err(invalid(format!("a text must be at most {} characters", Doc::MAX_SOURCE_TEXT_LENGTH)));
                }
                Ok(Self::Text { text: text.to_owned() })
            }
        }
    }
}

/// Whether `url` is an http or https URL with a host and no whitespace: all a link needs to open.
fn is_web_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")) else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !host.is_empty() && !host.starts_with(['@', ':']) && !url.contains(char::is_whitespace)
}

/// Stable identifier for a [`Doc`]. A doc is renamed freely, so it is known by an id of its own
/// rather than by its name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DocId(String);

impl DocId {
    /// Wraps an identifier as given: this type guarantees provenance, not content.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DocId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The two limits that are settings (`maxPageChars`, `maxSources`), checked when a doc is
/// written. The other limits are part of the format, and fixed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Longest page, in characters.
    pub page_chars: usize,
    /// Most sources one doc lists.
    pub sources: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            page_chars: Doc::MAX_DOCUMENTATION_LENGTH,
            sources: Doc::MAX_SOURCES,
        }
    }
}

impl Limits {
    /// No limit: what is read is never refused for its size, so lowering a setting cannot make the
    /// wiki unreadable.
    pub const READ: Self = Self {
        page_chars: usize::MAX,
        sources: usize::MAX,
    };

    /// These limits, raised to what `doc` already holds: an edit is refused only when it would make
    /// a doc that is over a lowered limit larger still.
    pub fn allowing(self, doc: &Doc) -> Self {
        Self {
            page_chars: self.page_chars.max(doc.documentation.chars().count()),
            sources: self.sources.max(doc.sources.len()),
        }
    }
}

/// What a doc says about itself, before it has been checked: the input to [`Doc::try_new`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocDetails {
    /// What the doc is called; trimmed, it must not be empty.
    pub name: String,
    /// What it covers, in a sentence or two; may be empty.
    pub description: String,
    /// The folder it is filed in, like `backend/api`; empty for the top level.
    pub dir: String,
    /// Where it comes from: files, web pages and pasted text, in the order given.
    pub sources: Vec<Source>,
    /// The page, in Markdown; may be empty.
    pub documentation: String,
}

/// One page of a workspace's wiki: a name and short description, the folder it is filed in, its
/// sources, and the page itself in Markdown, which links to other docs by name, as `[[Doc name]]`.
///
/// Invariants: the name is trimmed, non-empty and at most [`Doc::MAX_NAME_LENGTH`] characters; the
/// description and documentation are trimmed and within their limits; the folder is normalised
/// (`/`-separated, no empty, `.` or `..` segment) and possibly empty; every source is valid for its
/// kind, and none is listed twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    id: DocId,
    name: String,
    description: String,
    dir: String,
    sources: Vec<Source>,
    documentation: String,
}

impl Doc {
    /// Longest name, in characters: a name is a label, not a paragraph.
    pub const MAX_NAME_LENGTH: usize = 200;
    /// Longest description, in characters.
    pub const MAX_DESCRIPTION_LENGTH: usize = 10_000;
    /// Most sources one doc lists, by default (`maxSources`).
    pub const MAX_SOURCES: usize = 500;
    /// Longest file path, in characters.
    pub const MAX_FILE_PATH_LENGTH: usize = 1_000;
    /// Longest URL, in characters.
    pub const MAX_URL_LENGTH: usize = 2_000;
    /// Longest title of a URL source, in characters.
    pub const MAX_SOURCE_TITLE_LENGTH: usize = 200;
    /// Longest text source, in characters: a note or a quote, not a document (that is the page).
    pub const MAX_SOURCE_TEXT_LENGTH: usize = 4_000;
    /// Longest folder, in characters.
    pub const MAX_DIR_LENGTH: usize = 500;
    /// Longest documentation, in characters, by default (`maxPageChars`).
    pub const MAX_DOCUMENTATION_LENGTH: usize = 200_000;

    /// Checks `details` against `limits` and binds them to `id`. Editing a doc is the same call
    /// with the id it already has.
    pub fn try_new(id: DocId, details: DocDetails, limits: Limits) -> Result<Self, InvalidDoc> {
        let name = details.name.trim();
        if name.is_empty() {
            return Err(InvalidDoc::EmptyName);
        }
        if name.chars().count() > Self::MAX_NAME_LENGTH {
            return Err(InvalidDoc::TooLong {
                field: "name",
                limit: Self::MAX_NAME_LENGTH,
            });
        }
        let description = details.description.trim();
        if description.chars().count() > Self::MAX_DESCRIPTION_LENGTH {
            return Err(InvalidDoc::TooLong {
                field: "description",
                limit: Self::MAX_DESCRIPTION_LENGTH,
            });
        }
        let dir = normalise_dir(&details.dir)?;
        let documentation = details.documentation.trim();
        if documentation.chars().count() > limits.page_chars {
            return Err(InvalidDoc::TooLong {
                field: "documentation",
                limit: limits.page_chars,
            });
        }
        let mut sources: Vec<Source> = Vec::new();
        for (index, raw) in details.sources.iter().enumerate() {
            let source = raw.checked(index + 1)?;
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
        if sources.len() > limits.sources {
            return Err(InvalidDoc::TooManySources { limit: limits.sources });
        }
        Ok(Self {
            id,
            name: name.to_owned(),
            description: description.to_owned(),
            dir,
            sources,
            documentation: documentation.to_owned(),
        })
    }

    pub fn id(&self) -> &DocId {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn dir(&self) -> &str {
        &self.dir
    }

    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    pub fn documentation(&self) -> &str {
        &self.documentation
    }

    /// The details this doc was made from, to change some and keep the rest.
    pub fn details(&self) -> DocDetails {
        DocDetails {
            name: self.name.clone(),
            description: self.description.clone(),
            dir: self.dir.clone(),
            sources: self.sources.clone(),
            documentation: self.documentation.clone(),
        }
    }
}

/// Whether `a` and `b` name the same page as a link matches them: ignoring case and surrounding
/// space.
pub fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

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
            (None, Some(opening)) => {
                fence = Some(opening);
                relinked.push_str(line);
            }
            (Some((open, length)), Some((close, run))) if open == close && run >= length => {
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
/// backticks or tildes) as its character and length.
fn fence_marker(line: &str) -> Option<(char, usize)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let rest = &line[indent..];
    let fence = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let run = rest.chars().take_while(|c| *c == fence).count();
    (indent <= 3 && run >= 3).then_some((fence, run))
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

/// Normalises a folder: `\` read as `/`, leading, trailing, empty and `.` segments dropped. A
/// folder is a name to file docs under, not a place on disk, so `/backend` is `backend`; but `..`
/// is refused, as a name for "up" that would file the doc nowhere in particular.
pub fn normalise_dir(raw: &str) -> Result<String, InvalidDoc> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > Doc::MAX_DIR_LENGTH {
        return Err(InvalidDoc::TooLong {
            field: "folder",
            limit: Doc::MAX_DIR_LENGTH,
        });
    }
    let slashed = trimmed.replace('\\', "/");
    let segments = clean_segments(slashed.split('/').map(str::trim)).ok_or_else(|| InvalidDoc::InvalidDir { dir: raw.to_owned() })?;
    Ok(segments.join("/"))
}

/// The segments of a path that mean something: empty and `.` ones dropped. `None` when one is
/// `..`, which a path in the workspace never has.
pub(crate) fn clean_segments<'a>(segments: impl Iterator<Item = &'a str>) -> Option<Vec<&'a str>> {
    let mut kept = Vec::new();
    for segment in segments {
        match segment {
            "" | "." => {}
            ".." => return None,
            segment => kept.push(segment),
        }
    }
    Some(kept)
}

/// Normalises a path given relative to the workspace: `\` read as `/`, `.` and empty segments
/// dropped. A path that is absolute, names a drive, or climbs with `..` is refused rather than
/// fixed: it points outside the workspace, and quietly rewriting it would point somewhere else.
fn normalise_path(raw: &str) -> Result<String, String> {
    let invalid = || "a file must be a path inside the project, like src/main.rs".to_owned();
    let trimmed = raw.trim();
    if trimmed.chars().count() > Doc::MAX_FILE_PATH_LENGTH {
        return Err(format!("a file path must be at most {} characters", Doc::MAX_FILE_PATH_LENGTH));
    }
    let slashed = trimmed.replace('\\', "/");
    let names_a_drive = slashed.chars().nth(1) == Some(':');
    if slashed.starts_with('/') || names_a_drive {
        return Err(invalid());
    }
    let segments = clean_segments(slashed.split('/')).ok_or_else(invalid)?;
    if segments.is_empty() {
        return Err(invalid());
    }
    Ok(segments.join("/"))
}
