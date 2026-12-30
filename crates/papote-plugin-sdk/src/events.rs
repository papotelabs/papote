//! Events a plugin reports about its own world, for Papote's Activity feed: a pull request was
//! merged, a build failed, a deploy finished. The person sees them in Activity, agents read them
//! with `papote.read_activity`, and later a trigger may react to one ("on PR merged, start a
//! conversation").
//!
//! ```no_run
//! # #[cfg(target_arch = "wasm32")]
//! # fn merged() -> Result<(), String> {
//! use papote_plugin_sdk::events::Event;
//! use serde_json::json;
//!
//! // From a tool or a handler of the `git` plugin: stored as `git.pull-request.merged`.
//! Event::new("pull-request.merged", "PR 12 merged into dev")
//!     .target("https://github.com/acme/app/pull/12")
//!     .data(json!({ "number": 12, "base": "dev" }))
//!     .report()?;
//! # Ok(()) }
//! ```
//!
//! What the core does with it:
//!
//! - **The kind is yours, under your id.** `kind` is dotted names of lowercase letters, digits,
//!   `-` and `_` (at most 100 characters in all). The core makes your plugin's id its first
//!   segment, whatever you send: `pull-request.merged` and `git.pull-request.merged` are the same
//!   event from `git`, and no plugin can report as another or as the core. Pick a stable name:
//!   it is what triggers match on, by prefix.
//! - **Small and plain.** `summary` is one short line for the person (cut at 300 characters).
//!   `target` is what it is about, if anything (cut at 1000). `data` is small JSON, at most
//!   4000 bytes, of facts a trigger may match on (ids, names, numbers). Never a secret, a token
//!   or a file's content: Activity is shown to the person and read by agents.
//! - **Not too often.** At most 60 events a minute per plugin in a workspace; the rest are
//!   refused with an error, not queued. Report what happened, not each step of it.
//! - **Which conversation.** Reported while serving an agent's tool call, an event belongs to
//!   that call's conversation; name another with [`Event::conversation`], or none arises from a
//!   timer or a view's call.
//! - **Apart from the sandbox.** It is its own kind of entry (`event`): it never stands for, nor
//!   hides, what the sandbox logged of your plugin's network, programs, secrets and files.
//!
//! A native backend (a power plugin) sends the same request itself: the method [`METHOD`] with
//! [`Event::params`], plus `serving` (the id of the `tools/call` it answers) as for
//! `conversation.tags.set`.

use serde_json::{Map, Value};

/// The core request that records an event: part of the `conversation.*` family.
pub const METHOD: &str = "conversation.event";

/// Most bytes of an event's `data`, as JSON text. A larger one is refused.
pub const MAX_DATA: usize = 4_000;

/// One event to report.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    kind: String,
    summary: String,
    target: Option<String>,
    data: Option<Value>,
    conversation: Option<String>,
}

impl Event {
    /// An event of `kind` (see the module's rules) with a one-line `summary`.
    pub fn new(kind: impl Into<String>, summary: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            summary: summary.into(),
            target: None,
            data: None,
            conversation: None,
        }
    }

    /// What it is about: a URL, a branch, a path.
    #[must_use]
    pub fn target(mut self, target: impl Into<String>) -> Self {
        self.target = Some(target.into());
        self
    }

    /// Small structured facts, at most [`MAX_DATA`] bytes as JSON. Never a secret.
    #[must_use]
    pub fn data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }

    /// The conversation it belongs to, when it is not the one whose tool call is served.
    #[must_use]
    pub fn conversation(mut self, id: impl Into<String>) -> Self {
        self.conversation = Some(id.into());
        self
    }

    /// The params of the request [`METHOD`], `camelCase`, with what was not set left out.
    /// Fails when `data` is over [`MAX_DATA`] bytes, as the core would refuse it.
    pub fn params(&self) -> Result<Value, String> {
        if let Some(data) = &self.data {
            let size = serde_json::to_string(data)
                .map_err(|e| format!("the event's data is not JSON: {e}"))?
                .len();
            if size > MAX_DATA {
                return Err(format!("the event's data is {size} bytes, over {MAX_DATA}"));
            }
        }
        let mut params = Map::new();
        params.insert("kind".into(), self.kind.clone().into());
        params.insert("summary".into(), self.summary.clone().into());
        if let Some(target) = &self.target {
            params.insert("target".into(), target.clone().into());
        }
        if let Some(data) = &self.data {
            params.insert("data".into(), data.clone());
        }
        if let Some(conversation) = &self.conversation {
            params.insert("conversation".into(), conversation.clone().into());
        }
        Ok(Value::Object(params))
    }

    /// Reports the event to the core. `Err` says why not: a bad kind, `data` too big, a summary
    /// left empty, or more than 60 events in the last minute.
    #[cfg(target_arch = "wasm32")]
    pub fn report(&self) -> Result<(), String> {
        let params = self.params()?.to_string();
        crate::component::conversation::request(METHOD, &params).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_params_hold_what_was_set_in_the_cores_words() {
        let bare = Event::new("pull-request.merged", "PR 12 merged");
        assert_eq!(
            bare.params(),
            Ok(json!({ "kind": "pull-request.merged", "summary": "PR 12 merged" }))
        );
        let full = bare
            .target("https://example.org/pr/12")
            .data(json!({ "number": 12 }))
            .conversation("c_1");
        assert_eq!(
            full.params(),
            Ok(json!({
                "kind": "pull-request.merged", "summary": "PR 12 merged",
                "target": "https://example.org/pr/12", "data": { "number": 12 },
                "conversation": "c_1"
            }))
        );
    }

    #[test]
    fn data_over_the_cap_is_refused_before_it_is_sent() {
        let big = Event::new("a", "b").data(json!({ "x": "y".repeat(MAX_DATA) }));
        let why = big.params().unwrap_err();
        assert!(why.contains("over 4000"), "{why}");
        let edge = Event::new("a", "b").data(json!("y".repeat(MAX_DATA - 2)));
        assert!(edge.params().is_ok());
    }
}
