//! What a plugin sends Papote unasked: the notifications of wiki: Plugin runtime › Protocol, and
//! the changes to its timers (wiki: Plugin runtime › As built: timers). Both are queued while a
//! message is handled and applied after its answer (by the component's entry, through
//! `host.notify` and `timers`), so a native test reads them from the queue. A handler's
//! progress ([`crate::progress`]) is the exception: a component sends it at once.

use crate::rpc::notification;
use serde_json::{Value, json};

/// The largest `view.event` data, as JSON bytes: Papote drops a larger one.
pub const MAX_EVENT_DATA: usize = 64 * 1024;
/// The longest `view.event` name or timer id, as a handler's name.
const MAX_NAME: usize = 64;
/// The shortest period of a timer, in milliseconds, as the runner allows
/// (`crates/papote-plugin-runner/src/timers.rs`).
pub const MIN_TIMER_MS: u32 = 50;

/// A change to the plugin's timers, applied after the current answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimerChange {
    /// Start timer `id`, or change it: a tick every `every_ms` milliseconds.
    Every {
        /// The timer's id, which its ticks carry.
        id: String,
        /// Its period, at least [`MIN_TIMER_MS`].
        every_ms: u32,
    },
    /// Stop timer `id`.
    Stop {
        /// The timer's id.
        id: String,
    },
}

/// The notifications to send and the timer changes to apply after the current answer, each in
/// order.
#[derive(Debug, Default)]
pub struct Outbox {
    notes: Vec<String>,
    timers: Vec<TimerChange>,
}

impl Outbox {
    /// Queues any notification, as JSON-RPC text.
    pub fn notify(&mut self, method: &str, params: Value) {
        self.notes.push(notification(method, params));
    }

    /// Queues a notification already made: natively, a progress report
    /// ([`Outbox::progress`]), which a component sends at once instead.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn notify_line(&mut self, line: String) {
        self.notes.push(line);
    }

    /// `status.changed`: status item `id` (a `shell.status` entry of the manifest) now shows
    /// `value` (`{ text, icon?, tooltip?, tone? }`).
    pub fn status(&mut self, id: &str, value: Value) {
        self.notify("status.changed", json!({ "id": id, "value": value }));
    }

    /// `view.event`: every running view of this plugin hears `name` with `data` (its
    /// `onNotice(name, …)`). Nothing is stored: a view that starts later asks with a call.
    ///
    /// `name` follows the handler-name rules (a letter, then letters, digits, `_` or `.`; at most
    /// 64; not `initialize` or `ping`) and `data` is at most [`MAX_EVENT_DATA`] as JSON; Papote
    /// would drop a message breaking either, so it is not queued, and the plugin's log says why.
    pub fn event(&mut self, name: &str, data: Value) {
        if !is_name(name) || matches!(name, "initialize" | "ping") {
            eprintln!(
                "view.event {name:?} not sent: the name must start with a letter and hold only letters, digits, '_' and '.' (at most {MAX_NAME})"
            );
            return;
        }
        let message = notification("view.event", json!({ "name": name, "data": data }));
        // The envelope around `data` is under 100 bytes; counting it errs on the safe side.
        if message.len() > MAX_EVENT_DATA {
            eprintln!("view.event {name:?} not sent: its data is over {MAX_EVENT_DATA} bytes");
            return;
        }
        self.notes.push(message);
    }

    /// `notice`: tells the person something outside any view (an action that failed, a service
    /// that stopped answering). Papote keeps it in the bell and shows a toast, its title signed
    /// with the plugin's name. `title` is one line (cut at 120 characters), `body` more if any
    /// (cut at 2000). Papote drops one sent within 5 s of the last, or with the same title as one
    /// of the last 10 minutes: tell a change once, not every poll.
    pub fn notice(&mut self, title: &str, body: Option<&str>) {
        let mut params = json!({ "title": title });
        if let Some(body) = body {
            params["body"] = json!(body);
        }
        self.notify("notice", params);
    }

    /// `notify`: tells the person something they wait on, as an agent's `papote.notify` does: a
    /// bell entry, a toast, and a desktop notification while Papote is not in front, its title
    /// signed with the plugin's name. `title` is one line of at most 120 characters, `body` at
    /// most 2000; `link` adds a button `(label, link)` opening a place of this plugin's own
    /// workspace (an in-app route such as `/w/<workspace>?c=<id>`, or a `show:` link), never an
    /// outside address. At most five a minute: the rest are dropped. Activity says what became
    /// of each.
    pub fn notify_person(&mut self, title: &str, body: Option<&str>, link: Option<(&str, &str)>) {
        let mut params = json!({ "title": title });
        if let Some(body) = body {
            params["body"] = json!(body);
        }
        if let Some((label, link)) = link {
            params["action"] = json!({ "label": label, "link": link });
        }
        self.notify("notify", params);
    }

    /// `linksChanged`: the links of these schemes the shell shows may resolve otherwise now.
    pub fn links_changed(&mut self, schemes: &[&str]) {
        self.notify("linksChanged", json!({ "schemes": schemes }));
    }

    /// Starts timer `id`, or changes it: Papote hands the plugin a tick every `every_ms`
    /// milliseconds, the first `every_ms` after this message is answered, until
    /// [`Outbox::stop_timer`]. Each tick is [`Plugin::timer`](crate::Plugin::timer) with an
    /// `Outbox` whose notifications go out when it returns: the way to push on the plugin's own
    /// clock (a log fed while no view calls).
    ///
    /// A tick comes between Papote's calls, never during one; one due while the plugin is busy
    /// comes once it is free, the missed ones skipped. Timers end when the component is started
    /// again (after a timeout or a trap) and when the plugin stops (Reload, the idle stop, which
    /// ticks do not hold off): set them again on the next call that needs them.
    ///
    /// `id` follows the handler-name rules (a letter, then letters, digits, `_` or `.`; at most
    /// 64) and `every_ms` is at least [`MIN_TIMER_MS`]; the change is not queued otherwise, and
    /// the plugin's log says why. At most 16 timers at once: the runner refuses a 17th, logged.
    pub fn every(&mut self, id: &str, every_ms: u32) {
        if !is_name(id) {
            eprintln!(
                "timer {id:?} not set: the id must start with a letter and hold only letters, digits, '_' and '.' (at most {MAX_NAME})"
            );
            return;
        }
        if every_ms < MIN_TIMER_MS {
            eprintln!(
                "timer {id:?} not set: it ticks at most every {MIN_TIMER_MS} ms, not every {every_ms}"
            );
            return;
        }
        self.timers.push(TimerChange::Every {
            id: id.to_owned(),
            every_ms,
        });
    }

    /// Stops timer `id`; nothing if it is not set.
    pub fn stop_timer(&mut self, id: &str) {
        self.timers.push(TimerChange::Stop { id: id.to_owned() });
    }

    /// The notifications queued, oldest first: what a test reads.
    pub fn messages(&self) -> &[String] {
        &self.notes
    }

    /// Takes the notifications queued, oldest first, leaving them empty: what the entry sends.
    pub fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    /// The timer changes queued, oldest first: what a test reads.
    pub fn timer_changes(&self) -> &[TimerChange] {
        &self.timers
    }

    /// Takes the timer changes queued, oldest first, leaving them empty: what the entry applies.
    pub fn take_timers(&mut self) -> Vec<TimerChange> {
        std::mem::take(&mut self.timers)
    }
}

