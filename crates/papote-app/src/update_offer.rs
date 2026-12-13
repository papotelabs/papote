//! Whether an update the feed offers may be taken at all, decided here rather than by Tauri's
//! updater plugin.
//!
//! The feed (`latest.json`) is not signed: only the installer is. A host that serves the feed
//! could therefore offer an older build, genuinely signed with Papote's key, under a higher
//! number, or point the download elsewhere. So an offer is refused unless:
//! - its version is semver and **strictly newer** than the running Papote, by semver precedence
//!   (build metadata does not count: `1.0.0+x` is not newer than `1.0.0`);
//! - every version the offer states agrees: the feed's `version` field, the version the
//!   updater parsed from it, and the version in the installer's address when it gives one
//!   (`papote/<version>/Papote_<version>_...`, the layout `papote-publish` writes);
//! - the installer's address is https, on the release repository's own origin, under its
//!   `targets/papote/` folder ([`vet_installer_url`]). With several repositories (mirrors of
//!   one folder), the address the feed announces must be under one of them, and is moved onto
//!   the repository the feed was read from ([`onto_repository`]) before it is vetted;
//! - or, when the build names an installers prefix (GitHub Releases' download address,
//!   `crates/release-repositories.json`), the address is exactly
//!   `<prefix>v<version>/Papote_<version>_...` ([`vet_release_asset`]), left as it is.
//!
//! The address and version agreement is a **consistency check only**, not a rollback defence:
//! whoever writes the unsigned feed writes the address too, so it proves nothing about which
//! build the bytes are. The rollback defence is the updater's `requireSignedVersion`
//! (`tauri.conf.json`): the version the installer was signed for, inside its minisign trusted
//! comment, must equal the version offered, which this module requires to be strictly newer.

use papote_core::release_repositories::{self, ReleaseSources};
use semver::Version;
use std::cmp::Ordering;
use tauri::Url;

/// Longest version string accepted; real ones are a few dozen characters at most.
const MAX_VERSION_LEN: usize = 64;

/// The release folder of the repository layout, followed by a version segment.
const RELEASES: &str = "papote";

/// The prefix of an installer's file name, followed by its version and `_`.
const INSTALLER_PREFIX: &str = "Papote_";

/// What the updater returned for an offer, as far as vetting it needs.
#[derive(Debug, Clone, Copy)]
pub struct Offer<'a> {
    /// The feed's `version` field as written, when it is a string.
    pub feed_version: Option<&'a str>,
    /// The version the updater parsed from the feed.
    pub version: &'a str,
    /// Where the installer would be downloaded from.
    pub download_url: &'a Url,
    /// The release repository's vetted base URL, which the installer must be under unless it
    /// is under `installers`.
    pub base: &'a str,
    /// The build's installers prefix ([`ReleaseSources::installers`]), if any.
    pub installers: Option<&'a str>,
}

/// Parses a version as the feed may write it: one leading `v` allowed (Tauri's updater allows
/// it), nothing else around it.
fn parse_version(text: &str) -> Option<Version> {
    if text.len() > MAX_VERSION_LEN {
        return None;
    }
    Version::parse(text.strip_prefix('v').unwrap_or(text)).ok()
}

/// The versions the installer's address names: the segment after `papote/`, and the one in
/// `Papote_<version>_...`. Segments that do not parse as a version say nothing.
fn versions_in_url(url: &Url) -> Vec<Version> {
    let segments: Vec<&str> = url
        .path_segments()
        .map(Iterator::collect)
        .unwrap_or_default();
    let mut found = Vec::new();
    for pair in segments.windows(2) {
        if pair[0] == RELEASES
            && let Some(v) = parse_version(pair[1])
        {
            found.push(v);
        }
    }
    if let Some(name) = segments.last()
        && let Some(rest) = name.strip_prefix(INSTALLER_PREFIX)
        && let Some((version, _)) = rest.split_once('_')
        && let Some(v) = parse_version(version)
    {
        found.push(v);
    }
    found
}

/// The folder of the repository, under its base URL, that installers are served from
/// (`<base>/targets/papote/...`, the layout `papote-publish feed` writes).
const INSTALLERS_FOLDER: &str = "/targets/papote/";

