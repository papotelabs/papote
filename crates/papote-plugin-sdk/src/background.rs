//! Background activities: long work of the plugin told to the person by the tray at the end of
//! Papote's status bar (a fetch, an index being built, a sync), with an optional estimate and
//! progress. Needs no permission: an activity only displays. Papote signs it with the plugin
//! and its workspace, cuts the label at 80 characters and the detail at 200, and shows at most
//! 8 of a plugin at once per workspace: a begin past that is dropped, and the plugin's log
//! says so.
//!
//! A [`BackgroundActivity`] ends when dropped, so work that returns early or fails leaves
//! nothing in the tray; Papote also ends a plugin's activities when its process stops, and
//! when its component is started again (after a timeout or a trap). Keep the value for as long
//! as the work runs: in a local for work done within one call, in the plugin's own state for
//! work that spans calls (a child process polled by a timer).
//!
//! On `wasm32` each change goes out **at once**, through `host.notify`, while the handler
//! still runs, as a progress report does. A **native backend** calls [`send_on_stdout`] once
//! when it starts (or [`set_sender`] with its own writer): each change is then written at
//! once too, as one line of its stdout, from whichever thread makes it. Until a sender is set
//! (a test, a component's code built natively) changes are queued on their thread, for the
//! test to read with [`take_sent`].
//!
//! ```
//! use papote_plugin_sdk::background::{self, BackgroundBegin};
//!
//! {
//!     let fetch = BackgroundBegin::new("Fetching origin").expected_ms(4_000).start();
//!     fetch.set_progress(0.5);
//!     fetch.set_detail(Some("Receiving objects"));
//! } // Dropped: ended.
//! let sent = background::take_sent();
//! assert_eq!(sent.len(), 4);
//! assert!(sent[0].contains(r#""method":"background.begin""#));
//! assert!(sent[3].contains(r#""method":"background.end""#));
//! ```
//!
//! A backend that does not use this crate sends the same notifications itself:
//! `background.begin` `{ id, label, detail?, estimate?, progress? }`, `background.update`
//! `{ id, label?, detail?, estimate?, progress? }` (`null` clears a field) and `background.end`
//! `{ id }`, `id` a name of its own choosing (at most 64 bytes), `estimate`
//! `{ "remainingMs": n }` or `{ "endAt": <ms since the Unix epoch> }`, `progress` from 0 to 1.

use crate::rpc::notification;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

/// The notification that begins an activity.
pub const BACKGROUND_BEGIN: &str = "background.begin";
/// The notification that changes one.
pub const BACKGROUND_UPDATE: &str = "background.update";
/// The notification that ends one.
pub const BACKGROUND_END: &str = "background.end";

/// The names given to the activities begun without one.
static NEXT: AtomicU64 = AtomicU64::new(1);

