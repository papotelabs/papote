//! What the add card lists for a plugin besides its permissions block (wiki: Permissions and
//! approval levels › 3, Adding and updating): each item it requests, in words, with its size and
//! the checkbox the person ticks; and each tool with its size, which the plugin declares and the
//! person's Risk sizes table may override. Computed by the core, never read from a card.

use super::manifest::Manifest;
use crate::permission_items::account::words_with_scopes;
use crate::permission_items::{RiskSizes, Size};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One item a manifest requests, as the add card lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RequestView {
    /// The item, `kind:target` (`program:git`).
    pub item: String,
    /// What it lets the plugin do, in a sentence (`Runs `git` as you`).
    pub words: String,
    /// How much it gives away.
    pub size: Size,
    /// Whether it is a glob: it covers more than one thing.
    pub glob: bool,
    /// A program's version constraint (`>=2.40`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub version: Option<String>,
    /// Why the plugin asks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub why: Option<String>,
    /// Offered unticked, or ticked when the workspace already uses it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub optional: bool,
    /// For an account (`account:google`): the scopes the plugin asks, as the catalogue names
    /// them; `words` says each in plain words and `size` is the largest of theirs. Adding the
    /// plugin does not grant an account: the person picks one on the account's own card
    /// (design: Connected accounts › 5.3). Absent for any other item.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub scopes: Vec<String>,
}

impl RequestView {
    /// This request sized by `sizes`: the person's Risk sizes table, in place of the shipped one
    /// the core worked it out with.
    pub fn sized(mut self, sizes: &RiskSizes) -> Self {
        if let Ok(item) = crate::permission_items::Item::parse(&self.item) {
            self.size = sizes.size_of_account(&item, &self.scopes);
        }
        self
    }
}

/// The requests of a list sized by `sizes`.
pub fn sized_all(requests: Vec<RequestView>, sizes: &RiskSizes) -> Vec<RequestView> {
    requests.into_iter().map(|r| r.sized(sizes)).collect()
}

/// One tool of a manifest with its declared size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ToolView {
    /// Its bare name.
    pub name: String,
    /// Its size: what `tools.<name>.size` says, small when it says nothing.
    pub size: Size,
}

/// The items `m` requests, in order, each in words and sized by `sizes`.
pub fn requests_of(m: &Manifest, sizes: &RiskSizes) -> Vec<RequestView> {
    m.requests
        .iter()
        .map(|r| RequestView {
            item: r.item.to_string(),
            words: words_with_scopes(&r.item, &r.scopes),
            size: sizes.size_of_account(&r.item, &r.scopes),
            glob: r.item.is_glob(),
            version: r.version.clone(),
            why: r.why.clone(),
            optional: r.optional,
            scopes: r.scopes.clone(),
        })
        .collect()
}

/// The tools `m` lists, with the size it declares for each, in the order of the names, then
/// any tool it sizes without listing.
pub fn tools_of(m: &Manifest) -> Vec<ToolView> {
    let mut names: Vec<&String> = m.tools.iter().collect();
    names.extend(m.tool_sizes.keys().filter(|k| !m.tools.contains(k)));
    names
        .into_iter()
        .map(|name| ToolView {
            name: name.clone(),
            size: m.tool_sizes.get(name).copied().unwrap_or(Size::Small),
        })
        .collect()
}
