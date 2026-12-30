//! A page's JavaScript dialogs (`alert`, `confirm`, `prompt`, `beforeunload`), answered at once
//! (review R17).
//!
//! A headless page shows no dialog, and an open one blocks the page's main thread: every
//! `read`, `click` and `wait_for` would wait out its timeout, and a `beforeunload` prompt would
//! hold the next `open`. So the core answers each as it opens (`Page.javascriptDialogOpening`,
//! `Page.handleJavaScriptDialog`) and writes it in the page's log as a console line of level
//! `dialog`, its message page content like any console text:
//!
//! - `alert`: accepted (its only button);
//! - `beforeunload`: accepted, so the page leaves as asked;
//! - `confirm`: accepted when the owner's own input caused it (an agent's `click`, `type` or
//!   `press` under way: the agent clicked "Delete" and meant it), else dismissed;
//! - `prompt`: dismissed, there being no text to give.

use crate::client::{CALL_TIMEOUT, CdpClient};
use crate::page::lock;
use crate::page_log::PageLog;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Whether the owner's input call (click, type, press) runs on the page now.
#[derive(Debug, Clone, Default)]
pub(crate) struct Acting(Arc<AtomicBool>);

/// Marks the input call under way until dropped.
pub(crate) struct ActingNow(Arc<AtomicBool>);

impl Drop for ActingNow {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl Acting {
    /// Marks an input call of the owner as under way, until the answer is dropped.
    pub(crate) fn now(&self) -> ActingNow {
        self.0.store(true, Ordering::SeqCst);
        ActingNow(self.0.clone())
    }

    fn is_on(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Whether a dialog of `kind` is accepted, `acting` telling whether the owner's input call
/// caused it; and why, for the log.
pub(crate) fn answer(kind: &str, acting: bool) -> (bool, &'static str) {
    match kind {
        "alert" => (true, "accepted"),
        "beforeunload" => (true, "accepted: the page leaves"),
        "confirm" if acting => (true, "accepted: the agent's input opened it"),
        "confirm" => (false, "dismissed: no input of the agent opened it"),
        _ => (false, "dismissed"),
    }
}

/// Answers the dialog `params` tells of on `session`, and logs it.
pub(crate) fn on_opening(
    client: &CdpClient,
    session: &str,
    params: &Value,
    acting: &Acting,
    log: &Arc<Mutex<PageLog>>,
) {
    let kind = params
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("alert");
    let message = params.get("message").and_then(Value::as_str).unwrap_or("");
    let (accept, how) = answer(kind, acting.is_on());
    let url = params.get("url").and_then(Value::as_str).unwrap_or("");
    lock(log).dialog(kind, message, how, url);
    let client = client.clone();
    let session = session.to_owned();
    tokio::spawn(async move {
        // A page gone meanwhile has no dialog left.
        let _ = client
            .call(
                Some(&session),
                "Page.handleJavaScriptDialog",
                json!({ "accept": accept }),
                CALL_TIMEOUT,
            )
            .await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dialog_is_answered_by_its_kind_and_who_caused_it() {
        assert!(answer("alert", false).0);
        assert!(answer("beforeunload", false).0);
        assert!(answer("confirm", true).0);
        assert!(!answer("confirm", false).0);
        assert!(!answer("prompt", true).0);
    }

    #[test]
    fn acting_lasts_as_long_as_its_mark() {
        let acting = Acting::default();
        {
            let _now = acting.now();
            assert!(acting.is_on());
        }
        assert!(!acting.is_on());
    }
}
