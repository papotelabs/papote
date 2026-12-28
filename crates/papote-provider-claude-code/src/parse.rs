//! `claude -p --output-format stream-json` lines into Papote's terms (wiki: Claude Code
//! provider › Events). Pure: one [`Parser`] per segment keeps the state across lines. Unknown
//! types and fields are ignored, so a newer `claude` that adds some still works.

use crate::TOOL_PREFIX;
use papote_core::outside::{PlanUsage, PlanWindow};
use papote_core::provider::{ProviderError, ProviderErrorKind, ProviderEvent, Usage};
use serde_json::Value;
use std::collections::HashSet;

/// The text of `result.errors` when `--resume` names a session `claude` does not have
/// (seen on 2.1.319: `No conversation found with session ID: <uuid>`).
const NO_SESSION: &str = "No conversation found with session ID";

/// The model `claude` names on a message it made itself rather than the model's.
const SYNTHETIC: &str = "<synthetic>";

/// How such a message starts when the API could not read an image (seen on 2.1.319 with a
/// corrupt PNG: "API Error: an image in the conversation could not be processed and was
/// removed. …"). `claude` then goes on without the image, so the model would answer about a
/// picture it never saw: the segment fails instead.
const IMAGE_REFUSED: &str = "API Error: an image";

/// The `result.terminal_reason`s `claude` 2.1.319 knows. A good result with another one ended
/// in a way Papote does not know, and fails `other` (wiki: Claude Code provider › Errors).
const TERMINAL_REASONS: &[&str] = &[
    "blocking_limit",
    "rapid_refill_breaker",
    "prompt_too_long",
    "image_error",
    "model_error",
    "api_error",
    "malformed_tool_use_exhausted",
    "aborted_streaming",
    "aborted_tools",
    "stop_hook_prevented",
    "hook_stopped",
    "tool_deferred",
    "max_turns",
    "background_requested",
    "completed",
    "budget_exhausted",
    "structured_output_retry_exhausted",
    "tool_deferred_unavailable",
    "turn_setup_failed",
];

/// What one line said.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Parsed {
    /// `system/init`, checked: only Papote's tools, and Papote's server connected.
    Init {
        /// The session it runs under.
        session_id: String,
        /// The model that runs.
        model: String,
    },
    /// `message_start`: a new step.
    StepStarted,
    /// Text, reasoning, a tool call (wire name), or the step's usage.
    Model(ProviderEvent),
    /// `message_stop`.
    StepEnded,
    /// A result `claude` made itself (a call that never reached Papote).
    AgentResult {
        /// The call.
        call_id: String,
        /// Its text.
        content: String,
        /// Marks a failure.
        is_error: bool,
    },
    /// `claude` read the next message the person queued (`--replay-user-messages` echoed its
    /// user line): every echo but the first, which is the prompt's.
    UserRead,
    /// A line for the person.
    Notice(String),
    /// The plan's usage.
    Plan(PlanUsage),
    /// The running model's context window, in tokens (`result.modelUsage.<model>.contextWindow`).
    ContextWindow(u64),
    /// `prompt_suggestion` (`--prompt-suggestions`): the person's likely next message.
    Suggestion(String),
    /// `--resume` named a session `claude` no longer has.
    SessionLost,
    /// `claude` stopped at `--max-budget-usd` (`subtype: error_max_budget_usd`, seen).
    BudgetReached,
    /// What `claude` says the calls since its last result cost, in micro-dollars
    /// ([`crate::own_cost::reported`]): before what a result that names a usable cost gives.
    Cost {
        /// `result.model_usage_since_last_result`'s `costUSD`s, summed.
        micros: u64,
    },
    /// The segment ended well. `result.total_cost_usd` is not read: after `--resume` it is
    /// the whole session's.
    Done,
    /// The segment failed.
    Failed(ProviderError),
}

/// The state of one segment's stream.
#[derive(Debug, Default)]
pub(crate) struct Parser {
    /// The current step streamed text: the `assistant` copy of it is not used.
    deltas: bool,
    /// Tool calls already announced (`assistant` events repeat a message's blocks).
    calls: HashSet<String>,
    /// The error of the last `api_retry`, for the failure that may follow.
    retry_error: Option<String>,
    /// When a limit that refused the turn resets (Unix seconds).
    limit_resets_at: Option<u64>,
    /// The model `system/init` named, whose context window the result reports.
    model: Option<String>,
    /// The user lines of stdin echoed so far (`--replay-user-messages`), the prompt's first.
    echoes: usize,
}

