//! Full-text search over the pages of one wiki: what the `search` handler, the Pages pane and the
//! Ctrl K provider answer from. A pure function of the stored docs. The most hits listed is the `searchMaxResults` setting instead of a constant (wiki: Wiki plugin
//! › Search).

use serde::Serialize;

use crate::doc::Source;
use crate::store::StoredDoc;

/// Most pages one search lists by default (`searchMaxResults`); `total` still counts them all, so
/// the tab can say there are more.
pub const MAX_HITS: usize = 50;

/// Characters of the page shown before and after the match in an excerpt.
const EXCERPT_CONTEXT: usize = 60;

/// What a search found in a page, best first: a name is what the person typed to find a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Field {
    Name,
    Description,
    Text,
    /// The title or address of a URL source, or a text source.
    Source,
}

/// One page that matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub id: String,
    pub name: String,
    pub dir: String,
    /// Where the query was found first, in the order name, description, text.
    pub field: Field,
    /// A line around the match, newlines folded to spaces: the description's or the text's, and
    /// the description's start when only the name matched.
    pub excerpt: String,
}

/// The answer to one search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Results {
    pub query: String,
    /// How many pages match, which may be more than `hits` lists.
    pub total: usize,
    pub hits: Vec<Hit>,
}

/// `text` as chars with case folded one char to one, so an index into the folded chars is an index
/// into the original: `to_lowercase` of a whole string may change its length.
fn folded(text: &str) -> Vec<char> {
    text.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()
}

/// The index of the first place `needle` occurs in `haystack`.
fn find(haystack: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|window| window == needle)
}

/// The text around the match at `at`, `length` chars long, on one line without its Markdown marks,
/// unless the match holds one: the words found are always shown.
fn excerpt(text: &str, at: usize, length: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let start = at.saturating_sub(EXCERPT_CONTEXT);
    let end = (at + length + EXCERPT_CONTEXT).min(chars.len());
    let part = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    let line = |text: String| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let (body, found) = (part(start, end), part(at, at + length));
    let body = if without_marks(&found) == line(found) {
        without_marks(&body)
    } else {
        line(body)
    };
    format!("{}{body}{}", if start > 0 { "…" } else { "" }, if end < chars.len() { "…" } else { "" })
}

/// `text` on one line without the Markdown marks a reader trips on: emphasis, code ticks, brackets,
/// table pipes, and the words that are only a heading's, a quote's, a list's or a rule's mark. Not a
/// parser: a link keeps its address, in brackets after its words.
fn without_marks(text: &str) -> String {
    text.replace("](", " (")
        .replace('|', " ")
        .replace(['*', '`', '[', ']'], "")
        .split_whitespace()
        .filter(|word| !word.chars().all(|c| matches!(c, '#' | '>' | '-' | ':' | '=')))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The pages whose name, description, text or sources (a URL's title and address, a text) hold
/// `query`, ignoring case: name matches first, then description, then text, then sources, each
/// group in listing order, at most `max_hits` of them. A blank query matches nothing.
pub fn search(docs: &[StoredDoc], query: &str, max_hits: usize) -> Results {
    let query = query.trim();
    let needle = folded(query);
    let mut found: Vec<(Field, Hit)> = Vec::new();
    for stored in docs {
        let doc = &stored.doc;
        // Files are not searched: a path says where a page's code is, not what it is about.
        let sources = doc.sources().iter().flat_map(|source| match source {
            Source::File { .. } => Vec::new(),
            Source::Url { url, title } => vec![title.as_str(), url.as_str()],
            Source::Text { text } => vec![text.as_str()],
        });
        let matches = [
            (Field::Name, doc.name()),
            (Field::Description, doc.description()),
            (Field::Text, doc.documentation()),
        ]
        .into_iter()
        .chain(sources.map(|text| (Field::Source, text)))
        .find_map(|(field, text)| find(&folded(text), &needle).map(|at| (field, text, at)));
        if let Some((field, text, at)) = matches {
            let shown = match field {
                Field::Name => excerpt(doc.description(), 0, 0),
                Field::Description | Field::Text | Field::Source => excerpt(text, at, needle.len()),
            };
            found.push((
                field,
                Hit {
                    id: doc.id().to_string(),
                    name: doc.name().to_owned(),
                    dir: doc.dir().to_owned(),
                    field,
                    excerpt: shown,
                },
            ));
        }
    }
    // Stable, so pages with the same rank stay in the listing's order.
    found.sort_by_key(|(field, _)| *field);
    let total = found.len();
    Results {
        query: query.to_owned(),
        total,
        hits: found.into_iter().take(max_hits).map(|(_, hit)| hit).collect(),
    }
}
