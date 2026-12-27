//! `browser.layout`: a mechanical check of the page's boxes for display defects (text cut off,
//! content spilling out, overlaps, broken images, controls out of the window, near-misses in
//! alignment).
//!
//! **A heuristic, not a review.** The engine runs a script in the core's own world of the page
//! ([`LAYOUT_KINDS`] names what it looks for), on the visible elements only, and answers the
//! defects it found, worst first, each kind with its count and a few examples. It sees boxes and
//! styles, never pixels: a wrong icon, a wrong colour or odd spacing pass unseen, and a clean
//! answer is no proof that the page looks right. A screenshot is the other half.

use super::request::{check_query, fields_of};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

/// How many elements `layout` gives of each kind of defect; `count` counts them all.
pub const LAYOUT_EXAMPLES: usize = 5;
/// The longest summary of one element, in characters.
pub const LAYOUT_SUMMARY_CHARS: usize = 300;

/// Every kind of defect `layout` reports, worst first, with what it says in words. The answer
/// lists the kinds found in this order.
pub const LAYOUT_KINDS: [(&str, &str); 9] = [
    (
        "page-overflow",
        "The page is wider than the window: part of it needs a horizontal scroll, or is cut off.",
    ),
    (
        "broken-image",
        "A picture or icon that did not load (an image with no pixels, an SVG with no size or a missing symbol, a failed CSS background, an icon font that is missing) or a link or button of size 0.",
    ),
    (
        "clipped-text",
        "Text cut off by its element's size while overflow is hidden, with no ellipsis to say so.",
    ),
    (
        "covered",
        "An interactive element whose centre another element covers: a click lands on the other one.",
    ),
    (
        "off-viewport",
        "An interactive element partly outside the window horizontally, where the page cannot scroll to it.",
    ),
    (
        "overflowing",
        "A box that spills visibly out of its container, which neither clips nor scrolls it.",
    ),
    (
        "overlap",
        "Sibling text or interactive elements whose boxes overlap, neither being an overlay.",
    ),
    (
        "misaligned",
        "Siblings almost aligned: tops, text baselines or left edges 1 to 3 px apart.",
    ),
    (
        "truncated",
        "Text cut by an ellipsis or a line clamp: usually intended, listed last so the full text can be checked.",
    ),
];

/// `browser.layout`: the whole page, or the part a selector names.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export, rename = "BrowserLayoutParams")]
pub struct LayoutParams {
    /// The part to check: a CSS selector, every element it matches and what they hold; the
    /// whole page when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selector: Option<String>,
}

/// `browser.layout`'s answer: the defects found, worst first, and what was looked at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserLayout")]
pub struct Layout {
    /// The page's address.
    pub url: String,
    /// Its title (page content).
    pub title: String,
    /// The kinds of defect found, worst first; empty when the check found none.
    pub defects: Vec<LayoutDefect>,
    /// How much it looked at.
    pub checked: LayoutChecked,
}

/// One kind of defect, with how many elements show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserLayoutDefect")]
pub struct LayoutDefect {
    /// The kind, one of [`LAYOUT_KINDS`]' names (`clipped-text`, `overlap`).
    pub kind: String,
    /// What the kind means, in Papote's words.
    #[serde(default)]
    pub help: String,
    /// How many elements show it.
    pub count: u32,
    /// The first of them, at most [`LAYOUT_EXAMPLES`].
    pub examples: Vec<LayoutExample>,
}

/// One element showing a defect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserLayoutExample")]
pub struct LayoutExample {
    /// A CSS selector that finds it.
    pub target: String,
    /// What is wrong, cut at [`LAYOUT_SUMMARY_CHARS`]. It quotes the page's text, so from an
    /// agent's page it comes marked untrusted.
    pub summary: String,
    /// The box's left edge, in CSS pixels from the page's left.
    pub x: i32,
    /// The box's top edge, from the page's top.
    pub y: i32,
    /// The box's width.
    pub width: u32,
    /// The box's height.
    pub height: u32,
}

/// What a `layout` run looked at: the visible elements it checked, by what they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "BrowserLayoutChecked")]
pub struct LayoutChecked {
    /// Visible elements looked at (not hidden, not zero-size).
    pub elements: u32,
    /// Of them, those that hold text of their own.
    pub text: u32,
    /// Of them, the links, buttons and fields.
    pub interactive: u32,
    /// Of them, the images and SVGs.
    pub images: u32,
    /// Whether the page held more elements than the check takes: the rest were not looked at.
    #[serde(default)]
    pub capped: bool,
}

/// What `kind` means, in words; `None` for a kind the check does not know.
pub fn layout_help(kind: &str) -> Option<&'static str> {
    LAYOUT_KINDS
        .iter()
        .find(|(name, _)| *name == kind)
        .map(|(_, help)| *help)
}

/// Where `kind` stands among [`LAYOUT_KINDS`], worst first; unknown kinds come last.
pub fn layout_rank(kind: &str) -> usize {
    LAYOUT_KINDS
        .iter()
        .position(|(name, _)| *name == kind)
        .unwrap_or(LAYOUT_KINDS.len())
}

pub(super) fn parse_layout(fields: Map<String, Value>) -> Result<LayoutParams, String> {
    let params: LayoutParams = fields_of(fields)?;
    if let Some(selector) = &params.selector {
        check_query("selector", selector)?;
    }
    Ok(params)
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