/// Whether `rest`, a path below a vetted folder, holds an encoded `/` or `\`: a server may
/// decode `%2F` or `%5C` into a separator and leave the folder.
fn encodes_a_separator(rest: &str) -> bool {
    let lower = rest.to_ascii_lowercase();
    lower.contains("%2f") || lower.contains("%5c")
}

/// Vets where the installer would be downloaded from: https, the same origin (scheme, host,
/// port) as the release repository's `base` URL, no credentials, and a
/// path under `<base>/targets/papote/`. The feed is unsigned, so without this it could send the
/// download to any host; the signature still guards the bytes, but the host would learn who
/// updates and could serve anything up to the download cap. Vetted when offered, and again
/// just before a download starts.
pub fn vet_installer_url(url: &Url, base: &str) -> Result<(), String> {
    if url.scheme() != "https" {
        return Err(format!(
            "The update feed gave an installer address that is not https ({}): refused.",
            url.scheme()
        ));
    }
    let base = Url::parse(base)
        .map_err(|e| format!("The release repository address {base:?} is not a URL ({e})."))?;
    let host = url.host_str().unwrap_or("no host");
    if url.origin() != base.origin() || !url.username().is_empty() || url.password().is_some() {
        return Err(format!(
            "The update feed points the installer at {host}, which is not Papote's release \
             repository: refused."
        ));
    }
    let folder = format!("{}{INSTALLERS_FOLDER}", base.path().trim_end_matches('/'));
    let path = url.path();
    let inside = path
        .strip_prefix(folder.as_str())
        .is_some_and(|rest| !rest.is_empty() && !encodes_a_separator(rest));
    if !inside {
        return Err(
            "The update feed points the installer outside the release repository's \
             installers folder: refused."
                .into(),
        );
    }
    Ok(())
}

/// Vets an installer address under the installers prefix `installers` (GitHub Releases'
/// download address, `https://github.com/<owner>/<repo>/releases/download/`), for the offered
/// `version`, by core's one rule ([`release_repositories::check_release_asset`]): exactly
/// `<prefix>v<version>/Papote_<version>_...`, no credentials, query, fragment or `%`. Unlike a
/// repository's installer it is not moved onto the repository that served the feed: there is
/// one such host. Its download follows GitHub's redirect to its asset host
/// ([`crate::download_redirect`]). The minisign signature still guards the bytes; this keeps
/// the unsigned feed from pointing the download at another release, repository or host.
pub fn vet_release_asset(url: &Url, installers: &str, version: &str) -> Result<(), String> {
    release_repositories::check_release_asset(url, installers, version)
        .map_err(|why| format!("The update feed points the installer at {why}: refused."))
}

/// The one vetting of an installer address of `version`: under the installers prefix
/// `installers`, by [`vet_release_asset`]; anywhere else, by [`vet_installer_url`] against one
/// of `repositories` (the first that accepts it), or the error of the first, which names the
/// host. Returns the repository it is under, `None` for a release asset.
pub fn vet_address<'a>(
    url: &Url,
    installers: Option<&str>,
    repositories: &[&'a str],
    version: &str,
) -> Result<Option<&'a str>, String> {
    if let Some(installers) = installers
        && release_repositories::below_installers(url, installers).is_some()
    {
        return vet_release_asset(url, installers, version).map(|()| None);
    }
    under_repository(url, repositories).map(Some)
}

/// The first of `repositories` whose installers folder holds `url` ([`vet_installer_url`]),
/// or the error of the first, which names the host; none at all is
/// [`NO_REPOSITORY`](crate::update_source::NO_REPOSITORY).
fn under_repository<'a>(url: &Url, repositories: &[&'a str]) -> Result<&'a str, String> {
    let mut first_error = None;
    for base in repositories {
        match vet_installer_url(url, base) {
            Ok(()) => return Ok(base),
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    Err(first_error.unwrap_or_else(|| crate::update_source::NO_REPOSITORY.into()))
}

/// [`vet_address`] against every repository of `sources` and its installers prefix.
fn vet_download<'a>(
    url: &Url,
    sources: &'a ReleaseSources,
    version: &str,
) -> Result<Option<&'a str>, String> {
    let repositories: Vec<&str> = sources.repositories.iter().map(String::as_str).collect();
    vet_address(url, sources.installers.as_deref(), &repositories, version)
}

