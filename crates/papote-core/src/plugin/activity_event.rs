//! A plugin's own events in Activity (the SDK's `event` call, the host request `activity.event`):
//! something that happened in the plugin's world that the person, an agent or a later trigger may
//! want to see, such as `git.pull-request.merged`.
//!
//! Stored as the interface [`ActivityInterface::Event`], apart from the sandbox entries the
//! runner reports: a plugin writes events and nothing else, so what it reached through the
//! sandbox stays out of its hands. The host fixes the owner to the calling plugin and forces the
//! plugin's id as the first segment of the `kind` ([`namespaced_kind`]), so a plugin cannot sign
//! as another plugin or as the core. Texts are cut, `data` is refused above [`MAX_EVENT_DATA`]
//! bytes, and one plugin may report [`EVENTS_PER_MINUTE`] events a minute in a workspace
//! ([`EventLimiter`]): the rest are refused, not queued.

use super::activity::{Activity, ActivityInterface, ActivityOutcome};
use super::names::PluginId;
use crate::ids::WorkspaceSlug;
use crate::time::Timestamp;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, PoisonError};

/// Most bytes of an event's `data`, as JSON text.
pub const MAX_EVENT_DATA: usize = 4_000;

/// Longest `kind`, in characters, the plugin's id included.
pub const MAX_EVENT_KIND: usize = 100;

/// Longest `summary` kept, in characters; the rest is cut.
pub const MAX_EVENT_SUMMARY: usize = 300;

/// The request a plugin sends to report an event: `conversation.event` with an [`EventReport`]
/// as params. It rides the `conversation.*` family, which every plugin may use, a runner relays
/// for a component and a native backend sends itself (with `serving` as there); an event
/// reported while serving an agent's tool call belongs to that call's conversation unless the
/// report names another. Answered `{ "recorded": true }`; `-32602` for a bad report, `-32001`
/// past [`EVENTS_PER_MINUTE`].
pub const EVENT: &str = "conversation.event";

/// Longest conversation id accepted.
const MAX_CONVERSATION_ID: usize = 64;

/// Most events one plugin may report in a workspace within [`WINDOW_MS`].
pub const EVENTS_PER_MINUTE: usize = 60;

/// The window the rate limit counts over.
const WINDOW_MS: i64 = 60_000;

/// The first segments of the core's own kinds: a plugin of that id may not report events, so a
/// kind never reads as a core record's.
const CORE_NAMESPACES: [&str; 3] = ["tool", "request", "user"];

/// What a plugin reports: the params of `activity.event`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EventReport {
    /// Dotted, lowercase, namespaced to the plugin: `pull-request.merged` becomes
    /// `git.pull-request.merged`; `git.pull-request.merged` stays.
    pub kind: String,
    /// A short sentence for the person.
    pub summary: String,
    /// What it is about (a branch, a pull request's URL), when there is one.
    #[serde(default)]
    pub target: Option<String>,
    /// Small structured facts, as JSON, at most [`MAX_EVENT_DATA`] bytes: what a trigger would
    /// match on. Never a secret.
    #[serde(default)]
    pub data: Option<Value>,
    /// The conversation it belongs to, when there is one.
    #[serde(default)]
    pub conversation: Option<String>,
}

/// The kind a plugin's event is stored under: `kind` with `plugin`'s id as its first segment
/// (added when `kind` does not start with it). Each segment is 1 or more of lowercase letters,
/// digits, `-` and `_`, the whole at most [`MAX_EVENT_KIND`] characters. An error says why not.
pub fn namespaced_kind(plugin: &PluginId, kind: &str) -> Result<String, String> {
    let id = plugin.as_str();
    if CORE_NAMESPACES.contains(&id) {
        return Err(format!(
            "plugin {id} may not report events: its id is a namespace of the core's records"
        ));
    }
    let kind = kind.trim();
    let full = if kind == id {
        return Err(format!("the kind needs a name after {id}"));
    } else if kind.starts_with(&format!("{id}.")) {
        kind.to_owned()
    } else {
        format!("{id}.{kind}")
    };
    if full.chars().count() > MAX_EVENT_KIND {
        return Err(format!("the kind is over {MAX_EVENT_KIND} characters"));
    }
    let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_';
    if full.split('.').any(|s| s.is_empty() || !s.chars().all(ok)) {
        return Err(
            "a kind is dotted names of lowercase letters, digits, '-' and '_', none empty".into(),
        );
    }
    Ok(full)
}

impl EventReport {
    /// The entry of this report from `plugin` in `workspace`: owner and workspace come from the
    /// caller, never from the report. `Err` says what to fix: a bad kind, `data` over
    /// [`MAX_EVENT_DATA`] bytes, a bad conversation id or an empty summary.
    pub fn into_activity(
        self,
        workspace: WorkspaceSlug,
        plugin: &PluginId,
    ) -> Result<Activity, String> {
        let kind = namespaced_kind(plugin, &self.kind)?;
        let summary = self.summary.trim();
        if summary.is_empty() {
            return Err("the summary is empty".into());
        }
        if let Some(data) = &self.data {
            let size = serde_json::to_string(data).map_or(usize::MAX, |t| t.len());
            if size > MAX_EVENT_DATA {
                return Err(format!("data is over {MAX_EVENT_DATA} bytes"));
            }
        }
        if let Some(id) = &self.conversation {
            let fine = !id.is_empty()
                && id.len() <= MAX_CONVERSATION_ID
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
            if !fine {
                return Err("the conversation is not a conversation id".into());
            }
        }
        let mut a = Activity::one(
            workspace,
            plugin,
            ActivityInterface::Event,
            self.target.unwrap_or_default(),
            ActivityOutcome::Allowed,
            0,
            None,
        );
        a.kind = Some(kind);
        a.summary = Some(summary.chars().take(MAX_EVENT_SUMMARY).collect());
        a.data = self.data;
        a.conversation = self.conversation;
        Ok(a)
    }
}

