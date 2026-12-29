//! The `wiki:` scheme's resolver (`shell.link`, handler `resolveLink`) and the Ctrl K provider
//! (`shell.search`, handler `search.palette`) (wiki: Wiki plugin › The `wiki:` scheme, › Search;
//! Core slot handlers). A link names a page by id or by name (id first, then the name ignoring
//! case and surrounding space), and maybe a heading after `#`; its route uses the page's id, so a
//! link resolved once survives a rename.

use serde_json::{Value, json};

pub use papote_plugin_support::percent::percent_decoded;

use crate::doc::{DocId, same_name};
use crate::search::{Field, Hit, search};
use crate::store::{DocError, Store, StoredDoc};

/// The tab's id, the first segment of every route the plugin answers.
const TAB: &str = "wiki";
const ICON: &str = "file-text";

/// `resolveLink { workspace, links }`: one result per link, in the order asked. Read without the
/// write lock, as Ctrl K is: links on screen must not fail as busy while an agent writes. Only
/// when an entry waits for its id is the listing written back first, under the lock; if another
/// writer holds it, the links resolve from the read, a page whose id is not kept yet routed by its
/// name.
pub(crate) fn resolve(store: &mut Store, params: &Value) -> Result<Value, DocError> {
    let workspace = params["workspace"].as_str().unwrap_or_default();
    let mut listing = store.peek()?;
    if listing.rewrite {
        match store.list() {
            Ok(docs) => {
                listing.docs = docs;
                listing.minted.clear();
            }
            Err(DocError::Busy | DocError::Changed(_)) => {}
            Err(error) => return Err(error),
        }
    }
    let results: Vec<Value> = links_of(params)
        .iter()
        .map(|link| resolve_one(&listing.docs, &listing.minted, workspace, link))
        .collect();
    Ok(json!({ "results": results }))
}

/// Every link `unavailable`: the workspace has no folder, so no wiki.
pub fn unavailable(params: &Value) -> Value {
    let results: Vec<Value> = links_of(params).iter().map(|_| json!({ "error": "unavailable" })).collect();
    json!({ "results": results })
}

fn links_of(params: &Value) -> Vec<Value> {
    params["links"].as_array().cloned().unwrap_or_default()
}

/// The page `reference` names: by id first, then by name.
pub fn find<'a>(docs: &'a [StoredDoc], reference: &str) -> Option<&'a StoredDoc> {
    docs.iter()
        .find(|stored| stored.doc.id().as_str() == reference)
        .or_else(|| docs.iter().find(|stored| same_name(stored.doc.name(), reference)))
}

fn resolve_one(docs: &[StoredDoc], minted: &[DocId], workspace: &str, link: &Value) -> Value {
    let Some(rest) = link.as_str().and_then(|link| link.strip_prefix("wiki:")) else {
        return json!({ "error": "invalid", "message": "Not a wiki: link." });
    };
    let (reference, heading) = match rest.split_once('#') {
        Some((reference, heading)) => (reference, Some(heading.trim()).filter(|heading| !heading.is_empty())),
        None => (rest, None),
    };
    let reference = reference.trim();
    if reference.is_empty() {
        return json!({ "error": "invalid", "message": "A wiki: link names a page." });
    }
    let found = find(docs, reference).or_else(|| {
        let decoded = percent_decoded(reference);
        (decoded != reference).then(|| find(docs, &decoded)).flatten()
    });
    let Some(stored) = found else {
        return json!({ "error": "not-found", "message": format!("No page called {reference}.") });
    };
    let doc = &stored.doc;
    // An id not kept yet would lead nowhere once the listing is written back: the name does.
    let reference = if minted.contains(doc.id()) { doc.name() } else { doc.id().as_str() };
    let mut route = format!("/w/{workspace}/{TAB}/{}", encoded(reference));
    let mut answer = json!({ "title": doc.name(), "icon": ICON });
    if let Some(heading) = heading {
        // The anchor the page's heading gets in the shell, which is what the tab looks for.
        let anchor = heading_slug(heading);
        route.push('/');
        route.push_str(&encoded(&anchor));
        answer["target"] = json!({ "heading": anchor });
        answer["title"] = json!(format!("{} › {heading}", doc.name()));
    }
    answer["route"] = json!(route);
    answer
}