/// Vets an installer address of `version` against this build's `sources`: under the
/// installers prefix, or under the installers folder of one of the repositories. Used just
/// before a download, of an address [`vet_offer`] accepted (and, for a repository's,
/// [`onto_repository`] moved onto the repository whose feed offered it).
pub fn vet_installer_url_in(
    url: &Url,
    sources: &ReleaseSources,
    version: &str,
) -> Result<(), String> {
    vet_download(url, sources, version).map(|_| ())
}

/// Moves the installer address a feed announced onto `fetched`, the repository that feed
/// was read from. The repositories are one folder served at several addresses, so the feed
/// (which Tauri needs absolute) names the address of whichever repository it was written
/// for: the announced address must be under the installers folder of one of this build's
/// repositories, and the download then comes from the same place under `fetched`. So the
/// installer always comes from the origin whose feed offered it, and a feed can never send
/// the download to a host outside the list. The query, if any, is kept. An address under the
/// installers prefix is not a repository's: it is returned unchanged and **unvetted**, for
/// [`vet_offer`] to vet once.
pub fn onto_repository(url: &Url, sources: &ReleaseSources, fetched: &str) -> Result<Url, String> {
    if let Some(installers) = sources.installers.as_deref()
        && release_repositories::below_installers(url, installers).is_some()
    {
        return Ok(url.clone());
    }
    let repositories: Vec<&str> = sources.repositories.iter().map(String::as_str).collect();
    let announced = under_repository(url, &repositories)?;
    let announced_path = Url::parse(announced)
        .map_err(|e| format!("The release repository address {announced:?} is not a URL ({e})."))?
        .path()
        .trim_end_matches('/')
        .to_string();
    let folder = format!("{announced_path}{INSTALLERS_FOLDER}");
    // Vetted above: the path starts with the folder.
    let rest = url.path().strip_prefix(folder.as_str()).unwrap_or_default();
    let text = format!("{}{INSTALLERS_FOLDER}{rest}", fetched.trim_end_matches('/'));
    let mut moved = Url::parse(&text).map_err(|e| format!("{text} is not a URL ({e})."))?;
    moved.set_query(url.query());
    vet_installer_url(&moved, fetched)?;
    Ok(moved)
}

/// Accepts `offer` against the running version, or says why it is refused, as a sentence for
/// the person.
pub fn vet_offer(running: &str, offer: Offer<'_>) -> Result<(), String> {
    let current = parse_version(running)
        .ok_or_else(|| format!("This Papote's own version {running:?} is not a version."))?;
    let shown: String = offer.version.chars().take(MAX_VERSION_LEN).collect();
    let offered = parse_version(offer.version).ok_or_else(|| {
        format!("The update feed offered a version that is not a version ({shown:?}): refused.")
    })?;
    if offered.cmp_precedence(&current) != Ordering::Greater {
        return Err(format!(
            "The update feed offered Papote {shown}, which is not newer than this Papote \
             ({running}): refused."
        ));
    }
    let disagrees = |v: &Version| v.cmp_precedence(&offered) != Ordering::Equal;
    if let Some(raw) = offer.feed_version
        && parse_version(raw).as_ref().is_none_or(disagrees)
    {
        return Err(
            "The update feed's version does not match the version it offers: refused.".into(),
        );
    }
    if versions_in_url(offer.download_url).iter().any(disagrees) {
        return Err(format!(
            "The update feed offered Papote {shown}, but its installer is another version: \
             refused."
        ));
    }
    vet_address(
        offer.download_url,
        offer.installers,
        &[offer.base],
        &offered.to_string(),
    )
    .map(|_| ())
}

#[cfg(test)]
#[path = "update_offer_hostile.rs"]
mod hostile;

#[cfg(test)]
#[path = "update_offer_mirrors.rs"]
mod mirrors;

#[cfg(test)]
#[path = "update_offer_releases.rs"]
mod releases;