impl Parser {
    /// What `line` says, `now` being the Unix time in seconds (for a wait to report).
    pub fn feed(&mut self, line: &str, now: u64) -> Vec<Parsed> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        // Lines of a nested agent; none run (no `Task` tool), but never mix them in.
        if v.get("parent_tool_use_id").is_some_and(|p| !p.is_null()) {
            return Vec::new();
        }
        match str_at(&v, "type") {
            "system" => self.system(&v),
            "stream_event" => self.stream_event(&v["event"]),
            "assistant" => self.assistant(&v["message"]),
            "user" => self.user(&v),
            "rate_limit_event" => self.rate_limit(&v["rate_limit_info"]),
            "result" => {
                let window = context_window(&v["modelUsage"], self.model.as_deref());
                let mut out: Vec<Parsed> = window.map(Parsed::ContextWindow).into_iter().collect();
                let end = self.result(&v, now);
                // A lost session ran nothing: the engine starts another.
                let cost = crate::own_cost::reported(&v["model_usage_since_last_result"]);
                if let Some(micros) = cost.filter(|_| end != Parsed::SessionLost) {
                    out.push(Parsed::Cost { micros });
                }
                out.push(end);
                out
            }
            "prompt_suggestion" => match str_at(&v, "suggestion").trim() {
                "" => Vec::new(),
                text => vec![Parsed::Suggestion(text.to_owned())],
            },
            _ => Vec::new(),
        }
    }

    fn system(&mut self, v: &Value) -> Vec<Parsed> {
        match str_at(v, "subtype") {
            "init" => {
                let parsed = init(v);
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
            _ => Vec::new(),
        }
    }

    fn stream_event(&mut self, e: &Value) -> Vec<Parsed> {
        match str_at(e, "type") {
            "message_start" => {
                self.deltas = false;
                vec![Parsed::StepStarted]
            }
            "content_block_delta" => {
                let d = &e["delta"];
                match str_at(d, "type") {
                    "text_delta" => {
                        self.deltas = true;
                        text_event(str_at(d, "text"), ProviderEvent::TextDelta)
                    }
                    // `claude` sends the reasoning's text empty (only an estimate of its size)
                    // and the signature belongs to its session: the signature is not kept.
                    "thinking_delta" => {
                        text_event(str_at(d, "thinking"), ProviderEvent::ThinkingDelta)
                    }
                    _ => Vec::new(),
                }
            }
            "message_delta" => vec![Parsed::Model(ProviderEvent::Usage(usage(&e["usage"])))],
            "message_stop" => vec![Parsed::StepEnded],
            _ => Vec::new(),
        }
    }

    fn assistant(&mut self, m: &Value) -> Vec<Parsed> {
        if let Some(failure) = image_refused(m) {
            return vec![failure];
        }
        let mut out = Vec::new();
        for block in m["content"].as_array().into_iter().flatten() {
            match str_at(block, "type") {
                "tool_use" => {
                    let id = str_at(block, "id").to_owned();
                    if id.is_empty() || !self.calls.insert(id.clone()) {
                        continue;
                    }
                    let name = str_at(block, "name");
                    out.push(Parsed::Model(ProviderEvent::ToolCall {
                        id,
                        name: name.strip_prefix(TOOL_PREFIX).unwrap_or(name).to_owned(),
                        input: block["input"].clone(),
                    }));
                }
                "text" if !self.deltas => {
                    out.extend(text_event(str_at(block, "text"), ProviderEvent::TextDelta));
                }
                _ => {}
            }
        }
        out
    }

    fn rate_limit(&mut self, info: &Value) -> Vec<Parsed> {
        let plan = plan_usage(info);
        let mut out = Vec::new();
        // `allowed_warning` nears a limit; `rejected` is one, and the result that follows fails.
        if plan.status == "rejected" {
            self.limit_resets_at = plan.resets_at;
        }
        if plan.using_overage {
            out.push(Parsed::Notice(
                "Claude Code is using the plan's paid extra usage".to_owned(),
            ));
        }
        out.push(Parsed::Plan(plan));
        out
    }

    fn result(&self, v: &Value, now: u64) -> Parsed {
        let denied = denied_tools(v);
        if !denied.is_empty() {
            // Papote's tools run with `dontAsk` and are never refused by claude itself.
            eprintln!(
                "papote-server: claude-code: claude refused calls on its own side: {}",
                denied.join(", ")
            );
        }
        let errors: Vec<&str> = v["errors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if errors.iter().any(|e| e.contains(NO_SESSION)) {
            return Parsed::SessionLost;
        }
        if str_at(v, "subtype") == "error_max_budget_usd" {
            return Parsed::BudgetReached;
        }
        let reason = str_at(v, "terminal_reason");
        let unknown = !reason.is_empty() && !TERMINAL_REASONS.contains(&reason);
        if str_at(v, "subtype") == "success" && v["is_error"] != Value::Bool(true) && unknown {
            let said = format!("Claude Code ended for a reason Papote does not know ({reason})");
            return Parsed::Failed(ProviderError::new(ProviderErrorKind::Other, said));
        }
        if str_at(v, "subtype") == "success" && v["is_error"] != Value::Bool(true) {
            return Parsed::Done;
        }
        let text = match str_at(v, "result") {
            "" if errors.is_empty() => format!("Claude Code failed ({})", str_at(v, "subtype")),
            "" => errors.join("; "),
            text => text.to_owned(),
        };
        let kind = self.kind_of(v["api_error_status"].as_u64(), &text);
        let mut error = match kind {
            ProviderErrorKind::Authentication => ProviderError::new(
                kind,
                format!("Claude Code is not signed in: run `claude auth login`. ({text})"),
            ),
            _ => ProviderError::new(kind, text),
        };
        if kind == ProviderErrorKind::RateLimit {
            error.retry_after_seconds = self
                .limit_resets_at
                .and_then(|at| u32::try_from(at.saturating_sub(now)).ok());
        }
        Parsed::Failed(error)
    }

    /// The kind of a failed result: its HTTP status, else the last retry's error, else what
    /// its text or a refused rate limit says.
    fn kind_of(&self, status: Option<u64>, text: &str) -> ProviderErrorKind {
        use ProviderErrorKind::*;
        match status {
            Some(401 | 403) => return Authentication,
            Some(429) => return RateLimit,
            Some(500..=599) => return Unavailable,
            _ => {}
        }
        match self.retry_error.as_deref() {
            Some("authentication_failed" | "oauth_org_not_allowed" | "account_on_hold")
            | Some("billing_error") => return Authentication,
            Some("rate_limit") => return RateLimit,
            Some("overloaded" | "server_error") => return Unavailable,
            _ => {}
        }
        let lower = text.to_lowercase();
        if lower.contains("not logged in") || lower.contains("/login") {
            Authentication
        } else if self.limit_resets_at.is_some() {
            RateLimit
        } else if lower.contains("prompt is too long") || lower.contains("context window") {
            ContextFull
        } else {
            Other
        }
    }
}

