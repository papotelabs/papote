//! The release repositories of a build (wiki: Updates and distribution › Papote updates, › The
//! Papote catalogue source): the base URLs of Papote's release repository, one folder served at
//! several addresses and tried in order like mirrors. The app's updater reads its feed there,
//! the server its plugin catalogue (the repository holds the plugins too).
//!
//! The list may also name where **installers** are downloaded from when they are not in the
//! repository: a URL prefix (`installers`, e.g. GitHub Releases' download address), under which
//! the updater accepts `v<version>/<file>` ([`ReleaseSources::installers`]). The server ignores
//! it; the app's updater reads it with [`sources`].
//!
//! The list is `crates/release-repositories.json`, compiled into both the app and the server
//! ([`REPOSITORIES_FILE`]); `PAPOTE_RELEASE_URL` at build time replaces it with its one address
//! (each binary reads it with `option_env!`, so its own build reruns on a change). The
//! override replaces the whole file, its installers prefix included: a test build then has an
//! installers prefix only through `PAPOTE_RELEASE_INSTALLERS_URL`, which is refused without
//! `PAPOTE_RELEASE_URL`. A debug build reads no list ([`list_for_build`]): it must never offer
//! to replace itself with the release, nor browse the real catalogue, unless it was built with
//! the override. Pure: the caller hands in the overrides and the list; this vets them.

use serde::Deserialize;
use url::Url;

/// `crates/release-repositories.json`, as compiled into this build. A file rather than code so
/// a release's addresses change without touching Rust; a test parses it, so a broken file
/// fails the tests rather than a released app.
pub const REPOSITORIES_FILE: &str = include_str!("../../release-repositories.json");

/// What is said when a build has no release repository.
pub const NO_REPOSITORY: &str = "No release repository is configured.";

/// Why a build's release repositories cannot be used. Every variant but [`NoRepository`] is a
/// mistake of the build (a bad address in the list or the override), not a mirror that is down.
///
/// [`NoRepository`]: RepositoryError::NoRepository
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RepositoryError {
    /// No address: no override, and no list or an empty one.
    #[error("{NO_REPOSITORY}")]
    NoRepository,
    /// The list file is not `{ "repositories": [...], "installers"?: "..." }`.
    #[error("This build's list of release repositories cannot be read ({0}).")]
    Unreadable(String),
    /// An address does not parse.
    #[error("The release repository address {raw:?} is not a URL ({reason}).")]
    NotAUrl {
        /// The address as written, trimmed.
        raw: String,
        /// The parser's reason.
        reason: String,
    },
    /// An address is not https: the updater would refuse it, and the feed is unsigned.
    #[error("The release repository address {0:?} must start with https://.")]
    NotHttps(String),
    /// An address holds a user name or password.
    #[error("A release repository address must not hold a user name or password.")]
    Credentials,
    /// An address has a query or fragment, which paths appended to it would break.
    #[error("The release repository address {0:?} must not have a query or fragment.")]
    QueryOrFragment(String),
    /// The installers prefix is not an https URL without credentials, query or fragment, ending
    /// with `/`.
    #[error("The installers address {raw:?} {reason}.")]
    BadInstallers {
        /// The address as written, trimmed.
        raw: String,
        /// What is wrong with it, a phrase.
        reason: String,
    },
    /// `PAPOTE_RELEASE_INSTALLERS_URL` without `PAPOTE_RELEASE_URL`: it would mix a test
    /// prefix with the real repositories.
    #[error(
        "PAPOTE_RELEASE_INSTALLERS_URL is set without PAPOTE_RELEASE_URL: an installers \
         address replaces the list's only together with the repository."
    )]
    InstallersWithoutRepository,
    /// The installers prefix and a repository on the same origin, one's path within the other's.
    #[error(
        "The installers address {installers:?} overlaps the release repository {repository:?}: \
         neither may lie inside the other."
    )]
    InstallersOverlap {
        /// The vetted prefix.
        installers: String,
        /// The vetted repository.
        repository: String,
    },
}

/// The shape of [`REPOSITORIES_FILE`], in the order the addresses are tried. An unknown key is
/// refused, so a misspelt one is not silently ignored.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RepositoriesFile {
    repositories: Vec<String>,
    /// The installers prefix; optional, absent meaning installers come from the repository.
    #[serde(default)]
    installers: Option<String>,
}

/// Where a build's updates come from: the repositories, tried in order, and the prefix
/// installers may also be downloaded from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseSources {
    /// The vetted repositories, in the order they are tried; never empty.
    pub repositories: Vec<String>,
    /// The vetted installers prefix (https, ends with `/`), when the build has one. An
    /// installer under it must be `<installers>v<version>/<file>`; without it, installers come
    /// only from `<repository>/targets/papote/`.
    pub installers: Option<String>,
}

impl From<Vec<String>> for ReleaseSources {
    /// Repositories without an installers prefix, as a build with the override alone has.
    fn from(repositories: Vec<String>) -> Self {
        ReleaseSources {
            repositories,
            installers: None,
        }
    }
}

