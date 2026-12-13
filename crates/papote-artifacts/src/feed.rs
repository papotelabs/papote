//! Tauri's update feed, `updater/<channel>/latest.json`, built from the repository's state.
//!
//! The feed is Tauri's static format:
//! `{ "version", "notes", "pub_date", "platforms": { "<os>-<arch>": { "signature", "url" } } }`.
//! It names the newest version the channel offers (yanked ones never), with every installer
//! of that version the updater can install; `signature` is the content of the installer's
//! `.sig` written by the Tauri build (minisign, checked by the updater against the app's
//! public key). The feed itself is not signed: the installer's signature is what is trusted.

use crate::Error;
use crate::names::{Preference, TargetPath, installer_platform, parse_target};
use crate::record::{Channel, Record};
use jiff::Timestamp;
use papote_core::release_repositories;
use semver::Version;
use serde::Serialize;
use std::collections::BTreeMap;
use url::Url;

/// One target of the repository, as the feed reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedTarget {
    /// Its target name.
    pub name: String,
    /// Its record.
    pub record: Record,
}

/// Tauri's `latest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LatestJson {
    /// The version offered.
    pub version: String,
    /// Its notes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// When it was published (RFC 3339).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pub_date: Option<String>,
    /// The installer per `<os>-<arch>`.
    pub platforms: BTreeMap<String, Platform>,
}

/// One platform's installer in the feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Platform {
    /// The content of the installer's `.sig`.
    pub signature: String,
    /// Where the installer is downloaded from.
    pub url: String,
}

/// An installer the updater can use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installer<'a> {
    /// The target.
    pub listed: &'a ListedTarget,
    /// Its version.
    pub version: Version,
    /// Its file name, the last segment of its target name.
    pub file: String,
    /// Its platform key.
    pub platform: &'static str,
    /// Whether it is the preferred kind for the platform.
    pub preference: Preference,
}

/// The installer each platform is offered on `channel`: its newest one there (the preferred
/// kind when one version has two), so a platform missing from the newest version still gets
/// its older release. Empty when the channel offers no release.
pub fn newest<'a>(channel: Channel, listed: &'a [ListedTarget]) -> Vec<Installer<'a>> {
    let mut by_platform: BTreeMap<&'static str, Installer<'a>> = BTreeMap::new();
    let installers = listed
        .iter()
        .filter(|l| l.record.offered_on(channel))
        .filter_map(|l| match parse_target(&l.name)? {
            TargetPath::Release { version, file } => {
                let (platform, preference) = installer_platform(&file)?;
                Some(Installer {
                    listed: l,
                    version,
                    file,
                    platform,
                    preference,
                })
            }
            TargetPath::Plugin { .. } | TargetPath::ServerImage { .. } => None,
        });
    for i in installers {
        let keep = match by_platform.get(i.platform) {
            None => true,
            // A newer version wins; within one version the preferred kind, then the first by
            // name, so the feed never depends on listing order.
            Some(held) => {
                (&i.version, held.preference, &held.listed.name)
                    > (&held.version, i.preference, &i.listed.name)
            }
        };
        if keep {
            by_platform.insert(i.platform, i);
        }
    }
    by_platform.into_values().collect()
}

/// The download URL of a target under the repository's public base URL
/// (`<base>/targets/<name>`, each segment percent-encoded).
pub fn target_url(base: &Url, name: &str) -> Result<Url, Error> {
    let mut url = base.clone();
    {
        let mut segments = url.path_segments_mut().map_err(|()| {
            Error::Invalid(format!("{base} cannot be the base of a download address."))
        })?;
        segments.pop_if_empty().push("targets");
        segments.extend(name.split('/'));
    }
    Ok(url)
}

/// Checks the public base URL `feed` writes download addresses under, by the rule the app's
/// build applies to its repositories (`papote_core::release_repositories::base_url`): https,
/// no user name, password, query or fragment.
pub fn base_url(raw: &str) -> Result<Url, Error> {
    let vetted = release_repositories::base_url(Some(raw)).map_err(invalid)?;
    Url::parse(&vetted).map_err(|e| Error::Invalid(format!("{vetted:?} is not a URL ({e}).")))
}

/// Checks the installers prefix `feed --installer-base` writes download addresses under, by
/// the rule the app's build applies to its own (`release_repositories::installers_prefix`):
/// https, no user name, password, query or fragment, a path ending with `/`.
pub fn installers_base(raw: &str) -> Result<String, Error> {
    release_repositories::installers_prefix(raw).map_err(invalid)
}

/// A refusal of core's, as this crate's error.
fn invalid(e: impl std::fmt::Display) -> Error {
    Error::Invalid(e.to_string())
}

/// Where the feed says each installer is downloaded from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Downloads {
    /// From the repository served at this base URL ([`base_url`]):
    /// `<base>/targets/papote/<version>/<file>`.
    Repository(Url),
    /// From under this installers prefix ([`installers_base`]): `<prefix>v<version>/<file>`,
    /// the asset of the GitHub release tagged `v<version>`.
    Releases(String),
}

