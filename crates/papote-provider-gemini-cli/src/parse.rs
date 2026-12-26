//! One line of `gemini --output-format stream-json` into what it says ([`Parsed`]). Each line
//! is a JSON object with a `type`:
//!
//! - `init`: `session_id`, `model`;
//! - `message`: `role` (`user` echoes the prompt; `assistant` is answer text, `delta: true`
//!   while it streams), `content`;
//! - `tool_use`: `tool_name`, `tool_id`, `parameters`;
//! - `tool_result`: `tool_id`, `status` (`success` or `error`), `output`, `error.message`;
//! - `error`: `severity` (`warning` or `error`), `message`: not the end of the run;
//! - `result`: `status`, `error` (`type`, `message`) when it failed, and `stats`
//!   (`input_tokens`, `output_tokens`, `total_tokens`, and on newer CLIs `cached` and `input`).
//!
//! A line that is not such an object (a note the CLI prints on stdout, an unknown `type`) is
//! skipped, so a newer CLI that adds events still runs. Token counts come only once, for the
//! whole run, in `result`.

use papote_core::provider::{ProviderError, ProviderErrorKind, Usage};
use papote_provider_cli_common::seen::Announced;
use papote_provider_cli_common::stream::Parse;
use serde_json::Value;

/// What one line said.
#[derive(Debug, Clone, PartialEq)]
pub enum Parsed {
    /// The run started: its session and model.
    Init {
        /// The CLI's session id, which `--resume` takes.
        session_id: String,
        /// The model that runs (`gemini-2.5-pro`).
        model: String,
    },
    /// More answer text.
    Text(String),
    /// The model asked for a tool call; `name` is Papote's wire name when it names one of
    /// Papote's tools.
    ToolUse {
        /// The CLI's call id.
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
    /// A line for the person: a warning or an error the run goes on after.
    Notice(String),
    /// The run ended well, with its token counts.
    Done(Usage),
    /// The run ended with a failure, with the token counts it reported.
    Failed(ProviderError, Usage),
}

/// Reads the lines of one run. `tools` are Papote's wire names for the run, so a name the CLI
/// qualified with its server (`papote__files__read`, `mcp_papote_files__read`) is brought back
/// to Papote's (`files__read`).
#[derive(Debug, Clone, Default)]
pub struct Parser {
    tools: Vec<String>,
}

impl Parser {
    /// A parser for a run offered `tools`.
    pub fn new(tools: Vec<String>) -> Self {
        Self { tools }
    }

    /// What `line` says; `None` for a line to skip.
    pub fn line(&self, line: &str) -> Option<Parsed> {
        let v: Value = serde_json::from_str(line.trim()).ok()?;
        let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        match v.get("type")?.as_str()? {
            "init" => Some(Parsed::Init {
                session_id: text("session_id")?,
                model: text("model").unwrap_or_default(),
            }),
            "message" if v.get("role").and_then(Value::as_str) == Some("assistant") => {
                text("content").filter(|t| !t.is_empty()).map(Parsed::Text)
            }
            "tool_use" => Some(Parsed::ToolUse {
                id: text("tool_id")?,
                name: self.wire_name(&text("tool_name")?),
                input: v.get("parameters").cloned().unwrap_or(Value::Null),
            }),
            "tool_result" => {
                let is_error = v.get("status").and_then(Value::as_str) != Some("success");
                let error = v.pointer("/error/message").and_then(Value::as_str);
                let content = match (text("output"), error) {
                    (Some(out), _) if !out.is_empty() => out,
                    (_, Some(e)) => e.to_owned(),
                    _ => String::new(),
                };
                Some(Parsed::ToolResult {
                    id: text("tool_id")?,
                    content,
                    is_error,
                })
            }
            "error" => {
                let message = text("message")?;
                let severity = text("severity").unwrap_or_else(|| "error".to_owned());
                Some(Parsed::Notice(format!("Gemini CLI {severity}: {message}")))
            }
            "result" => {
                let usage = usage(v.get("stats"));
                if v.get("status").and_then(Value::as_str) == Some("success") {
                    return Some(Parsed::Done(usage));
                }
                let kind = v.pointer("/error/type").and_then(Value::as_str);
                let message = v
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or("the run failed and said nothing more");
                Some(Parsed::Failed(classify(kind, message), usage))
            }
            _ => None,
        }
    }

    /// `name` as Papote knows it: itself when Papote offers it, else without the server's
    /// prefix when that leaves a name Papote offers, else as it came (the engine answers an
    /// unknown tool).
    fn wire_name(&self, name: &str) -> String {
        if self.tools.iter().any(|t| t == name) {
            return name.to_owned();
        }
        ["papote__", "mcp_papote_", "mcp__papote__"]
            .iter()
            .filter_map(|prefix| name.strip_prefix(prefix))
            .find(|rest| self.tools.iter().any(|t| t == rest))
            .unwrap_or(name)
            .to_owned()
    }
}

/// The run's token counts from `stats`. The input the CLI reports holds the cached part:
/// `input` (newer CLIs) is the part read at the base rate, else it is `input_tokens` less
/// `cached`. Tokens of `total_tokens` that neither input nor output covers (the model's
/// thinking) are counted as output, so a cap never undercounts.
fn usage(stats: Option<&Value>) -> Usage {
    let Some(stats) = stats else {
        return Usage::default();
    };
    let n = |k: &str| stats.get(k).and_then(Value::as_u64);
    let input_all = n("input_tokens").unwrap_or(0);
    let cached = n("cached").unwrap_or(0).min(input_all);
    let input = n("input").unwrap_or(input_all - cached);
    let output = n("output_tokens").unwrap_or(0);
    let total = n("total_tokens").unwrap_or(0);
    Usage {
        input_tokens: input,
        output_tokens: output.max(total.saturating_sub(input_all)),
        cache_read_tokens: cached,
        cache_write_tokens: 0,
    }
}

/// The kind of a failure the CLI reported, from its error type and words.
pub(crate) fn classify(kind: Option<&str>, message: &str) -> ProviderError {
    let said = |words: &[&str]| {
        let lower = format!("{} {}", kind.unwrap_or_default(), message).to_ascii_lowercase();
        words.iter().any(|w| lower.contains(w))
    };
    let kind = if said(&["quota", "resource_exhausted", "rate limit", "429"]) {
        ProviderErrorKind::RateLimit
    } else if said(&[
        "auth",
        "api key",
        "credential",
        "permission_denied",
        "401",
        "403",
    ]) {
        ProviderErrorKind::Authentication
    } else if said(&[
        "token count",
        "context window",
        "too long",
        "maximum number of tokens",
    ]) {
        ProviderErrorKind::ContextFull
    } else if said(&["unavailable", "overloaded", "503", "fetch failed", "econn"]) {
        ProviderErrorKind::Unavailable
    } else {
        ProviderErrorKind::Other
    };
    ProviderError::new(kind, format!("Gemini CLI: {message}"))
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