/// Counts the events each plugin reported over the last minute, per workspace, and says whether
/// one more may be written. Shared by the host's request handlers.
#[derive(Debug, Default)]
pub struct EventLimiter {
    recent: Mutex<HashMap<(WorkspaceSlug, PluginId), VecDeque<i64>>>,
}

impl EventLimiter {
    /// Records an event of `plugin` in `workspace` at `now` and returns `true`, or returns
    /// `false` (recording nothing) when it already reported [`EVENTS_PER_MINUTE`] in the last
    /// minute.
    pub fn allow(&self, workspace: &WorkspaceSlug, plugin: &PluginId, now: Timestamp) -> bool {
        let mut map = self.recent.lock().unwrap_or_else(PoisonError::into_inner);
        let times = map.entry((workspace.clone(), plugin.clone())).or_default();
        while times.front().is_some_and(|t| now.0 - t >= WINDOW_MS) {
            times.pop_front();
        }
        if times.len() >= EVENTS_PER_MINUTE {
            return false;
        }
        times.push_back(now.0);
        true
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // a broken test setup panics
mod tests {
    use super::*;
    use serde_json::json;

    fn ws() -> WorkspaceSlug {
        WorkspaceSlug::parse("main").unwrap()
    }

    fn git() -> PluginId {
        PluginId::parse("git").unwrap()
    }

    fn report(kind: &str) -> EventReport {
        EventReport {
            kind: kind.into(),
            summary: "PR 12 merged".into(),
            target: Some("https://example.org/pr/12".into()),
            data: Some(json!({ "number": 12 })),
            conversation: Some("c_1".into()),
        }
    }

    #[test]
    fn the_plugins_id_is_forced_as_the_first_segment() {
        let p = git();
        for (given, stored) in [
            ("pull-request.merged", "git.pull-request.merged"),
            ("git.pull-request.merged", "git.pull-request.merged"),
            ("papote.user.answer", "git.papote.user.answer"),
            ("gitx.merged", "git.gitx.merged"),
        ] {
            assert_eq!(namespaced_kind(&p, given).as_deref(), Ok(stored), "{given}");
        }
        for bad in [
            "git",
            "",
            "a..b",
            "Merged",
            "a b",
            "a.",
            &"x".repeat(MAX_EVENT_KIND),
        ] {
            assert!(namespaced_kind(&p, bad).is_err(), "{bad:?}");
        }
        // A plugin whose id is a namespace of the core's kinds reports none.
        let user = PluginId::parse("user").unwrap();
        assert!(namespaced_kind(&user, "answer").is_err());
    }

    #[test]
    fn a_report_becomes_an_event_entry_owned_by_the_caller() {
        let a = report("pull-request.merged")
            .into_activity(ws(), &git())
            .unwrap();
        assert_eq!(a.interface, ActivityInterface::Event);
        assert_eq!(a.plugin, git());
        assert_eq!(a.kind.as_deref(), Some("git.pull-request.merged"));
        assert_eq!(a.summary.as_deref(), Some("PR 12 merged"));
        assert_eq!(a.target, "https://example.org/pr/12");
        assert_eq!(a.data, Some(json!({ "number": 12 })));
        assert_eq!(a.conversation.as_deref(), Some("c_1"));
        assert_eq!(a.outcome, ActivityOutcome::Allowed);
        // Fields of the report that name an owner are not read.
        let forged = json!({ "kind": "x", "summary": "s", "plugin": "papote" });
        assert!(serde_json::from_value::<EventReport>(forged).is_err());
    }

    #[test]
    fn what_is_too_big_or_malformed_is_refused() {
        let mut big = report("a");
        big.data = Some(json!({ "x": "y".repeat(MAX_EVENT_DATA) }));
        assert!(big.into_activity(ws(), &git()).is_err());
        let mut blank = report("a");
        blank.summary = "  ".into();
        assert!(blank.into_activity(ws(), &git()).is_err());
        let mut conv = report("a");
        conv.conversation = Some("c 1; drop".into());
        assert!(conv.into_activity(ws(), &git()).is_err());
        let mut long = report("a");
        long.summary = "é".repeat(MAX_EVENT_SUMMARY + 20);
        let a = long.into_activity(ws(), &git()).unwrap();
        assert_eq!(
            a.summary.map(|s| s.chars().count()),
            Some(MAX_EVENT_SUMMARY)
        );
    }

    #[test]
    fn a_plugin_may_report_a_limited_number_a_minute() {
        let limiter = EventLimiter::default();
        let (w, p) = (ws(), git());
        let other = PluginId::parse("docker").unwrap();
        for _ in 0..EVENTS_PER_MINUTE {
            assert!(limiter.allow(&w, &p, Timestamp(1_000)));
        }
        assert!(!limiter.allow(&w, &p, Timestamp(30_000)));
        // Another plugin, another workspace: their own count.
        assert!(limiter.allow(&w, &other, Timestamp(30_000)));
        assert!(limiter.allow(&WorkspaceSlug::parse("dev").unwrap(), &p, Timestamp(30_000)));
        // The minute passes.
        assert!(limiter.allow(&w, &p, Timestamp(61_000)));
    }
}