impl Downloads {
    /// The download URL of `installer`. Under an installers prefix it is built and checked by
    /// core's one rule (`release_repositories::release_asset_url`), so the feed never offers
    /// an address Papote's updater refuses.
    fn installer_url(&self, installer: &Installer<'_>) -> Result<Url, Error> {
        match self {
            Downloads::Repository(base) => target_url(base, &installer.listed.name),
            Downloads::Releases(prefix) => {
                let version = installer.version.to_string();
                release_repositories::release_asset_url(prefix, &version, &installer.file).map_err(
                    |why| {
                        Error::Invalid(format!(
                            "{} cannot be offered under {prefix}: the feed would point the \
                             installer at {why} (Papote's updater accepts only \
                             Papote_{version}_..., of letters, digits, `.`, `_` and `-`).",
                            installer.listed.name
                        ))
                    },
                )
            }
        }
    }
}

/// The feed of `channel`, or `None` when it offers no release. `signature` gives the content
/// of a target's `.sig` (by the installer's target name); an installer without one is an
/// error, never published unsigned. `downloads` says where each installer is downloaded from:
/// the repository, or the installers prefix (the installer stays a target of the repository
/// either way, so its hash is still signed there).
///
/// Tauri's feed has one `version` for every platform, and the updater installs a platform's
/// file whenever `version` is above the running one, without checking what the file holds. So
/// when the platforms' newest versions differ (a release built for some platforms only), the
/// feed names the *oldest* of them: each platform still gets its own newest installer, a
/// machine below that version updates to at least it, and none is offered an installer older
/// than the version announced, which would reinstall it at every check. The cost: a platform
/// left behind holds the announced version back for the others until it catches up or its
/// releases are yanked.
pub fn build(
    channel: Channel,
    listed: &[ListedTarget],
    downloads: &Downloads,
    signature: impl Fn(&str) -> Option<String>,
) -> Result<Option<LatestJson>, Error> {
    let chosen = newest(channel, listed);
    let Some(first) = chosen.iter().min_by(|a, b| a.version.cmp(&b.version)) else {
        return Ok(None);
    };
    let mut platforms = BTreeMap::new();
    for i in &chosen {
        // A blank `.sig` is no signature: every client would fail to verify the installer.
        let sig = signature(&i.listed.name)
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                Error::Invalid(format!(
                    "{} has no signature ({}.sig is missing or empty).",
                    i.listed.name, i.listed.name
                ))
            })?;
        platforms.insert(
            i.platform.to_string(),
            Platform {
                signature: sig.trim().to_string(),
                url: downloads.installer_url(i)?.to_string(),
            },
        );
    }
    Ok(Some(LatestJson {
        version: first.version.to_string(),
        notes: first.listed.record.notes.clone(),
        pub_date: first
            .listed
            .record
            .published
            .as_deref()
            .map(rfc3339)
            .transpose()?,
        platforms,
    }))
}

/// `published` checked and written as RFC 3339 in UTC, which Tauri's updater requires of
/// `pub_date`: a hand-edited value it cannot read would fail the check on every client.
fn rfc3339(published: &str) -> Result<String, Error> {
    let refused = || {
        Error::Invalid(format!(
            "The publication date {published:?} is not an RFC 3339 date and time \
             (e.g. 2026-11-01T10:00:00Z)."
        ))
    };
    let text = published
        .parse::<Timestamp>()
        .map_err(|_| refused())?
        .to_string();
    // jiff writes years before 0 or after 9999 with a sign, which RFC 3339 has not.
    if text.starts_with(['-', '+']) {
        return Err(refused());
    }
    Ok(text)
}

/// Fixtures shared by the feed's tests and its hostile tests.
#[cfg(test)]
mod fixtures {
    use super::*;

    /// A target named `name` on `channel`, with notes and a publication date.
    pub fn listed(name: &str, channel: Channel, yanked: bool) -> ListedTarget {
        let mut record = Record::new(channel);
        record.yanked = yanked;
        record.notes = Some(format!("notes of {name}"));
        record.published = Some("2026-11-01T10:00:00Z".into());
        ListedTarget {
            name: name.into(),
            record,
        }
    }

    /// The Windows x64 installer of Papote `v`, not yanked.
    pub fn win(v: &str, channel: Channel) -> ListedTarget {
        listed(
            &format!("papote/{v}/Papote_{v}_x64-setup.exe"),
            channel,
            false,
        )
    }

    /// The repository's public address, installers in it.
    pub fn base() -> Downloads {
        Downloads::Repository(base_url("https://releases.example.test/repo/").unwrap())
    }