/// A handler's name: a letter, then letters, digits, `_` or `.`; at most [`MAX_NAME`] bytes.
fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    name.len() <= MAX_NAME
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(out: &Outbox) -> Vec<Value> {
        out.messages()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect()
    }

    #[test]
    fn queues_the_notifications_papote_knows_in_order() {
        let mut out = Outbox::default();
        out.status("rolls", json!({ "text": "1 roll" }));
        out.event("rolled", json!({ "count": 1 }));
        out.links_changed(&["wiki"]);
        assert_eq!(
            sent(&out),
            [
                json!({ "jsonrpc": "2.0", "method": "status.changed", "params": { "id": "rolls", "value": { "text": "1 roll" } } }),
                json!({ "jsonrpc": "2.0", "method": "view.event", "params": { "name": "rolled", "data": { "count": 1 } } }),
                json!({ "jsonrpc": "2.0", "method": "linksChanged", "params": { "schemes": ["wiki"] } }),
            ]
        );
        assert_eq!(out.take().len(), 3);
        assert!(out.messages().is_empty());
    }

    #[test]
    fn notify_person_queues_a_notify_with_its_button() {
        let mut out = Outbox::default();
        out.notify_person("CI failed", Some("lint"), Some(("Open", "/w/dev?c=c_1")));
        out.notify_person("Done", None, None);
        assert_eq!(
            sent(&out),
            [
                json!({ "jsonrpc": "2.0", "method": "notify", "params": { "title": "CI failed",
                    "body": "lint", "action": { "label": "Open", "link": "/w/dev?c=c_1" } } }),
                json!({ "jsonrpc": "2.0", "method": "notify", "params": { "title": "Done" } }),
            ]
        );
    }

    #[test]
    fn an_event_papote_would_drop_is_not_queued() {
        let mut out = Outbox::default();
        for bad in ["", "1st", "a-b", "ping", &"a".repeat(65)] {
            out.event(bad, Value::Null);
        }
        out.event("big", json!("x".repeat(MAX_EVENT_DATA)));
        assert!(out.messages().is_empty());
        out.event("a.b_2", Value::Null);
        assert_eq!(out.messages().len(), 1);
    }

    #[test]
    fn timer_changes_are_queued_apart_from_the_notifications() {
        let mut out = Outbox::default();
        out.every("log.tick", 100);
        out.status("rolls", json!({ "text": "1 roll" }));
        out.stop_timer("log.tick");
        assert_eq!(out.messages().len(), 1);
        assert_eq!(
            out.timer_changes(),
            [
                TimerChange::Every {
                    id: "log.tick".into(),
                    every_ms: 100
                },
                TimerChange::Stop {
                    id: "log.tick".into()
                },
            ]
        );
        assert_eq!(out.take_timers().len(), 2);
        assert!(out.timer_changes().is_empty());
        assert_eq!(
            out.take().len(),
            1,
            "the notifications are left as they were"
        );
    }

    #[test]
    fn a_timer_the_runner_would_refuse_is_not_queued() {
        let mut out = Outbox::default();
        for bad in ["", "1st", "a-b", &"a".repeat(65)] {
            out.every(bad, 100);
        }
        out.every("fast", MIN_TIMER_MS - 1);
        assert!(out.timer_changes().is_empty());
        out.every("ok", MIN_TIMER_MS);
        assert_eq!(out.timer_changes().len(), 1);
    }
}
