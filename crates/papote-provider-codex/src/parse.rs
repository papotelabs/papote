//! One line of `codex exec --json` into what it says ([`Parsed`]). Each line is a JSON object
//! with a `type`:
//!
//! - `thread.started`: `thread_id`, the id `codex exec resume` takes;
//! - `turn.started`: nothing to read;
//! - `item.started`, `item.updated`, `item.completed`: an `item` with its `id` (`item_3`, counted
//!   from 0 in each run) and its `type`:
//!   - `agent_message` (`text`) and `reasoning` (`text`), read once completed;
//!   - `mcp_tool_call` (`server`, `tool`, `arguments`, then `status`, `result.content`,
//!     `error.message`): read when started (the call) and when completed (its result);
//!   - `command_execution`, `file_change`, `web_search`: the CLI's own tools, which Papote turns
//!     off; told to the person should one still run;
//!   - `error` (`message`): a warning the run goes on after;
//! - `turn.completed`: `usage` (`input_tokens`, which holds `cached_input_tokens`, and
//!   `output_tokens`, which holds the reasoning);
//! - `turn.failed`: `error.message`, and the `usage` counted so far when the CLI gives it;
//! - `error`: `message`, a failure of the stream; `turn.failed` follows when it ends the run.
//!
//! A line that is not such an object (a note on stdout, an unknown `type` or item) is skipped,
//! so a newer CLI that adds events still runs.

use papote_core::provider::{ProviderError, ProviderErrorKind, Usage};
use papote_provider_cli_common::seen::Announced;
use papote_provider_cli_common::stream::Parse;
use serde_json::Value;

/// What one line said.
#[derive(Debug, Clone, PartialEq)]
pub enum Parsed {
    /// The thread started: its id.
    Started {
        /// The CLI's thread id, which `codex exec resume` takes.
        thread_id: String,
    },
    /// A whole answer message.
    Text(String),
    /// A whole reasoning summary.
    Thinking(String),
    /// The model asked for a tool call; `name` is Papote's wire name for Papote's server.
    ToolUse {
        /// The call's id, unique in the conversation ([`Parser::new`]).
        id: String,
        /// The tool's name.
        name: String,
        /// Its arguments.
        input: Value,
    },
    /// A call's result as the CLI recorded it.
    ToolResult {
        /// The call.
        id: String,
        /// Its text.
        content: String,
        /// It failed.
        is_error: bool,
    },
    /// A line for the person: a warning, or what the CLI did with one of its own tools.
    Notice(String),
    /// The stream failed; the run may still end well (the CLI retries) or fail next.
    StreamError(String),
    /// The run ended well, with its token counts.
    Done(Usage),
    /// The run ended with a failure, and the token counts it reported (zero when it gave
    /// none): the run's cost is recorded all the same.
    Failed(ProviderError, Usage),
}

/// Reads the lines of one run. The CLI counts its item ids from 0 in each run, so each id is
/// given the run's own `prefix`: a call of one segment never takes the id of another's.
#[derive(Debug, Clone, Default)]
pub struct Parser {
    tools: Vec<String>,
    prefix: String,
}

impl Parser {
    /// A parser for a run offered `tools` (Papote's wire names), its call ids starting with
    /// `prefix`.
    pub fn new(tools: Vec<String>, prefix: impl Into<String>) -> Self {
        Self {
            tools,
            prefix: prefix.into(),
        }
    }

    /// What `line` says; `None` for a line to skip.
    pub fn line(&self, line: &str) -> Option<Parsed> {
        let v: Value = serde_json::from_str(line.trim()).ok()?;
        match v.get("type")?.as_str()? {
            "thread.started" => Some(Parsed::Started {
                thread_id: text(&v, "thread_id")?,
            }),
            "item.started" => self.item_started(v.get("item")?),
            "item.completed" => self.item_completed(v.get("item")?),
            "turn.completed" => Some(Parsed::Done(usage(v.get("usage")))),
            "turn.failed" => {
                let message = v
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or("the run failed and said nothing more");
                Some(Parsed::Failed(classify(message), usage(v.get("usage"))))
            }
            "error" => Some(Parsed::StreamError(text(&v, "message")?)),
            _ => None,
        }
    }

    fn id(&self, item: &Value) -> Option<String> {
        Some(format!("{}{}", self.prefix, text(item, "id")?))
    }

    fn item_started(&self, item: &Value) -> Option<Parsed> {
        if item.get("type")?.as_str()? != "mcp_tool_call" {
            return None;
        }
        Some(Parsed::ToolUse {
            id: self.id(item)?,
            name: self.tool_name(item)?,
            input: item.get("arguments").cloned().unwrap_or(Value::Null),
        })
    }

