//! Screenshots and accessibility audits (build piece 6): `browser.screenshot` and
//! `browser.audit` (wiki: Browser plugin › 2. Agent
//! tools, decision 6).
//!
//! **A screenshot is sized for the model and the plugin's message line.** The page part taken
//! is the window, the whole page or one element, cut at [`SCREENSHOT_CUT`] CSS pixels a side,
//! then scaled so its longer side is at most [`SCREENSHOT_MAX_SIDE`] pixels (1568, the
//! size past which the API scales an image down itself). Its file is at most
//! [`SCREENSHOT_MAX_BYTES`]: PNG when it fits, else JPEG of falling quality. That keeps it under
//! the core's image limits (5 MiB, 8000 px, `ImageLimits`) and, as base64 inside the plugin's
//! tool result, well under a plugin's 4 MiB message line (`plugin::mcp::MAX_LINE`).
//!
//! **The answer carries the image and where it was saved.** The engine saves each screenshot
//! as a file in Papote's data folder, never the workspace (threat model: a screenshot keeps
//! what the page showed). The plugin's tool relays the answer as an MCP `image` item, `data`
//! and `mimeType` as given, and `path` as its `_meta["papote/path"]` (decision 12), so a model
//! that reads images sees it and one that does not is told the path.

use super::input::{Locator, check_locator, locator};
use super::request::{check_query, fields_of};
use super::save_path::check_relative;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

/// The longest side of a screenshot, in pixels: the size past which the Anthropic
/// API scales an image down before the model sees it.
pub const SCREENSHOT_MAX_SIDE: u32 = 1568;
/// The most CSS pixels of the page a screenshot takes on a side: a longer page or element is
/// cut there (8000, the API's own limit per side).
pub const SCREENSHOT_CUT: u32 = 8000;
/// The largest screenshot file, in bytes: 2 MiB, 2.7 MiB as base64, so the plugin's tool result
/// holding it stays well under a plugin's 4 MiB message line, and under the core's 5 MiB an
/// image.
pub const SCREENSHOT_MAX_BYTES: usize = 2 * 1024 * 1024;
/// The extensions `saveTo` may end in.
pub const SAVE_TO_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg"];
/// The most `highlight` entries a screenshot takes.
pub const MAX_HIGHLIGHTS: usize = 10;
/// The longest `highlight` label, in characters.
pub const MAX_HIGHLIGHT_LABEL: usize = 60;
/// How many failing elements `audit` gives of each violation; `nodes` counts them all.
pub const AUDIT_EXAMPLES: usize = 5;
/// The longest summary of one failing element, in characters.
pub const AUDIT_SUMMARY_CHARS: usize = 500;
/// The most tags `audit` takes.
const MAX_AUDIT_TAGS: usize = 16;
/// The longest tag, in characters (`wcag21aa`, `best-practice`, `EN-301-549`).
const MAX_TAG: usize = 40;

/// `browser.screenshot`: the window (default), the whole page (`fullPage`), or one element by
/// `selector` or by the `text` it shows.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserScreenshotParams")]
pub struct ScreenshotParams {
    /// An element: a CSS selector matching exactly one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selector: Option<String>,
    /// Instead of `selector`: the text the element shows, whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub text: Option<String>,
    /// The whole page rather than the window, cut at 8000 CSS pixels. Not with an element.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub full_page: bool,
    /// Also write the image to this file, a path relative to the workspace folder ending in
    /// `.png`, `.jpg` or `.jpeg` (see [`SAVE_TO_EXTENSIONS`]). Checked here for its form, and by
    /// the host for where it lands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub save_to: Option<String>,
    /// Elements to outline before the image is taken, at most [`MAX_HIGHLIGHTS`]; each
    /// selector outlines every element it matches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<Highlight>>", optional)]
    pub highlight: Vec<Highlight>,
}

/// One `highlight` entry of a screenshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserHighlight")]
pub struct Highlight {
    /// A CSS selector: every element it matches is outlined.
    pub selector: String,
    /// A short text shown in a badge above the outline, at most [`MAX_HIGHLIGHT_LABEL`]
    /// characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub label: Option<String>,
}

/// What one `highlight` entry matched, in a screenshot's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserHighlighted")]
pub struct Highlighted {
    /// The entry's selector, as given.
    pub selector: String,
    /// How many elements it matched; 0 is not an error.
    pub matched: u32,
}

/// What a screenshot takes, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShotTarget {
    /// The window, as the page shows it now.
    Viewport,
    /// The whole page from its top, cut at [`SCREENSHOT_CUT`].
    FullPage,
    /// One element.
    Element(Locator),
}

impl ScreenshotParams {
    /// What to take.
    pub fn target(&self) -> ShotTarget {
        match locator(&self.selector, &self.text, Locator::Text) {
            Some(element) => ShotTarget::Element(element),
            None if self.full_page => ShotTarget::FullPage,
            None => ShotTarget::Viewport,
        }
    }
}

/// What a screenshot shows, in its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserShotOf")]
pub enum ShotOf {
    /// The window.
    Viewport,
    /// The whole page.
    FullPage,
    /// One element.
    Element,
}

