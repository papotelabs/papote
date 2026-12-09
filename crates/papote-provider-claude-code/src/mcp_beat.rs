//! A long `tools/call` answered as a stream (wiki: Claude Code provider › The endpoint): MCP
//! `notifications/progress` at a fixed interval, then the call's response, as server-sent
//! events in the reply to the POST. A client that counts silence against a call (Claude Code
//! drops one that "sent no response or progress" for five minutes, while Papote still runs it)
//! reads each beat as the call being alive.
//!
//! The stream owns the call's future: when the client closes the connection, hyper drops the
//! body and the call with it, as it drops a call answered in JSON.

use bytes::Bytes;
use hyper::body::{Body, Frame};
use serde_json::{Value, json};
use std::convert::Infallible;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::time::{Instant, Interval, MissedTickBehavior};

/// How often a running call says it is alive: well under the five minutes of silence after
/// which Claude Code gives a call up, and rare enough to cost nothing.
pub(crate) const BEAT: Duration = Duration::from_secs(30);

/// A `tools/call` on its way to its result.
pub(crate) type Running = Pin<Box<dyn Future<Output = Value> + Send>>;

/// The body of a streamed answer: a progress event per beat while the call runs, then its
/// JSON-RPC response, then the end of the stream.
pub(crate) struct Beating {
    /// The call; `None` once its response was sent.
    running: Option<Running>,
    beat: Interval,
    /// When the call began, for the seconds a beat names.
    since: Instant,
    id: Value,
    /// The request's `_meta.progressToken`, echoed in each beat.
    token: Value,
    /// The tool's wire name, for the beat's message.
    name: String,
    /// The beats sent: the `progress` value, which must grow.
    beats: u64,
}

impl Beating {
    /// A stream for `running`, which began at `since` and already ran for one `beat` without a
    /// result: the first beat is sent at once.
    pub fn new(
        running: Running,
        beat: Duration,
        since: Instant,
        id: Value,
        token: Value,
        name: String,
    ) -> Self {
        // A zero period panics in tokio.
        let mut beat = tokio::time::interval(beat.max(Duration::from_millis(1)));
        beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        Self {
            running: Some(running),
            beat,
            since,
            id,
            token,
            name,
            beats: 0,
        }
    }

    fn progress(&mut self) -> Bytes {
        self.beats += 1;
        let said = format!(
            "{} is still running ({} s)",
            self.name,
            self.since.elapsed().as_secs()
        );
        event(
            &json!({"jsonrpc": "2.0", "method": "notifications/progress", "params": {
            "progressToken": self.token, "progress": self.beats, "message": said}}),
        )
    }
}

impl Body for Beating {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        let this = self.get_mut();
        let Some(running) = this.running.as_mut() else {
            return Poll::Ready(None);
        };
        if let Poll::Ready(result) = running.as_mut().poll(cx) {
            this.running = None;
            let response = json!({"jsonrpc": "2.0", "id": this.id, "result": result});
            return Poll::Ready(Some(Ok(Frame::data(event(&response)))));
        }
        match this.beat.poll_tick(cx) {
            Poll::Ready(_) => Poll::Ready(Some(Ok(Frame::data(this.progress())))),
            Poll::Pending => Poll::Pending,
        }
    }

    fn is_end_stream(&self) -> bool {
        self.running.is_none()
    }
}

/// One JSON-RPC message as a server-sent event (serde writes it on one line).
fn event(message: &Value) -> Bytes {
    Bytes::from(format!("event: message\ndata: {message}\n\n"))
}
