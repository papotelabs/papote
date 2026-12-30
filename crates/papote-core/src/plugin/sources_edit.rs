//! The changes the person makes to the saved sources (wiki: Updates and distribution ›
//! Methods and notifications): add, rename, turn on or off, change channel or badge, move,
//! remove, and the update settings. Each is checked whole before anything changes, so a refusal
//! leaves the file as it was.
//!
//! The Papote catalogue can be turned off and its channel changed, never renamed, given
//! another badge or removed (`built-in`). A badge is what every plugin of the source shows as
//! its origin, so setting one needs the person's confirmation (`badge-needs-confirmation`). A
//! local folder never carries one (`badge-not-allowed`): its plugins always show "local".

use super::sources::{
    PluginUpdatePolicy, PluginUpdateSettings, SavedSource, SourceChannel, SourceId, SourceKind,
    SourcesFile, check_address, check_badge, check_name, is_reserved_label,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Why a change to the sources was refused: the `data` of the `-32002` error of the
/// `plugin.source*` methods, tagged by `reason`. Nothing was changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(
    tag = "reason",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum SourceRefusal {
    /// No saved source has that id.
    #[error("there is no source {id:?}")]
    UnknownSource {
        /// The id asked for.
        id: String,
    },
    /// The Papote catalogue can be turned off, not removed, renamed or given another badge.
    #[error("the Papote catalogue can be turned off, but not removed, renamed or rebadged")]
    BuiltIn {
        /// The catalogue's id.
        id: String,
    },
    /// The name or badge is one of Papote's own origin badges ("Papote", "Local", "From a
    /// file", "Built in"), compared folded.
    #[error("{name:?} is reserved to Papote")]
    NameReserved {
        /// The name or badge given.
        name: String,
    },
    /// The name or badge is empty, too long or holds a control character.
    #[error("{message}")]
    BadName {
        /// Which rule it breaks, for the person.
        message: String,
    },
    /// A new badge was given without `confirmBadge`: every plugin from the source would show
    /// it, so the person confirms they trust whoever runs the source.
    #[error("every plugin from this source will show {badge:?}: confirm the badge first")]
    BadgeNeedsConfirmation {
        /// The badge given, or the one its root grants ("Papote").
        badge: String,
    },
    /// A local folder source never carries a badge: its plugins always show "local"
    /// (decided by the person, 2026-11-25). Nothing vouches for what a folder holds.
    #[error("a local folder's plugins always show \"local\": it cannot carry the badge {badge:?}")]
    BadgeNotAllowed {
        /// The badge given.
        badge: String,
    },
    /// The address is neither an https URL nor an absolute folder fitting the kind (plain http
    /// is refused), or the folder is not there.
    #[error("{message}")]
    BadAddress {
        /// Why, for the person.
        message: String,
    },
    /// The root could not be fetched: DNS, connection, TLS, timeout, an HTTP error, a folder
    /// that cannot be read.
    #[error("{message}")]
    SourceUnreachable {
        /// Why, for the person.
        message: String,
    },
    /// What the address (or the file given) holds is not a TUF repository's root: no
    /// `metadata/1.root.json`, or a file that is not a root.
    #[error("{message}")]
    NotARepository {
        /// Why, for the person.
        message: String,
    },
    /// The root read now is not the one whose fingerprint the person confirmed: nothing was
    /// added; show the new fingerprint and ask again.
    #[error("the root has changed since it was shown: its fingerprint is now {fingerprint}")]
    RootChanged {
        /// The fingerprint of the root read now.
        fingerprint: String,
    },
    /// A saved source already reads that address.
    #[error("the source {id:?} already reads this address")]
    Duplicate {
        /// The source that has it.
        id: String,
    },
}

/// A source the person adds (`plugin.sourceAdd`), its root already read and fingerprinted by
/// the caller; [`SourcesFile::add`] checks the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSource {
    /// What it is; never the Papote catalogue.
    pub kind: SourceKind,
    /// The person's name for it; its id is a slug of it.
    pub name: String,
    /// An https URL, or an absolute folder for a folder kind.
    pub address: String,
    /// The fingerprint of the root read and confirmed; `None` for a local folder.
    pub root_fingerprint: Option<String>,
    /// The channel followed.
    pub channel: SourceChannel,
    /// The badge the person gave; `None` for none.
    pub badge: Option<String>,
    /// The person confirmed that every plugin from it shows its badge.
    pub confirm_badge: bool,
    /// The badge its root grants whatever it is named: "Papote" when the root is the Papote
    /// catalogue's (row 203 D13), else `None`. It needs the confirmation too.
    pub root_badge: Option<String>,
}