/// The list a build reads: [`REPOSITORIES_FILE`] in a release build, none in a debug one
/// (`debug_build` is the caller's `cfg!(debug_assertions)`, so the binary's own profile
/// decides).
pub fn list_for_build(debug_build: bool) -> Option<&'static str> {
    (!debug_build).then_some(REPOSITORIES_FILE)
}

/// The vetted base URL: https, no credentials, no query or fragment, any trailing `/`
/// dropped. `None` or blank is [`RepositoryError::NoRepository`].
pub fn base_url(raw: Option<&str>) -> Result<String, RepositoryError> {
    let raw = match raw.map(str::trim) {
        None | Some("") => return Err(RepositoryError::NoRepository),
        Some(r) => r.trim_end_matches('/'),
    };
    let url = Url::parse(raw).map_err(|e| RepositoryError::NotAUrl {
        raw: raw.to_owned(),
        reason: e.to_string(),
    })?;
    if url.scheme() != "https" {
        return Err(RepositoryError::NotHttps(raw.to_owned()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(RepositoryError::Credentials);
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(RepositoryError::QueryOrFragment(raw.to_owned()));
    }
    Ok(raw.to_owned())
}

/// The vetted installers prefix: https, no credentials, no query or fragment, and a path
/// ending with `/` (release asset addresses are `<prefix>v<version>/<file>`, so a missing `/`
/// would let `.../downloadv1.0.0/` pass for `.../download/v1.0.0/`). Returned as the URL
/// parser writes it (host in lower case), which is how the updater compares it.
pub fn installers_prefix(raw: &str) -> Result<String, RepositoryError> {
    let raw = raw.trim();
    let bad = |reason: &str| RepositoryError::BadInstallers {
        raw: raw.to_owned(),
        reason: reason.to_owned(),
    };
    let url = Url::parse(raw).map_err(|e| bad(&format!("is not a URL ({e})")))?;
    if url.scheme() != "https" {
        return Err(bad("must start with https://"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(bad("must not hold a user name or password"));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(bad("must not have a query or fragment"));
    }
    if !url.path().ends_with('/') {
        return Err(bad("must end with /"));
    }
    Ok(url.into())
}

/// Reads a list file.
fn read_list(list: &str) -> Result<RepositoriesFile, RepositoryError> {
    serde_json::from_str(list).map_err(|e| RepositoryError::Unreadable(e.to_string()))
}

/// The override, unless blank.
fn given(value: Option<&str>) -> Option<&str> {
    value.filter(|v| !v.trim().is_empty())
}

/// The vetted entries of a list, in order, each once; any bad entry fails them all, none is
/// [`RepositoryError::NoRepository`].
fn vet_list(entries: &[String]) -> Result<Vec<String>, RepositoryError> {
    let mut vetted: Vec<String> = Vec::new();
    for entry in entries {
        let base = base_url(Some(entry))?;
        if !vetted.contains(&base) {
            vetted.push(base);
        }
    }
    if vetted.is_empty() {
        return Err(RepositoryError::NoRepository);
    }
    Ok(vetted)
}

/// The vetted repositories, in the order they are tried: the override's one address when given
/// (blank counts as none), else every entry of `list` (a [`REPOSITORIES_FILE`]; `None` in a
/// debug build). An entry listed twice is tried once; any bad entry fails the whole list.
/// Nothing at all is [`RepositoryError::NoRepository`]. The list's installers prefix is not
/// vetted here: the server, which reads only the repositories, does not depend on it.
pub fn repositories(
    override_url: Option<&str>,
    list: Option<&str>,
) -> Result<Vec<String>, RepositoryError> {
    if let Some(url) = given(override_url) {
        return Ok(vec![base_url(Some(url))?]);
    }
    vet_list(&read_list(list.ok_or(RepositoryError::NoRepository)?)?.repositories)
}

/// The vetted [`ReleaseSources`] of a build: [`repositories`], and the installers prefix.
/// With the repository override, the prefix is `installers_override` alone (blank counts as
/// none), never the list's: the override replaces the whole file. Without it, the prefix is
/// the list's `installers`, and an `installers_override` is
/// [`RepositoryError::InstallersWithoutRepository`]. A bad prefix, or one overlapping a
/// repository ([`RepositoryError::InstallersOverlap`]), fails the whole build's sources, as a
/// bad repository does.
pub fn sources(
    override_url: Option<&str>,
    installers_override: Option<&str>,
    list: Option<&str>,
) -> Result<ReleaseSources, RepositoryError> {
    let (repositories, raw) = match (given(override_url), given(installers_override)) {
        (Some(url), installers) => (vec![base_url(Some(url))?], installers.map(str::to_owned)),
        (None, Some(_)) => return Err(RepositoryError::InstallersWithoutRepository),
        (None, None) => {
            let listed = read_list(list.ok_or(RepositoryError::NoRepository)?)?;
            (vet_list(&listed.repositories)?, listed.installers)
        }
    };
    let installers = given(raw.as_deref()).map(installers_prefix).transpose()?;
    if let Some(prefix) = &installers
        && let Some(repository) = overlapping(prefix, &repositories)
    {
        return Err(RepositoryError::InstallersOverlap {
            installers: prefix.clone(),
            repository: repository.to_owned(),
        });
    }
    Ok(ReleaseSources {
        repositories,
        installers,
    })
}

/// The first of `repositories` on the origin of the vetted prefix `installers` whose folder
/// holds the prefix's or is held by it: an address there would match both the repository's
/// `targets/papote/` rule and the release asset rule, and a redirect allowed from the prefix
/// would be allowed from the repository's files.
fn overlapping<'a>(installers: &str, repositories: &'a [String]) -> Option<&'a str> {
    let prefix = Url::parse(installers).ok()?;
    repositories
        .iter()
        .find(|repository| {
            Url::parse(repository).is_ok_and(|base| {
                let folder = format!("{}/", base.path().trim_end_matches('/'));
                base.origin() == prefix.origin()
                    && (folder.starts_with(prefix.path()) || prefix.path().starts_with(&folder))
            })
        })
        .map(String::as_str)
}

/// The file name of a Papote installer starts with it, followed by its version and `_`.
const INSTALLER_PREFIX: &str = "Papote_";

/// Why an address is not the release asset of a version under the installers prefix: what the
/// address is, completing "points the installer at …".
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AssetError {
    /// Not on the prefix's origin, or not under its path.
    #[error("an address outside Papote's releases")]
    Outside,
    /// A user name or password.
    #[error("a release address with a user name or password")]
    Credentials,
    /// A query or fragment.
    #[error("a release address with a query or fragment")]
    QueryOrFragment,
    /// Not exactly two segments below the prefix.
    #[error("a release address other than v<version>/<file>")]
    Layout,
    /// The tag segment is not `v<version>`.
    #[error("another version's release")]
    OtherVersion,
    /// The file is not `Papote_<version>_...` of letters, digits, `.`, `_` and `-`.
    #[error("a file that is not this version's installer")]
    OtherFile,
}

/// The part of `url`'s path below the vetted installers prefix `installers`, when `url` is on
/// the prefix's origin (scheme, host, port) and under its path.
pub fn below_installers<'u>(url: &'u Url, installers: &str) -> Option<&'u str> {
    let prefix = Url::parse(installers).ok()?;
    if url.origin() != prefix.origin() {
        return None;
    }
    url.path().strip_prefix(prefix.path())
}

