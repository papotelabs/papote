//! `papote.read_activity` ([`crate::read_activity`]) in the loop: the workspace's Activity feed
//! as the stored log holds it, filtered and paged. The call was judged as `tool:<name>` at the
//! size the Risk sizes table gives it before it got here ([`crate::tool_gate`]); this only
//! reads.

use super::Engine;
use super::core_tools::{done, failed};
use super::tools::ToolStep;
use crate::ids::WorkspaceSlug;
use crate::read_activity::{ActivityReader, parse_read, render};
use serde_json::Value;
use std::sync::Arc;

impl Engine {
    /// Reads Activity through `reader`: the server's log. By default none, and the tool
    /// answers that the log is not available.
    pub fn with_activity_reader(mut self, reader: Arc<dyn ActivityReader>) -> Self {
        self.activity_reader = reader;
        self
    }

    /// `papote.read_activity` in `ws`: only this workspace's entries.
    pub(super) async fn read_activity_tool(&self, ws: &WorkspaceSlug, input: &Value) -> ToolStep {
        let query = match parse_read(input) {
            Ok(query) => query,
            Err(e) => return failed(e),
        };
        match self.activity_reader.read(ws, &query.filter).await {
            Ok(found) => done(render(&found, query.page)),
            Err(e) => failed(e),
        }
    }
}
