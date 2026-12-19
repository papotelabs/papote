//! `browser.check`: whether a URL answers, for a view of the Browser plugin (its Dashboard's
//! "URL check" panel). The check runs in a **throwaway page**, owned by neither the person nor
//! an agent: the engine makes it, loads the URL, reads what it needs and closes it, so neither
//! the person's page (the Browser tab) nor an agent's is touched.
//!
//! **Where it may go** ([`check_url`]): `http` and `https` only; `localhost`, `127.0.0.1`,
//! `[::1]` and the hosts of the plugin's `allowedHosts` setting. Any other host is refused at
//! once: never held for the person, never a card, since a view polls on a timer and a timer must
//! never raise one. A private address stays refused unless `allowedHosts` lists it, as for an
//! agent's `open`. The page's own requests follow the rules of an agent's approved page
//! ([`super::OriginRules::check_request`]).
//!
//! **Bounded**: the whole call, the engine's start included, ends within [`CHECK_TIMEOUT_MS`]
//! (or the `timeoutMs` asked, shorter); the host runs one check at a time for each plugin in a
//! workspace and refuses a second while one runs. The thumbnail, when asked, is at most
//! [`THUMBNAIL_MAX_SIDE`] pixels a side, kept in memory and never saved.

use super::origin::{ALLOWED_HOSTS, OriginRules, Verdict};
use super::request::{MAX_URL, check_version, fields_of};
use super::{BROWSER_CHECK, BrowserFailure, Problems};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;
use ts_rs::TS;

/// The longest a check may take, in ms: its default and its bound.
pub const CHECK_TIMEOUT_MS: u32 = 15_000;
/// The longest side of a check's thumbnail, in pixels.
pub const THUMBNAIL_MAX_SIDE: u32 = 320;

/// `browser.check`: the URL, whether to take a thumbnail, and how long it may take.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserCheckParams")]
pub struct CheckParams {
    /// The address to check: `http` or `https`, a local host or one `allowedHosts` lists.
    pub url: String,
    /// Also answer a thumbnail of the loaded page (at most 320 px a side).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub thumbnail: bool,
    /// How long the whole check may take, in ms (default and most 15 000).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub timeout_ms: Option<u32>,
}

impl CheckParams {
    /// `browser.check`'s params, checked: an object, its `"v"` this core's, no unknown field
    /// (`owner` among them), a URL of 1 to [`MAX_URL`] characters with no control character,
    /// and a `timeoutMs` of 1 to [`CHECK_TIMEOUT_MS`]. The URL's host is judged apart, by
    /// [`check_url`], against the workspace's rules.
    pub fn parse(params: &Value) -> Result<Self, BrowserFailure> {
        let invalid = |why: String| BrowserFailure::Invalid(format!("{BROWSER_CHECK}: {why}"));
        let mut fields = match params {
            Value::Object(fields) => fields.clone(),
            _ => return Err(invalid("the params must be an object".into())),
        };
        check_version(fields.remove("v")).map_err(invalid)?;
        let mut params: Self = fields_of(fields).map_err(invalid)?;
        let url = params.url.trim();
        if url.is_empty() || url.chars().count() > MAX_URL {
            return Err(invalid(format!("url must be 1 to {MAX_URL} characters")));
        }
        if url.chars().any(char::is_control) {
            return Err(invalid("url holds a control character".into()));
        }
        params.url = url.to_owned();
        if let Some(ms) = params.timeout_ms
            && (ms == 0 || ms > CHECK_TIMEOUT_MS)
        {
            return Err(invalid(format!(
                "timeoutMs must be 1 to {CHECK_TIMEOUT_MS}"
            )));
        }
        Ok(params)
    }

    /// How long the whole check may take, its default filled in.
    pub fn timeout(&self) -> Duration {
        Duration::from_millis(u64::from(self.timeout_ms.unwrap_or(CHECK_TIMEOUT_MS)))
    }
}

/// Whether a check may load `url` under `rules` (the plugin's `allowedHosts`, nothing lent):
/// `Err` with why, in words for the person, at once. Judged by the URL's text; the engine
/// resolves the name again before it loads.
pub fn check_url(rules: &OriginRules, url: &str) -> Result<(), String> {
    let scheme = url.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
    if !matches!(scheme.as_deref(), Some("http" | "https")) {
        return Err(format!(
            "{url:?} is not an http or https address: a check loads only those"
        ));
    }
    match rules.check_open(url) {
        Verdict::Allowed => Ok(()),
        Verdict::Refused(why) => Err(why),
        Verdict::Ask(host) => Err(format!(
            "{host} is not checked: a check reaches localhost, 127.0.0.1, [::1] and the hosts \
             of the Browser plugin's setting {ALLOWED_HOSTS} (Other hosts agents may open); add \
             {host} there to check it"
        )),
    }
}

/// `browser.check`'s answer: where the URL led, how it was answered and how long it took.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserChecked")]
pub struct Checked {
    /// The address after redirects.
    pub url: String,
    /// The HTTP status of the document; `null` when none came over HTTP.
    pub status: Option<u16>,
    /// From the navigation's start to the document's `load`, in ms.
    pub elapsed_ms: u32,
    /// The page's title (page content).
    pub title: String,
    /// What the page logged while it loaded, counted.
    pub problems: Problems,
    /// The thumbnail, when asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub thumbnail: Option<Thumbnail>,
}

/// A small picture of the checked page's window, in memory only: never saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserThumbnail")]
pub struct Thumbnail {
    /// `image/png`, or `image/jpeg` when a PNG would be too large.
    pub mime_type: String,
    /// In pixels, at most [`THUMBNAIL_MAX_SIDE`].
    pub width: u32,
    /// In pixels, at most [`THUMBNAIL_MAX_SIDE`].
    pub height: u32,
    /// The image, base64.
    pub data: String,
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
