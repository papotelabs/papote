//! `browser.layout`: a script over the page's boxes and styles that finds display defects.
//!
//! **In the core's world.** Like axe for `audit`, the script runs in the core's isolated world of
//! the page's main frame ([`crate::world`]): it reads the same document, but the page's scripts
//! cannot see it, replace its functions or forge its result. It is evaluated, not requested, so
//! the origin guard never sees it, and it leaves nothing in the page.
//!
//! **The script** is the files of `layout/`, joined into one arrow function that takes the
//! selector and the limits and answers the defects by kind. It looks at visible elements only
//! (not `display: none`, `visibility: hidden`, transparent, under 2 px, or in an `aria-hidden`
//! subtree that is off the page). The Rust side orders the kinds worst first, puts Papote's
//! words on each and cuts what the script could not know to cut.

use crate::client::CALL_TIMEOUT;
use crate::page::Page;
use crate::world::thrown;
use papote_core::plugin::browser::{
    BrowserFailure, LAYOUT_EXAMPLES, LAYOUT_SUMMARY_CHARS, Layout, LayoutChecked, LayoutDefect,
    LayoutParams, layout_help, layout_rank,
};
use serde_json::{Value, json};
use std::time::Duration;

/// The script's parts, in the order they run; the first opens the function, the last closes it.
const SCRIPT: &str = concat!(
    include_str!("../layout/1_base.js"),
    include_str!("../layout/2_text.js"),
    include_str!("../layout/3_boxes.js"),
    include_str!("../layout/4_media.js"),
    include_str!("../layout/5_align.js"),
    include_str!("../layout/6_answer.js"),
);
/// How long one check may take: a page of thousands of elements takes a second or two.
const LAYOUT_TIMEOUT: Duration = CALL_TIMEOUT;

/// The check as one expression: the script called with the selector and the limits.
pub(crate) fn run_script(params: &LayoutParams) -> String {
    format!(
        "({SCRIPT})({selector}, {examples}, {summary})",
        selector = json!(params.selector),
        examples = LAYOUT_EXAMPLES,
        summary = LAYOUT_SUMMARY_CHARS,
    )
}

/// The script's answer as the request's parts: the defects, worst first, each with its words,
/// at most [`LAYOUT_EXAMPLES`] examples and summaries cut at [`LAYOUT_SUMMARY_CHARS`]; and what
/// was looked at.
pub(crate) fn summarise(run: &Value) -> Result<(Vec<LayoutDefect>, LayoutChecked), String> {
    let mut defects: Vec<LayoutDefect> =
        serde_json::from_value(run.get("defects").cloned().unwrap_or(Value::Null))
            .map_err(|e| format!("the layout check's result is unreadable: {e}"))?;
    let checked: LayoutChecked =
        serde_json::from_value(run.get("checked").cloned().unwrap_or(Value::Null))
            .map_err(|e| format!("the layout check's counts are unreadable: {e}"))?;
    defects.retain(|d| d.count > 0);
    defects.sort_by_key(|d| layout_rank(&d.kind));
    for defect in &mut defects {
        defect.help = layout_help(&defect.kind).unwrap_or_default().to_owned();
        defect.examples.truncate(LAYOUT_EXAMPLES);
        for example in &mut defect.examples {
            if let Some((cut, _)) = example.summary.char_indices().nth(LAYOUT_SUMMARY_CHARS) {
                example.summary.truncate(cut);
            }
        }
    }
    Ok((defects, checked))
}

/// The address and title the script read in the same run as the defects, so both name the same
/// document even when the page navigates between two calls; empty when the run lacks them.
pub(crate) fn place_of(run: &Value) -> (String, String) {
    let text = |key: &str| {
        run.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    (text("url"), text("title"))
}

impl Page {
    /// Checks the page, or the part `params.selector` names, for display defects.
    pub(crate) async fn layout(&self, params: &LayoutParams) -> Result<Layout, BrowserFailure> {
        let call = json!({ "expression": run_script(params), "returnByValue": true });
        let answer = self.evaluate_in_world(call, LAYOUT_TIMEOUT).await?;
        if let Some(details) = answer.get("exceptionDetails") {
            let (BrowserFailure::Failed(text) | BrowserFailure::Invalid(text)) = thrown(details);
            return Err(BrowserFailure::Failed(format!(
                "the layout check failed: {text}"
            )));
        }
        let run = answer.pointer("/result/value").unwrap_or(&Value::Null);
        let selector = params.selector.as_deref().unwrap_or_default();
        if run.get("missing") == Some(&Value::Bool(true)) {
            return Err(BrowserFailure::Failed(format!(
                "no element on the page matches the selector {selector:?}"
            )));
        }
        if run.get("invalid") == Some(&Value::Bool(true)) {
            return Err(BrowserFailure::Failed(format!(
                "the selector {selector:?} is not a valid selector"
            )));
        }
        let (defects, checked) = summarise(run).map_err(BrowserFailure::Failed)?;
        let (url, title) = place_of(run);
        Ok(Layout {
            url,
            title,
            defects,
            checked,
        })
    }
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
