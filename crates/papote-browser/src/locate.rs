//! Finding the element an input request names, and making it ready for input: scrolled into
//! view, visible, still and uncovered.

use crate::input_scripts as js;
use crate::page::{Page, lock};
use crate::world::thrown;
use papote_core::plugin::browser::{BrowserFailure, Locator, Point, Problems, mark_untrusted};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::Instant;

/// How long an element has to become visible and still before input gives up on it.
const ACTIONABLE_WITHIN: Duration = Duration::from_secs(5);
/// How often its box is measured meanwhile.
const MEASURE_EVERY: Duration = Duration::from_millis(50);
/// The object group the input requests' page objects are made in, released at their end.
const GROUP: &str = "papote-input";

/// An element of the page, held by the core for the length of one input request.
#[derive(Debug, Clone)]
pub(crate) struct Element {
    pub(crate) object_id: String,
    /// In a few words, for the answer (page content).
    pub(crate) description: String,
    /// Whether `type` can type into it.
    pub(crate) field: bool,
}

/// What the page logged since `before`.
pub(crate) fn added(before: Problems, after: Problems) -> Problems {
    Problems {
        console_errors: after.console_errors.saturating_sub(before.console_errors),
        exceptions: after.exceptions.saturating_sub(before.exceptions),
        failed_requests: after.failed_requests.saturating_sub(before.failed_requests),
        blocked_requests: after
            .blocked_requests
            .saturating_sub(before.blocked_requests),
    }
}

impl Page {
    /// Makes the page the front one of its window before input. A key the browser takes as
    /// its own shortcut (Edge's Ctrl+Shift+K duplicates the tab) can put another tab in front;
    /// the page behind it is hidden and renders no frames, so a wheel event would never be
    /// answered.
    pub(crate) async fn to_front(&self) -> Result<(), BrowserFailure> {
        self.call("Page.bringToFront", json!({})).await.map(|_| ())
    }

    /// The page's `words` (an element's description) as an error quotes them: between the
    /// untrusted markers when the caller is an agent ([`Page::marks_content`]), so the agent
    /// tells the page's words from the core's own; as they are for the person.
    pub(crate) fn page_words(&self, words: &str) -> String {
        match self.marks_content() {
            true => mark_untrusted(words),
            false => words.to_owned(),
        }
    }

    /// What the page has logged since its last `open`: on a tab shared with an agent, what the
    /// site shared logged alone, so an answer never counts another site's problems.
    pub(crate) fn problems(&self) -> Problems {
        let site = self.shared_site();
        lock(&self.log).problems_in(site.as_deref())
    }

    /// Runs `function` on the page object `object_id` with `args`, answering its value; a
    /// thrown error is the failure.
    pub(crate) async fn call_on(
        &self,
        object_id: &str,
        function: &str,
        args: &[Value],
    ) -> Result<Value, BrowserFailure> {
        let arguments: Vec<Value> = args.iter().map(|v| json!({ "value": v })).collect();
        let answer = self
            .call(
                "Runtime.callFunctionOn",
                json!({
                    "objectId": object_id, "functionDeclaration": function,
                    "arguments": arguments, "returnByValue": true, "awaitPromise": true,
                }),
            )
            .await?;
        value_of(answer)
    }

    /// Frees the page objects the input request held. A page already gone frees them itself.
    pub(crate) async fn release_input(&self) {
        let _ = self
            .call(
                "Runtime.releaseObjectGroup",
                json!({ "objectGroup": GROUP }),
            )
            .await;
    }

