//! `shell.link`: the core resolves the links of a message or page through the plugins that own
//! their schemes (wiki: Core slot handlers, `shell.link`), and relays their `linksChanged`.
//!
//! The shell sends one batch (`link.resolve`, at most [`MAX_LINKS`]); the core groups the links
//! by owner (the first plugin **added** to the workspace whose manifest opens the scheme), calls
//! each owner's `handler` once with `{ workspace, links }`, all owners at once, and answers one
//! [`LinkResult`] per link, **in the order asked**. What a plugin answers is data, checked here:
//! a route outside the owner's own tabs, a malformed target or a missing title turns that link
//! into `unavailable`, with why; a whole call that fails, or answers the wrong number of
//! results, makes every link of its batch `unavailable`. A link nobody added owns is
//! `no-owner`, naming the plugins found that would open it.
//!
//! The core resolves no scheme itself: `file:` is the Files plugin's, and with no Files added a
//! `file:` link is `no-owner` like any other.

use super::added::Found;
use super::link_route::check_route;
use super::manifest::Manifest;
use super::names::PluginId;
use super::refusal::PluginRef;
use super::slots::{LinkEntry, RESERVED_SCHEMES};
use super::{PluginError, PluginHost};
use crate::card_text::first_hidden_in_line;
use crate::ids::WorkspaceSlug;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use ts_rs::TS;

/// Most links one `link.resolve` takes; the shell splits a longer list. Each owner's batch is
/// then at most this too.
pub const MAX_LINKS: usize = 200;

/// Longest link text, in bytes; a longer one is `invalid` without asking anyone.
pub const MAX_LINK_LEN: usize = 2048;

/// Longest `title` kept from a plugin's answer, in characters; longer is cut.
const MAX_TITLE: usize = 200;

/// Longest error `message` kept from a plugin's answer, in characters; longer is cut.
const MAX_MESSAGE: usize = 500;

/// Longest `target.selector` or `target.heading` of a plugin's answer, in characters; a longer
/// one refuses the answer.
const MAX_TARGET: usize = 512;

/// Why a link did not resolve. The first four are the plugin's (wiki: Core slot handlers,
/// error codes); an unknown code from a plugin reads as `unavailable`. `no-owner` is the
/// core's: no plugin added to the workspace opens the scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum LinkErrorCode {
    /// The target is gone.
    NotFound,
    /// It exists but may not be opened (a `file:` path outside the grant).
    Forbidden,
    /// Malformed for its scheme, or no scheme at all.
    Invalid,
    /// Cannot tell now: the owner failed, timed out, or answered something the core refused.
    Unavailable,
    /// No plugin added to the workspace opens this scheme.
    NoOwner,
}

/// What to ring after navigating, as the owner says. Exactly one form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum LinkTarget {
    /// A CSS selector in the owner's view.
    Selector {
        /// The selector.
        selector: String,
    },
    /// A line or a range of lines, `16` or `16-17`.
    Lines {
        /// `<from>` or `<from>-<to>`, 1-based.
        lines: String,
    },
    /// A heading's anchor.
    Heading {
        /// The anchor.
        heading: String,
    },
}

/// A link that resolved: where to go and how to draw its chip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResolvedLink {
    /// The plugin that resolved it (the scheme's owner), so the shell can drop its cached
    /// entries when it is removed or sends `link.changed`.
    pub plugin: String,
    /// An address under one of the owner's tabs, `/w/<ws>/<tab>[/<path>][?<query>]`; the core
    /// checked that it stays there.
    pub route: String,
    /// What to ring once there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub target: Option<LinkTarget>,
    /// Text of the link chip, at most 200 characters.
    pub title: String,
    /// A Lucide name; absent: the shell's default for a link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub icon: Option<String>,
}

/// A link that did not resolve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LinkFailure {
    /// Why.
    pub error: LinkErrorCode,
    /// For the person: the owner's words, or the core's when it refused the answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message: Option<String>,
    /// The owner asked; absent for `no-owner` and for a link with no valid scheme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plugin: Option<String>,
    /// For `no-owner`: the scheme, for the tooltip `No plugin handles <scheme>:`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub scheme: Option<String>,
    /// For `no-owner`: the plugins found but not added here whose manifest opens the scheme,
    /// for the tooltip naming the missing plugin; empty otherwise.
    #[serde(default)]
    pub offered_by: Vec<PluginRef>,
}

/// One link's answer: resolved, or why not. The shell tells them apart by `error`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum LinkResult {
    /// Resolved.
    Resolved(ResolvedLink),
    /// Not resolved.
    Failed(LinkFailure),
}

impl LinkResult {
    fn failed(error: LinkErrorCode, message: impl Into<String>, plugin: Option<&str>) -> Self {
        LinkResult::Failed(LinkFailure {
            error,
            message: Some(message.into()),
            plugin: plugin.map(str::to_owned),
            scheme: None,
            offered_by: Vec::new(),
        })
    }
}

