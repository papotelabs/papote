//! The rules of installing a plugin from a source (wiki: Updates and distribution › Installing
//! from a source): which version a plan takes, when a source may be installed from, and the
//! check that the package downloaded is the one its target names. The download and the reading
//! of the package are the adapters'; the plan, the confirmation and Undo are the file install's
//! ([`super::install_plan`]).
//!
//! **Which version:** the one asked for, which must be offered on the source's channel (a
//! withdrawn one is refused `yanked`); by default the highest whose `papote` range fits this
//! Papote, as the listing offers it, else the newest, so the plan shows the blocking
//! `incompatible` problem rather than a bare refusal.
//!
//! **Which sources:** an enabled source. One whose row is `ok`, or not checked yet, goes on to
//! the plan's own verified load. One whose row is a problem (unreachable, expired, untrusted)
//! is checked again first: if that works the row turns `ok` and the plan goes on, else the plan
//! is refused with the problem found now. Its old index offers nothing (row 203 D8). Off and
//! not configured are refused at once.

use super::install_package::InstallRefusalData;
use super::remote::offered;
use super::semver::Version;
use super::sources::SourceId;
use super::sources_view::SourceState;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One version a source offers of a plugin, as its verified targets say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceOffer {
    /// Its semantic version.
    pub version: String,
    /// The Papote versions it fits, when its record says.
    pub papote: Option<String>,
}

impl SourceOffer {
    /// Its version and its `papote` range, as [`offered`] reads them.
    fn offer(&self) -> (&str, Option<&str>) {
        (&self.version, self.papote.as_deref())
    }
}

/// Why `plugin.sourcePlan` refused before any plan, beside the file install's refusals
/// ([`InstallRefusalData`]). Tagged by `reason`; no reason is one of theirs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(
    tag = "reason",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum SourcePlanRefusal {
    /// The source is turned off.
    #[error("the source {source_id} is off: turn it on in Marketplace › Advanced first")]
    SourceOff {
        /// The source.
        #[serde(rename = "source")]
        source_id: SourceId,
    },
    /// The Papote catalogue of a build with no address or root.
    #[error("this build has no catalogue address to install from")]
    SourceNotConfigured {
        /// The source.
        #[serde(rename = "source")]
        source_id: SourceId,
    },
    /// The source cannot be reached now.
    #[error("the source {source_id} is unreachable: {message}")]
    SourceUnreachable {
        /// The source.
        #[serde(rename = "source")]
        source_id: SourceId,
        /// What failed.
        message: String,
    },
    /// The source's signatures expired: nothing is installed from it until they are renewed.
    #[error("the source {source_id}'s signatures expired: {message}")]
    SourceExpired {
        /// The source.
        #[serde(rename = "source")]
        source_id: SourceId,
        /// What lapsed.
        message: String,
    },
    /// The source's metadata, or the package, did not verify.
    #[error("the source {source_id} is refused: {message}")]
    SourceUntrusted {
        /// The source.
        #[serde(rename = "source")]
        source_id: SourceId,
        /// What did not verify.
        message: String,
    },
    /// The source offers no such plugin, or not that version, on its channel.
    #[error("the source {source_id} does not offer {plugin}{}", version.as_deref().map(|v| format!(" {v}")).unwrap_or_default())]
    NotOffered {
        /// The source.
        #[serde(rename = "source")]
        source_id: SourceId,
        /// The plugin asked for.
        plugin: String,
        /// The version asked for, when one was.
        version: Option<String>,
    },
    /// Its publisher withdrew that version.
    #[error("{plugin} {version} was withdrawn by its publisher")]
    Yanked {
        /// The source.
        #[serde(rename = "source")]
        source_id: SourceId,
        /// The plugin.
        plugin: String,
        /// The version withdrawn.
        version: String,
    },
    /// The package's `plugin.json` names another id or version than its target.
    #[error("the package published as {expected} holds {found}")]
    PackageMismatch {
        /// `<id> <version>`, as the target names it.
        expected: String,
        /// `<id> <version>`, as the package's `plugin.json` says.
        found: String,
    },
}

impl From<SourcePlanRefusal> for InstallRefusalData {
    fn from(r: SourcePlanRefusal) -> Self {
        InstallRefusalData::Source(r)
    }
}

/// The version a plan takes of `plugin` among `offers` (see the module); `yanked` are the
/// versions withdrawn, `wanted` the one asked for.
pub fn pick_version(
    source: &SourceId,
    plugin: &str,
    offers: &[SourceOffer],
    yanked: &[String],
    wanted: Option<&str>,
    papote_version: &str,
) -> Result<String, SourcePlanRefusal> {
    let not_offered = |version: Option<&str>| SourcePlanRefusal::NotOffered {
        source_id: source.clone(),
        plugin: plugin.to_owned(),
        version: version.map(str::to_owned),
    };
    if let Some(wanted) = wanted {
        // The version becomes a folder name of the install: one that is not semver is never
        // taken, whatever the index lists.
        if Version::parse(wanted).is_none() {
            return Err(not_offered(Some(wanted)));
        }
        if offers.iter().any(|o| o.version == wanted) {
            return Ok(wanted.to_owned());
        }
        if yanked.iter().any(|y| y == wanted) {
            return Err(SourcePlanRefusal::Yanked {
                source_id: source.clone(),
                plugin: plugin.to_owned(),
                version: wanted.to_owned(),
            });
        }
        return Err(not_offered(Some(wanted)));
    }
    offered(offers, SourceOffer::offer, papote_version)
        .map(|(o, _)| o.version.clone())
        .ok_or_else(|| not_offered(None))
}

/// Whether `state` is a problem its last check found (unreachable, expired, untrusted): the
/// plan checks such a source again instead of refusing on the old row, since the problem may be
/// gone. `off` and not configured are not: only the person changes those.
pub fn is_problem(state: SourceState) -> bool {
    matches!(
        state,
        SourceState::Unreachable | SourceState::Expired | SourceState::Untrusted
    )
}

/// Why a source in `state` may not be installed from, if it may not; `message` is what its
/// last check found. For a problem state ([`is_problem`]) it is the refusal after a fresh check
/// still found it.
pub fn refusal_for_state(
    source: &SourceId,
    state: SourceState,
    message: Option<&str>,
) -> Option<SourcePlanRefusal> {
    let source = source.clone();
    let message = message
        .unwrap_or("see Marketplace › Advanced › Sources")
        .to_owned();
    match state {
        SourceState::Ok | SourceState::Checking => None,
        SourceState::Off => Some(SourcePlanRefusal::SourceOff { source_id: source }),
        SourceState::NotConfigured => {
            Some(SourcePlanRefusal::SourceNotConfigured { source_id: source })
        }
        SourceState::Unreachable => Some(SourcePlanRefusal::SourceUnreachable {
            source_id: source,
            message,
        }),
        SourceState::Expired => Some(SourcePlanRefusal::SourceExpired {
            source_id: source,
            message,
        }),
        SourceState::Untrusted => Some(SourcePlanRefusal::SourceUntrusted {
            source_id: source,
            message,
        }),
    }
}

/// The package's `plugin.json` must name the id and version its target does.
pub fn check_package(
    id: &str,
    version: &str,
    found_id: &str,
    found_version: &str,
) -> Result<(), SourcePlanRefusal> {
    if id == found_id && version == found_version {
        return Ok(());
    }
    Err(SourcePlanRefusal::PackageMismatch {
        expected: format!("{id} {version}"),
        found: format!("{found_id} {found_version}"),
    })
}

#[cfg(test)]
#[path = "source_install_tests.rs"]
mod tests;
