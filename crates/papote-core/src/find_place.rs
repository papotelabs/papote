//! `papote.find_place` (wiki: Show links, The catalogue tool): answers "where is the button to do
//! x" with ready `show:` links, so an agent never guesses a route or an element. Pure: the engine
//! hands it the places of the shell ([`crate::places`]) and of the plugins added to the
//! workspace ([`crate::find_place_plugins`]), and it ranks them and writes the result.
//!
//! **Ranking.** The query is cut into lower-case words of at least 2 characters. A word found as
//! a substring of the title counts 3, of the `where` 2, of the description 1; the scores of the
//! words add up. A place no word matched is dropped; ties go to a shell place before a plugin's,
//! then by id. Without a query, the places come in table order. At most [`RESULTS_MAX`].

use crate::ids::WorkspaceSlug;
use crate::places::shell_places;
use crate::plugin::plugin_text::mark_note_within;
use crate::plugin::tab_places::{PLACE_DESCRIPTION_MAX, PLACE_TITLE_MAX};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Dotted name of the tool.
pub const FIND_PLACE: &str = "papote.find_place";

/// The tool's description for the model.
pub const FIND_PLACE_DESCRIPTION: &str = "Find where something is in Papote's interface (a \
setting, a button, a page, a place in a plugin's tab) and get a ready link to it. Call it \
whenever the person asks where something is or how to get to it. Give `query`: a few words of \
what they want to do or find (\"approval levels\", \"add a script\", \"theme\"); without it, \
the first places are listed. Each result has `id`, `title`, `description`, `where` (the path \
the person would follow) and `link`, a show: link made for this workspace. Answer with the \
link written [Label](link), copied exactly, rather than describe the path in words alone: the \
person gets a button that opens the page and highlights the element. Never write a show: link this tool did not give, nor build or change \
one; when nothing matches, say so. A plugin's words come marked as its note.";

/// Longest `query`, in characters.
pub const QUERY_MAX: usize = 200;
/// Most words of a `query`.
pub const QUERY_WORDS_MAX: usize = 12;
/// Most places in one result; the others are counted in `more`.
pub const RESULTS_MAX: usize = 10;
/// Longest `where` of a plugin's place, in characters, once on one line.
pub const WHERE_MAX: usize = 120;

/// The `note` when a query matched nothing.
pub const NO_MATCH: &str = "No place matches. Say so; do not guess a link.";
/// The `note` when a query matched more places than are listed.
pub const NARROW: &str = "More places match than are listed: narrow the query to see them.";
/// The `note` when no query was given and more places exist than are listed.
pub const GIVE_A_QUERY: &str =
    "These are only the first places: give a query to find the one the person asked about.";

/// The `inputSchema` of `papote.find_place`.
pub fn find_place_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "query": { "type": "string", "maxLength": QUERY_MAX,
                "description": "What the person wants to do or find, in a few words (at most 12): \
    \"approval levels\", \"add a script\". Leave it out to list the first places." }
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    #[serde(default)]
    query: Option<String>,
}

/// What a call asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FindPlaceArgs {
    /// The query's lower-case words of at least 2 characters; empty: no query.
    pub words: Vec<String>,
}

/// Reads and checks a `papote.find_place` call. The error text goes to the model.
pub fn parse_find_place(input: &Value) -> Result<FindPlaceArgs, String> {
    let input = if input.is_null() {
        json!({})
    } else {
        input.clone()
    };
    let Input { query } =
        serde_json::from_value(input).map_err(|e| format!("invalid params: {e}"))?;
    let query = query.unwrap_or_default();
    if query.chars().count() > QUERY_MAX {
        return Err(format!(
            "invalid params: query must be at most {QUERY_MAX} characters"
        ));
    }
    if query.split_whitespace().count() > QUERY_WORDS_MAX {
        return Err(format!(
            "invalid params: query must be at most {QUERY_WORDS_MAX} words"
        ));
    }
    let words = query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 2)
        .map(str::to_owned)
        .collect();
    Ok(FindPlaceArgs { words })
}