#[cfg(not(target_arch = "wasm32"))]
thread_local! {
    static SENT: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A native backend's way out: one notification line, with no newline, to write to the server.
#[cfg(not(target_arch = "wasm32"))]
type Sender = Box<dyn Fn(String) + Send + Sync>;

/// The process's sender, set once; none: changes are queued in [`SENT`].
#[cfg(not(target_arch = "wasm32"))]
static SENDER: std::sync::OnceLock<Sender> = std::sync::OnceLock::new();

/// Natively, the notifications queued on this thread so far, oldest first, taken: what a test
/// reads. Nothing is queued once the process has a sender ([`set_sender`]), and a component
/// sends them at once and keeps none.
#[cfg(not(target_arch = "wasm32"))]
pub fn take_sent() -> Vec<String> {
    SENT.with_borrow_mut(std::mem::take)
}

/// Natively, sends every change from now on through `sender`, from whichever thread makes it:
/// it is given one notification as a line of JSON, with no newline, and writes it to the
/// server whole (never split by another thread's line). Call it once, before the first
/// activity begins. Returns false, and changes nothing, when the process already has a sender:
/// the first one stays.
#[cfg(not(target_arch = "wasm32"))]
pub fn set_sender(sender: impl Fn(String) + Send + Sync + 'static) -> bool {
    SENDER.set(Box::new(sender)).is_ok()
}

/// [`set_sender`] for a native backend that speaks the protocol on its stdio, as Papote starts
/// one: each change is one line of stdout, written and flushed under stdout's lock, so a
/// backend that writes its own lines under that lock too never sees one split. A stdout that
/// cannot be written is logged on stderr: the server is gone, and the backend's read of stdin
/// ends it.
#[cfg(not(target_arch = "wasm32"))]
pub fn send_on_stdout() -> bool {
    set_sender(|line| {
        if let Err(why) = write_line(&mut std::io::stdout().lock(), &line) {
            eprintln!("background: cannot write stdout: {why}");
        }
    })
}

/// Writes `line` and its newline in one write, then flushes.
#[cfg(not(target_arch = "wasm32"))]
fn write_line(out: &mut impl std::io::Write, line: &str) -> std::io::Result<()> {
    out.write_all(format!("{line}\n").as_bytes())?;
    out.flush()
}

fn send(method: &str, params: Value) {
    let line = notification(method, params);
    #[cfg(target_arch = "wasm32")]
    crate::component::host::notify(&line);
    #[cfg(not(target_arch = "wasm32"))]
    match SENDER.get() {
        Some(sender) => sender(line),
        None => SENT.with_borrow_mut(|sent| sent.push(line)),
    }
}

/// What begins an activity: its label, and what is known of it. [`BackgroundBegin::start`]
/// sends it.
#[derive(Debug, Clone, PartialEq)]
#[must_use = "nothing is shown until `start`"]
pub struct BackgroundBegin {
    key: Option<String>,
    label: String,
    detail: Option<String>,
    estimate: Option<Value>,
    progress: Option<f64>,
}

impl BackgroundBegin {
    /// An activity labelled `label`: what is being done, in a few plain words ("Fetching
    /// origin"). Papote puts it on one line and cuts it at 80 characters.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            key: None,
            label: label.into(),
            detail: None,
            estimate: None,
            progress: None,
        }
    }

    /// Names it `key` (at most 64 bytes) rather than by a counter: beginning the same name
    /// again replaces the activity, so work restarted shows once.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// More about it (a path, a step), cut at 200 characters.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// How long it is expected to take, in milliseconds.
    pub fn expected_ms(mut self, ms: u64) -> Self {
        self.estimate = Some(json!({ "remainingMs": ms }));
        self
    }

    /// When it is expected to end, in milliseconds since the Unix epoch.
    pub fn expected_end_at(mut self, at_ms: u64) -> Self {
        self.estimate = Some(json!({ "endAt": at_ms }));
        self
    }

    /// How far it already is, from 0 to 1.
    pub fn progress(mut self, progress: f64) -> Self {
        self.progress = Some(progress);
        self
    }

    /// Begins it: shown from now until the value returned is dropped.
    pub fn start(self) -> BackgroundActivity {
        let key = self
            .key
            .unwrap_or_else(|| format!("a{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        let mut params = json!({ "id": key, "label": self.label });
        if let Some(detail) = self.detail {
            params["detail"] = json!(detail);
        }
        if let Some(estimate) = self.estimate {
            params["estimate"] = estimate;
        }
        if let Some(progress) = self.progress {
            params["progress"] = json!(progress);
        }
        send(BACKGROUND_BEGIN, params);
        BackgroundActivity { key }
    }
}

/// One activity of the plugin, running: ended when dropped.
#[derive(Debug)]
#[must_use = "dropping it ends the activity at once"]
pub struct BackgroundActivity {
    key: String,
}

impl BackgroundActivity {
    /// Begins an activity labelled `label` with nothing else known of it.
    pub fn begin(label: impl Into<String>) -> Self {
        BackgroundBegin::new(label).start()
    }

    /// Its name, as Papote knows it among this plugin's.
    pub fn key(&self) -> &str {
        &self.key
    }

    fn update(&self, field: &str, value: Value) {
        let mut params = json!({ "id": self.key });
        params[field] = value;
        send(BACKGROUND_UPDATE, params);
    }

    /// Says what is being done now.
    pub fn set_label(&self, label: &str) {
        self.update("label", json!(label));
    }

    /// Says more about the step it is on; `None` shows none any more.
    pub fn set_detail(&self, detail: Option<&str>) {
        self.update("detail", json!(detail));
    }

    /// Says how far it is, from 0 to 1. A few times a second at most: Papote drops the excess.
    pub fn set_progress(&self, progress: f64) {
        self.update("progress", json!(progress));
    }

    /// Shows no progress any more: the work goes on, and how far it is is no longer known (a
    /// step that gives no figure after one that gave one).
    pub fn clear_progress(&self) {
        self.update("progress", Value::Null);
    }

    /// Says how long it is still expected to take, in milliseconds from now; `None` shows no
    /// estimate any more.
    pub fn set_expected_ms(&self, remaining_ms: Option<u64>) {
        let estimate = remaining_ms.map(|ms| json!({ "remainingMs": ms }));
        self.update("estimate", json!(estimate));
    }

    /// Ends it now: the same as dropping it, said aloud.
    pub fn end(self) {}
}

impl Drop for BackgroundActivity {
    fn drop(&mut self) {
        send(BACKGROUND_END, json!({ "id": self.key }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent() -> Vec<Value> {
        take_sent()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect()
    }

    #[test]
    fn an_activity_begins_with_what_is_known_and_ends_when_dropped() {
        take_sent();
        let work = BackgroundBegin::new("Indexing the wiki")
            .key("index")
            .detail("42 pages")
            .expected_ms(4_000)
            .progress(0.1)
            .start();
        assert_eq!(work.key(), "index");
        drop(work);
        assert_eq!(
            sent(),
            [
                json!({ "jsonrpc": "2.0", "method": "background.begin", "params": {
                    "id": "index", "label": "Indexing the wiki", "detail": "42 pages",
                    "estimate": { "remainingMs": 4000 }, "progress": 0.1 } }),
                json!({ "jsonrpc": "2.0", "method": "background.end", "params": { "id": "index" } }),
            ]
        );
    }

    #[test]
    fn each_change_is_an_update_of_one_field_and_none_clears_it() {
        take_sent();
        let work = BackgroundActivity::begin("Syncing");
        let key = work.key().to_owned();
        work.set_label("Syncing 2/3");
        work.set_detail(None);
        work.set_progress(0.66);
        work.clear_progress();
        work.set_expected_ms(Some(500));
        work.set_expected_ms(None);
        work.end();
        let params: Vec<Value> = sent().into_iter().map(|m| m["params"].clone()).collect();
        assert_eq!(
            params,
            [
                json!({ "id": key, "label": "Syncing" }),
                json!({ "id": key, "label": "Syncing 2/3" }),
                json!({ "id": key, "detail": null }),
                json!({ "id": key, "progress": 0.66 }),
                json!({ "id": key, "progress": null }),
                json!({ "id": key, "estimate": { "remainingMs": 500 } }),
                json!({ "id": key, "estimate": null }),
                json!({ "id": key }),
            ]
        );
    }

    #[test]
    fn a_line_goes_out_whole_with_its_newline() {
        let mut out = Vec::new();
        write_line(&mut out, r#"{"method":"background.end"}"#).unwrap();
        write_line(&mut out, "{}").unwrap();
        assert_eq!(out, b"{\"method\":\"background.end\"}\n{}\n");
    }

    #[test]
    fn activities_begun_without_a_name_get_one_each() {
        take_sent();
        let (a, b) = (
            BackgroundActivity::begin("a"),
            BackgroundActivity::begin("b"),
        );
        assert_ne!(a.key(), b.key());
        // A failure that unwinds past the work ends it too.
        let failed = std::panic::catch_unwind(|| {
            let _work = BackgroundActivity::begin("Doomed");
            panic!("the work failed");
        });
        assert!(failed.is_err());
        let methods: Vec<String> = sent()
            .iter()
            .map(|m| m["method"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(methods.iter().filter(|m| *m == BACKGROUND_END).count(), 1);
        drop((a, b));
    }
}
