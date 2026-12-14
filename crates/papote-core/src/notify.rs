//! `papote.notify`: a `notification` card for the person, with an optional button. No wait:
//! the card waits for nobody (`status: null`) and the call's result is `Shown.`. The button
//! runs only when the person presses it; the shell then records the press with `card.answer`
//! (`{ kind: "notification" }`, outcome `{ pressed: true }`).

use crate::card_text::is_one_line;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::hash::Hash;
use ts_rs::TS;

/// Dotted name of the tool.
pub const NOTIFY: &str = "papote.notify";

/// The tool's description for the model.
pub const NOTIFY_DESCRIPTION: &str = "Tell the person something they are waiting on (a long \
task done, a result that needs their decision): a toast, a desktop notification when Papote \
is not in front, a bell entry. Never for progress. Optional button: a Papote link or a \
plugin's command (`<plugin>.<command>`), run only when the person presses it. At most 5 a \
minute.";

/// Most characters of `title`.
pub const TITLE_MAX: usize = 120;
/// Most characters of `body`.
pub const BODY_MAX: usize = 2_000;
/// Most characters of a button's label.
pub const LABEL_MAX: usize = 40;
/// Most characters of a link.
pub const LINK_MAX: usize = 2_048;
/// Notifications a conversation may raise in [`RATE_WINDOW_MS`].
pub const RATE_LIMIT: usize = 5;
/// The window of [`RATE_LIMIT`]: a minute.
pub const RATE_WINDOW_MS: i64 = 60_000;

/// The result when the card is shown.
pub const SHOWN: &str = "Shown.";
/// The error when a `papote.notify` button names an app action, which only the core raises.
pub const APP_ACTION_REFUSED: &str =
    "invalid params: action.app is not offered; a button takes a link or a command";
/// The error past [`RATE_LIMIT`].
pub const RATE_LIMITED: &str = "rate limited: too many notifications, wait before the next";

/// A notification's button: a link to open, a plugin's command to run, or an action of the
/// app itself. `papote.notify` raises the first two only; an app action is raised by the core
/// alone (`papote.request_restart`), so no agent can put one on a button of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum NotifyAction {
    /// Opens a Papote link: an in-app route (`/w/dev?c=…`) or a `show:` link.
    Link {
        /// The button's text, 1 to 40 characters.
        label: String,
        /// Where it leads.
        link: String,
    },
    /// Runs a `shell.command` contribution, with no arguments, as the palette would.
    Command {
        /// The button's text, 1 to 40 characters.
        label: String,
        /// `<plugin>.<command>`.
        command: String,
    },
    /// Runs an action of the app (the Tauri side), named by [`AppAction`].
    App {
        /// The button's text, 1 to 40 characters.
        label: String,
        /// Which action.
        app: AppAction,
    },
}

/// An action of the app a notification's button may run. Closed: the shell knows each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum AppAction {
    /// Rebuild and restart Papote in the dev loop: the app's `dev_restart` command.
    DevRestart,
}

/// `notification` data, fixed once shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct NotificationData {
    /// One line.
    pub title: String,
    /// Plain text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub body: Option<String>,
    /// The optional button.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub action: Option<NotifyAction>,
    /// The MCP link a turn's notice is about (one that did not answer, or needs signing in
    /// again), so the shell can offer what its status needs. Set by the core alone, never by
    /// `papote.notify`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(as = "Option<String>", optional)]
    pub mcp_link: Option<crate::link::LinkId>,
}

/// `notification` outcome: set once the person pressed the button. Unknown fields are refused,
/// so no other kind's outcome reads as this one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct NotificationOutcome {
    /// Always `true`: an unpressed card has no outcome.
    pub pressed: bool,
}

