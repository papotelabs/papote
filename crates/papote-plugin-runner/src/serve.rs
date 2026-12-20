//! The runner's loop: hands the component each message from the core, in order, and each due
//! tick of its timers ([`crate::timers`]) between them, one at a time, and relays what it answers.
//! A handler call that carries a progress token is opened in [`crate::progress_window`] while it
//! runs: it holds up every other message meanwhile, as any call does. A handler call the core
//! waits on longer than the handler limit carries its own limit ([`call_limit`]).

use std::time::{Duration, Instant};

use papote_core::background::plugin::BACKGROUND_RESET;
use papote_core::plugin::handler_limit::{LIMIT_META, take_limit};
use papote_core::plugin::handler_progress::{HANDLER_PROGRESS_CAP, PROGRESS_TOKEN};
use papote_core::plugin::sandbox::RunnerLimits;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::answer::{self, Relay, failure};
use crate::broker::Broker;
use crate::core::Incoming;
use crate::plugin::{Outcome, Plugin};
use crate::state::Lines;
use crate::timers::{self, TIMER};

/// What the loop does next.
enum Work {
    /// A message from the core.
    Core(Incoming),
    /// A timer is due.
    Tick,
}

/// Serves until the core closes the channel. When a message and a tick are both ready the
/// message goes first: a timer never delays a call.
pub async fn serve(
    plugin: &mut Plugin,
    mut messages: UnboundedReceiver<Incoming>,
    lines: &Lines,
    live: &Broker,
    limits: RunnerLimits,
) -> anyhow::Result<()> {
    let handler_limit = Duration::from_millis(limits.handler_call_ms);
    loop {
        let due = plugin.timers().next_due();
        let work = tokio::select! {
            biased;
            incoming = messages.recv() => match incoming {
                Some(incoming) => Work::Core(incoming),
                None => return Ok(()),
            },
            () = until(due) => Work::Tick,
        };
        match work {
            Work::Core(mut incoming) => {
                if incoming.line.trim().is_empty() {
                    continue;
                }
                let (id, method) = (incoming.id().cloned(), incoming.method().to_owned());
                let limit = call_limit(&mut incoming, &method, limits);
                // What it reports while serving a tool call belongs to the turn that made the call.
                live.set_in_tool_call(method == "tools/call");
                // What it asks of the core's browser acts for this message's caller.
                live.set_serving(id.as_ref().and_then(Value::as_u64));
                // A view's call reporting progress runs on its handler limit from each report.
                if let Some(token) = progress_token(&incoming, &method) {
                    live.progress.open(token, limit, HANDLER_PROGRESS_CAP);
                }
                let outcome = plugin.handle(&incoming.line, limit).await;
                live.progress.close();
                live.set_serving(None);
                live.set_in_tool_call(false);
                relay(lines, id, &method, outcome?)?;
            }
            Work::Tick => {
                let Some(timer) = plugin.timers().take_due(Instant::now()) else {
                    continue;
                };
                let outcome = plugin.handle(&timers::tick(&timer), handler_limit).await;
                relay(lines, None, TIMER, outcome?)?;
            }
        }
    }
}

/// The limit `incoming` (of `method`) is served under: a `tools/call`'s is the tool-call limit;
/// any other request's is the one the core gave in its `params._meta`
/// ([`papote_core::plugin::handler_limit`]), else the handler limit. The core's key is taken out
/// of the line the component gets, whatever the method: it is never the plugin's to read.
fn call_limit(incoming: &mut Incoming, method: &str, limits: RunnerLimits) -> Duration {
    let given = incoming.parsed.as_mut().and_then(take_limit);
    if let (Some(given), Some(parsed)) = (given, &incoming.parsed) {
        incoming.line = parsed.to_string();
        if given.is_none() {
            eprintln!("runner: {method}: its {LIMIT_META} is not a number of milliseconds");
        }
    }
    if method == "tools/call" {
        return Duration::from_millis(limits.tool_call_ms);
    }
    given
        .flatten()
        .unwrap_or(Duration::from_millis(limits.handler_call_ms))
}

/// The progress token the core put in a handler call's `params._meta`; never a tool call's,
/// which keeps its own limit.
fn progress_token(incoming: &Incoming, method: &str) -> Option<u64> {
    if method == "tools/call" {
        return None;
    }
    incoming
        .parsed
        .as_ref()?
        .pointer("/params/_meta")?
        .get(PROGRESS_TOKEN)?
        .as_u64()
}

/// Waits until `due`, or for ever when no timer is set.
async fn until(due: Option<Instant>) {
    match due {
        Some(at) => tokio::time::sleep_until(tokio::time::Instant::from_std(at)).await,
        None => std::future::pending().await,
    }
}

