//! `papote.search_plugins`: the plugins the agent can offer the person, searched by what they
//! do, so a `papote.propose_plugin` call names a real id instead of a guess. Pure: the engine
//! hands it the plugins found (installed) and what the enabled sources offer
//! ([`crate::plugin::offers`]), and it writes the result the model reads.
//!
//! **What is listed:** every valid plugin found, and every plugin an enabled source offers in a
//! version that fits this Papote, one entry per id (a plugin both installed and offered is its
//! installed manifest, with the source that offers it). A plugin whose manifest says
//! `experimental` is left out while Settings › Experimental has experimental plugins off,
//! unless it is added, as `papote.propose_plugin` and the Marketplace hide it: its id is not
//! named, from the installed manifest or a source's card.
//!
//! **The query** is matched, case-insensitively and word by word, against the id, name,
//! description, keywords and category; a plugin matching more of its words comes first. No
//! query lists everything, by id.

use crate::instructions::{DESCRIPTION_MAX, one_line_within};
use crate::plugin::added::Found;
use crate::plugin::manifest::Manifest;
use crate::plugin::offers::OfferedPlugin;
use crate::plugin::plugin_text::mark_note_within;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Dotted name of the tool.
pub const SEARCH_PLUGINS: &str = "papote.search_plugins";

/// The tool's description for the model.
pub const SEARCH_PLUGINS_DESCRIPTION: &str = "Search the plugins you can propose to this \
workspace: those installed and those the person's marketplace sources offer. Give a query \
(words of what the plugin should do: files, git, browser…) or none to list them all. Each \
result has the exact id papote__propose_plugin takes, whether it is installed and whether it is \
already added. Search before proposing: never guess a plugin id.";

/// Longest `query`, in characters.
pub const QUERY_MAX: usize = 200;

/// Most plugins in one result; the others are counted, so a big marketplace cannot fill the
/// context.
pub const RESULTS_MAX: usize = 30;

/// Most characters of a plugin's name in a result.
const NAME_MAX: usize = 60;

/// The `inputSchema` of `papote.search_plugins`.
pub fn search_plugins_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "query": { "type": "string", "maxLength": QUERY_MAX,
                "description": "Words of what the plugin should do, or of its name. Leave it \
    out to list every plugin." }
        }
    })
}

/// The arguments of a `papote.search_plugins` call.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchArgs {
    /// The words to look for; `None` or blank lists everything.
    #[serde(default)]
    pub query: Option<String>,
}

/// Reads and checks the arguments. The error text goes to the model.
pub fn parse_search(input: &Value) -> Result<SearchArgs, String> {
    let args: SearchArgs =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    if args
        .query
        .as_ref()
        .is_some_and(|q| q.chars().count() > QUERY_MAX)
    {
        return Err(format!(
            "invalid params: query must be at most {QUERY_MAX} characters"
        ));
    }
    Ok(args)
}

/// One plugin of the result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginHit {
    /// Exactly what `papote.propose_plugin` takes.
    pub id: String,
    /// Its display name, on one line and bounded.
    pub name: String,
    /// Its one-line description, cut to [`DESCRIPTION_MAX`] characters and marked as the
    /// plugin's own words (a marketplace source's text reaches the model here), as the
    /// instructions mark it; empty when it has none.
    pub description: String,
    /// The version installed, else the version its source offers.
    pub version: String,
    /// The name of the source that offers it; `null` for a plugin installed from a folder or
    /// a file that no enabled source lists.
    pub source: Option<String>,
    /// A valid manifest of it is found (installed or in a local folder).
    pub installed: bool,
    /// It is added to this workspace.
    pub added: bool,
}

/// What a search reads.
#[derive(Debug, Clone, Copy)]
pub struct SearchInput<'a> {
    /// The plugins found.
    pub found: &'a Found,
    /// What the enabled sources offer.
    pub offered: &'a [OfferedPlugin],
    /// The ids of the plugins added to the workspace.
    pub added: &'a BTreeSet<String>,
    /// Settings › Experimental has experimental plugins on.
    pub experimental_plugins: bool,
}

/// A plugin and the text its query is matched against, lowercased.
struct Entry {
    hit: PluginHit,
    haystack: String,
}

