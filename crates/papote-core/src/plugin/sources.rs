//! The saved sources of the Marketplace (wiki: Updates and distribution › Sources and the
//! remote catalogue): `plugins/sources.json`, the instance's list of catalogues and other
//! repositories plugins are installed from, in priority order, with the plugin update
//! settings.
//!
//! Pure data and rules: the file is read and written by `papote-plugin-host` (`SourcesStore`),
//! the changes are [`super::sources_edit`], what the shell reads is [`super::sources_view`].
//!
//! **Invariants of [`SourcesFile`]** ([`SourcesFile::check`], after [`SourcesFile::normalized`]):
//! - ids are unique; `papote` is the Papote catalogue's and only its; `local`, `file` and
//!   `builtin` name no saved source;
//! - exactly one Papote catalogue, with no address and no fingerprint of its own (the build
//!   gives both), its name and badge fixed;
//! - every other source has a valid name, a badge that is valid and not reserved, an address
//!   fitting its kind (https for a URL, an absolute local path for a folder), and a root
//!   fingerprint when it is a TUF repository.
//!
//! A file that breaks them is unreadable: set aside and replaced by the default, the Papote
//! catalogue alone, on.

use super::granted_roots::is_network_path;
use crate::slug::{numbered, slug_or};
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;
use ts_rs::TS;

/// The format of `sources.json` this build writes. A file of another format is unreadable.
pub const SOURCES_FORMAT: u32 = 1;
/// The Papote catalogue's id, reserved to it.
pub const CATALOGUE_ID: &str = "papote";
/// The Papote catalogue's name, fixed.
pub const CATALOGUE_NAME: &str = "Papote catalogue";
/// The badge of every plugin from a source verifying against Papote's root, fixed.
pub const CATALOGUE_BADGE: &str = "Papote";
/// Ids no saved source may take: they name the catalogue or other origins (`installed.json`
/// and the install view's address use them).
pub const RESERVED_IDS: [&str; 4] = [CATALOGUE_ID, "local", "file", "builtin"];
/// The longest name, in characters.
pub const MAX_NAME_CHARS: usize = 60;
/// The longest badge, in characters: it is drawn on every card.
pub const MAX_BADGE_CHARS: usize = 30;
/// The longest id, as a workspace slug's.
const MAX_ID_LEN: usize = 64;
/// The names and badges no source may take but the catalogue, compared folded
/// ([`is_reserved_label`]): they are the origin badges Papote itself shows.
const RESERVED_LABELS: [&str; 5] = ["papote", "papotecatalogue", "local", "fromafile", "builtin"];

/// A source's id: lowercase letters, digits and `-`, as a workspace slug. Never changes once
/// given: `installed.json` and `plugin-sources/<id>/` name it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
#[ts(export)]
pub struct SourceId(String);

/// The text given is not a source id.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid source id {0:?}: lowercase letters, digits and '-', 1 to 64 characters")]
pub struct InvalidSourceId(pub String);

impl SourceId {
    /// Checks the characters and length. A reserved id parses: whether it may be saved is the
    /// file's rule ([`SourcesFile::check`]).
    pub fn parse(id: &str) -> Result<Self, InvalidSourceId> {
        let ok = (1..=MAX_ID_LEN).contains(&id.len())
            && !id.starts_with('-')
            && !id.ends_with('-')
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if ok {
            Ok(Self(id.to_owned()))
        } else {
            Err(InvalidSourceId(id.to_owned()))
        }
    }

