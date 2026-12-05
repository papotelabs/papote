//! **Detect again** and the `--version` check of a plugin's programs (wiki: Plugin sandbox ›
//! Grants and recorded paths, A missing program; Plugin runtime › Programs).
//!
//! When a plugin is added, and each time the person asks to **Detect again**, the core finds
//! each granted program on the `PATH` (the host's [`super::PluginHost::locate_programs`]), runs
//! `<program> --version` with a clean environment and a short timeout
//! ([`super::PluginHost::version_outputs`]), takes the **first semver** in what it printed
//! ([`first_semver`]) and checks it against the version the manifest asks for, if any
//! (`"git>=2.40"`, [`super::permissions::ProgramRequirement`]). This module is the pure part:
//! reading the output and judging it ([`judge`]).
//!
//! What is recorded ([`recorded_paths`]): the path of a program **found** in a fitting version,
//! or whose version cannot be read (`unknown-version`: Papote cannot prove it unfit, so it is
//! not held back). A program **missing**, **too old** or **too new** has no recorded path, so
//! its runner answers `program-missing` until the person installs a fitting one and detects
//! again (Papote installs nothing).

use super::permissions::ProgramRequirement;
use super::semver::satisfies;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use ts_rs::TS;

/// How a granted program stood when it was last detected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ProgramState {
    /// On the `PATH`, in a version that fits what the manifest asks (or it asks none).
    Found,
    /// Not on the `PATH`.
    Missing,
    /// On the `PATH`, below the version the manifest asks (`git` 2.30.1 for `>=2.40`).
    TooOld,
    /// On the `PATH`, above the version the manifest allows (`node` 23.1.0 for `<23`).
    TooNew,
    /// On the `PATH`, the manifest asks a version, and `--version` printed none Papote could
    /// read (or did not answer in time). Recorded all the same: Papote cannot tell it unfit.
    UnknownVersion,
}

impl ProgramState {
    /// Whether the runner is given its path: found, or of a version Papote cannot read.
    pub fn usable(self) -> bool {
        matches!(self, Self::Found | Self::UnknownVersion)
    }
}

/// One granted program, as last detected: what **Detect again** returns, what a grant keeps
/// ([`super::added::PluginGrant::program_checks`]) and what the add plan and the store page
/// show beside each program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProgramCheck {
    /// The granted name (`git`).
    pub name: String,
    /// The version the manifest asks, as written (`>=2.40`); absent for any version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub requires: Option<String>,
    /// Where it was found on the `PATH`; absent when [`ProgramState::Missing`]. Recorded for the
    /// runner only when [`ProgramState::usable`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "string")]
    pub path: Option<PathBuf>,
    /// The first semver its `--version` printed (`2.43.0` from `git version 2.43.0.windows.1`);
    /// absent when none was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub version: Option<String>,
    /// How it stands.
    pub state: ProgramState,
}

/// The first version in `output`: `major.minor[.patch]`, digits only, starting at a number
/// that follows neither a digit nor a dot (`v22.6.0` gives `22.6.0`; `git version
/// 2.43.0.windows.1` gives `2.43.0`). A two-part version is completed with `.0` so that it
/// reads as semver (`1.2` gives `1.2.0`); a lone number is not a version. Pre-release and
/// build text is dropped: the check compares releases.
pub fn first_semver(output: &str) -> Option<String> {
    let bytes = output.as_bytes();
    (0..bytes.len())
        .filter(|&i| {
            bytes[i].is_ascii_digit()
                && (i == 0 || !(bytes[i - 1].is_ascii_digit() || bytes[i - 1] == b'.'))
        })
        .find_map(|i| version_at(bytes, i))
}

/// The version starting at `start` (a digit); `None` for a lone number.
fn version_at(bytes: &[u8], start: usize) -> Option<String> {
    let mut parts: Vec<u64> = Vec::new();
    let mut i = start;
    while parts.len() < 3 {
        let from = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == from {
            break;
        }
        parts.push(std::str::from_utf8(&bytes[from..i]).ok()?.parse().ok()?);
        let more = i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit();
        if !more {
            break;
        }
        i += 1;
    }
    match parts.as_slice() {
        [major, minor] => Some(format!("{major}.{minor}.0")),
        [major, minor, patch] => Some(format!("{major}.{minor}.{patch}")),
        _ => None,
    }
}

/// How `requirement` stands with the program found at `path` (`None`: not on the `PATH`), whose
/// `--version` printed `output` (`None`: it could not be run, or not in time).
pub fn judge(
    requirement: &ProgramRequirement,
    path: Option<PathBuf>,
    output: Option<&str>,
) -> ProgramCheck {
    let version = path.as_ref().and(output).and_then(first_semver);
    let state = match (&path, &version, &requirement.constraint) {
        (None, _, _) => ProgramState::Missing,
        (Some(_), _, None) => ProgramState::Found,
        (Some(_), None, Some(_)) => ProgramState::UnknownVersion,
        (Some(_), Some(v), Some(range)) => fit(range, v),
    };
    ProgramCheck {
        name: requirement.name.clone(),
        requires: requirement.constraint.clone(),
        path,
        version,
        state,
    }
}

/// `found` when `version` is in `range` (one comparator, as the manifest reader allows), else
/// which side of it the version lies on.
fn fit(range: &str, version: &str) -> ProgramState {
    match satisfies(range, version) {
        Some(true) => ProgramState::Found,
        Some(false) => {
            let bound = range.trim_start_matches(['<', '>', '=']);
            if satisfies(&format!("<{bound}"), version) == Some(true) {
                ProgramState::TooOld
            } else {
                ProgramState::TooNew
            }
        }
        // The reader refuses a constraint `satisfies` cannot read; were one to pass, the
        // version is not held against it.
        None => ProgramState::UnknownVersion,
    }
}

/// The paths a grant records for its runner: those of the usable checks, by name.
pub fn recorded_paths(checks: &[ProgramCheck]) -> BTreeMap<String, PathBuf> {
    checks
        .iter()
        .filter(|c| c.state.usable())
        .filter_map(|c| Some((c.name.clone(), c.path.clone()?)))
        .collect()
}

#[cfg(test)]
#[path = "program_check_tests.rs"]
mod tests;