/// Whether `file` is the installer of `version` as GitHub keeps it and the updater accepts
/// it: `Papote_<version>_` and more, of ASCII letters, digits, `.`, `_` and `-` only (no `%`,
/// so no encoded `/` or `\`, nothing a server could decode into another path).
fn is_installer_of(file: &str, version: &str) -> bool {
    let plain = file
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    let named = file
        .strip_prefix(INSTALLER_PREFIX)
        .and_then(|rest| rest.strip_prefix(version))
        .and_then(|rest| rest.strip_prefix('_'))
        .is_some_and(|rest| !rest.is_empty());
    plain && named
}

/// The one rule for an installer under the installers prefix (GitHub Releases' download
/// address): `url` must be on the prefix's origin (https, as the prefix is), without user
/// name, password, query or fragment, and its path exactly `<prefix>v<version>/<file>`, one
/// segment each, `<file>` the installer of `version` ([`is_installer_of`]). The app's updater
/// vets a feed's address with it; `papote-publish feed` vets what it writes.
pub fn check_release_asset(url: &Url, installers: &str, version: &str) -> Result<(), AssetError> {
    let rest = below_installers(url, installers).ok_or(AssetError::Outside)?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AssetError::Credentials);
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(AssetError::QueryOrFragment);
    }
    let segments: Vec<&str> = rest.split('/').collect();
    let [tag, file] = segments.as_slice() else {
        return Err(AssetError::Layout);
    };
    if *tag != format!("v{version}") {
        return Err(AssetError::OtherVersion);
    }
    if !is_installer_of(file, version) {
        return Err(AssetError::OtherFile);
    }
    Ok(())
}

/// The address of `version`'s installer `file` under the vetted installers prefix
/// `installers`, `<prefix>v<version>/<file>` (the asset of the GitHub release tagged
/// `v<version>`), checked by [`check_release_asset`] so nothing is written that the updater
/// would refuse.
pub fn release_asset_url(installers: &str, version: &str, file: &str) -> Result<Url, AssetError> {
    // The file is checked first: its characters then need no encoding, so the text is the path.
    if !is_installer_of(file, version) {
        return Err(AssetError::OtherFile);
    }
    let url =
        Url::parse(&format!("{installers}v{version}/{file}")).map_err(|_| AssetError::Outside)?;
    check_release_asset(&url, installers, version)?;
    Ok(url)
}

#[cfg(test)]
#[path = "release_repositories_tests.rs"]
mod tests;
