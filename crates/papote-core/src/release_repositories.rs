//! The release repositories of a build (wiki: Updates and distribution › Papote updates, › The
//! Papote catalogue source): the base URLs of Papote's release repository, one folder served at
//! several addresses and tried in order like mirrors. The app's updater reads its feed there,
//! the server its plugin catalogue (the repository holds the plugins too).
//!
//! The list is `crates/release-repositories.json`, compiled into both the app and the server
//! ([`REPOSITORIES_FILE`]); `PAPOTE_RELEASE_URL` at build time replaces it with its one address
//! (each binary reads it with `option_env!`, so its own build reruns on a change). A debug
//! build reads no list ([`list_for_build`]): it must never offer to replace itself with the
//! release, nor browse the real catalogue, unless it was built with the override. Pure: the
//! caller hands in the override and the list; this vets them.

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
    /// The list file is not `{ "repositories": [...] }`.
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
}

/// The shape of [`REPOSITORIES_FILE`], in the order the addresses are tried. An unknown key is
/// refused, so a misspelt one is not silently ignored.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RepositoriesFile {
    repositories: Vec<String>,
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

/// The vetted repositories, in the order they are tried: the override's one address when given
/// (blank counts as none), else every entry of `list` (a [`REPOSITORIES_FILE`]; `None` in a
/// debug build). An entry listed twice is tried once; any bad entry fails the whole list.
/// Nothing at all is [`RepositoryError::NoRepository`].
pub fn repositories(
    override_url: Option<&str>,
    list: Option<&str>,
) -> Result<Vec<String>, RepositoryError> {
    if let Some(url) = override_url.filter(|u| !u.trim().is_empty()) {
        return Ok(vec![base_url(Some(url))?]);
    }
    let Some(list) = list else {
        return Err(RepositoryError::NoRepository);
    };
    let listed: RepositoriesFile =
        serde_json::from_str(list).map_err(|e| RepositoryError::Unreadable(e.to_string()))?;
    let mut vetted: Vec<String> = Vec::new();
    for entry in &listed.repositories {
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

#[cfg(test)]
#[path = "release_repositories_tests.rs"]
mod tests;
