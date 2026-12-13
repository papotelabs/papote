//! Where updates come from, and whether this build can update at all.
//!
//! Two things must be set for a build to update itself, and both are decided by whoever builds
//! it, not at run time:
//! - the **release repositories**, a list of base URLs tried in order like mirrors: the list
//!   in `crates/release-repositories.json`, shared with the server's plugin catalogue and
//!   vetted by [`papote_core::release_repositories`] (embedded when the app is compiled; a
//!   debug build reads none), unless `PAPOTE_RELEASE_URL` is set at build time, which then
//!   replaces the whole list with its one address (the local release test builds with it);
//!   the list may also name an **installers prefix** (GitHub Releases' download address)
//!   installers are downloaded from instead of the repository, which the override replaces
//!   too: a test build has one only through `PAPOTE_RELEASE_INSTALLERS_URL`;
//! - **Papote's update public key** in `tauri.conf.json` (`plugins.updater.pubkey`), which the
//!   person generates with `tauri signer generate`. Until then the file holds
//!   [`PUBKEY_PLACEHOLDER`].
//!
//! When either is missing, checking says so plainly instead of failing on a bad key or URL.
//! The feed of a channel is `<base>/updater/<channel>/latest.json`, the layout
//! `papote-publish feed` writes; every repository of the list is the same folder served at
//! another address, so each has its own copy of the same feed.

use crate::update_settings::UpdateChannel;
use papote_core::release_repositories::{self, ReleaseSources};
use tauri::Url;

/// The value of `plugins.updater.pubkey` until the person puts their public key there. The
/// updater plugin needs a string to start; this one is never a valid key.
pub const PUBKEY_PLACEHOLDER: &str =
    "SET-ME: the public key printed by `pnpm --dir shell tauri signer generate`";

/// What checking says when the build has no release repository.
pub const NO_REPOSITORY: &str = release_repositories::NO_REPOSITORY;

/// What checking says when the build has no update key.
pub const NO_KEY: &str = "This build cannot update itself: Papote's update key has not been set.";

/// The list of repositories this build reads: `crates/release-repositories.json` in a release
/// build, none in a debug one, which then has a repository only through the override (a dev
/// build must never offer to replace itself with the release).
pub fn compiled_list() -> Option<&'static str> {
    release_repositories::list_for_build(cfg!(debug_assertions))
}

/// The build-time override, if any (`PAPOTE_RELEASE_URL`). Blank counts as unset.
pub fn compiled_override() -> Option<&'static str> {
    option_env!("PAPOTE_RELEASE_URL").filter(|u| !u.trim().is_empty())
}

/// The build-time installers override, if any (`PAPOTE_RELEASE_INSTALLERS_URL`): the prefix
/// installers may be downloaded from in a build made with [`compiled_override`] (a test
/// release), which ignores the list's. Blank counts as unset (in core); `build.rs` refuses a
/// build that sets it without `PAPOTE_RELEASE_URL`, or with a bad value.
pub fn compiled_installers_override() -> Option<&'static str> {
    option_env!("PAPOTE_RELEASE_INSTALLERS_URL")
}

/// Whether `pubkey` looks like a key rather than the placeholder or nothing. The updater
/// reads the key itself when it verifies an installer; this only tells "not set" apart.
pub fn key_is_set(pubkey: Option<&str>) -> bool {
    match pubkey.map(str::trim) {
        None | Some("") => false,
        Some(k) => k != PUBKEY_PLACEHOLDER && !k.starts_with("SET-ME"),
    }
}

/// The feed of `channel` under a vetted base URL.
pub fn feed_url(base: &str, channel: UpdateChannel) -> Result<Url, String> {
    let text = format!("{base}/updater/{}/latest.json", channel.as_str());
    Url::parse(&text).map_err(|e| format!("{text} is not a URL ({e})."))
}

/// Whether this build can update: the vetted repositories in the order they are tried (the
/// override's one address, else the entries of `list`, a [`compiled_list`]) with the
/// installers prefix (`installers_override` with the override, else the list's), or the
/// sentence saying why not. The key is vetted first: without it nothing can be installed,
/// wherever it comes from.
pub fn resolve(
    override_url: Option<&str>,
    installers_override: Option<&str>,
    list: Option<&str>,
    pubkey: Option<&str>,
) -> Result<ReleaseSources, String> {
    if !key_is_set(pubkey) {
        return Err(NO_KEY.into());
    }
    release_repositories::sources(override_url, installers_override, list)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "update_source_tests.rs"]
mod tests;
