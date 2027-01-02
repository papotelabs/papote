//! ollama.com's search page (`/search?q=…`) read as a list of models: Ollama publishes no search
//! API, so the page's HTML is read, as untrusted text, with limits, and may change. Each result is
//! a link `<a href="/library/<name>">` (the library's own) or `<a href="/<user>/<name>">` (a
//! community model) holding an `<h2>`; in it, a description (`<p>`), the update date (`title=
//! "Updated December 15, 2026"`), the downloads (`title="9,986,153 downloads"`) and short spans:
//! size tags (`8b`, `0.6b`, `e2b`) and capabilities (`tools`, `vision`). What cannot be read is
//! left out, never guessed. A page with none of it is "could not be read", told apart from a
//! search with no result (`data-result-count="0"`, or "No models found.").

use crate::names::is_part;
use crate::text::{clean, cut, decode, strip_tags};
use serde_json::{Value, json};

/// The most of the page read.
pub const MAX_PAGE: usize = 2 * 1024 * 1024;
/// The most results kept.
const MAX_RESULTS: usize = 50;
/// The most of one result read.
const MAX_BLOCK: usize = 24 * 1024;
/// The most size tags and capabilities kept of one result.
const MAX_SIZES: usize = 24;
const MAX_CAPABILITIES: usize = 8;
/// The longest description kept, in characters.
const MAX_DESCRIPTION: usize = 300;

/// One model of the results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// `qwen3`, or `user/model` for a community model.
    pub name: String,
    pub community: bool,
    pub description: Option<String>,
    /// Size tags, in the page's order: `0.6b`, `8b`.
    pub sizes: Vec<String>,
    pub capabilities: Vec<String>,
    pub downloads: Option<u64>,
    /// `2026-12-15`.
    pub updated: Option<String>,
}

impl Entry {
    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name, "community": self.community, "description": self.description,
            "sizes": self.sizes, "capabilities": self.capabilities,
            "downloads": self.downloads, "updated": self.updated,
        })
    }
}

/// The results, in the page's order; empty for a search that found none. An error when the page
/// is not one this plugin can read.
pub fn parse(page: &[u8]) -> Result<Vec<Entry>, String> {
    let page = String::from_utf8_lossy(&page[..page.len().min(MAX_PAGE)]);
    let count = attr_after(&page, "data-result-count=\"").and_then(|n| n.parse::<u64>().ok());
    let mut found = Vec::new();
    let mut at = 0;
    while found.len() < MAX_RESULTS {
        let Some(start) = page[at..].find("<a href=\"/").map(|i| at + i) else {
            break;
        };
        let href_start = start + "<a href=\"".len();
        let Some(href_len) = page[href_start..].find('"') else {
            break;
        };
        let href = &page[href_start..href_start + href_len];
        let rest = &page[href_start + href_len..];
        let end = rest.find("</a>").unwrap_or(rest.len()).min(MAX_BLOCK);
        let block = cut_at_char(rest, end);
        at = href_start + href_len + block.len();
        if let Some(entry) =
            entry(href, block).filter(|e| !found.iter().any(|f: &Entry| f.name == e.name))
        {
            found.push(entry);
        }
    }
    if found.is_empty() && count != Some(0) && !page.contains("No models found") {
        return Err("ollama.com answered a page this plugin could not read".into());
    }
    Ok(found)
}

/// One result from its link and what the link holds; none when it is not a model's.
fn entry(href: &str, block: &str) -> Option<Entry> {
    if !block.contains("<h2") {
        return None;
    }
    let path = href.strip_prefix('/')?;
    let (name, community) = match path.split('/').collect::<Vec<_>>().as_slice() {
        ["library", name] if is_part(name) => ((*name).to_owned(), false),
        [user, name] if is_part(user) && is_part(name) && *user != "library" => {
            (format!("{user}/{name}"), true)
        }
        _ => return None,
    };
    let after_title = block.find("</h2>").map_or(block, |i| &block[i..]);
    let (sizes, capabilities) = spans(after_title);
    Some(Entry {
        name,
        community,
        description: description(block),
        sizes,
        capabilities,
        downloads: downloads(block),
        updated: attr_after(block, "title=\"Updated ").and_then(|d| iso_date(&d)),
    })
}

/// The value of the attribute that starts with `prefix` (up to its closing quote), decoded.
fn attr_after(text: &str, prefix: &str) -> Option<String> {
    let start = text.find(prefix)? + prefix.len();
    let len = text[start..].find('"')?;
    Some(clean(&decode(&text[start..start + len])))
}

/// The first paragraph's text.
fn description(block: &str) -> Option<String> {
    let open = block.find("<p")?;
    let body = open + block[open..].find('>')? + 1;
    let len = block[body..].find("</p>")?;
    let text = clean(&decode(&strip_tags(&block[body..body + len])));
    (!text.is_empty()).then(|| cut(&text, MAX_DESCRIPTION))
}

/// `title="9,986,153 downloads"`: the count.
fn downloads(block: &str) -> Option<u64> {
    let end = block.find(" downloads\"")?;
    let start = block[..end].rfind("title=\"")? + "title=\"".len();
    let digits: String = block[start..end].chars().filter(|c| *c != ',').collect();
    digits.parse().ok()
}

/// The texts of the spans that hold only text and no `title`: size tags and capabilities.
fn spans(block: &str) -> (Vec<String>, Vec<String>) {
    let (mut sizes, mut capabilities) = (Vec::new(), Vec::new());
    let mut at = 0;
    while let Some(open) = block[at..].find("<span").map(|i| at + i) {
        let Some(tag_end) = block[open..].find('>').map(|i| open + i) else {
            break;
        };
        let Some(close) = block[tag_end..].find("</span>").map(|i| tag_end + i) else {
            break;
        };
        let opening = &block[open..tag_end];
        let inner = &block[tag_end + 1..close];
        at = tag_end + 1;
        if opening.contains("title=") || inner.contains('<') {
            continue;
        }
        let word = decode(inner).trim().to_owned();
        if is_size(&word) && sizes.len() < MAX_SIZES && !sizes.contains(&word) {
            sizes.push(word);
        } else if is_capability(&word)
            && capabilities.len() < MAX_CAPABILITIES
            && !capabilities.contains(&word)
        {
            capabilities.push(word);
        }
    }
    (sizes, capabilities)
}

/// `8b`, `0.6b`, `e2b`, `8x7b`, `270m`: lower case, a digit in it, a count's unit at its end.
fn is_size(word: &str) -> bool {
    (2..=12).contains(&word.len())
        && word
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.')
        && word.chars().any(|c| c.is_ascii_digit())
        && (word.ends_with('b') || word.ends_with('m'))
        && is_part(word)
}

/// `tools`, `vision`: one lower-case word.
fn is_capability(word: &str) -> bool {
    (2..=16).contains(&word.len()) && word.chars().all(|c| c.is_ascii_lowercase())
}

/// `December 15, 2026` as `2026-12-15`.
fn iso_date(text: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut words = text.split_whitespace();
    let name = words.next()?;
    let month = MONTHS.iter().position(|m| *m == name)? + 1;
    let day: u32 = words.next()?.trim_end_matches(',').parse().ok()?;
    let year: u32 = words.next()?.parse().ok()?;
    ((1..=31).contains(&day) && (1970..=9999).contains(&year))
        .then(|| format!("{year:04}-{month:02}-{day:02}"))
}

/// `text` up to byte `end`, moved back to a character's start.
fn cut_at_char(text: &str, mut end: usize) -> &str {
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
#[path = "catalogue_tests.rs"]
mod tests;