    /// The Papote catalogue's id.
    pub fn catalogue() -> Self {
        Self(CATALOGUE_ID.to_owned())
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the id is one of [`RESERVED_IDS`].
    pub fn is_reserved(&self) -> bool {
        RESERVED_IDS.contains(&self.0.as_str())
    }

    /// The id a new source named `name` gets: a slug of the name, then `-2`, `-3`… until it
    /// is neither in `taken` nor reserved. A name with no letter or digit gives `source`.
    pub fn for_name(name: &str, taken: &[SourceId]) -> Result<Self, InvalidSourceId> {
        let invalid = |e: crate::ids::InvalidSlug| InvalidSourceId(e.0);
        let base = slug_or(name, "source").map_err(invalid)?;
        let last = u32::try_from(taken.len() + RESERVED_IDS.len())
            .unwrap_or(u32::MAX)
            .saturating_add(1);
        for n in 1..=last {
            let id = Self::parse(numbered(&base, n).map_err(invalid)?.as_str())?;
            if !id.is_reserved() && !taken.contains(&id) {
                return Ok(id);
            }
        }
        Err(InvalidSourceId(name.to_owned()))
    }
}

impl fmt::Display for SourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for SourceId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).map_err(serde::de::Error::custom)
    }
}

/// What a source is. The first four are TUF repositories that differ only in label, default
/// text and whether the address is a URL or a folder; a local folder is read in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum SourceKind {
    /// Papote's own catalogue: one, built in, its address and root given by the build.
    PapoteCatalogue,
    /// A company's copy of a repository, over https.
    CompanyCopy,
    /// A community registry, over https.
    CommunityRegistry,
    /// A repository copied to a folder (`papote-publish export`).
    OfflineExport,
    /// A folder of plugins being written, run in place; not a TUF repository.
    LocalFolder,
}

impl SourceKind {
    /// Whether its plugins are vouched for by a TUF root (all but a local folder).
    pub fn is_tuf(self) -> bool {
        !matches!(self, Self::LocalFolder)
    }

    /// Whether its address is a folder rather than an https URL.
    pub fn address_is_folder(self) -> bool {
        matches!(self, Self::OfflineExport | Self::LocalFolder)
    }
}

/// The release channel a source is followed on. `beta` is offered `stable` too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum SourceChannel {
    /// Released versions only.
    #[default]
    Stable,
    /// Pre-releases as well.
    Beta,
}

/// What the last check of a source found wrong; `null` when it went well or never ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum SourceProblem {
    /// It could not be reached (DNS, connection, TLS, timeout, an HTTP error, a missing
    /// folder).
    Unreachable,
    /// Its signed metadata expired: its publisher has not renewed its signatures.
    Expired,
    /// A signature or the root did not verify, or a version went backwards.
    Untrusted,
}

/// When an offered plugin update is applied without asking (instance-wide).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum PluginUpdatePolicy {
    /// Offers are listed and announced; nothing is applied.
    #[default]
    Ask,
    /// A patch of the installed version, or an update flagged `security`, is applied.
    PatchSecurity,
    /// Every offer that fits this Papote and the plugins around it is applied.
    AllCompatible,
    /// Nothing is applied and nothing announced; offers are still listed.
    Never,
}

/// The plugin update settings, the `updates` block of `sources.json`. A field the file lacks
/// takes its default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct PluginUpdateSettings {
    /// When an update is applied without asking. Added permissions always ask.
    pub policy: PluginUpdatePolicy,
    /// Check every enabled source when the server starts.
    pub check_at_start: bool,
    /// Check every enabled source once a day while the server runs.
    pub check_daily: bool,
}

impl Default for PluginUpdateSettings {
    fn default() -> Self {
        Self {
            policy: PluginUpdatePolicy::Ask,
            check_at_start: true,
            check_daily: true,
        }
    }
}

fn enabled_default() -> bool {
    true
}

/// One saved source, as `sources.json` holds it. Its place in the list is its priority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSource {
    /// Never changes.
    pub id: SourceId,
    /// What it is.
    pub kind: SourceKind,
    /// The person's name for it; fixed for the catalogue.
    pub name: String,
    /// An https URL or an absolute folder; `None` for the catalogue (the build gives it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The fingerprint of the root the person confirmed (the root is in
    /// `plugin-sources/<id>/root.json`); `None` for the catalogue and a local folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_fingerprint: Option<String>,
    /// The channel followed.
    #[serde(default)]
    pub channel: SourceChannel,
    /// Off: not read, not listed, not updated from; its installed plugins stay.
    #[serde(default = "enabled_default")]
    pub enabled: bool,
    /// The origin badge of its plugins; `None` shows its name as plain text.
    #[serde(default)]
    pub badge: Option<String>,
    /// When it was last checked, whatever the outcome.
    #[serde(default)]
    pub last_checked: Option<Timestamp>,
    /// The first failure of the current run of failures; cleared by a success.
    #[serde(default)]
    pub unreachable_since: Option<Timestamp>,
    /// What the last check found wrong.
    #[serde(default)]
    pub problem: Option<SourceProblem>,
}

