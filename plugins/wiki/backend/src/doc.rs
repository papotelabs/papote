//! The domain of a workspace's wiki: a [`Doc`] and the rules it keeps, and [`relink`]
//! (`relink.rs`), what a rename does to the links pointing at the renamed doc. No IO: the store
//! reads and writes the files. The messages are worded in the wiki page (wiki: Wiki plugin ›
//! Errors).
//!
//! Two departures: the page's and the sources' limits are [`Limits`], settings checked when
//! writing and never when reading (wiki: Wiki plugin › Limits); and a rename carries
//! `[[Name#Heading]]` links too, keeping the heading (decided 5).

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};

pub(crate) use crate::relink::relink;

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
    /// A name holding a character a `[[link]]` reads as its end, its heading or its label.
    NameBreaksLinks { name: String },
}

impl fmt::Display for InvalidDoc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => f.write_str("doc name must not be empty"),
            Self::TooLong { field, limit } => write!(f, "a doc's {field} must be at most {limit} characters"),
            Self::InvalidSource { number, shown, reason } => write!(f, "source {number} ({shown}) is not valid: {reason}"),
            Self::InvalidDir { dir } => write!(
                f,
                "a doc's folder must be a relative path like backend/api, without .., a drive (C:) or a leading / or \\, got {dir:?}"
            ),
            Self::TooManySources { limit } => write!(f, "a doc may list at most {limit} sources"),
            Self::NameBreaksLinks { name } => write!(
                f,
                "a doc's name must not hold #, |, [, ] or a line break, which a [[link]] to it would read as its heading, its label or its end: got {name:?}"
            ),
        }
    }
}

impl std::error::Error for InvalidDoc {}

/// Where a doc's content comes from: a file of the workspace, a web page, or a piece of text
/// pasted in. Stored in the index as `{"kind": "file", "path": …}`, `{"kind": "url", "url": …,
/// "title": …}` or `{"kind": "text", "text": …}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
        // A set, so that a list of many sources (an index entry is read with no limit) stays linear.
        let mut sources: Vec<Source> = Vec::new();
        let mut listed = HashSet::new();
        for (index, raw) in details.sources.iter().enumerate() {
            let source = raw.checked(index + 1)?;
            if listed.insert(source.clone()) {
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

/// Refuses a name a `[[link]]` cannot name: one holding `#` or `|` (read as the start of a heading
/// or a label), `[` or `]` (the link's end), or a line break or other control character. Checked
/// when a name is written (a create, a rename, an adoption), not when the index is read, so an
/// existing page named so still lists.
pub(crate) fn check_link_name(name: &str) -> Result<(), InvalidDoc> {
    if name.chars().any(|c| matches!(c, '#' | '|' | '[' | ']') || c.is_control()) {
        return Err(InvalidDoc::NameBreaksLinks { name: name.to_owned() });
    }
    Ok(())
}

/// Whether `a` and `b` name the same page as a link matches them: ignoring case and surrounding
/// space.
pub fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Normalises a folder: `\` read as `/`, trailing, empty and `.` segments dropped. A folder is a
/// name to file docs under, not a place on disk: an absolute path, a UNC path and a drive are
/// refused, and so is `..`, a name for "up" that would file the doc nowhere in particular.
pub fn normalise_dir(raw: &str) -> Result<String, InvalidDoc> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > Doc::MAX_DIR_LENGTH {
        return Err(InvalidDoc::TooLong {
            field: "folder",
            limit: Doc::MAX_DIR_LENGTH,
        });
    }
    let invalid = || InvalidDoc::InvalidDir { dir: raw.to_owned() };
    let slashed = trimmed.replace('\\', "/");
    // An absolute path, a UNC one (`//server`) or a drive (`C:`) is a place on disk, not a folder.
    if slashed.starts_with('/') || slashed.chars().nth(1) == Some(':') {
        return Err(invalid());
    }
    let segments = clean_segments(slashed.split('/').map(str::trim)).ok_or_else(invalid)?;
    let normal = segments.join("/");
    // `./C:/x` passes the raw check above and only shows its drive once `./` is dropped: what is
    // stored, and read back by the next listing, is checked too.
    if normal.chars().nth(1) == Some(':') {
        return Err(invalid());
    }
    Ok(normal)
}

/// The folder of an index entry read from disk, when the strict [`normalise_dir`] refuses it (an
/// entry stored before drives were refused, `C:/x`): the same label made safe (`C/x`: the drive's
/// colon dropped, a leading `/` too), so the page stays listed and can be updated. `None` when
/// the folder reads as it is, or is refused for another reason (`..`, too long): that entry is
/// skipped as before.
pub(crate) fn migrated_dir(raw: &str) -> Option<String> {
    if normalise_dir(raw).is_ok() {
        return None;
    }
    let slashed = raw.trim().replace('\\', "/");
    let mut segments = clean_segments(slashed.split('/').map(str::trim))?
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if let Some(first) = segments.first_mut()
        && first.chars().nth(1) == Some(':')
    {
        first.remove(1);
    }
    normalise_dir(&segments.join("/")).ok()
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
