//! The Log tab's backend side: lines a fake dev server and a fake build would print, sent as the
//! notice [`FEED`], which the tab's `ui-log` names in its `feed`. The shell hands such a notice
//! straight to the log (wiki: Log widget, "How lines arrive"): the lines never pass through the
//! view's worker. Its `data` is `append`'s arguments plus `log`, the id the view gave the widget.
//!
//! The ticker runs on the backend's own clock: `log.ticker.start` sets a timer ([`TIMER`], every
//! [`TICK_MS`]) whose each tick sends one line (wiki: Plugin runtime › As built: timers), so it keeps
//! filling the log while the tab is hidden and its view stopped.

use papote_plugin_sdk::Args;
use papote_plugin_sdk::outbox::MAX_EVENT_DATA;
use serde_json::{Value, json};

/// The notice the tab's `ui-log` names in its `feed` (`FEED` in shared/types.ts).
pub const FEED: &str = "log.feed";

/// The most lines one `log.flood` sends: the most a log may hold (Settings › General allows
/// 100 to 100,000).
pub const MAX_FLOOD: u64 = 100_000;

/// The ticker's timer id, which its ticks carry.
pub const TIMER: &str = "log.ticker";

/// The ticker's pace, in milliseconds.
pub const TICK_MS: u32 = 100;

/// Text per flood notice, counted as JSON: room under the 64 KiB notice cap for the envelope.
const CHUNK_BUDGET: usize = MAX_EVENT_DATA - 4 * 1024;

/// The longest log id the view may give.
const MAX_LOG_ID: usize = 64;

/// `log`, the widget's id the lines go to: a short, non-empty string.
fn log_id<'a>(args: &Args<'a>) -> Result<&'a str, String> {
    let log = args.string("log")?;
    if log.is_empty() || log.len() > MAX_LOG_ID {
        return Err(format!("log must be 1 to {MAX_LOG_ID} bytes long"));
    }
    Ok(log)
}

/// The ticker's line `n` (from 1), as a dev server would print a request, and its level. An
/// error names the line that failed, a path relative to the plugin's folder (the log's `cwd`).
pub fn tick_line(n: u64) -> (String, Option<&'static str>) {
    const PATHS: [&str; 5] = ["/api/health", "/api/items", "/api/orders", "/", "/assets/app.js"];
    let path = PATHS[(n % PATHS.len() as u64) as usize];
    let ms = 2 + (n * 7) % 40;
    if n.is_multiple_of(25) {
        let text = format!(
            "\x1b[31mERROR\x1b[0m GET {path} \x1b[1;31m500\x1b[0m in {} ms: upstream timed out --> backend/src/log.rs:50:13",
            ms * 20
        );
        (text, Some("error"))
    } else if n.is_multiple_of(10) {
        (format!("\x1b[33mWARN\x1b[0m  GET {path} took {} ms", ms * 10), Some("warn"))
    } else {
        (format!("\x1b[32mGET\x1b[0m {path} \x1b[2m200 in {ms} ms\x1b[0m"), None)
    }
}

/// `log.ticker.start { log }`: the log the ticker's lines go to.
pub fn ticker_log(params: &Value) -> Result<String, String> {
    let args = Args::new(params);
    args.only(&["log"])?;
    Ok(log_id(&args)?.to_owned())
}

/// The notice data of the ticker's line `n` for `log`, written at `now_ms`.
pub fn tick(log: &str, n: u64, now_ms: u64) -> Value {
    let (text, level) = tick_line(n);
    let mut line = json!({ "text": format!("#{n} {text}"), "ts": now_ms, "stream": "stdout" });
    if let Some(level) = level {
        line["level"] = json!(level);
    }
    json!({ "log": log, "lines": [line] })
}

/// The flood's line `i` of `count`: a build's output, a warning now and then.
pub fn flood_line(i: u64, count: u64) -> String {
    if i.is_multiple_of(500) {
        format!("\x1b[33mwarning\x1b[0m: unused variable `x{i}` --> src/gen/part_{}.rs:{}:9", i % 7, i % 300 + 1)
    } else {
        format!("[{i:>6}/{count}] \x1b[36mCompiling\x1b[0m crate_{} v0.{}.{}", i % 97, i % 13, i % 5)
    }
}

