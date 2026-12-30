//! `conversation.event` (wiki: Activity; [`papote_core::plugin::activity_event`]): a plugin
//! reports an event of its own world, which the core writes in Activity as the interface `event`.
//! Answered for a native backend and for a wasm plugin's runner by one set of rules, beside the
//! other `conversation.*` requests ([`crate::requests_conversation`]).
//!
//! The owner and the workspace are the process's, never the params' (they are refused there);
//! the `kind` is forced under the plugin's own id; `data` is capped; and a plugin may report 60
//! events a minute in a workspace. A report made while serving an agent's tool call belongs to
//! that call's conversation, which the host reads from its table of callers, unless it names one.

use crate::callers::Caller;
use crate::requests::Answer;
use crate::requests_conversation::ConversationAccess;
use crate::rpc_codes::{INVALID_PARAMS, REFUSED};
use papote_core::plugin::activity_event::{EVENT, EVENTS_PER_MINUTE, EventReport, MAX_EVENT_DATA};
use papote_core::time::Timestamp;
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

/// `conversation.event`: records `params` as an event of `access`'s plugin.
pub(crate) fn report(access: &ConversationAccess, serving: Option<u64>, params: Value) -> Answer {
    let invalid = |why: String| (INVALID_PARAMS, format!("{EVENT}: {why}"));
    let mut report: EventReport = serde_json::from_value(params).map_err(|e| {
        invalid(format!(
            "{e} (expected kind, summary, target?, data? of at most {MAX_EVENT_DATA} bytes, \
             conversation?)"
        ))
    })?;
    if report.conversation.is_none()
        && let Some(Caller::Tool(conversation, _)) = serving.and_then(|id| access.callers.of(id))
    {
        report.conversation = Some(conversation.to_string());
    }
    let activity = report
        .into_activity(access.ws.clone(), &access.plugin)
        .map_err(invalid)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    if !access
        .events
        .allow(&access.ws, &access.plugin, Timestamp(now))
    {
        return Err((
            REFUSED,
            format!(
                "{EVENT}: plugin {} already reported {EVENTS_PER_MINUTE} events in the last \
                 minute",
                access.plugin
            ),
        ));
    }
    (access.log)(activity);
    Ok(json!({ "recorded": true }))
}
