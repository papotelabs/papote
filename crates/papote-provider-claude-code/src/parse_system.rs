//! `system` lines of `claude -p --output-format stream-json`: `init`, checked before anything
//! runs, a retry of the API, and `compact_boundary`, which `claude` writes once it compacted
//! the session by itself. A child of [`super`], whose parser keeps the model and the last
//! retry's error.

use super::{Parsed, Parser, str_at};
use crate::{TOOL_PREFIX, TOOL_SEARCH};
use papote_core::provider::{ProviderError, ProviderErrorKind};
use serde_json::Value;

impl Parser {
    /// What a `system` line says.
    pub(super) fn system(&mut self, v: &Value) -> Vec<Parsed> {
        match str_at(v, "subtype") {
            "init" => {
                let parsed = init(v, self.search, self.deferred);
                if let Parsed::Init { model, .. } = &parsed {
                    self.model = Some(model.clone());
                }
                vec![parsed]
            }
            "api_retry" => {
                let error = str_at(v, "error").to_owned();
                let attempt = v["attempt"].as_u64().unwrap_or(0);
                let most = v["max_retries"].as_u64().unwrap_or(0);
                let said =
                    format!("Claude Code is retrying: {error} (attempt {attempt} of {most})");
                self.retry_error = Some(error);
                vec![Parsed::Notice(said)]
            }
            "compact_boundary" => vec![Parsed::Compacted],
            _ => Vec::new(),
        }
    }
}

/// `system/init`, failing closed: any tool that is not Papote's, a missing or malformed
/// `tools` list (a `claude` release that renamed it would otherwise pass unchecked), or
/// Papote's server not connected, fails the segment. `search`: the segment asked for Claude
/// Code's tool search, the one built-in tool that may then be listed; asked for or not, any
/// other is refused. `deferred`: the request sent tools as deferred, which only the tool search
/// loads, so an `init` without it comes from a `claude` too old for it: a failure, never a
/// segment whose later tools cannot be reached.
fn init(v: &Value, search: bool, deferred: bool) -> Parsed {
    let Some(tools) = v["tools"].as_array() else {
        let said = "Claude Code's init message has no list of tools, so Papote cannot check that \
                    it offers none of its own";
        return Parsed::Failed(ProviderError::new(ProviderErrorKind::Other, said));
    };
    let foreign: Vec<&str> = tools
        .iter()
        .filter_map(Value::as_str)
        .filter(|t| {
            let own = t.starts_with(TOOL_PREFIX) || (search && *t == TOOL_SEARCH);
            !own
        })
        .collect();
    if !foreign.is_empty() {
        let said = format!(
            "Claude Code offered its own tools ({}), which Papote does not allow",
            foreign.join(", ")
        );
        return Parsed::Failed(ProviderError::new(ProviderErrorKind::Other, said));
    }
    if deferred && !tools.iter().any(|t| t.as_str() == Some(TOOL_SEARCH)) {
        let said = "This Claude Code is too old to load the tools Papote deferred (its init \
                    message lacks ToolSearch): update claude to 2.1.358 or later";
        return Parsed::Failed(ProviderError::new(ProviderErrorKind::Other, said));
    }
    let papote = v["mcp_servers"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|s| str_at(s, "name") == "papote");
    let status = papote.map_or("missing", |s| str_at(s, "status"));
    if status != "connected" {
        let said = format!("Claude Code could not reach Papote's tools (server {status})");
        return Parsed::Failed(ProviderError::new(ProviderErrorKind::Unavailable, said));
    }
    Parsed::Init {
        session_id: str_at(v, "session_id").to_owned(),
        model: str_at(v, "model").to_owned(),
    }
}

#[cfg(test)]
#[path = "parse_system_tests.rs"]
mod tests;
