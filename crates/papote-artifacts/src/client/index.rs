//! The index of one source: its plugins and the versions it offers, read from its verified
//! targets (wiki: Updates and distribution › The index of a source). Kept as
//! `plugin-sources/<id>/index.json` after each successful check, for offline listing of what is
//! installed; a source with a problem offers nothing from it.
//!
//! **What a version is:** a target `plugins/<id>/<version>/<file>.zip` whose record is offered on
//! the source's channel (`beta` sees `stable` too; a yanked one never). One `.zip` per version
//! folder: a folder with two is ambiguous and left out. A record that does not read (an unknown
//! channel, a `yanked` that is not a boolean) leaves its target out, failing closed. Other files
//! (`logo.<ext>`, releases, server images) are not versions.
//!
//! **The card** is a preview, from the record's fields; a field that is not one line within the
//! manifest's limits is dropped, as the shell drops the store keys. A logo is kept only when it
//! names a target in the same version folder.

use crate::names::{TargetPath, check_plugin_id, parse_target};
use crate::record::{Card, Channel, Record};
use papote_core::plugin::mark;
use papote_core::plugin::names::{MAX_NAME, check_icon};
use papote_core::plugin::store_page::{MAX_KEYWORD, MAX_KEYWORDS, MAX_PUBLISHER_NAME, check_line};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tough::schema::Target;

/// The format of `index.json` this build writes and reads; another is ignored.
pub const INDEX_FORMAT: u32 = 1;
/// The file's name in a source's state folder.
pub const INDEX_FILE: &str = "index.json";
/// The longest description kept, in characters (the manifest sets none).
pub const MAX_DESCRIPTION: usize = 500;
/// The longest category kept, in characters (the manifest sets none).
pub const MAX_CATEGORY: usize = 64;
/// The longest icon kept, in characters (the manifest sets none).
pub const MAX_ICON: usize = 200;

/// One source's plugins as last verified.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceIndex {
    /// [`INDEX_FORMAT`].
    pub format: u32,
    /// When it was verified (RFC 3339).
    pub checked: String,
    /// The channel it was built for.
    pub channel: Channel,
    /// The fingerprint of the root the metadata verified against, after any rotation.
    pub root_fingerprint: String,
    /// For a folder: when its copy was made, read as the timestamp role's expiry less the
    /// week `papote-publish` signs it for (RFC 3339).
    #[serde(default)]
    pub made_on: Option<String>,
    /// Every plugin with an offered version, by id; also one whose versions are all yanked
    /// (no `versions`, a `yanked` list).
    pub plugins: BTreeMap<String, IndexedPlugin>,
}

/// One plugin of a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexedPlugin {
    /// The versions offered on the channel, newest first.
    pub versions: Vec<IndexedVersion>,
    /// The versions withdrawn (yanked): never offered, kept so an installed one can be told
    /// it was withdrawn.
    #[serde(default)]
    pub yanked: Vec<String>,
}

/// One offered version of a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexedVersion {
    /// Its semantic version.
    pub version: String,
    /// The channel it is published on.
    pub channel: Channel,
    /// The install zip.
    pub package: IndexedFile,
    /// The Papote versions it fits (a semver range), when it says.
    pub papote: Option<String>,
    /// When it was published (RFC 3339), when it says.
    pub published: Option<String>,
    /// A patch or security fix.
    pub security: bool,
    /// The card.
    pub card: IndexedCard,
    /// Its logo, when it has a valid one.
    pub logo: Option<IndexedFile>,
}

/// A target and what its signed metadata says of it, so it can be fetched and checked later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexedFile {
    /// The target name.
    pub target: String,
    /// Its length in bytes.
    pub length: u64,
    /// Its SHA-256, lowercase hex.
    pub sha256: String,
}

/// The card fields kept, each checked (see the module).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexedCard {
    /// The plugin's name.
    pub name: Option<String>,
    /// One line of description.
    pub description: Option<String>,
    /// Its catalogue category.
    pub category: Option<String>,
    /// Its publisher's name (never the badge, which is the source's).
    pub publisher: Option<String>,
    /// Its search keywords.
    pub keywords: Vec<String>,
    /// Its icon: a Lucide name or an `.svg` path. Absent in an index written before it existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Its mark (`{ colouring, pieces }`), checked by `mark::read`. Absent in an index written
    /// before it existed. Kept as JSON so the index stays `Eq`; the reader of the index turns it
    /// back into a `PluginMark`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<serde_json::Value>,
    /// Its manifest says experimental. Absent in an index written before it existed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub experimental: bool,
    /// Papote's team reviewed it, as the signed record says. Absent in an index written before it
    /// existed. Only the Papote catalogue's listing may show it (`papote-server`'s `remote_read`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reviewed: bool,
}

impl SourceIndex {
    /// How many plugins it offers: one kept only for its yanked versions is not counted.
    pub fn plugin_count(&self) -> usize {
        offered_count(&self.plugins)
    }
}

/// How many of `plugins` have a version on offer.
pub fn offered_count(plugins: &BTreeMap<String, IndexedPlugin>) -> usize {
    plugins.values().filter(|p| !p.versions.is_empty()).count()
}