/// The scheme of `link`, or why it has none the core can route.
pub(super) fn scheme_of(link: &str) -> Result<&str, String> {
    if link.len() > MAX_LINK_LEN {
        return Err(format!("a link is at most {MAX_LINK_LEN} bytes"));
    }
    if link.chars().any(char::is_control) {
        return Err("a link may not hold control characters".into());
    }
    let Some((scheme, _)) = link.split_once(':') else {
        return Err("a link starts with its scheme, as in file:".into());
    };
    let mut chars = scheme.chars();
    let ok = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '+' | '-' | '.'));
    if !ok {
        return Err(format!("{scheme:?} is not a scheme"));
    }
    if RESERVED_SCHEMES.contains(&scheme) {
        return Err(format!("{scheme}: links are never a plugin's to open"));
    }
    Ok(scheme)
}

/// The owners of a workspace's schemes: for each scheme, the first plugin added that opens it,
/// with its manifest and its `shell.link` entry.
fn owners<'a>(
    added: &[PluginId],
    found: &'a Found,
) -> BTreeMap<&'a str, (&'a Manifest, &'a LinkEntry)> {
    let mut owners = BTreeMap::new();
    for id in added {
        let Some(manifest) = found.get(id.as_str()) else {
            continue;
        };
        for entry in &manifest.contribute.links {
            owners
                .entry(entry.scheme.as_str())
                .or_insert((manifest, entry));
        }
    }
    owners
}

/// The plugins found, not added, that open `scheme`.
fn offered_by(scheme: &str, added: &[PluginId], found: &Found) -> Vec<PluginRef> {
    found
        .valid
        .iter()
        .filter(|m| !added.contains(&m.id))
        .filter(|m| m.contribute.links.iter().any(|l| l.scheme == scheme))
        .map(|m| PluginRef {
            id: m.id.to_string(),
            name: Some(m.name.clone()),
        })
        .collect()
}

/// One handler's share of the batch (an owner opening two schemes may name two handlers): the
/// owner's manifest, the handler, and the links with their place in the answer.
struct Batch<'a> {
    manifest: &'a Manifest,
    handler: &'a str,
    links: Vec<(usize, String)>,
}

/// Resolves `links` in `workspace`, whose added plugins are `added` (in the order added) among
/// those `found`. Answers one result per link, in order. The caller checks the cap and the
/// workspace. `base` is the working folder of the conversation that wrote the links, relative
/// to the workspace folder (`/`-separated): given to each owner as `base`, absent when the
/// conversation works in the workspace folder or the links are outside a conversation.
pub async fn resolve(
    host: &dyn PluginHost,
    workspace: &WorkspaceSlug,
    added: &[PluginId],
    found: &Found,
    links: Vec<String>,
    base: Option<&str>,
) -> Vec<LinkResult> {
    let owners = owners(added, found);
    let mut results: Vec<Option<LinkResult>> = vec![None; links.len()];
    let mut batches: BTreeMap<(&str, &str), Batch<'_>> = BTreeMap::new();
    for (index, link) in links.into_iter().enumerate() {
        let scheme = match scheme_of(&link) {
            Ok(s) => s,
            Err(why) => {
                results[index] = Some(LinkResult::failed(LinkErrorCode::Invalid, why, None));
                continue;
            }
        };
        let Some((manifest, entry)) = owners.get(scheme).copied() else {
            results[index] = Some(LinkResult::Failed(LinkFailure {
                error: LinkErrorCode::NoOwner,
                message: None,
                plugin: None,
                scheme: Some(scheme.to_owned()),
                offered_by: offered_by(scheme, added, found),
            }));
            continue;
        };
        batches
            .entry((manifest.id.as_str(), entry.handler.as_str()))
            .or_insert_with(|| Batch {
                manifest,
                handler: entry.handler.as_str(),
                links: Vec::new(),
            })
            .links
            .push((index, link));
    }
    let calls = batches
        .into_values()
        .map(|batch| call_owner(host, workspace, batch, base));
    for answers in futures_util::future::join_all(calls).await {
        for (index, result) in answers {
            results[index] = Some(result);
        }
    }
    results
        .into_iter()
        .map(|r| {
            r.unwrap_or_else(|| {
                LinkResult::failed(LinkErrorCode::Unavailable, "not resolved", None)
            })
        })
        .collect()
}

/// Calls one owner with its batch and checks each answer.
async fn call_owner(
    host: &dyn PluginHost,
    workspace: &WorkspaceSlug,
    batch: Batch<'_>,
    base: Option<&str>,
) -> Vec<(usize, LinkResult)> {
    let plugin = batch.manifest.id.as_str();
    let texts: Vec<&str> = batch.links.iter().map(|(_, l)| l.as_str()).collect();
    let mut params = json!({ "workspace": workspace, "links": texts });
    if let Some(base) = base {
        params["base"] = json!(base);
    }
    let answer = host
        .call_handler(workspace, plugin, batch.handler, params)
        .await;
    let items = match answer
        .map_err(|e| e.to_string())
        .and_then(|v| results_of(v, texts.len()))
    {
        Ok(items) => items,
        Err(why) => {
            let fail = || LinkResult::failed(LinkErrorCode::Unavailable, why.clone(), Some(plugin));
            return batch.links.iter().map(|(i, _)| (*i, fail())).collect();
        }
    };
    let tabs = tab_segments(batch.manifest);
    batch
        .links
        .iter()
        .zip(items)
        .map(|((index, _), item)| (*index, check_item(item, plugin, workspace, &tabs)))
        .collect()
}