/// The tools of `result.permission_denials` (`[{ tool_name, … }]`), which should be none.
pub(crate) fn denied_tools(v: &Value) -> Vec<&str> {
    v["permission_denials"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| match str_at(d, "tool_name") {
            "" => "a tool",
            name => name,
        })
        .collect()
}

/// The failure of a message `claude` made itself to say an image could not be read.
fn image_refused(m: &Value) -> Option<Parsed> {
    if str_at(m, "model") != SYNTHETIC {
        return None;
    }
    let said = m["content"]
        .as_array()?
        .iter()
        .map(|b| str_at(b, "text"))
        .find(|t| t.starts_with(IMAGE_REFUSED))?;
    let message = format!("Claude Code could not read an image of the message ({said})");
    Some(Parsed::Failed(ProviderError::new(
        ProviderErrorKind::Other,
        message,
    )))
}

/// `system/init`, failing closed: any tool that is not Papote's, a missing or malformed
/// `tools` list (a `claude` release that renamed it would otherwise pass unchecked), or
/// Papote's server not connected, fails the segment.
fn init(v: &Value) -> Parsed {
    let Some(tools) = v["tools"].as_array() else {
        let said = "Claude Code's init message has no list of tools, so Papote cannot check that \
                    it offers none of its own";
        return Parsed::Failed(ProviderError::new(ProviderErrorKind::Other, said));
    };
    let foreign: Vec<&str> = tools
        .iter()
        .filter_map(Value::as_str)
        .filter(|t| !t.starts_with(TOOL_PREFIX))
        .collect();
    if !foreign.is_empty() {
        let said = format!(
            "Claude Code offered its own tools ({}), which Papote does not allow",
            foreign.join(", ")
        );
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

fn plan_usage(info: &Value) -> PlanUsage {
    let window = |w: &Value| {
        w.is_object().then(|| PlanWindow {
            utilization: w["utilization"].as_f64().unwrap_or(0.0),
            resets_at: w["resetsAt"].as_u64(),
        })
    };
    let windows = &info["unifiedWindows"];
    PlanUsage {
        status: str_at(info, "status").to_owned(),
        limit_type: info["rateLimitType"].as_str().map(str::to_owned),
        resets_at: info["resetsAt"].as_u64(),
        five_hour: window(&windows["five_hour"]),
        seven_day: window(&windows["seven_day"]),
        seven_day_overage: window(&windows["seven_day_overage_included"]),
        models: model_windows(windows, &window),
        using_overage: info["isUsingOverage"].as_bool().unwrap_or(false),
        // Set by the engine when it saves the report.
        reported_at: None,
    }
}

/// The `seven_day_<x>` suffixes that are not a model: `overage_included` is the seven-day
/// window counting paid extra usage (`PlanUsage::seven_day_overage`). Any other suffix starting
/// with `overage` is skipped too, in case the CLI adds a variant.
const NOT_MODELS: &[&str] = &["overage_included"];

/// The `seven_day_<model>` windows of a report (`seven_day_fable`), by the model's name;
/// `None` when there is none. Which models the CLI reports is not verified: the name is read
/// from the key, so a model added later shows without a change here. The suffixes in
/// `NOT_MODELS`, and any starting with `overage`, are left out.
fn model_windows(
    windows: &Value,
    window: &dyn Fn(&Value) -> Option<PlanWindow>,
) -> Option<std::collections::BTreeMap<String, PlanWindow>> {
    let found: std::collections::BTreeMap<String, PlanWindow> = windows
        .as_object()?
        .iter()
        .filter_map(|(key, w)| {
            let model = key.strip_prefix("seven_day_")?;
            let not_model = NOT_MODELS.contains(&model) || model.starts_with("overage");
            (!model.is_empty() && !not_model).then(|| Some((model.to_owned(), window(w)?)))?
        })
        .collect();
    (!found.is_empty()).then_some(found)
}

/// The context window of `model` in a result's `modelUsage` (keyed by model id, one entry per
/// model the session called). When `model` is unknown or not there, the largest reported:
/// `claude` may call a smaller model on the side, never one with a larger window than the one
/// that runs. `None` when no entry has one.
fn context_window(model_usage: &Value, model: Option<&str>) -> Option<u64> {
    let window = |entry: &Value| entry["contextWindow"].as_u64().filter(|&n| n > 0);
    if let Some(found) = model.and_then(|m| window(&model_usage[m])) {
        return Some(found);
    }
    model_usage.as_object()?.values().filter_map(window).max()
}

fn usage(u: &Value) -> Usage {
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    Usage {
        input_tokens: n("input_tokens"),
        output_tokens: n("output_tokens"),
        cache_read_tokens: n("cache_read_input_tokens"),
        cache_write_tokens: n("cache_creation_input_tokens"),
    }
}

fn text_event(text: &str, make: fn(String) -> ProviderEvent) -> Vec<Parsed> {
    if text.is_empty() {
        Vec::new()
    } else {
        vec![Parsed::Model(make(text.to_owned()))]
    }
}

fn str_at<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

#[path = "parse_user.rs"]
mod user;

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "parse_cost_tests.rs"]
mod cost_tests;