    fn item_completed(&self, item: &Value) -> Option<Parsed> {
        let said = |k: &str| text(item, k).filter(|t| !t.trim().is_empty());
        match item.get("type")?.as_str()? {
            "agent_message" => said("text").map(Parsed::Text),
            "reasoning" => said("text").map(Parsed::Thinking),
            "mcp_tool_call" => {
                let error = item.pointer("/error/message").and_then(Value::as_str);
                let failed = item.get("status").and_then(Value::as_str) == Some("failed");
                let content = match (result_text(item.get("result")), error) {
                    (Some(out), _) if !out.is_empty() => out,
                    (_, Some(e)) => e.to_owned(),
                    _ => String::new(),
                };
                let tool_error = item
                    .pointer("/result/is_error")
                    .or_else(|| item.pointer("/result/isError"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Some(Parsed::ToolResult {
                    id: self.id(item)?,
                    content,
                    is_error: failed || error.is_some() || tool_error,
                })
            }
            "command_execution" => said("command")
                .map(|c| Parsed::Notice(format!("Codex CLI ran a command of its own: {c}"))),
            "file_change" => {
                let paths: Vec<&str> = item
                    .get("changes")?
                    .as_array()?
                    .iter()
                    .filter_map(|c| c.get("path")?.as_str())
                    .collect();
                Some(Parsed::Notice(format!(
                    "Codex CLI changed files on its own: {}",
                    paths.join(", ")
                )))
            }
            "web_search" => said("query")
                .map(|q| Parsed::Notice(format!("Codex CLI searched the web on its own: {q}"))),
            "error" => said("message").map(|m| Parsed::Notice(format!("Codex CLI: {m}"))),
            _ => None,
        }
    }

    /// The call's tool as Papote knows it: the tool's own name for Papote's server, brought
    /// back to Papote's when the CLI qualified it (`mcp__papote__files__read`); for another
    /// server (none should run), `<server>__<tool>`.
    fn tool_name(&self, item: &Value) -> Option<String> {
        let tool = text(item, "tool")?;
        let server = text(item, "server").unwrap_or_default();
        if !server.is_empty() && server != crate::command::SERVER {
            return Some(format!("{server}__{tool}"));
        }
        if self.tools.contains(&tool) {
            return Some(tool);
        }
        let unprefixed = ["mcp__papote__", "papote__"]
            .iter()
            .filter_map(|prefix| tool.strip_prefix(prefix))
            .find(|rest| self.tools.iter().any(|t| t == rest))
            .map(str::to_owned);
        Some(unprefixed.unwrap_or(tool))
    }
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// The text items of an MCP result (`content: [{type: "text", text}]`), one per line.
fn result_text(result: Option<&Value>) -> Option<String> {
    let content = result?.get("content")?.as_array()?;
    let texts: Vec<&str> = content
        .iter()
        .filter_map(|c| c.get("text")?.as_str())
        .collect();
    Some(texts.join("\n"))
}

/// The run's token counts from `usage`. The input the CLI reports holds the cached part, read
/// at the cache's rate; the output holds the reasoning.
fn usage(usage: Option<&Value>) -> Usage {
    let Some(usage) = usage else {
        return Usage::default();
    };
    let n = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
    let input_all = n("input_tokens");
    let cached = n("cached_input_tokens").min(input_all);
    Usage {
        input_tokens: input_all - cached,
        output_tokens: n("output_tokens"),
        cache_read_tokens: cached,
        cache_write_tokens: 0,
    }
}

/// The kind of a failure the CLI reported, from its words.
pub(crate) fn classify(message: &str) -> ProviderError {
    let lower = message.to_ascii_lowercase();
    let said = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    let kind = if said(&[
        "usage limit",
        "rate limit",
        "too many requests",
        "429",
        "quota",
    ]) {
        ProviderErrorKind::RateLimit
    } else if said(&[
        "401",
        "403",
        "unauthorized",
        "not logged in",
        "log in",
        "login",
        "api key",
        "authentication",
        "token expired",
    ]) {
        ProviderErrorKind::Authentication
    } else if said(&[
        "context window",
        "context_length_exceeded",
        "context length",
        "too long",
        "maximum context",
    ]) {
        ProviderErrorKind::ContextFull
    } else if said(&[
        "stream disconnected",
        "overloaded",
        "unavailable",
        "500",
        "502",
        "503",
        "connection",
        "timed out",
    ]) {
        ProviderErrorKind::Unavailable
    } else {
        ProviderErrorKind::Other
    };
    ProviderError::new(kind, format!("Codex CLI: {message}"))
}

impl Parse for Parser {
    type Parsed = Parsed;

    fn line(&self, text: &str) -> Option<Parsed> {
        Parser::line(self, text)
    }

    fn announced(parsed: &Parsed) -> Option<Announced> {
        let Parsed::ToolUse { id, name, input } = parsed else {
            return None;
        };
        Some(Announced {
            id: id.clone(),
            name: name.clone(),
            input: input.clone(),
        })
    }
}

#[cfg(test)]
#[path = "parse_tests.rs"]
pub(crate) mod tests;
