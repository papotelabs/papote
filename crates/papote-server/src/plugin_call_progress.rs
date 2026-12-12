//! `plugin.callProgress`: the progress a view's handler call reports, sent to the connection
//! that made the `plugin.call`, naming its request (wiki: Plugin runtime › Long handler calls).
//!
//! The host passes on at most 4 reports a second per call, all before the call's answer, which
//! the same outbox carries after them; none comes after the answer.

use crate::hub::Outbox;
use crate::rpc::notification;
use papote_core::plugin::handler_progress::{HandlerProgress, PLUGIN_CALL_PROGRESS, ProgressSink};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use ts_rs::TS;

/// `plugin.callProgress` params: one progress report of the handler a `plugin.call` of this
/// connection runs, for the shell to hand to the view that made the call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginCallProgressParams {
    /// The JSON-RPC id of the `plugin.call` request, as the shell sent it.
    #[ts(type = "number | string")]
    pub request_id: Value,
    /// How far the work is: a finite number, at least 0.
    pub progress: f64,
    /// What `progress` reaches when done, when the plugin knows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub total: Option<f64>,
    /// What it is doing: one line, at most 200 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message: Option<String>,
}

/// Where the progress of request `request_id` goes: a notification on `outbox`. A connection
/// gone (or closing because it stopped reading) loses it, as it loses the answer.
pub(crate) fn sink(outbox: Outbox, request_id: Value) -> ProgressSink {
    Arc::new(move |report: HandlerProgress| {
        let params = PluginCallProgressParams {
            request_id: request_id.clone(),
            progress: report.progress,
            total: report.total,
            message: report.message,
        };
        let _ = outbox.send(notification(PLUGIN_CALL_PROGRESS, &params));
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn a_report_reaches_the_connection_naming_its_request() {
        let (outbox, mut sent) = Outbox::new(4);
        let sink = sink(outbox, json!(12));
        sink(HandlerProgress {
            progress: 3.0,
            total: Some(10.0),
            message: Some("Cloning".into()),
        });
        sink(HandlerProgress {
            progress: 4.0,
            total: None,
            message: None,
        });
        let first: Value = serde_json::from_str(&sent.recv().await.unwrap()).unwrap();
        assert_eq!(
            first,
            json!({ "jsonrpc": "2.0", "method": "plugin.callProgress", "params": {
                "requestId": 12, "progress": 3.0, "total": 10.0, "message": "Cloning" } })
        );
        let second: Value = serde_json::from_str(&sent.recv().await.unwrap()).unwrap();
        assert_eq!(
            second["params"],
            json!({ "requestId": 12, "progress": 4.0 })
        );
    }
}
