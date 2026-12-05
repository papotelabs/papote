//! `browser.audit` (build piece 6): an accessibility run of axe-core, bundled with Papote and
//! injected into the page, its violations summarised.
//!
//! **Bundled, never fetched.** axe-core 4.14.1 (`vendor/axe-core/axe.min.js`, MPL-2.0, its
//! licence beside it) is compiled into the core and evaluated over the debugging channel.
//! Evaluating a script is no request of the page's, so piece 4's guard, which holds an agent's
//! page to its origin rules through CDP's `Fetch`, never sees it; and DevTools evaluation is not
//! held to the page's Content-Security-Policy.
//!
//! **In a world of its own.** axe runs in an isolated world of the page's main frame
//! (`Page.createIsolatedWorld`): it reads the same document, but the page's scripts cannot see
//! it, replace its functions or forge its result, and it leaves nothing in the page's globals.
//! Frames are not audited (`iframes: false`): axe would need injecting into each.

use crate::client::CALL_TIMEOUT;
use crate::page::{Page, failed};
use papote_core::plugin::browser::{
    AUDIT_EXAMPLES, AUDIT_SUMMARY_CHARS, Audit, AuditParams, BrowserFailure, Violation,
};
use serde_json::{Value, json};
use std::time::Duration;

/// axe-core's minified build, as published on npm (integrity in `vendor/axe-core/README.md`).
const AXE_SOURCE: &str = include_str!("../vendor/axe-core/axe.min.js");
/// The version bundled; the run answers the one that actually ran.
pub(crate) const AXE_VERSION: &str = "4.14.1";
/// The isolated world's name, as the browser lists it.
const WORLD: &str = "papote-audit";
/// How long one run may take: axe on a large page takes seconds.
const AUDIT_TIMEOUT: Duration = Duration::from_secs(60);

/// The run: axe on the part `params` names, its result summarised in the page so only the
/// summary crosses the channel. Answers `{ missing: true }` when the selector matches nothing,
/// `{ invalid: true }` when it cannot be parsed.
pub(crate) fn run_script(params: &AuditParams) -> String {
    let options = if params.tags.is_empty() {
        json!({ "iframes": false, "resultTypes": ["violations"] })
    } else {
        json!({ "iframes": false, "resultTypes": ["violations"],
                "runOnly": { "type": "tag", "values": params.tags } })
    };
    format!(
        r#"(async () => {{
const selector = {selector};
if (selector !== null) {{
  try {{ if (document.querySelectorAll(selector).length === 0) return {{ missing: true }}; }}
  catch (e) {{ return {{ invalid: true }}; }}
}}
const result = await axe.run(selector === null ? document : selector, {options});
const target = (t) => (Array.isArray(t) ? t.join(' >>> ') : String(t));
return {{
  version: axe.version,
  violations: result.violations.map((v) => ({{
    id: v.id, impact: v.impact || null, help: v.help, helpUrl: v.helpUrl, nodes: v.nodes.length,
    examples: v.nodes.slice(0, {examples}).map((n) => ({{
      target: n.target.map(target).join(', '),
      summary: (n.failureSummary || '').slice(0, {summary}),
    }})),
  }})),
  passes: result.passes.length,
  incomplete: result.incomplete.length,
  inapplicable: result.inapplicable.length,
}};
}})()"#,
        selector = json!(params.selector),
        options = options,
        examples = AUDIT_EXAMPLES,
        summary = AUDIT_SUMMARY_CHARS,
    )
}

/// How bad an axe impact is, worst first.
fn rank(impact: Option<&str>) -> u8 {
    match impact {
        Some("critical") => 0,
        Some("serious") => 1,
        Some("moderate") => 2,
        Some("minor") => 3,
        _ => 4,
    }
}

/// The run's summary as the answer's parts: the version and the violations, worst first.
pub(crate) fn summarise(run: &Value) -> Result<(String, Vec<Violation>, [u32; 3]), String> {
    let mut violations: Vec<Violation> =
        serde_json::from_value(run.get("violations").cloned().unwrap_or(Value::Null))
            .map_err(|e| format!("axe's result is unreadable: {e}"))?;
    violations.sort_by_key(|v| rank(v.impact.as_deref()));
    for violation in &mut violations {
        violation.examples.truncate(AUDIT_EXAMPLES);
        for node in &mut violation.examples {
            if let Some((cut, _)) = node.summary.char_indices().nth(AUDIT_SUMMARY_CHARS) {
                node.summary.truncate(cut);
            }
        }
    }
    let count = |key: &str| {
        run.get(key)
            .and_then(Value::as_u64)
            .map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX))
    };
    let version = run
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or(AXE_VERSION)
        .to_owned();
    Ok((
        version,
        violations,
        [count("passes"), count("incomplete"), count("inapplicable")],
    ))
}

impl Page {
    /// Runs axe-core on the page, or the part `params.selector` names.
    pub(crate) async fn audit(&self, params: &AuditParams) -> Result<Audit, BrowserFailure> {
        let world = self
            .call(
                "Page.createIsolatedWorld",
                json!({ "frameId": self.main_frame, "worldName": WORLD }),
            )
            .await?;
        let context = world
            .get("executionContextId")
            .and_then(Value::as_i64)
            .ok_or_else(|| BrowserFailure::Failed("the browser made no world for axe".into()))?;
        self.evaluate_in(context, AXE_SOURCE, CALL_TIMEOUT).await?;
        let run = self
            .evaluate_in(context, &run_script(params), AUDIT_TIMEOUT)
            .await?;
        if run.get("missing") == Some(&Value::Bool(true)) {
            let selector = params.selector.as_deref().unwrap_or_default();
            return Err(BrowserFailure::Failed(format!(
                "no element on the page matches the selector {selector:?}"
            )));
        }
        if run.get("invalid") == Some(&Value::Bool(true)) {
            let selector = params.selector.as_deref().unwrap_or_default();
            return Err(BrowserFailure::Failed(format!(
                "the selector {selector:?} is not a valid selector"
            )));
        }
        let (axe, violations, [passes, incomplete, inapplicable]) =
            summarise(&run).map_err(BrowserFailure::Failed)?;
        let place = self.place().await?;
        Ok(Audit {
            url: place.url,
            title: place.title,
            axe,
            violations,
            passes,
            incomplete,
            inapplicable,
        })
    }

    /// Runs `expression` in the execution context `context`, waiting `timeout`; answers its
    /// value, a thrown error being the failure.
    async fn evaluate_in(
        &self,
        context: i64,
        expression: &str,
        timeout: Duration,
    ) -> Result<Value, BrowserFailure> {
        let params = json!({ "expression": expression, "contextId": context,
                             "returnByValue": true, "awaitPromise": true });
        let answer = self
            .client
            .call(Some(self.session()), "Runtime.evaluate", params, timeout)
            .await
            .map_err(failed)?;
        if let Some(details) = answer.get("exceptionDetails") {
            let text = details
                .pointer("/exception/description")
                .or_else(|| details.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("the audit's script failed");
            return Err(BrowserFailure::Failed(format!("axe failed: {text}")));
        }
        Ok(answer
            .pointer("/result/value")
            .cloned()
            .unwrap_or(Value::Null))
    }
}

#[cfg(test)]
#[path = "audit_tests.rs"]
mod tests;
