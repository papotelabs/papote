//! `windowConsole.report`: the shell tells the server what its console logged (errors,
//! warnings, uncaught exceptions, unhandled rejections), in batches, so that
//! `papote.window_console` can show an agent what the person's window says.
//!
//! The entries go to memory ([`papote_core::window_console::WindowConsole`]) after the core
//! cut and redacted them again: never to disk, never to the log. A malformed batch is `-32602`
//! and keeps nothing; its message may quote what was sent ([`crate::rpc::parse_params`]),
//! back to the window that sent it only.

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params};
use papote_core::time::Timestamp;
use papote_core::window_console::{ConsoleEntry, ConsoleLevel, ConsoleSource};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

/// Entries one report may carry.
pub const MAX_REPORT_ENTRIES: usize = 50;
/// Characters of a window id: the core's bound, which it cuts to.
pub use papote_core::window_console::MAX_WINDOW_ID;

/// `windowConsole.report` params. Answers `{}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct WindowConsoleReportParams {
    /// The id the shell made once for this page load: 1 to 64 of `[A-Za-z0-9_-]`.
    pub window: String,
    /// 1 to 50 entries, oldest first.
    pub entries: Vec<WindowConsoleEntryParams>,
}

/// One entry of [`WindowConsoleReportParams`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct WindowConsoleEntryParams {
    /// When the window logged it, in milliseconds since the Unix epoch.
    pub time: f64,
    /// `error` (console.error, uncaught error, unhandled rejection) or `warn`.
    pub level: ConsoleLevel,
    /// `console`, `error` or `unhandledrejection`.
    pub source: ConsoleSource,
    /// The message, secrets already redacted by the shell.
    pub text: String,
    /// The stack, a few lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub stack: Option<String>,
}

fn invalid(what: &str) -> RpcError {
    RpcError::new(codes::INVALID_PARAMS, format!("invalid params: {what}"))
}

/// The window id and the entries of a report, or `-32602` when the batch is malformed.
pub fn checked_report(
    params: WindowConsoleReportParams,
) -> Result<(String, Vec<ConsoleEntry>), RpcError> {
    let WindowConsoleReportParams { window, entries } = params;
    let id_ok = (1..=MAX_WINDOW_ID).contains(&window.chars().count())
        && window
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !id_ok {
        return Err(invalid(
            "window must be 1 to 64 characters of A-Z a-z 0-9 _ -",
        ));
    }
    if !(1..=MAX_REPORT_ENTRIES).contains(&entries.len()) {
        return Err(invalid("entries must hold 1 to 50 entries"));
    }
    let entries = entries
        .into_iter()
        .map(|e| {
            // Any date a browser can make: ±8.64e15 ms.
            if !e.time.is_finite() || e.time.abs() > 8.64e15 {
                return Err(invalid("time must be a number of milliseconds"));
            }
            Ok(ConsoleEntry {
                time: Timestamp(e.time as i64),
                level: e.level,
                source: e.source,
                text: e.text,
                stack: e.stack,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((window, entries))
}

impl App {
    /// `windowConsole.*` methods; `None` for another method.
    pub(crate) async fn call_window_console_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "windowConsole.report" => self.window_console_report(params),
            _ => return None,
        })
    }

    fn window_console_report(&self, params: Value) -> Result<Value, RpcError> {
        let (window, entries) = checked_report(parse_params(params)?)?;
        self.window_console.report(&window, entries);
        Ok(json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(params: Value) -> Result<(String, Vec<ConsoleEntry>), RpcError> {
        checked_report(parse_params(params)?)
    }

    fn entry() -> Value {
        json!({ "time": 1_800_000_000_000_i64, "level": "error", "source": "console", "text": "boom" })
    }

    #[test]
    fn a_well_formed_report_is_read() {
        let (window, entries) = parse(json!({
            "window": "aB3_-x",
            "entries": [
                entry(),
                { "time": 1.5, "level": "warn", "source": "unhandledrejection",
                  "text": "t", "stack": "at a" }
            ]
        }))
        .unwrap();
        assert_eq!(window, "aB3_-x");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].time, Timestamp(1_800_000_000_000));
        assert_eq!(entries[0].level, ConsoleLevel::Error);
        assert_eq!(entries[0].stack, None);
        assert_eq!(entries[1].source, ConsoleSource::Unhandledrejection);
        assert_eq!(entries[1].stack.as_deref(), Some("at a"));
        let longest = "w".repeat(MAX_WINDOW_ID);
        assert!(parse(json!({ "window": longest, "entries": [entry()] })).is_ok());
        let fifty = vec![entry(); MAX_REPORT_ENTRIES];
        assert!(parse(json!({ "window": "w", "entries": fifty })).is_ok());
    }

    #[test]
    fn a_malformed_report_is_invalid_params() {
        let many = vec![entry(); MAX_REPORT_ENTRIES + 1];
        let mut extra = entry();
        extra["extra"] = json!(1);
        let bad = [
            json!({}),
            json!({ "window": "w" }),
            json!({ "entries": [entry()] }),
            json!({ "window": "", "entries": [entry()] }),
            json!({ "window": "w".repeat(MAX_WINDOW_ID + 1), "entries": [entry()] }),
            json!({ "window": "a b", "entries": [entry()] }),
            json!({ "window": "a/b", "entries": [entry()] }),
            json!({ "window": "é", "entries": [entry()] }),
            json!({ "window": "w", "entries": [] }),
            json!({ "window": "w", "entries": many }),
            json!({ "window": "w", "entries": [extra] }),
            json!({ "window": "w", "entries": [entry()], "extra": 1 }),
            json!({ "window": "w", "entries": [{ "time": 1, "level": "info", "source": "console", "text": "t" }] }),
            json!({ "window": "w", "entries": [{ "time": 1, "level": "error", "source": "other", "text": "t" }] }),
            json!({ "window": "w", "entries": [{ "time": "1", "level": "error", "source": "console", "text": "t" }] }),
            json!({ "window": "w", "entries": [{ "time": 1e300, "level": "error", "source": "console", "text": "t" }] }),
            json!({ "window": "w", "entries": [{ "time": 1, "level": "error", "source": "console" }] }),
            json!({ "window": "w", "entries": [{ "time": 1, "level": "error", "source": "console", "text": "t", "stack": 3 }] }),
        ];
        for params in bad {
            let e = parse(params.clone()).unwrap_err();
            assert_eq!(e.code, codes::INVALID_PARAMS, "{params}");
        }
        assert_eq!(parse(Value::Null).unwrap_err().code, codes::INVALID_PARAMS);
    }
}