/// `log.flood { log, count }`: `count` lines, as raw chunks of text, each under the notice cap.
/// Answers the notices' data, to send in order, and `{ lines, notices }`.
pub fn flood(params: &Value, now_ms: u64) -> Result<(Vec<Value>, Value), String> {
    let args = Args::new(params);
    args.only(&["log", "count"])?;
    let log = log_id(&args)?;
    let count = args.int("count", 1..=MAX_FLOOD)?;
    let mut notices = Vec::new();
    let mut text = String::new();
    let mut size = 0;
    let mut push = |text: &mut String| {
        notices.push(json!({ "log": log, "text": std::mem::take(text), "stream": "stdout", "ts": now_ms }));
    };
    for i in 1..=count {
        let line = flood_line(i, count) + "\n";
        let n = json_len(&line);
        if size + n > CHUNK_BUDGET && !text.is_empty() {
            push(&mut text);
            size = 0;
        }
        text.push_str(&line);
        size += n;
    }
    if !text.is_empty() {
        push(&mut text);
    }
    let summary = json!({ "lines": count, "notices": notices.len() });
    Ok((notices, summary))
}

/// The length of `s` inside a JSON string: control characters take six bytes (`\u001b`), a quote,
/// a backslash and a newline two.
fn json_len(s: &str) -> usize {
    s.chars()
        .map(|c| match c {
            '"' | '\\' | '\n' | '\r' | '\t' => 2,
            c if (c as u32) < 0x20 => 6,
            c => c.len_utf8(),
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tick_is_one_line_with_its_time_and_a_level_now_and_then() {
        let data = tick("demo", 3, 1_000);
        assert_eq!(data["log"], "demo");
        let line = &data["lines"][0];
        assert_eq!(line["ts"], 1_000);
        assert!(line["text"].as_str().unwrap().starts_with("#3 [32mGET"));
        assert!(line.get("level").is_none());
        assert_eq!(tick("demo", 10, 0)["lines"][0]["level"], "warn");
        let error = tick("demo", 50, 0);
        assert_eq!(error["lines"][0]["level"], "error");
        assert!(error["lines"][0]["text"].as_str().unwrap().ends_with("--> backend/src/log.rs:50:13"));
    }

    #[test]
    fn the_error_line_names_the_line_that_writes_it() {
        let source = include_str!("log.rs");
        let line = source.lines().nth(49).unwrap();
        assert!(line.contains("upstream timed out"), "{line}");
    }

    #[test]
    fn the_ticker_needs_a_log_id() {
        assert_eq!(ticker_log(&json!({ "log": "demo" })).unwrap(), "demo");
        assert!(ticker_log(&json!({})).is_err());
        assert!(ticker_log(&json!({ "log": "" })).is_err());
        assert!(ticker_log(&json!({ "log": "a", "more": 1 })).is_err());
    }

    #[test]
    fn a_flood_is_every_line_in_notices_under_the_cap() {
        let (notices, summary) = flood(&json!({ "log": "demo", "count": 5_000 }), 7).unwrap();
        assert_eq!(summary["lines"], 5_000);
        assert_eq!(summary["notices"], notices.len());
        assert!(notices.len() > 1);
        let mut all = String::new();
        for n in &notices {
            assert_eq!(n["log"], "demo");
            assert_eq!(n["ts"], 7);
            let size = serde_json::to_string(n).unwrap().len();
            assert!(size < MAX_EVENT_DATA - 1024, "{size}");
            all.push_str(n["text"].as_str().unwrap());
        }
        let lines: Vec<&str> = all.lines().collect();
        assert_eq!(lines.len(), 5_000);
        assert_eq!(lines[0], flood_line(1, 5_000));
        assert_eq!(lines[4_999], flood_line(5_000, 5_000));
        assert!(all.ends_with('\n'));
    }

    #[test]
    fn a_flood_has_bounds() {
        assert!(flood(&json!({ "log": "demo", "count": 0 }), 0).is_err());
        assert!(flood(&json!({ "log": "demo", "count": MAX_FLOOD + 1 }), 0).is_err());
        assert!(flood(&json!({ "count": 10 }), 0).is_err());
    }

    #[test]
    fn json_len_counts_escapes() {
        let s = "a\"\n\x1b[0m";
        assert_eq!(json_len(s), serde_json::to_string(s).unwrap().len() - 2);
    }
}
