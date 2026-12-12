//! `papote.request_restart`: asks the person to rebuild and restart Papote, in the dev loop
//! only (Papote run by its own dev script, which rebuilds and relaunches it when the app asks).
//! It is a `papote.notify` with a fixed title and button: a `notification` card that waits for
//! nobody, a bell entry, and the same 5-a-minute limit, shared with `papote.notify`. The button
//! is the app action [`AppAction::DevRestart`], which `papote.notify` itself refuses.

use crate::notify::{AppAction, BODY_MAX, NotificationData, NotifyAction};
use serde::Deserialize;
use serde_json::{Value, json};

/// Dotted name of the tool.
pub const REQUEST_RESTART: &str = "papote.request_restart";

/// The tool's description for the model.
pub const REQUEST_RESTART_DESCRIPTION: &str = "Ask the person to rebuild and restart Papote: a \
notification with a \"Rebuild and restart\" button. Use it only once you have finished a change \
that takes a rebuild to run (Rust crates, plugins, and the shell under `shell/`: in the dev loop \
Vite neither watches nor hot-reloads it, so a window reload keeps the old shell), never in the \
middle of one, and once per change. `reason`: one to a few lines on what changed and why it \
needs a restart. Then finish your turn: this conversation is still here after the restart.";

/// The card's title.
pub const TITLE: &str = "Papote needs a restart";
/// The button's label.
pub const BUTTON: &str = "Rebuild and restart";

/// The result the model gets once the card is shown.
pub const ASKED: &str = "The person was asked to rebuild and restart Papote. Finish your turn \
now. This conversation will be here after the restart; a turn still working when Papote stops \
is interrupted, and the person can resume it.";

/// The `inputSchema` of `papote.request_restart`.
pub fn request_restart_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["reason"],
        "properties": {
            "reason": { "type": "string", "minLength": 1, "maxLength": BODY_MAX,
                "description": "What changed and why it needs a restart, one to a few lines." }
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    reason: String,
}

/// Reads a `papote.request_restart` call into its notification. The error text goes to the
/// model.
pub fn parse_request_restart(input: &Value) -> Result<NotificationData, String> {
    let Input { reason } =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let reason = reason.trim().to_owned();
    if reason.is_empty() || reason.chars().count() > BODY_MAX {
        return Err(format!(
            "invalid params: reason must be 1 to {BODY_MAX} characters"
        ));
    }
    Ok(NotificationData {
        title: TITLE.to_owned(),
        body: Some(reason),
        action: Some(NotifyAction::App {
            label: BUTTON.to_owned(),
            app: AppAction::DevRestart,
        }),
        mcp_link: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_becomes_the_body_under_a_fixed_title_and_button() {
        let data =
            parse_request_restart(&json!({ "reason": "  Changed the notify tool.  " })).unwrap();
        assert_eq!(data.title, TITLE);
        assert_eq!(data.body.as_deref(), Some("Changed the notify tool."));
        assert_eq!(
            data.action,
            Some(NotifyAction::App {
                label: BUTTON.into(),
                app: AppAction::DevRestart
            })
        );
        for bad in [
            json!({}),
            json!({ "reason": " " }),
            json!({ "reason": "x".repeat(BODY_MAX + 1) }),
            json!({ "reason": "r", "title": "t" }),
        ] {
            assert!(parse_request_restart(&bad).is_err(), "{bad}");
        }
    }
}