impl SavedSource {
    /// The Papote catalogue as a new instance has it: on, stable, never checked.
    pub fn catalogue() -> Self {
        Self {
            id: SourceId::catalogue(),
            kind: SourceKind::PapoteCatalogue,
            name: CATALOGUE_NAME.to_owned(),
            address: None,
            root_fingerprint: None,
            channel: SourceChannel::Stable,
            enabled: true,
            badge: Some(CATALOGUE_BADGE.to_owned()),
            last_checked: None,
            unreachable_since: None,
            problem: None,
        }
    }

    /// Whether it is the built-in Papote catalogue.
    pub fn is_catalogue(&self) -> bool {
        self.kind == SourceKind::PapoteCatalogue
    }

    /// Whether it holds to the rules of one source (see the module).
    fn check(&self) -> Result<(), String> {
        let id = &self.id;
        if self.is_catalogue() != (id.as_str() == CATALOGUE_ID) {
            return Err(format!(
                "{id}: only the Papote catalogue has the id {CATALOGUE_ID}"
            ));
        }
        if self.is_catalogue() {
            return Ok(());
        }
        if id.is_reserved() {
            return Err(format!("{id}: the id is reserved"));
        }
        check_name(&self.name).map_err(|e| format!("{id}: {e}"))?;
        if let Some(badge) = &self.badge {
            check_badge(badge).map_err(|e| format!("{id}: {e}"))?;
        }
        for label in std::iter::once(&self.name).chain(&self.badge) {
            if is_reserved_label(label) {
                return Err(format!("{id}: {label:?} is reserved to Papote"));
            }
        }
        let address = self.address.as_deref().unwrap_or_default();
        check_address(self.kind, address).map_err(|e| format!("{id}: {e}"))?;
        match (&self.root_fingerprint, self.kind.is_tuf()) {
            (Some(f), true) if !f.trim().is_empty() => Ok(()),
            (None, false) => Ok(()),
            (_, true) => Err(format!("{id}: a repository needs its root's fingerprint")),
            (Some(_), false) => Err(format!("{id}: a local folder has no root")),
        }?;
        match (self.kind, &self.badge) {
            (SourceKind::LocalFolder, Some(_)) => {
                Err(format!("{id}: a local folder carries no badge"))
            }
            _ => Ok(()),
        }
    }
}

/// `plugins/sources.json`: the saved sources, in priority order, and the update settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourcesFile {
    /// [`SOURCES_FORMAT`].
    pub version: u32,
    /// The plugin update settings.
    #[serde(default)]
    pub updates: PluginUpdateSettings,
    /// Every saved source; the first wins when several offer a plugin.
    #[serde(default)]
    pub sources: Vec<SavedSource>,
}

impl Default for SourcesFile {
    /// The Papote catalogue alone, on; the default update settings.
    fn default() -> Self {
        Self {
            version: SOURCES_FORMAT,
            updates: PluginUpdateSettings::default(),
            sources: vec![SavedSource::catalogue()],
        }
    }
}

impl SourcesFile {
    /// The file with what the build owns put right, never a fault: the catalogue's name and
    /// badge fixed and its address and fingerprint dropped (the build gives them), the
    /// catalogue added last when the file lacks it, and a local folder's badge dropped.
    pub fn normalized(mut self) -> Self {
        let mut has_catalogue = false;
        // A local folder never carries a badge (decided 2026-11-25): one written by hand is
        // dropped, not a fault that would set the whole file aside.
        for s in self.sources.iter_mut() {
            if s.kind == SourceKind::LocalFolder {
                s.badge = None;
            }
        }
        for s in self.sources.iter_mut().filter(|s| s.is_catalogue()) {
            has_catalogue = true;
            s.name = CATALOGUE_NAME.to_owned();
            s.badge = Some(CATALOGUE_BADGE.to_owned());
            s.address = None;
            s.root_fingerprint = None;
        }
        if !has_catalogue {
            self.sources.push(SavedSource::catalogue());
        }
        self
    }