/// A change to one source; `None` keeps a field.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceChange {
    /// A new name.
    pub name: Option<String>,
    /// On or off.
    pub enabled: Option<bool>,
    /// The channel followed.
    pub channel: Option<SourceChannel>,
    /// `Some(None)` removes the badge, `Some(Some(_))` sets one (confirmed below).
    pub badge: Option<Option<String>>,
    /// The person confirmed a new badge.
    pub confirm_badge: bool,
}

/// A change to the update settings; `None` keeps a field.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PluginUpdateSettingsChange {
    /// When updates apply without asking.
    pub policy: Option<PluginUpdatePolicy>,
    /// Check at server start.
    pub check_at_start: Option<bool>,
    /// Check once a day.
    pub check_daily: Option<bool>,
}

impl PluginUpdateSettings {
    /// The settings with `change` made.
    pub fn with(self, change: PluginUpdateSettingsChange) -> Self {
        Self {
            policy: change.policy.unwrap_or(self.policy),
            check_at_start: change.check_at_start.unwrap_or(self.check_at_start),
            check_daily: change.check_daily.unwrap_or(self.check_daily),
        }
    }
}

/// Checks `change` against `source`. Giving a field its current value is no change, and needs
/// no check; the Papote catalogue's name and badge are not the person's to change.
fn check_change(source: &SavedSource, change: &SourceChange) -> Result<(), SourceRefusal> {
    let built_in = || SourceRefusal::BuiltIn {
        id: source.id.to_string(),
    };
    if let Some(name) = change.name.as_ref().filter(|n| **n != source.name) {
        if source.is_catalogue() {
            return Err(built_in());
        }
        check_label(name, check_name)?;
    }
    let Some(badge) = change.badge.as_ref().filter(|b| **b != source.badge) else {
        return Ok(());
    };
    if source.is_catalogue() {
        return Err(built_in());
    }
    match badge {
        Some(badge) => check_new_badge(source, badge, change.confirm_badge),
        None => Ok(()),
    }
}

/// A badge given to `source`: never on a local folder, well formed, and confirmed.
fn check_new_badge(
    source: &SavedSource,
    badge: &str,
    confirmed: bool,
) -> Result<(), SourceRefusal> {
    if source.kind == SourceKind::LocalFolder {
        return Err(SourceRefusal::BadgeNotAllowed {
            badge: badge.to_owned(),
        });
    }
    check_label(badge, check_badge)?;
    if !confirmed {
        return Err(SourceRefusal::BadgeNeedsConfirmation {
            badge: badge.to_owned(),
        });
    }
    Ok(())
}

impl SourcesFile {
    fn position(&self, id: &str) -> Result<usize, SourceRefusal> {
        self.sources
            .iter()
            .position(|s| s.id.as_str() == id)
            .ok_or_else(|| SourceRefusal::UnknownSource { id: id.to_owned() })
    }

    /// Makes `change` to the source `id`, or refuses it whole.
    pub fn update(&mut self, id: &str, change: SourceChange) -> Result<(), SourceRefusal> {
        let at = self.position(id)?;
        check_change(&self.sources[at], &change)?;
        let source = &mut self.sources[at];
        if let Some(name) = change.name {
            source.name = name;
        }
        if let Some(badge) = change.badge {
            source.badge = badge;
        }
        if let Some(enabled) = change.enabled {
            source.enabled = enabled;
        }
        if let Some(channel) = change.channel {
            source.channel = channel;
        }
        Ok(())
    }

    /// Moves the source `id` just before `before`, or last when `None`: the order is the
    /// priority. Moving a source before itself changes nothing.
    pub fn move_before(&mut self, id: &str, before: Option<&str>) -> Result<(), SourceRefusal> {
        let from = self.position(id)?;
        if let Some(before) = before {
            self.position(before)?;
        }
        if before == Some(id) {
            return Ok(());
        }
        let moved = self.sources.remove(from);
        let to = match before {
            Some(before) => self.position(before)?,
            None => self.sources.len(),
        };
        self.sources.insert(to, moved);
        Ok(())
    }

