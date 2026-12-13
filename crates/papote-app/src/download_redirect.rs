//! Which redirects the updater's HTTP client follows.
//!
//! Left alone, the client Tauri's updater builds follows up to 10 redirects to any host and
//! scheme, https to http included: the vetting of the feed's installer address
//! ([`crate::update_offer`]) would then say nothing about where the bytes come from. So the
//! updater is given a policy ([`policy`], through its `configure_client`, for the feed and the
//! download alike) that refuses every redirect but one kind: GitHub answers an installer of
//! the build's installers prefix (`https://github.com/<owner>/<repo>/releases/download/...`)
//! with a `302` to its asset host, which must be followed. Allowed only when:
//! - the build has an installers prefix, and the request it started from was under it (a
//!   feed, or an installer in a repository, never redirects);
//! - the next address is https, on one of [`ASSET_HOSTS`] at the default port, without a user
//!   name or password;
//! - fewer than [`MAX_REDIRECTS`] were followed before it.
//!
//! The download bounds of [`crate::download_guard`] (size, stall, overall time) count the
//! response finally read, so they hold through a redirect; the minisign signature remains what
//! proves the bytes.

use papote_core::release_repositories;
use reqwest_updater::redirect::{Attempt, Policy};
use tauri::Url;

/// The hosts GitHub redirects a release asset's download to: `release-assets` today,
/// `objects` before it.
pub const ASSET_HOSTS: [&str; 2] = [
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
];

/// The most redirects followed for one request. GitHub answers with one.
pub const MAX_REDIRECTS: usize = 3;

/// Whether to follow a redirect to `next`, `previous` being the addresses already requested
/// (the first is the request the updater made), under the build's installers prefix
/// `installers`; the error says why not, as the end of a sentence.
pub fn may_follow(next: &Url, previous: &[Url], installers: Option<&str>) -> Result<(), String> {
    let from_installers = previous
        .first()
        .zip(installers)
        .is_some_and(|(first, prefix)| {
            release_repositories::below_installers(first, prefix).is_some()
        });
    if !from_installers {
        return Err("Papote's release addresses do not redirect".into());
    }
    if previous.len() > MAX_REDIRECTS {
        return Err(format!("more than {MAX_REDIRECTS} redirects"));
    }
    let host = next.host_str().unwrap_or("no host");
    let asset_host = next.scheme() == "https"
        && ASSET_HOSTS.contains(&host)
        && next.port().is_none()
        && next.username().is_empty()
        && next.password().is_none();
    if !asset_host {
        return Err(format!(
            "a redirect to {}://{host} is not to GitHub's release assets",
            next.scheme()
        ));
    }
    Ok(())
}

/// The redirect policy of the updater's client, for a build whose installers prefix is
/// `installers`: [`may_follow`] decides; a refused redirect fails the request with its
/// reason, rather than handing the `302` to the updater as the answer.
///
/// The feed's own request is refused any redirect, deliberately: a repository moved behind a
/// custom domain (GitHub Pages answers the old address with a `301`) must be given its new
/// address in `crates/release-repositories.json`, not followed there.
pub fn policy(installers: Option<String>) -> Policy {
    Policy::custom(move |attempt: Attempt| {
        match may_follow(attempt.url(), attempt.previous(), installers.as_deref()) {
            Ok(()) => attempt.follow(),
            Err(why) => attempt.error(format!("redirect refused: {why}")),
        }
    })
}

#[cfg(test)]
#[path = "download_redirect_tests.rs"]
mod tests;