/// Sends what the component's `outcome` calls for, for the message `id` (none: a notification)
/// of `method`.
fn relay(lines: &Lines, id: Option<Value>, method: &str, outcome: Outcome) -> anyhow::Result<()> {
    match outcome {
        Outcome::Answer(answer) => match answer::check(id.as_ref(), answer.as_deref()) {
            Relay::Send(text) => lines.send(&text)?,
            Relay::Nothing(why) => {
                if let Some(why) = why {
                    eprintln!("runner: {method}: {why}");
                }
            }
            Relay::Protocol(why) => {
                eprintln!("runner: {method}: {why}");
                if let Some(id) = id {
                    lines.send(&failure(id, "protocol").to_string())?;
                }
            }
        },
        Outcome::Failed { reason, detail } => {
            eprintln!("runner: {method} ended ({reason}), component restarted: {detail}");
            // The instance that would have ended its background activities is gone: the core
            // ends them, so none stays in the tray.
            lines.send(
                &json!({ "jsonrpc": "2.0", "method": BACKGROUND_RESET, "params": {} }).to_string(),
            )?;
            // A request gets an answer; a notification that failed is only logged.
            if let Some(id) = id {
                lines.send(&failure(id, reason).to_string())?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn incoming(message: &Value) -> Incoming {
        Incoming {
            line: message.to_string(),
            parsed: Some(message.clone()),
        }
    }

    fn limits() -> RunnerLimits {
        RunnerLimits {
            handler_call_ms: 15_000,
            tool_call_ms: 120_000,
            ..RunnerLimits::default()
        }
    }

    #[test]
    fn a_handler_call_runs_under_the_limit_the_core_gave() {
        let message = json!({ "jsonrpc": "2.0", "id": 4, "method": "worktree.end",
            "params": { "branch": "b", "_meta": { "papote/limitMs": 120_000 } } });
        let mut call = incoming(&message);
        let limit = call_limit(&mut call, "worktree.end", limits());
        assert_eq!(limit, Duration::from_secs(120));
        // The component never reads the core's key.
        let line: Value = serde_json::from_str(&call.line).unwrap_or_default();
        assert_eq!(line["params"], json!({ "branch": "b" }));
        assert_eq!(line["id"], 4);
    }

    #[test]
    fn without_a_limit_the_handler_limit_applies() {
        let message = json!({ "jsonrpc": "2.0", "id": 4, "method": "status",
            "params": { "_meta": { "progressToken": 4 } } });
        let mut call = incoming(&message);
        assert_eq!(
            call_limit(&mut call, "status", limits()),
            Duration::from_secs(15)
        );
        assert_eq!(call.line, message.to_string(), "the line is left as sent");
        // A value that is no number of milliseconds: taken out, and the default.
        let bad = json!({ "id": 5, "method": "status",
            "params": { "_meta": { "papote/limitMs": "long" } } });
        let mut call = incoming(&bad);
        assert_eq!(
            call_limit(&mut call, "status", limits()),
            Duration::from_secs(15)
        );
        assert!(!call.line.contains("papote/limitMs"), "{}", call.line);
    }

    #[test]
    fn a_component_started_again_has_its_background_activities_ended() {
        let (lines, sent) = Lines::captured();
        let failed = Outcome::Failed {
            reason: "timeout",
            detail: "took too long".into(),
        };
        relay(&lines, Some(json!(3)), "tools/call", failed).unwrap();
        let sent: Vec<Value> = sent
            .lines()
            .iter()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        // The reset first, then the call's failure.
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert_eq!(sent[0]["method"], "background.reset");
        assert_eq!(sent[0].get("id"), None);
        assert_eq!(sent[1]["id"], 3);
        // An answer resets nothing.
        let (lines, sent) = Lines::captured();
        let answer = json!({ "jsonrpc": "2.0", "id": 4, "result": {} }).to_string();
        relay(
            &lines,
            Some(json!(4)),
            "status",
            Outcome::Answer(Some(answer)),
        )
        .unwrap();
        assert_eq!(sent.lines().len(), 1);
    }

    #[test]
    fn a_tool_call_keeps_the_tool_limit_and_never_sees_the_key() {
        let message = json!({ "id": 6, "method": "tools/call",
            "params": { "name": "x", "_meta": { "papote/limitMs": 1 } } });
        let mut call = incoming(&message);
        assert_eq!(
            call_limit(&mut call, "tools/call", limits()),
            Duration::from_secs(120)
        );
        assert!(!call.line.contains("papote/limitMs"), "{}", call.line);
    }
}
