//! The core's own world in a page: an isolated world of the main frame where every script the
//! core runs to read the page, find an element or audit it is evaluated (review R17).
//!
//! An isolated world shares the page's document but not its JavaScript: the page's scripts
//! cannot replace `querySelector` or `innerText` there to forge what `read` answers or where an
//! element is, nor throw a message of their choosing into the tool's error text. axe-core is
//! loaded into the same world once per document, not again at each `audit`.
//!
//! A world lives as long as its document. The page's events keep the list of the core's worlds
//! ([`track`]): made (`Runtime.executionContextCreated`), destroyed, or cleared by a navigation.
//! Scripts are evaluated by the world's `uniqueId` (`uniqueContextId`), which, unlike a context
//! id, is never reused by another renderer process, so a script never lands in the page's own
//! world after a navigation; a world gone meanwhile is made again, once.

use crate::client::{CALL_TIMEOUT, CdpError, Event};
use crate::page::{Page, failed};
use papote_core::plugin::browser::BrowserFailure;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::watch;

/// The world's name, as the browser lists it.
pub(crate) const WORLD: &str = "papote";
/// How long the browser has to report a world it made.
const WORLD_REPORTED: Duration = Duration::from_secs(5);
/// The longest text of a script's error, in characters: it can quote the page.
const MAX_ERROR: usize = 500;

/// The core's worlds of the main frame's current document: context id to unique id.
pub(crate) type Worlds = HashMap<i64, String>;

/// Keeps `worlds` up to date with `event`, for the main frame `main_frame`.
pub(crate) fn track(worlds: &watch::Sender<Worlds>, event: &Event, main_frame: &str) {
    let p = &event.params;
    match event.method.as_str() {
        "Runtime.executionContextCreated" => {
            let context = &p["context"];
            let ours = context.get("name").and_then(Value::as_str) == Some(WORLD)
                && context.pointer("/auxData/frameId").and_then(Value::as_str) == Some(main_frame);
            if let (true, Some(id), Some(unique)) = (
                ours,
                context.get("id").and_then(Value::as_i64),
                context.get("uniqueId").and_then(Value::as_str),
            ) {
                worlds.send_modify(|w| {
                    w.insert(id, unique.to_owned());
                });
            }
        }
        "Runtime.executionContextDestroyed" => {
            let id = p.get("executionContextId").and_then(Value::as_i64);
            let unique = p.get("executionContextUniqueId").and_then(Value::as_str);
            worlds.send_if_modified(|w| {
                let before = w.len();
                w.retain(|i, u| Some(*i) != id && Some(u.as_str()) != unique);
                w.len() != before
            });
        }
        "Runtime.executionContextsCleared" => {
            worlds.send_if_modified(|w| {
                let had = !w.is_empty();
                w.clear();
                had
            });
        }
        _ => {}
    }
}

/// A script's thrown error as the request's failure, cut: its text can come from the page.
pub(crate) fn thrown(details: &Value) -> BrowserFailure {
    let text = details
        .pointer("/exception/description")
        .or_else(|| details.get("text"))
        .and_then(Value::as_str)
        .unwrap_or("the page's script failed");
    let text = match text.char_indices().nth(MAX_ERROR) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    };
    BrowserFailure::Failed(text)
}

impl Page {
    /// `Runtime.evaluate` with `params` in the core's world, waiting `timeout`; the browser's
    /// answer as it is (a thrown error is the caller's to read).
    pub(crate) async fn evaluate_in_world(
        &self,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, BrowserFailure> {
        let mut retried = false;
        loop {
            let unique = self.world().await?;
            let mut params = params.clone();
            params["uniqueContextId"] = json!(unique);
            let answer = self
                .client
                .call(Some(self.session()), "Runtime.evaluate", params, timeout)
                .await;
            match answer {
                // The document changed under the world: once more, in the new document's.
                Err(CdpError::Protocol { message, .. })
                    if !retried && message.to_ascii_lowercase().contains("context") =>
                {
                    self.forget_world(&unique);
                    retried = true;
                }
                other => return other.map_err(failed),
            }
        }
    }

    /// Runs `expression` in the core's world and answers its value; a thrown error is the
    /// failure.
    pub(crate) async fn evaluate(&self, expression: &str) -> Result<Value, BrowserFailure> {
        let params =
            json!({ "expression": expression, "returnByValue": true, "awaitPromise": true });
        let answer = self.evaluate_in_world(params, CALL_TIMEOUT).await?;
        if let Some(details) = answer.get("exceptionDetails") {
            return Err(thrown(details));
        }
        Ok(answer
            .pointer("/result/value")
            .cloned()
            .unwrap_or(Value::Null))
    }

    /// The unique id of the core's world in the main frame's document, made when there is none.
    async fn world(&self) -> Result<String, BrowserFailure> {
        if let Some(unique) = self.worlds.borrow().values().next() {
            return Ok(unique.clone());
        }
        let made = self
            .call(
                "Page.createIsolatedWorld",
                json!({ "frameId": self.main_frame, "worldName": WORLD }),
            )
            .await?;
        let id = made
            .get("executionContextId")
            .and_then(Value::as_i64)
            .ok_or_else(|| BrowserFailure::Failed("the browser made no world for Papote".into()))?;
        let mut worlds = self.worlds.subscribe();
        let reported =
            tokio::time::timeout(WORLD_REPORTED, worlds.wait_for(|w| w.contains_key(&id))).await;
        match reported {
            Ok(Ok(worlds)) => Ok(worlds.get(&id).cloned().unwrap_or_default()),
            _ => Err(BrowserFailure::Failed(
                "the browser did not report the world it made for Papote".into(),
            )),
        }
    }

    /// Forgets a world the browser no longer knows.
    fn forget_world(&self, unique: &str) {
        self.worlds.send_if_modified(|w| {
            let before = w.len();
            w.retain(|_, u| u != unique);
            w.len() != before
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(method: &str, params: Value) -> Event {
        Event {
            method: method.into(),
            params,
        }
    }

    #[test]
    fn only_the_cores_world_of_the_main_frame_is_kept_until_it_goes() {
        let (worlds, seen) = watch::channel(Worlds::new());
        let created = |id: i64, name: &str, frame: &str| {
            event(
                "Runtime.executionContextCreated",
                json!({ "context": { "id": id, "name": name, "uniqueId": format!("u{id}"),
                    "auxData": { "frameId": frame, "isDefault": false } } }),
            )
        };
        track(&worlds, &created(1, "", "F"), "F");
        track(&worlds, &created(2, WORLD, "child"), "F");
        track(&worlds, &created(3, WORLD, "F"), "F");
        assert_eq!(*seen.borrow(), Worlds::from([(3, "u3".to_owned())]));
        track(
            &worlds,
            &event(
                "Runtime.executionContextDestroyed",
                json!({ "executionContextId": 3, "executionContextUniqueId": "u3" }),
            ),
            "F",
        );
        assert!(seen.borrow().is_empty());
        track(&worlds, &created(4, WORLD, "F"), "F");
        track(
            &worlds,
            &event("Runtime.executionContextsCleared", json!({})),
            "F",
        );
        assert!(seen.borrow().is_empty());
    }

    #[test]
    fn a_thrown_error_is_cut() {
        let long = "x".repeat(MAX_ERROR + 10);
        let failure = thrown(&json!({ "exception": { "description": long } }));
        let BrowserFailure::Failed(text) = failure else {
            panic!("a failure");
        };
        assert_eq!(text.chars().count(), MAX_ERROR + 1);
        assert!(text.ends_with('…'));
    }
}