/// One place a `show:` link opens, before it is ranked and written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// `shell.<page>.<anchor>`, `<plugin>.<anchor>` or `<plugin>.setting.<key>`.
    pub id: String,
    /// What it is called, as written by the shell's table or the plugin.
    pub title: String,
    /// What is in it; may be empty for a plugin's place.
    pub description: String,
    /// The breadcrumb the person reads.
    pub where_: String,
    /// The complete `show:` link for this workspace.
    pub link: String,
    /// The plugin whose words the title, description and `where` are; `None` for the shell's.
    pub plugin: Option<String>,
}

/// The shell's places offered in `workspace`, or outside any (`None`: only those whose route
/// needs no workspace), in table order.
pub fn shell_candidates(workspace: Option<&WorkspaceSlug>) -> Vec<Place> {
    shell_places()
        .iter()
        .filter_map(|p| {
            Some(Place {
                id: p.id.clone(),
                title: p.title.clone(),
                description: p.description.clone(),
                where_: p.where_.clone(),
                link: p.link(workspace)?,
                plugin: None,
            })
        })
        .collect()
}

/// How well `place` matches `words` (see the module).
pub fn score(place: &Place, words: &[String]) -> u32 {
    let title = place.title.to_lowercase();
    let where_ = place.where_.to_lowercase();
    let description = place.description.to_lowercase();
    words
        .iter()
        .map(|w| {
            3 * u32::from(title.contains(w.as_str()))
                + 2 * u32::from(where_.contains(w.as_str()))
                + u32::from(description.contains(w.as_str()))
        })
        .sum()
}

/// `places` ranked for `words`, every one of them: without words, as given; with words, those
/// matched, best first, a shell place before a plugin's on a tie, then by id.
pub fn rank(places: Vec<Place>, words: &[String]) -> Vec<Place> {
    if words.is_empty() {
        return places;
    }
    let mut scored: Vec<(u32, Place)> = places
        .into_iter()
        .map(|p| (score(&p, words), p))
        .filter(|(s, _)| *s > 0)
        .collect();
    scored.sort_by(|(sa, a), (sb, b)| {
        sb.cmp(sa)
            .then_with(|| a.plugin.is_some().cmp(&b.plugin.is_some()))
            .then_with(|| a.id.cmp(&b.id))
    });
    scored.into_iter().map(|(_, p)| p).collect()
}

#[derive(Serialize)]
struct Shown {
    id: String,
    title: String,
    description: String,
    #[serde(rename = "where")]
    where_: String,
    link: String,
}

/// A place as the model reads it: a plugin's words each on one line, cut and marked as its note.
fn shown(p: &Place) -> Shown {
    let (title, description, where_) = match &p.plugin {
        Some(plugin) => (
            mark_note_within(plugin, &p.title, PLACE_TITLE_MAX),
            mark_note_within(plugin, &p.description, PLACE_DESCRIPTION_MAX),
            mark_note_within(plugin, &p.where_, WHERE_MAX),
        ),
        None => (p.title.clone(), p.description.clone(), p.where_.clone()),
    };
    Shown {
        id: p.id.clone(),
        title,
        description,
        where_,
        link: p.link.clone(),
    }
}

/// The result: `{ places, more?, note? }`, the first [`RESULTS_MAX`] of `ranked` (as [`rank`]
/// gives them), `queried` saying whether the call had words.
pub fn render(ranked: &[Place], queried: bool) -> String {
    let places: Vec<Shown> = ranked.iter().take(RESULTS_MAX).map(shown).collect();
    let mut out = json!({ "places": places });
    let more = ranked.len().saturating_sub(RESULTS_MAX);
    if more > 0 {
        out["more"] = json!(more);
    }
    let note = match (ranked.is_empty(), more > 0, queried) {
        (true, _, _) => Some(NO_MATCH),
        (false, true, true) => Some(NARROW),
        (false, true, false) => Some(GIVE_A_QUERY),
        (false, false, _) => None,
    };
    if let Some(note) = note {
        out["note"] = json!(note);
    }
    serde_json::to_string_pretty(&out).unwrap_or_else(|_| NO_MATCH.to_owned())
}

#[cfg(test)]
#[path = "find_place_tests.rs"]
mod tests;