/// The plugins matching `query`, best first, then by id (see the module).
pub fn search(input: &SearchInput<'_>, query: Option<&str>) -> Vec<PluginHit> {
    let words: Vec<String> = query
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    let mut scored: Vec<(usize, PluginHit)> = entries(input)
        .into_values()
        .filter_map(|e| {
            let score = words.iter().filter(|w| e.haystack.contains(*w)).count();
            (words.is_empty() || score > 0).then_some((score, e.hit))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    scored.into_iter().map(|(_, hit)| hit).collect()
}

/// Every plugin listable, by id.
fn entries(input: &SearchInput<'_>) -> BTreeMap<String, Entry> {
    let hidden: BTreeSet<&str> = input
        .found
        .valid
        .iter()
        .filter(|m| m.experimental && !input.experimental_plugins)
        .map(|m| m.id.as_str())
        .filter(|id| !input.added.contains(*id))
        .collect();
    let offer_of = |id: &str| input.offered.iter().find(|o| o.plugin.id.as_str() == id);
    let mut out = BTreeMap::new();
    for m in &input.found.valid {
        if hidden.contains(m.id.as_str()) {
            continue;
        }
        let offer = offer_of(m.id.as_str());
        out.insert(m.id.to_string(), installed_entry(m, offer, input.added));
    }
    for o in input.offered {
        let id = o.plugin.id.as_str();
        // Not addable from a source: too new or old for this Papote, or listed only because
        // installed from a source with a problem.
        let addable = o.plugin.compatible && !o.plugin.stale;
        let hidden_offer =
            o.plugin.card.experimental && !input.experimental_plugins && !input.added.contains(id);
        if out.contains_key(id) || hidden.contains(id) || hidden_offer || !addable {
            continue;
        }
        out.insert(id.to_owned(), offered_entry(o, input.added));
    }
    out
}

fn installed_entry(m: &Manifest, offer: Option<&OfferedPlugin>, added: &BTreeSet<String>) -> Entry {
    let mut text: Vec<&str> = vec![m.id.as_str(), &m.name, &m.description];
    text.extend(m.store.keywords.iter().map(String::as_str));
    text.extend(m.category.as_deref());
    if let Some(o) = offer {
        text.extend(o.plugin.card.keywords.iter().map(String::as_str));
        text.extend(o.plugin.card.category.as_deref());
    }
    Entry {
        haystack: text.join("\n").to_lowercase(),
        hit: PluginHit {
            id: m.id.to_string(),
            name: one_line_within(&m.name, NAME_MAX),
            description: mark_note_within(m.id.as_str(), &m.description, DESCRIPTION_MAX),
            version: m.version.clone(),
            source: offer.map(|o| o.source_name.clone()),
            installed: true,
            added: added.contains(m.id.as_str()),
        },
    }
}

fn offered_entry(o: &OfferedPlugin, added: &BTreeSet<String>) -> Entry {
    let card = &o.plugin.card;
    let id = o.plugin.id.as_str();
    let name = card.name.as_deref().filter(|n| !n.trim().is_empty());
    let description = card.description.as_deref().unwrap_or_default();
    let mut text: Vec<&str> = vec![id, name.unwrap_or(id), description];
    text.extend(card.keywords.iter().map(String::as_str));
    text.extend(card.category.as_deref());
    Entry {
        haystack: text.join("\n").to_lowercase(),
        hit: PluginHit {
            id: id.to_owned(),
            name: one_line_within(name.unwrap_or(id), NAME_MAX),
            description: mark_note_within(id, description, DESCRIPTION_MAX),
            version: o.plugin.version.clone(),
            source: Some(o.source_name.clone()),
            installed: false,
            added: added.contains(id),
        },
    }
}

/// The result text: the hits, at most [`RESULTS_MAX`] of them and the rest counted, and why
/// the sources could not be read (`unread`) when they could not: the installed plugins are
/// listed all the same.
///
/// # Errors
/// A sentence for the model when the hits cannot be written as JSON, rather than an empty
/// answer.
pub fn render(hits: &[PluginHit], unread: Option<&str>) -> Result<String, String> {
    let shown = &hits[..hits.len().min(RESULTS_MAX)];
    let mut out = json!({ "plugins": shown });
    if hits.len() > RESULTS_MAX {
        out["more"] = json!(hits.len() - RESULTS_MAX);
        out["moreNote"] = json!("Not listed: narrow the query to see them.");
    }
    if let Some(why) = unread {
        out["sourcesUnread"] = json!(format!(
            "the marketplace sources could not be read ({why}): only installed plugins are listed"
        ));
    }
    serde_json::to_string_pretty(&out)
        .map_err(|e| format!("the plugins found could not be written: {e}"))
}

#[cfg(test)]
#[path = "search_plugins_tests.rs"]
mod tests;