/// `browser.screenshot`'s answer: the image, base64, and the file it was saved as.
///
/// A plugin returns it to the model as one MCP `image` item: `{ "type": "image", "data":
/// data, "mimeType": mimeType, "_meta": { "papote/path": path } }`, beside a text item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserScreenshot")]
pub struct Screenshot {
    /// The page's address.
    pub url: String,
    /// Its title (page content).
    pub title: String,
    /// What was taken.
    pub of: ShotOf,
    /// The element, in a few words (page content); for `of: "element"` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub element: Option<String>,
    /// `image/png`, or `image/jpeg` when a PNG would have been over [`SCREENSHOT_MAX_BYTES`].
    pub mime_type: String,
    /// The image file, base64.
    pub data: String,
    /// In pixels.
    pub width: u32,
    /// In pixels.
    pub height: u32,
    /// The file's size in bytes, at most [`SCREENSHOT_MAX_BYTES`].
    pub bytes: u32,
    /// Image pixels per CSS pixel: below 1 when the part taken was scaled down to
    /// [`SCREENSHOT_MAX_SIDE`].
    pub scale: f64,
    /// Whether the page or the element was longer than [`SCREENSHOT_CUT`] CSS pixels on a side,
    /// and cut there.
    pub cut: bool,
    /// The saved file, in Papote's data folder.
    pub path: String,
    /// When `saveTo` was given: the file the image was also written to, relative to the
    /// workspace folder and `/`-separated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub saved_to: Option<String>,
    /// When `highlight` was given: each entry's selector and how many elements it matched.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<Highlighted>>", optional)]
    pub highlighted: Vec<Highlighted>,
}

/// `browser.audit`: an axe-core run on the page, or on one element and what it holds.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserAuditParams")]
pub struct AuditParams {
    /// The part to audit: a CSS selector, every element it matches and what they hold; the
    /// whole page when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selector: Option<String>,
    /// Only the rules of these axe tags (`wcag2a`, `wcag2aa`, `wcag21aa`, `best-practice`…);
    /// axe's default rules when absent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub tags: Vec<String>,
}

/// `browser.audit`'s answer: axe's violations, summarised, and how many rules passed, need a
/// person's review or did not apply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserAudit")]
pub struct Audit {
    /// The page's address.
    pub url: String,
    /// Its title (page content).
    pub title: String,
    /// The axe-core version that ran.
    pub axe: String,
    /// The rules that failed, worst impact first.
    pub violations: Vec<Violation>,
    /// Rules that passed.
    pub passes: u32,
    /// Rules axe could not decide, for a person to check.
    pub incomplete: u32,
    /// Rules with nothing to check on this page.
    pub inapplicable: u32,
}

/// One rule that failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserAuditViolation")]
pub struct Violation {
    /// The axe rule (`color-contrast`, `image-alt`).
    pub id: String,
    /// `critical`, `serious`, `moderate` or `minor`; `null` when axe gave none.
    pub impact: Option<String>,
    /// What the rule asks, in axe's words.
    pub help: String,
    /// Where axe explains it.
    pub help_url: String,
    /// How many elements fail it.
    pub nodes: u32,
    /// The first of them, at most [`AUDIT_EXAMPLES`].
    pub examples: Vec<ViolationNode>,
}

/// One failing element.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserAuditNode")]
pub struct ViolationNode {
    /// A CSS selector that finds it, as axe writes it.
    pub target: String,
    /// What to fix, in axe's words, cut at [`AUDIT_SUMMARY_CHARS`]. It can quote the page's
    /// attribute values, so from an agent's page it comes marked untrusted.
    pub summary: String,
}

pub(super) fn parse_screenshot(fields: Map<String, Value>) -> Result<ScreenshotParams, String> {
    let params: ScreenshotParams = fields_of(fields)?;
    check_locator(&params.selector, ("text", &params.text), false)?;
    if params.full_page && (params.selector.is_some() || params.text.is_some()) {
        return Err("fullPage takes the whole page: give it or an element, not both".into());
    }
    if let Some(save_to) = &params.save_to {
        check_relative("saveTo", save_to, SAVE_TO_EXTENSIONS)?;
    }
    if params.highlight.len() > MAX_HIGHLIGHTS {
        return Err(format!("give at most {MAX_HIGHLIGHTS} highlight entries"));
    }
    for entry in &params.highlight {
        check_query("highlight selector", &entry.selector)?;
        let long = entry.label.as_deref().map(|l| l.chars().count());
        if long.is_some_and(|n| n > MAX_HIGHLIGHT_LABEL) {
            return Err(format!(
                "a highlight label must be at most {MAX_HIGHLIGHT_LABEL} characters"
            ));
        }
    }
    Ok(params)
}

pub(super) fn parse_audit(fields: Map<String, Value>) -> Result<AuditParams, String> {
    let params: AuditParams = fields_of(fields)?;
    if let Some(selector) = &params.selector {
        check_query("selector", selector)?;
    }
    if params.tags.len() > MAX_AUDIT_TAGS {
        return Err(format!("give at most {MAX_AUDIT_TAGS} tags"));
    }
    let bad = |t: &String| {
        t.is_empty()
            || t.len() > MAX_TAG
            || !t
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if let Some(tag) = params.tags.iter().find(|t| bad(t)) {
        return Err(format!(
            "tag {tag:?} is not an axe tag (letters, digits, `-`, `_` and `.`, at most \
             {MAX_TAG})"
        ));
    }
    Ok(params)
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;
