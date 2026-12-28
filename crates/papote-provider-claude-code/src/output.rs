//! Reading a segment's output: `claude`'s stdout line by line into the segment's bounded
//! channel ([`read_stdout`]), and its stderr logged with the credential removed, its tail kept
//! for a failure's message ([`keep_stderr`]). Both read in bounded pieces, as the CLI providers
//! share them ([`papote_provider_cli_common::output`]).

use crate::mcp::Route;
use crate::parse::{Parsed, Parser};
use crate::segment::Item;
use papote_core::provider::{ProviderError, ProviderErrorKind, ProviderEvent};
use papote_process::ChildStderr;
use papote_provider_cli_common::output::{Line, keep_lines, read_line};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncRead, BufReader};
use tokio::sync::mpsc;

/// What a segment fails with when a line of stdout passes the shared limit (4 MiB).
pub(crate) const LINE_TOO_LONG: &str = "a line of claude's output is over 4 MiB";

/// Reads `claude`'s stdout into the channel, waiting while it is full. A call is marked seen
/// once its `tool_use` is queued, so the endpoint's request for it always comes after it. A
/// line over 4 MiB is a failure (`other`), not an end of the output (wiki: Claude Code
/// provider › Events); a read error is an end.
///
/// What the session started with is written at the segment's first step and forgotten when
/// `claude` compacts the session ([`crate::kept::Keeper`], the route's): here, where the
/// lines are read in order, so neither waits on the engine nor holds a lock.
pub(crate) async fn read_stdout<R: AsyncRead + Unpin>(
    stdout: R,
    tx: mpsc::Sender<Item>,
    route: Arc<Route>,
) {
    let mut reader = BufReader::new(stdout);
    let mut parser =
        Parser::new(route.offer.search).with_deferred(!route.offer.deferred.is_empty());
    let mut keeper = route.offer.keeper.clone();
    loop {
        let line = match read_line(&mut reader).await {
            Ok(Line::Read(line)) => line,
            Ok(Line::TooLong) => {
                let failure = ProviderError::new(ProviderErrorKind::Other, LINE_TOO_LONG);
                let _ = tx.send(Item::Parsed(Parsed::Failed(failure))).await;
                return;
            }
            Ok(Line::End) | Err(_) => break,
        };
        let text = String::from_utf8_lossy(&line);
        // A clock before 1970 is no reason to stop reading: `now` only times a rate-limit wait.
        let now = unix_now().unwrap_or(0);
        for parsed in parser.feed(&text, now) {
            // The session's file follows the stream, before the engine reads the same line.
            match &parsed {
                Parsed::StepStarted => keeper.reached_model().await,
                Parsed::Compacted => keeper.compacted().await,
                _ => {}
            }
            let call = match &parsed {
                Parsed::Model(ProviderEvent::ToolCall { id, .. }) => Some(id.clone()),
                _ => None,
            };
            if tx.send(Item::Parsed(parsed)).await.is_err() {
                return;
            }
            if let Some(id) = call {
                route.seen.add(&id);
            }
        }
    }
    let _ = tx.send(Item::Eof).await;
}

/// Logs claude's stderr, credential removed, and keeps its last 8 KiB.
pub(crate) async fn keep_stderr(
    stderr: ChildStderr,
    tail: Arc<Mutex<Vec<u8>>>,
    credential: String,
) {
    keep_lines("claude", stderr, &tail, &credential).await;
}

pub(crate) fn unix_now() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
