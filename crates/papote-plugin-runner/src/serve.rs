//! The runner's loop: hands the component each message from the core, in order, and each due
//! tick of its timers ([`crate::timers`]) between them, one at a time, and relays what it answers.
//! A handler call that carries a progress token is opened in [`crate::progress_window`] while it
//! runs: it holds up every other message meanwhile, as any call does.

use std::time::{Duration, Instant};

use papote_core::plugin::handler_progress::{HANDLER_PROGRESS_CAP, PROGRESS_TOKEN};
use papote_core::plugin::sandbox::RunnerLimits;
use serde_json::Value;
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
            Work::Core(incoming) => {
                if incoming.line.trim().is_empty() {
                    continue;
                }
                let (id, method) = (incoming.id().cloned(), incoming.method().to_owned());
                let limit = if method == "tools/call" {
                    Duration::from_millis(limits.tool_call_ms)
                } else {
                    handler_limit
                };
                // What it reports while serving a tool call belongs to the turn that made the call.
                live.set_in_tool_call(method == "tools/call");
                // What it asks of the core's browser acts for this message's caller.
                live.set_serving(id.as_ref().and_then(Value::as_u64));
                // A view's call reporting progress runs on a handler limit from each report.
                if let Some(token) = progress_token(&incoming, &method) {
                    live.progress
                        .open(token, handler_limit, HANDLER_PROGRESS_CAP);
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
            // A request gets an answer; a notification that failed is only logged.
            if let Some(id) = id {
                lines.send(&failure(id, reason).to_string())?;
            }
        }
    }
    Ok(())
}