/// A plugin's version folders: each version's packages (offered or yanked), with their records.
type Folders<'a> = BTreeMap<Version, Vec<(&'a str, &'a Target, Record)>>;

/// The plugins of `targets` offered on `channel` (see the module).
pub fn plugins_of(
    targets: &BTreeMap<String, Target>,
    channel: Channel,
) -> BTreeMap<String, IndexedPlugin> {
    let mut found: BTreeMap<String, Folders<'_>> = BTreeMap::new();
    for (name, target) in targets {
        let Some(TargetPath::Plugin { id, version, file }) = parse_target(name) else {
            continue;
        };
        if !file.to_ascii_lowercase().ends_with(".zip") || check_plugin_id(&id).is_err() {
            continue;
        }
        let Ok(Some(record)) = Record::read(&target.custom) else {
            continue;
        };
        if !papote_range_reads(target) {
            continue;
        }
        found
            .entry(id)
            .or_default()
            .entry(version)
            .or_default()
            .push((name.as_str(), target, record));
    }
    let mut plugins = BTreeMap::new();
    for (id, versions) in found {
        let plugin = indexed_plugin(versions, channel, targets);
        // A plugin whose every version is yanked stays, with no versions: its `yanked` list is
        // what tells an installed copy it was withdrawn.
        if !plugin.versions.is_empty() || !plugin.yanked.is_empty() {
            plugins.insert(id, plugin);
        }
    }
    plugins
}

/// One plugin's offered and yanked versions, newest first, from its version folders.
fn indexed_plugin(
    versions: Folders<'_>,
    channel: Channel,
    targets: &BTreeMap<String, Target>,
) -> IndexedPlugin {
    let mut plugin = IndexedPlugin {
        versions: Vec::new(),
        yanked: Vec::new(),
    };
    for (version, packages) in versions.into_iter().rev() {
        let [(name, target, record)] = packages.as_slice() else {
            continue;
        };
        if record.yanked {
            plugin.yanked.push(version.to_string());
        } else if record.offered_on(channel) {
            plugin
                .versions
                .push(indexed(name, target, record, &version, targets));
        }
    }
    plugin
}

/// Whether the target's `papote` range, when it has one, is a line of text an index may carry.
/// Fails closed, as `yanked` does: dropped, a range that does not read would list the version
/// as fitting every Papote, so the version is left out instead.
fn papote_range_reads(target: &Target) -> bool {
    match target.custom.get("papote") {
        None | Some(serde_json::Value::Null) => true,
        Some(serde_json::Value::String(range)) => check_line(range, MAX_RANGE_CHARS).is_ok(),
        Some(_) => false,
    }
}

/// The longest `papote` range an index carries.
const MAX_RANGE_CHARS: usize = 200;

fn indexed(
    name: &str,
    target: &Target,
    record: &Record,
    version: &Version,
    targets: &BTreeMap<String, Target>,
) -> IndexedVersion {
    let folder = name
        .rsplit_once('/')
        .map(|(dir, _)| dir)
        .unwrap_or_default();
    let logo = record
        .card
        .logo
        .as_deref()
        .filter(|logo| logo.rsplit_once('/').map(|(dir, _)| dir) == Some(folder))
        .and_then(|logo| targets.get(logo).map(|t| file(logo, t)));
    IndexedVersion {
        version: version.to_string(),
        channel: record.channel,
        package: file(name, target),
        papote: record.papote.clone(),
        published: record
            .published
            .clone()
            .filter(|p| p.parse::<jiff::Timestamp>().is_ok()),
        security: record.security,
        card: card(&record.card),
        logo,
    }
}

fn file(name: &str, target: &Target) -> IndexedFile {
    IndexedFile {
        target: name.to_owned(),
        length: target.length,
        sha256: hex(target.hashes.sha256.as_ref()),
    }
}

fn card(card: &Card) -> IndexedCard {
    let line =
        |text: &Option<String>, max: usize| text.clone().filter(|t| check_line(t, max).is_ok());
    IndexedCard {
        name: line(&card.name, MAX_NAME),
        description: line(&card.description, MAX_DESCRIPTION),
        category: line(&card.category, MAX_CATEGORY),
        publisher: line(&card.publisher, MAX_PUBLISHER_NAME),
        keywords: card
            .keywords
            .iter()
            .filter(|k| check_line(k, MAX_KEYWORD).is_ok())
            .take(MAX_KEYWORDS)
            .cloned()
            .collect(),
        icon: card
            .icon
            .clone()
            .filter(|i| check_line(i, MAX_ICON).is_ok() && check_icon(i).is_ok()),
        mark: card.mark.as_deref().and_then(checked_mark),
        experimental: card.experimental,
        reviewed: card.reviewed,
    }
}

/// The record's mark text re-checked with the manifest's rules and written back as JSON in its
/// canonical form; `None` for text that is not JSON or a mark that breaks a rule (a source is
/// never trusted).
fn checked_mark(text: &str) -> Option<serde_json::Value> {
    let mark = mark::read(serde_json::from_str(text).ok()?).ok()?;
    serde_json::to_value(mark).ok()
}

/// Lowercase hex of `bytes`.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
