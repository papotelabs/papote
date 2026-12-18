//! The one link an end action may give to what it made (a pull request, a release page), read
//! from the plugin's `end` answer as `link` and carried to the shell with `conversation.end`'s
//! result. Generic: any plugin's end action may give one, not only Git's.
//!
//! The action is done when its answer is read, so a link out of shape is **dropped**, never a
//! failure of the end: the conversation still ends with the plugin's message and warnings.
//! What the shell receives is safe to draw as a clickable link: an `https:` address with a
//! host and no credentials, at most [`MAX_LINK_URL`] characters, and a one-line title.

use super::working_folder::cut;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// Longest link title, in characters; longer is cut.
pub const MAX_LINK_TITLE: usize = 120;
/// Longest link address, in characters, as given and as normalised; longer drops the link.
pub const MAX_LINK_URL: usize = 2_000;

/// A link to what an end action made, for the end's toast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EndLink {
    /// One line, 1 to 120 characters ("Pull request #42"), shown as text.
    pub title: String,
    /// An `https:` address with a host and no user or password, at most 2,000 characters,
    /// normalised (WHATWG). Opened in the person's browser.
    pub url: String,
}

/// The checked `link` of an `end` answer: `None` when absent, `null` or out of shape (not an
/// object, a title empty or not text, an address that does not parse, is not `https:`, has no
/// host, carries credentials or is too long).
pub fn link_of(answer: &Value) -> Option<EndLink> {
    let link = answer.get("link")?;
    let title = link.get("title")?.as_str()?;
    let title = cut(title.lines().next().unwrap_or("").trim(), MAX_LINK_TITLE);
    if title.is_empty() {
        return None;
    }
    let url = https_url(link.get("url")?.as_str()?)?;
    Some(EndLink { title, url })
}

/// `raw` parsed and normalised when it is an `https:` address with a host, no credentials,
/// and at most [`MAX_LINK_URL`] characters before and after normalising.
fn https_url(raw: &str) -> Option<String> {
    if raw.chars().count() > MAX_LINK_URL {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    let fits = url.scheme() == "https"
        && url.host_str().is_some_and(|h| !h.is_empty())
        && url.username().is_empty()
        && url.password().is_none()
        && url.as_str().chars().count() <= MAX_LINK_URL;
    fits.then(|| url.as_str().to_owned())
}

#[cfg(test)]
#[path = "end_link_tests.rs"]
mod tests;