    /// The one element `locator` names; `field` looks among the fields by their label.
    pub(crate) async fn element(&self, locator: &Locator) -> Result<Element, BrowserFailure> {
        let (expression, what) = match locator {
            Locator::Selector(s) => (js::by_selector(s), format!("the selector {s:?}")),
            Locator::Text(t) => (js::by_text(t, false), format!("the text {t:?}")),
            Locator::Label(l) => (js::by_text(l, true), format!("the label {l:?}")),
        };
        let answer = self
            .evaluate_in_world(
                json!({ "expression": expression, "objectGroup": GROUP, "returnByValue": false }),
                crate::client::CALL_TIMEOUT,
            )
            .await?;
        let result = object_of(&answer)?;
        if let Some(object_id) = result
            .get("objectId")
            .and_then(Value::as_str)
            .filter(|_| result.get("subtype").and_then(Value::as_str) == Some("node"))
        {
            let described = self.call_on(object_id, &js::describe(), &[]).await?;
            return Ok(Element {
                object_id: object_id.to_owned(),
                description: described
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("the element")
                    .to_owned(),
                field: described.get("field") == Some(&Value::Bool(true)),
            });
        }
        let value = result.get("value");
        if value.and_then(Value::as_str) == Some("invalid") {
            return Err(BrowserFailure::Failed(format!(
                "{what} is not a valid selector"
            )));
        }
        let shown = match locator {
            Locator::Selector(_) => "match",
            Locator::Text(_) => "show",
            Locator::Label(_) => "are fields named by",
        };
        Err(BrowserFailure::Failed(
            match value.and_then(Value::as_u64).unwrap_or(0) {
                0 => format!("no element on the page {shown} {what}"),
                n => format!("{n} elements {shown} {what}; name one with a selector"),
            },
        ))
    }

    /// Scrolls `element` into the middle of the window, waits up to 5 s for it to be visible
    /// and still, refuses when something else is at its centre, and answers that centre.
    pub(crate) async fn actionable_point(
        &self,
        element: &Element,
    ) -> Result<Point, BrowserFailure> {
        let deadline = Instant::now() + ACTIONABLE_WITHIN;
        let mut previous: Option<[f64; 4]> = None;
        let shape = js::shape();
        let point = loop {
            let measured = self.call_on(&element.object_id, &shape, &[]).await?;
            let number = |key: &str| measured.get(key).and_then(Value::as_f64).unwrap_or(0.0);
            let rect = [number("x"), number("y"), number("width"), number("height")];
            let visible = measured.get("visible") == Some(&Value::Bool(true));
            let still =
                previous.is_some_and(|p| p.iter().zip(rect).all(|(a, b)| (a - b).abs() < 0.5));
            if visible && still {
                break Point {
                    x: rect[0] + rect[2] / 2.0,
                    y: rect[1] + rect[3] / 2.0,
                };
            }
            if Instant::now() >= deadline {
                let what = self.page_words(&element.description);
                return Err(BrowserFailure::Failed(if visible {
                    format!("{what} kept moving for 5 s")
                } else {
                    format!("{what} is not visible")
                }));
            }
            previous = Some(rect);
            tokio::time::sleep(MEASURE_EVERY).await;
        };
        let covering = self
            .call_on(
                &element.object_id,
                &js::covering(),
                &[json!(point.x), json!(point.y)],
            )
            .await?;
        if let Some(covering) = covering.as_str() {
            return Err(BrowserFailure::Failed(format!(
                "{} is covered by {}",
                self.page_words(&element.description),
                self.page_words(covering)
            )));
        }
        Ok(point)
    }

    /// Where key events go now, described.
    pub(crate) async fn focused(&self) -> String {
        self.evaluate(&js::focused())
            .await
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| "the page (body)".into())
    }
}

/// The `result` of an evaluation; a thrown error is the failure.
fn object_of(answer: &Value) -> Result<&Value, BrowserFailure> {
    if let Some(details) = answer.get("exceptionDetails") {
        return Err(thrown(details));
    }
    answer
        .get("result")
        .ok_or_else(|| BrowserFailure::Failed("the browser's answer has no result".into()))
}

/// The value of a `returnByValue` evaluation.
fn value_of(answer: Value) -> Result<Value, BrowserFailure> {
    let result = object_of(&answer)?;
    Ok(result.get("value").cloned().unwrap_or(Value::Null))
}