    /// A `.sig` for every target, ending in a newline as the Tauri build writes it.
    pub fn sig(name: &str) -> Option<String> {
        Some(format!("sig of {name}\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{base, listed, sig, win};
    use super::*;

    #[test]
    fn a_refused_date_is_said_in_one_sentence_without_a_run_of_spaces() {
        let said = rfc3339("next tuesday").unwrap_err().to_string();
        assert!(
            said.ends_with("date and time (e.g. 2026-11-01T10:00:00Z)."),
            "{said}"
        );
    }

    #[test]
    fn stable_takes_the_newest_stable_and_beta_the_newest_of_both() {
        let all = vec![
            win("0.2.0", Channel::Stable),
            listed(
                "papote/0.2.0/Papote_0.2.0_x64-setup.exe.sig",
                Channel::Stable,
                false,
            ),
            win("0.3.0-beta.1", Channel::Beta),
            listed("plugins/wiki/9.0.0/wiki.zip", Channel::Stable, false),
        ];
        let stable = build(Channel::Stable, &all, &base(), sig).unwrap().unwrap();
        assert_eq!(stable.version, "0.2.0");
        let beta = build(Channel::Beta, &all, &base(), sig).unwrap().unwrap();
        assert_eq!(beta.version, "0.3.0-beta.1");
        assert_eq!(
            beta.platforms["windows-x86_64"].url,
            "https://releases.example.test/repo/targets/papote/0.3.0-beta.1/Papote_0.3.0-beta.1_x64-setup.exe"
        );
        assert_eq!(
            beta.platforms["windows-x86_64"].signature,
            "sig of papote/0.3.0-beta.1/Papote_0.3.0-beta.1_x64-setup.exe"
        );
    }

    #[test]
    fn a_stable_newer_than_the_beta_wins_on_beta() {
        let all = vec![
            win("0.3.0-beta.1", Channel::Beta),
            win("0.3.0", Channel::Stable),
        ];
        let beta = build(Channel::Beta, &all, &base(), sig).unwrap().unwrap();
        assert_eq!(beta.version, "0.3.0", "0.3.0 > 0.3.0-beta.1 in semver");
    }

    #[test]
    fn yanked_versions_are_skipped() {
        let all = vec![
            win("0.2.0", Channel::Stable),
            listed(
                "papote/0.3.0/Papote_0.3.0_x64-setup.exe",
                Channel::Stable,
                true,
            ),
        ];
        let stable = build(Channel::Stable, &all, &base(), sig).unwrap().unwrap();
        assert_eq!(stable.version, "0.2.0");
        let none = vec![listed(
            "papote/0.3.0/Papote_0.3.0_x64-setup.exe",
            Channel::Stable,
            true,
        )];
        assert_eq!(build(Channel::Stable, &none, &base(), sig).unwrap(), None);
    }

    #[test]
    fn nsis_is_preferred_and_platforms_are_grouped() {
        let all = vec![
            listed(
                "papote/1.0.0/Papote_1.0.0_x64_en-US.msi",
                Channel::Stable,
                false,
            ),
            win("1.0.0", Channel::Stable),
            listed(
                "papote/1.0.0/Papote_1.0.0_arm64-setup.exe",
                Channel::Stable,
                false,
            ),
        ];
        let feed = build(Channel::Stable, &all, &base(), sig).unwrap().unwrap();
        assert_eq!(feed.platforms.len(), 2);
        assert!(
            feed.platforms["windows-x86_64"]
                .url
                .ends_with("x64-setup.exe")
        );
        assert!(feed.platforms.contains_key("windows-aarch64"));
    }

    #[test]
    fn a_missing_signature_is_an_error() {
        let all = vec![win("1.0.0", Channel::Stable)];
        assert!(build(Channel::Stable, &all, &base(), |_| None).is_err());
    }

    #[test]
    fn the_json_is_tauris_shape() {
        let all = vec![listed(
            "papote/1.0.0/Papote 1.0.0_x64-setup.exe",
            Channel::Stable,
            false,
        )];
        let feed = build(Channel::Stable, &all, &base(), sig).unwrap().unwrap();
        let json = serde_json::to_value(&feed).unwrap();
        assert_eq!(json["version"], "1.0.0");
        assert_eq!(json["pub_date"], "2026-11-01T10:00:00Z");
        assert!(json["notes"].is_string());
        assert!(
            json["platforms"]["windows-x86_64"]["url"]
                .as_str()
                .unwrap()
                .ends_with("/Papote%201.0.0_x64-setup.exe")
        );
    }

    #[test]
    fn the_base_must_be_https() {
        assert!(base_url("http://r.example.test").is_err());
        assert!(base_url("https://r.example.test/?a").is_err());
        assert!(base_url("https://user:pw@r.example.test").is_err());
        assert!(base_url("https://user@r.example.test").is_err());
        assert_eq!(
            target_url(&base_url("https://r.example.test").unwrap(), "a/b")
                .unwrap()
                .as_str(),
            "https://r.example.test/targets/a/b"
        );
    }
}

#[cfg(test)]
#[path = "feed_hostile.rs"]
mod hostile;

#[cfg(test)]
#[path = "feed_releases.rs"]
mod releases;
