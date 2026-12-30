//! The URL check panel's calls (`dashboard.panel` `urlcheck`, views/panel/urlcheck.ts): `url.check`
//! asks the core's `browser.check` whether one URL answers, in a throwaway page of no owner, with
//! a thumbnail; `url.thumbnail` hands that picture to the panel's `ui-image`. Any view of the
//! plugin may make them: the core answers `browser.check` under `capability:browser` alone, for
//! a view's call, never an agent's.
//!
//! The picture stays here, in memory, never in a file: the panel gets its size and a `rev`, and
//! the shell fetches its bytes with `url.thumbnail { url }`, so they never cross the view's
//! worker. A trap or a restart forgets it; the next check takes another.
//!
//! The runner hands the core's refusal over as its words only, so `url.check` names its kind in
//! the error's `data` from them: `host` (the host is neither local nor in `allowedHosts`), `busy`
//! (another check of the plugin runs now; the panel retries quietly), `timeout`, `failed`.

use crate::plugin::{BROWSER_API, Browser};
use papote_plugin_sdk::RpcError;
use serde_json::{Value, json};

/// The core's request.
pub const BROWSER_CHECK: &str = "browser.check";
/// How long a check may take, in ms: under the 15 s a view's call has, so the panel always hears
/// why a check failed rather than the call's own timeout.
pub const CHECK_TIMEOUT_MS: u64 = 10_000;
/// How many URLs' pictures are kept: a few panels on a few dashboards.
pub const KEPT: usize = 8;
/// The longest URL a check takes, as the core counts it (characters).
pub const MAX_URL: usize = 2048;

/// The last picture of each URL checked, oldest first; `rev` grows with each picture kept.
#[derive(Default)]
pub struct Thumbnails {
    kept: Vec<(String, Value)>,
    next: u64,
}

impl Thumbnails {
    /// Keeps `image` (`{ mime, data }`) as `url`'s picture, dropping the oldest past [`KEPT`];
    /// answers its `rev`.
    pub fn keep(&mut self, url: &str, image: Value) -> u64 {
        self.forget(url);
        self.next += 1;
        self.kept.push((url.to_owned(), image));
        if self.kept.len() > KEPT {
            self.kept.remove(0);
        }
        self.next
    }

    pub fn get(&self, url: &str) -> Option<&Value> {
        self.kept.iter().find(|(u, _)| u == url).map(|(_, image)| image)
    }

    pub fn forget(&mut self, url: &str) {
        self.kept.retain(|(u, _)| u != url);
    }
}

/// The kind of a refusal of `browser.check`, from the core's words (crates/papote-core
/// plugin/browser/check.rs and origin.rs; crates/papote-plugin-host requests_browser_check.rs).
pub fn kind_of(message: &str) -> &'static str {
    if message.contains("another check of this plugin runs now") {
        "busy"
    } else if message.contains(" is not checked: ") || message.contains(" is a private network address") {
        "host"
    } else if message.contains("did not answer within") || message.contains("did not finish loading within") {
        "timeout"
    } else {
        "failed"
    }
}

/// The URL a check asks for: an `http` or `https` address of 1 to [`MAX_URL`] characters.
fn url_of(params: &Value) -> Result<&str, RpcError> {
    let url = params["url"].as_str().map(str::trim).unwrap_or_default();
    let lower = url.to_ascii_lowercase();
    let web = lower.starts_with("http://") || lower.starts_with("https://");
    if !web || url.chars().count() > MAX_URL || url.chars().any(char::is_control) {
        return Err(RpcError::invalid_params(format!("url.check: url must be an http or https address of at most {MAX_URL} characters")));
    }
    Ok(url)
}

impl Browser {
    /// `url.check { url }`: the core's `BrowserChecked`, its thumbnail replaced by
    /// `{ width, height, rev }` (the bytes kept here for `url.thumbnail`), or a refusal whose
    /// `data` is `{ kind, message }`.
    pub fn check(&mut self, params: &Value) -> Result<Value, RpcError> {
        let url = url_of(params)?.to_owned();
        let asked = json!({ "v": BROWSER_API, "url": url, "thumbnail": true, "timeoutMs": CHECK_TIMEOUT_MS });
        let mut answer = self.ask(BROWSER_CHECK, &asked).map_err(|why| {
            let kind = kind_of(&why);
            RpcError::new(-32002, why.clone()).with_data(json!({ "kind": kind, "message": why }))
        })?;
        let picture = answer.as_object_mut().and_then(|fields| fields.remove("thumbnail"));
        match picture.as_ref().and_then(image_of) {
            Some((image, width, height)) => {
                let rev = self.thumbnails.keep(&url, image);
                answer["thumbnail"] = json!({ "width": width, "height": height, "rev": rev });
            }
            None => self.thumbnails.forget(&url),
        }
        Ok(answer)
    }

    /// `url.thumbnail { url }`: `ui-image`'s `{ mime, data }` of the last check of `url`.
    pub fn thumbnail(&self, params: &Value) -> Result<Value, RpcError> {
        let url = params["url"].as_str().map(str::trim).unwrap_or_default();
        self.thumbnails.get(url).cloned().ok_or_else(|| RpcError::new(-32002, "url.thumbnail: no picture of this address is kept; check it again"))
    }
}

/// The core's `BrowserThumbnail` as `ui-image` reads it, with its size; none when malformed.
fn image_of(thumbnail: &Value) -> Option<(Value, u64, u64)> {
    let mime = thumbnail["mimeType"].as_str()?;
    let data = thumbnail["data"].as_str()?;
    let width = thumbnail["width"].as_u64()?;
    let height = thumbnail["height"].as_u64()?;
    if data.is_empty() || !mime.starts_with("image/") {
        return None;
    }
    Some((json!({ "mime": mime, "data": data }), width, height))
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