/// The `inputSchema` of `papote.notify`.
pub fn notify_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["title"],
        "properties": {
            "title": { "type": "string", "minLength": 1, "maxLength": TITLE_MAX },
            "body": { "type": "string", "maxLength": BODY_MAX },
            "action": {
                "type": "object",
                "description": "A button: {label, link} or {label, command}.",
                "additionalProperties": false,
                "required": ["label"],
                "properties": {
                    "label": { "type": "string", "minLength": 1, "maxLength": LABEL_MAX },
                    "link": { "type": "string",
                        "description": "A Papote route such as /w/<workspace>?c=<id>, or a show: link." },
                    "command": { "type": "string", "pattern": "^[a-z0-9][a-z0-9-]*\\.[A-Za-z0-9._-]+$",
                        "description": "<plugin>.<command>, a command the plugin contributes." }
                }
            }
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    title: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    action: Option<ActionInput>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionInput {
    label: String,
    #[serde(default)]
    link: Option<String>,
    #[serde(default)]
    command: Option<String>,
    /// Read only to be refused with a reason ([`APP_ACTION_REFUSED`]).
    #[serde(default)]
    app: Option<Value>,
}

/// Reads and checks a `papote.notify` call, but not whether its command exists (the engine
/// asks the plugins). The error text goes to the model.
pub fn parse_notify(input: &Value) -> Result<NotificationData, String> {
    let Input {
        title,
        body,
        action,
    } = serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let title = title.trim().to_owned();
    if title.is_empty() || title.chars().count() > TITLE_MAX || !is_one_line(&title) {
        return Err(format!(
            "invalid params: title must be one line of 1 to {TITLE_MAX} characters"
        ));
    }
    let body = body.map(|b| b.trim().to_owned()).filter(|b| !b.is_empty());
    if body.as_ref().is_some_and(|b| b.chars().count() > BODY_MAX) {
        return Err(format!(
            "invalid params: body is over {BODY_MAX} characters"
        ));
    }
    let action = action.map(check_action).transpose()?;
    Ok(NotificationData {
        title,
        body,
        action,
        mcp_link: None,
    })
}

fn check_action(a: ActionInput) -> Result<NotifyAction, String> {
    let label = a.label.trim().to_owned();
    if label.is_empty() || label.chars().count() > LABEL_MAX || !is_one_line(&label) {
        return Err(format!(
            "invalid params: action.label must be one line of 1 to {LABEL_MAX} characters"
        ));
    }
    if a.app.is_some() {
        return Err(APP_ACTION_REFUSED.into());
    }
    match (a.link, a.command) {
        (Some(link), None) => {
            if !is_papote_link(&link) {
                return Err("invalid link".into());
            }
            Ok(NotifyAction::Link { label, link })
        }
        (None, Some(command)) => {
            if command_parts(&command).is_none() {
                return Err(format!("unknown command: {command}"));
            }
            Ok(NotifyAction::Command { label, command })
        }
        _ => Err("invalid params: action takes exactly one of link and command".into()),
    }
}

/// A link the button may open: an in-app route (`/` then anything but `/` or `\`, as a status
/// item's link) or a well-formed `show:` link ([`crate::show_link::parse_show`]), without control
/// characters, at most [`LINK_MAX`].
pub fn is_papote_link(link: &str) -> bool {
    if link.starts_with(crate::show_link::SHOW_PREFIX) {
        return crate::show_link::parse_show(link).is_ok();
    }
    if link.is_empty() || link.chars().count() > LINK_MAX || link.chars().any(char::is_control) {
        return false;
    }
    let mut chars = link.chars();
    chars.next() == Some('/') && chars.next().is_some_and(|c| c != '/' && c != '\\')
}

/// `<plugin>.<command>` split in two, when it matches
/// `^[a-z0-9][a-z0-9-]*\.[A-Za-z0-9._-]+$`.
pub fn command_parts(command: &str) -> Option<(&str, &str)> {
    let (plugin, id) = command.split_once('.')?;
    let mut p = plugin.chars();
    let plugin_ok = p
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && p.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    let id_ok = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    (plugin_ok && id_ok).then_some((plugin, id))
}

/// The card's plain text: `<title>. <body>`, or the title alone.
pub fn fallback(data: &NotificationData) -> String {
    match &data.body {
        Some(body) => format!("{}. {body}", data.title.trim_end_matches('.')),
        None => data.title.clone(),
    }
}

/// Whether one more notification fits the rate limit at `now`; if so it is counted. `sent`
/// holds the times of the earlier ones and is pruned of those out of the window.
pub fn take_slot(sent: &mut Vec<Timestamp>, now: Timestamp) -> bool {
    sent.retain(|t| now.0 - t.0 < RATE_WINDOW_MS);
    if sent.len() >= RATE_LIMIT {
        return false;
    }
    sent.push(now);
    true
}

/// [`take_slot`] for `key` among several (one per conversation), dropping the keys whose
/// window has passed, so the map holds only those that sent within the last minute.
pub fn take_slot_of<K: Eq + Hash + Clone>(
    sent: &mut HashMap<K, Vec<Timestamp>>,
    key: &K,
    now: Timestamp,
) -> bool {
    let fits = take_slot(sent.entry(key.clone()).or_default(), now);
    sent.retain(|_, times| times.last().is_some_and(|t| now.0 - t.0 < RATE_WINDOW_MS));
    fits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_limit_forgets_conversations_whose_window_passed() {
        let mut sent = HashMap::new();
        assert!(take_slot_of(&mut sent, &"a", Timestamp(0)));
        assert!(take_slot_of(&mut sent, &"b", Timestamp(RATE_WINDOW_MS - 1)));
        assert_eq!(sent.len(), 2);
        assert!(take_slot_of(&mut sent, &"b", Timestamp(RATE_WINDOW_MS)));
        assert_eq!(sent.keys().collect::<Vec<_>>(), [&"b"]);
    }

    #[test]
    fn a_call_is_checked() {
        let plain = parse_notify(&json!({ "title": "Build done", "body": "  " })).unwrap();
        assert_eq!(plain.body, None);
        assert_eq!(fallback(&plain), "Build done");
        let full = parse_notify(&json!({ "title": "Build done.", "body": "All green",
            "action": { "label": "Open", "link": "/w/dev?c=c_1" } }))
        .unwrap();
        assert_eq!(fallback(&full), "Build done. All green");
        assert!(matches!(full.action, Some(NotifyAction::Link { .. })));
        let cmd = parse_notify(&json!({ "title": "t",
            "action": { "label": "Run", "command": "runner.restart" } }))
        .unwrap();
        assert!(
            matches!(cmd.action, Some(NotifyAction::Command { ref command, .. }) if command == "runner.restart")
        );

        for bad in [
            json!({ "title": "" }),
            json!({ "title": "x".repeat(121) }),
            json!({ "title": "t", "body": "x".repeat(2001) }),
            json!({ "title": "t", "action": { "label": "", "link": "/w" } }),
            json!({ "title": "t", "action": { "label": "a", "link": "/w", "command": "a.b" } }),
            json!({ "title": "t", "action": { "label": "a" } }),
            json!({ "title": "t", "extra": 1 }),
            json!({ "title": "a\rb" }),
            json!({ "title": "t", "action": { "label": "Open\nDelete all", "link": "/w" } }),
            json!({ "title": "t", "action": { "label": "Open\u{202E}", "link": "/w" } }),
            json!({ "title": "t", "action": { "label": "a\tb", "link": "/w" } }),
        ] {
            assert!(parse_notify(&bad).is_err(), "{bad}");
        }
        let link = parse_notify(
            &json!({ "title": "t", "action": { "label": "a", "link": "//evil.example" } }),
        );
        assert_eq!(link, Err("invalid link".into()));
        let app = parse_notify(
            &json!({ "title": "t", "action": { "label": "a", "app": "dev-restart" } }),
        );
        assert_eq!(app, Err(APP_ACTION_REFUSED.into()));
        let command = parse_notify(
            &json!({ "title": "t", "action": { "label": "a", "command": "Runner.x" } }),
        );
        assert_eq!(command, Err("unknown command: Runner.x".into()));
    }

    #[test]
    fn an_app_action_reads_and_writes_as_label_and_app() {
        let action = NotifyAction::App {
            label: "Rebuild and restart".into(),
            app: AppAction::DevRestart,
        };
        let wire = json!({ "label": "Rebuild and restart", "app": "dev-restart" });
        assert_eq!(serde_json::to_value(&action).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<NotifyAction>(wire).unwrap(),
            action
        );
    }

    #[test]
    fn links_and_commands() {
        for ok in [
            "/w/dev",
            "/settings/plugins/plugin/git?ws=dev",
            "show:/settings/agents?ws=dev#approval-levels",
            "show:/conversations",
        ] {
            assert!(is_papote_link(ok), "{ok}");
        }
        for bad in [
            "",
            "/",
            "//host",
            "/\\host",
            "https://x.example",
            "/a\tb",
            "show:",
            "show:x",
            "show:#/files",
            "show:/settings#a#b",
        ] {
            assert!(!is_papote_link(bad), "{bad}");
        }
        assert_eq!(command_parts("git.push_tags"), Some(("git", "push_tags")));
        assert_eq!(
            command_parts("my-plugin.a.b-c"),
            Some(("my-plugin", "a.b-c"))
        );
        for bad in ["git", "-git.x", "git.", ".x", "Git.x", "git.a b"] {
            assert_eq!(command_parts(bad), None, "{bad}");
        }
    }

    #[test]
    fn five_a_minute() {
        let mut sent = Vec::new();
        for i in 0..5 {
            assert!(take_slot(&mut sent, Timestamp(i * 1_000)));
        }
        assert!(!take_slot(&mut sent, Timestamp(59_999)));
        // The first one leaves the window.
        assert!(take_slot(&mut sent, Timestamp(60_000)));
        assert!(!take_slot(&mut sent, Timestamp(60_001)));
    }
}