    /// Whether the file holds to its invariants (see the module); the fault otherwise.
    pub fn check(&self) -> Result<(), String> {
        if self.version != SOURCES_FORMAT {
            return Err(format!("version {} is not {SOURCES_FORMAT}", self.version));
        }
        for (i, source) in self.sources.iter().enumerate() {
            if self.sources[..i].iter().any(|s| s.id == source.id) {
                return Err(format!("{}: the id is used twice", source.id));
            }
            source.check()?;
        }
        if !self.sources.iter().any(SavedSource::is_catalogue) {
            return Err("the Papote catalogue is missing".into());
        }
        Ok(())
    }

    /// The source `id`.
    pub fn get(&self, id: &str) -> Option<&SavedSource> {
        self.sources.iter().find(|s| s.id.as_str() == id)
    }

    /// The ids, in priority order.
    pub fn order(&self) -> Vec<SourceId> {
        self.sources.iter().map(|s| s.id.clone()).collect()
    }
}

/// `text` as a name: trimmed, not empty, at most [`MAX_NAME_CHARS`], no control character.
pub fn check_name(text: &str) -> Result<(), String> {
    check_label("a name", text, MAX_NAME_CHARS)
}

/// `text` as a badge: as a name, at most [`MAX_BADGE_CHARS`].
pub fn check_badge(text: &str) -> Result<(), String> {
    check_label("a badge", text, MAX_BADGE_CHARS)
}

fn check_label(what: &str, text: &str, max: usize) -> Result<(), String> {
    if text.trim() != text || text.is_empty() {
        return Err(format!(
            "{what} must not be empty or start or end with a space"
        ));
    }
    if text.chars().count() > max {
        return Err(format!("{what} has at most {max} characters"));
    }
    if text.chars().any(char::is_control) {
        return Err(format!("{what} must not hold a control character"));
    }
    Ok(())
}

/// Whether `label` (a name or a badge) is one of Papote's own badges, compared folded: case,
/// spaces and punctuation ignored, so "Built-in" and "from a FILE" are reserved too.
pub fn is_reserved_label(label: &str) -> bool {
    let folded: String = label
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    RESERVED_LABELS.contains(&folded.as_str())
}

/// `address` for a source of `kind`: an absolute folder, or an https URL with a host and no
/// space. Plain http is refused, as for the release repository. The URL is checked fully when
/// the source is added; this is the file's rule.
///
/// A folder is never a network path (`\\server\share`): reading one makes Windows send the
/// person's NTLM credentials to that server, so a saved file holding one is refused too.
pub fn check_address(kind: SourceKind, address: &str) -> Result<(), String> {
    if kind == SourceKind::PapoteCatalogue {
        return Ok(());
    }
    if kind.address_is_folder() && is_network_path(address) {
        return Err(format!(
            "the folder {address:?} is a network (UNC) path, which is not accepted"
        ));
    }
    if kind.address_is_folder() {
        return match Path::new(address).is_absolute() {
            true => Ok(()),
            false => Err(format!("the folder {address:?} is not an absolute path")),
        };
    }
    let rest = address
        .get(..8)
        .filter(|scheme| scheme.eq_ignore_ascii_case("https://"))
        .and_then(|_| address.get(8..))
        .ok_or_else(|| format!("the address {address:?} must start with https://"))?;
    let host = rest.split('/').next().unwrap_or_default();
    if host.is_empty() || address.chars().any(char::is_whitespace) {
        return Err(format!("the address {address:?} is not a URL"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "sources_tests.rs"]
mod tests;