/// The `results` list of an answer, if it has exactly `n`.
fn results_of(answer: Value, n: usize) -> Result<Vec<Value>, String> {
    let protocol = |why: String| PluginError::Protocol(why).to_string();
    match answer {
        Value::Object(mut answer) => match answer.remove("results") {
            Some(Value::Array(items)) if items.len() == n => Ok(items),
            Some(Value::Array(items)) => {
                Err(protocol(format!("{} results for {n} links", items.len())))
            }
            _ => Err(protocol("the answer has no `results` list".into())),
        },
        _ => Err(protocol("the answer is not an object".into())),
    }
}

/// The address segments of a plugin's tabs, as the shell writes them (the tab id, lowercase).
fn tab_segments(manifest: &Manifest) -> Vec<String> {
    manifest
        .contribute
        .tabs
        .iter()
        .map(|t| t.id.to_lowercase())
        .collect()
}

/// One item of an owner's answer, checked.
fn check_item(item: Value, plugin: &str, workspace: &WorkspaceSlug, tabs: &[String]) -> LinkResult {
    match read_item(item, plugin, workspace, tabs) {
        Ok(result) => result,
        Err(why) => LinkResult::failed(
            LinkErrorCode::Unavailable,
            format!("{plugin} answered a link Papote cannot open: {why}"),
            Some(plugin),
        ),
    }
}

/// The wire shape of one item, before it is checked.
#[derive(Deserialize)]
struct Item {
    route: Option<String>,
    target: Option<LinkTarget>,
    title: Option<String>,
    icon: Option<String>,
    error: Option<String>,
    message: Option<String>,
}

fn read_item(
    item: Value,
    plugin: &str,
    workspace: &WorkspaceSlug,
    tabs: &[String],
) -> Result<LinkResult, String> {
    let item: Item = serde_json::from_value(item).map_err(|e| format!("{e}"))?;
    if let Some(code) = item.error {
        let error = match code.as_str() {
            "not-found" => LinkErrorCode::NotFound,
            "forbidden" => LinkErrorCode::Forbidden,
            "invalid" => LinkErrorCode::Invalid,
            _ => LinkErrorCode::Unavailable,
        };
        if let Some(message) = &item.message {
            check_shown("message", message)?;
        }
        return Ok(LinkResult::Failed(LinkFailure {
            error,
            message: item.message.map(|m| cut(&m, MAX_MESSAGE)),
            plugin: Some(plugin.to_owned()),
            scheme: None,
            offered_by: Vec::new(),
        }));
    }
    let route = item.route.ok_or("no `route`")?;
    check_route(&route, workspace, tabs)?;
    let title = item.title.ok_or("no `title`")?;
    if title.trim().is_empty() {
        return Err("an empty `title`".into());
    }
    check_shown("title", &title)?;
    if let Some(target) = &item.target {
        check_target(target)?;
    }
    if let Some(icon) = &item.icon {
        check_lucide(icon)?;
    }
    Ok(LinkResult::Resolved(ResolvedLink {
        plugin: plugin.to_owned(),
        route,
        target: item.target,
        title: cut(&title, MAX_TITLE),
        icon: item.icon,
    }))
}

/// A line of the plugin's the person reads (a chip, a tooltip): no control, bidi or zero-width
/// character, which could make it read other than it is.
fn check_shown(field: &str, text: &str) -> Result<(), String> {
    match first_hidden_in_line(text) {
        Some(c) => Err(format!("`{field}` holds U+{:04X}", u32::from(c))),
        None => Ok(()),
    }
}

/// A selector or heading: not blank, at most [`MAX_TARGET`] characters, shown as is.
fn check_target_text(field: &str, text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err(format!("an empty `{field}`"));
    }
    if text.chars().count() > MAX_TARGET {
        return Err(format!("`{field}` is over {MAX_TARGET} characters"));
    }
    check_shown(field, text)
}

fn check_target(target: &LinkTarget) -> Result<(), String> {
    match target {
        LinkTarget::Selector { selector } => check_target_text("target.selector", selector),
        LinkTarget::Heading { heading } => check_target_text("target.heading", heading),
        LinkTarget::Lines { lines } => {
            let line = |s: &str| s.parse::<u32>().ok().filter(|n| *n >= 1);
            let ok = match lines.split_once('-') {
                Some((from, to)) => matches!((line(from), line(to)), (Some(a), Some(b)) if a <= b),
                None => line(lines).is_some(),
            };
            if ok {
                Ok(())
            } else {
                Err(format!(
                    "`target.lines` {lines:?} is not <from> or <from>-<to>"
                ))
            }
        }
    }
}

/// A result's icon is data: a Lucide name only, never a file of the plugin.
fn check_lucide(icon: &str) -> Result<(), String> {
    let ok = (1..=64).contains(&icon.len())
        && icon
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(format!("`icon` {icon:?} is not a Lucide name"))
    }
}

fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