/// A heading's anchor, as the shell makes it (`headingSlug` in `markdownLinks.ts`, first of its
/// text): trimmed and lowercased, everything but letters, marks, numbers, connector punctuation,
/// spaces and `-` dropped, each space a `-`, cut at 200 UTF-16 units. The same rule is in
/// `views/slug.ts` and the shell's `headingSlug`: keep the three in step.
pub fn heading_slug(text: &str) -> String {
    let mut slug = String::new();
    let mut units = 0;
    for c in text.trim().chars().flat_map(char::to_lowercase) {
        let kept = c.is_alphanumeric() || is_mark(c) || is_connector(c) || c == '-' || c == ' ';
        if !kept {
            continue;
        }
        units += c.len_utf16();
        if units > 200 {
            break;
        }
        slug.push(if c == ' ' { '-' } else { c });
    }
    slug
}

/// A combining mark (`\p{M}`): the blocks of them.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}')
}

/// Connector punctuation (`\p{Pc}`).
fn is_connector(c: char) -> bool {
    matches!(
        c,
        '_' | '\u{203F}' | '\u{2040}' | '\u{2054}' | '\u{FE33}' | '\u{FE34}' | '\u{FE4D}'..='\u{FE4F}' | '\u{FF3F}'
    )
}

/// `search.palette { workspace, query, seq, limit }`: the pages matching the query, for Ctrl K,
/// group *Wiki*, each opened through its `wiki:` link. At most `limit` of them (1 to 100, 8 when
/// not given) and never more than `max` (the `searchMaxResults` setting), the best first; `more`
/// counts the matching pages left out, so `results` and `more` add up to every page that matches.
/// A result's `detail` is the page's folder, then a line of what matched (the description's start
/// when the name matched), joined by ` · `.
pub fn palette(store: &mut Store, params: &Value, max: usize) -> Result<Value, DocError> {
    let seq = params["seq"].clone();
    let query = params["query"].as_str().unwrap_or_default();
    let limit = params["limit"].as_u64().map_or(8, |n| usize::try_from(n).unwrap_or(8)).clamp(1, 100).min(max);
    if query.trim().is_empty() {
        return Ok(json!({ "seq": seq, "results": [] }));
    }
    // No write lock: a keystroke during an agent's write must not get `busy`.
    let Some(docs) = store.peek_texts()? else {
        return Ok(json!({ "seq": seq, "results": [] }));
    };
    // Every hit, then the best `limit`: a name starting with the query must not be cut for one
    // that only holds it. `search` builds every hit before it cuts, so this reads no more.
    let found = search(&docs, query, usize::MAX);
    let start = query.trim().to_lowercase();
    let mut scored: Vec<(f64, &Hit)> = found.hits.iter().map(|hit| (score_of(hit, &start), hit)).collect();
    // Stable: pages of one score stay in the listing's order.
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.truncate(limit);
    let results: Vec<Value> = scored
        .iter()
        .map(|(score, hit)| {
            let mut result = json!({ "id": hit.id, "group": "Wiki", "title": hit.name, "icon": ICON, "target": format!("wiki:{}", hit.id), "score": score });
            let detail = [hit.dir.as_str(), hit.excerpt.as_str()]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            if !detail.is_empty() {
                result["detail"] = json!(detail);
            }
            result
        })
        .collect();
    Ok(json!({ "seq": seq, "results": results, "more": found.total.saturating_sub(results.len()) }))
}

/// A hit's rank among the Wiki's own results: where the query was found, a name that starts with
/// it (`start`, lowercased) first. Not a measure other providers share.
fn score_of(hit: &Hit, start: &str) -> f64 {
    match hit.field {
        Field::Name if hit.name.to_lowercase().starts_with(start) => 0.9,
        Field::Name => 0.8,
        Field::Description => 0.6,
        Field::Text => 0.5,
        Field::Source => 0.4,
    }
}

/// `text` percent-encoded for one segment of a route: all but letters, digits and `-._~`.
pub fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