    /// Removes the source `id` and answers it. The Papote catalogue is refused `built-in`.
    pub fn remove(&mut self, id: &str) -> Result<SavedSource, SourceRefusal> {
        let at = self.position(id)?;
        if self.sources[at].is_catalogue() {
            return Err(SourceRefusal::BuiltIn { id: id.to_owned() });
        }
        Ok(self.sources.remove(at))
    }

    /// Adds `new` and answers its id: a slug of its name, `-2`, `-3` when taken. A local
    /// folder goes first (it is meant to win over the published copies), any other source
    /// last, below the ones the person already ordered. Refused whole: the Papote catalogue
    /// (`built-in`), a bad or reserved name or badge, a badge on a local folder
    /// (`badge-not-allowed`), a badge (given or granted by the root) not confirmed, an
    /// address unfit for the kind (`bad-address`) or already read by a source (`duplicate`).
    pub fn add(&mut self, new: NewSource) -> Result<SourceId, SourceRefusal> {
        self.add_avoiding(new, &[])
    }

    /// [`SourcesFile::add`], the new id also none of `avoid`: the ids of removed sources that
    /// installed plugins still name as where they came from, or that the grants record as where
    /// the copy they were given to was installed from. A grant given to a copy installed
    /// from a source fits a copy installed from a source of the same id
    /// ([`super::grant_place::fits`]): a new source never takes such an id.
    pub fn add_avoiding(
        &mut self,
        new: NewSource,
        avoid: &[SourceId],
    ) -> Result<SourceId, SourceRefusal> {
        if new.kind == SourceKind::PapoteCatalogue {
            return Err(SourceRefusal::BuiltIn {
                id: SourceId::catalogue().to_string(),
            });
        }
        check_label(&new.name, check_name)?;
        let local = new.kind == SourceKind::LocalFolder;
        if let Some(badge) = &new.badge {
            if local {
                return Err(SourceRefusal::BadgeNotAllowed {
                    badge: badge.clone(),
                });
            }
            check_label(badge, check_badge)?;
        }
        check_address(new.kind, &new.address)
            .map_err(|message| SourceRefusal::BadAddress { message })?;
        let address = same_address(&new.address);
        let taken = self.sources.iter().find(|s| {
            s.address
                .as_deref()
                .is_some_and(|a| same_address(a) == address)
        });
        if let Some(taken) = taken {
            return Err(SourceRefusal::Duplicate {
                id: taken.id.to_string(),
            });
        }
        let root_fingerprint = match (local, new.root_fingerprint) {
            (false, Some(f)) if !f.trim().is_empty() => Some(f),
            (false, _) => {
                return Err(SourceRefusal::NotARepository {
                    message: "a repository is added with its root's fingerprint".into(),
                });
            }
            (true, _) => None,
        };
        // Last, so the person is asked to confirm only what would otherwise be added.
        let shown = new.root_badge.as_ref().or(new.badge.as_ref());
        if let Some(badge) = shown.filter(|_| !new.confirm_badge) {
            return Err(SourceRefusal::BadgeNeedsConfirmation {
                badge: badge.clone(),
            });
        }
        let taken: Vec<SourceId> = self.order().into_iter().chain(avoid.to_vec()).collect();
        let id = SourceId::for_name(&new.name, &taken).map_err(|e| SourceRefusal::BadName {
            message: e.to_string(),
        })?;
        let source = SavedSource {
            id: id.clone(),
            kind: new.kind,
            name: new.name,
            address: Some(new.address),
            root_fingerprint,
            channel: new.channel,
            enabled: true,
            badge: new.badge,
            last_checked: None,
            unreachable_since: None,
            problem: None,
        };
        match local {
            true => self.sources.insert(0, source),
            false => self.sources.push(source),
        }
        Ok(id)
    }
}

/// An address as compared for duplicates: trimmed, without trailing separators, case folded
/// (folders on Windows and hosts ignore case; two URLs differing only by the case of their
/// path are taken as one, which errs on the side of refusing).
pub(crate) fn same_address(address: &str) -> String {
    address.trim().trim_end_matches(['/', '\\']).to_lowercase()
}

/// `label` checked by `rule`, then against Papote's reserved badges.
fn check_label(label: &str, rule: fn(&str) -> Result<(), String>) -> Result<(), SourceRefusal> {
    rule(label).map_err(|message| SourceRefusal::BadName { message })?;
    if is_reserved_label(label) {
        return Err(SourceRefusal::NameReserved {
            name: label.to_owned(),
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "sources_edit_tests.rs"]
mod tests;
