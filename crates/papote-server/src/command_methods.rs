//! The method of the core's command tool (wiki: Core tools and cards › `papote.run_trimmed`): a
//! saved output for the panel (`conversation.output`). Papote keeps no grant of its own: what a
//! command may run and reach is the workspace's approval levels (`settings.levels`,
//! `settings.alwaysDeny`). Without command ports (a server started without a sandbox) it is
//! `-32002`, `conflict: commands are not available here`.

use crate::methods::App;
use crate::rpc::{RpcError, parse_params, to_json};
use papote_core::command::output::OutputId;
use papote_core::ids::ConversationId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `conversation.output` params: lines of a saved command output; the result is an
/// `OutputPage` (at most 5,000 lines; ask again from `to + 1` for more).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ConversationOutputParams {
    /// The conversation the output belongs to.
    pub conversation: ConversationId,
    /// Its id, `out_<n>`.
    pub output: OutputId,
    /// First line, 1-based; absent: 1.
    #[serde(default)]
    #[ts(optional, type = "number")]
    pub from: Option<u64>,
    /// Last line, inclusive; absent: the last.
    #[serde(default)]
    #[ts(optional, type = "number")]
    pub to: Option<u64>,
}

impl App {
    /// `conversation.output`.
    pub(crate) async fn conversation_output(&self, params: Value) -> Result<Value, RpcError> {
        let p: ConversationOutputParams = parse_params(params)?;
        to_json(
            self.engine
                .read_output(&p.conversation, &p.output, p.from, p.to)
                .await?,
        )
    }
}
