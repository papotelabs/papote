//! The `screencast.*` methods: the shell watches a browser page as a stream of frames (wiki:
//! Browser plugin, piece 9). Who may watch which page is the gateway's check
//! ([`papote_core::plugin::gateway::PluginGateway::may_watch_page`]); the frames come from the
//! server's browser ([`Screencasts`]), paced by the shell's `screencast.ack`.
//!
//! A stream belongs to the connection that started it: only that connection acknowledges or
//! stops it, and its streams stop when it closes ([`Streams::release`]). Its frames go to that
//! connection's outbox alone, never through the hub: they are not a topic's state, and each
//! viewer is paced on its own.
//!
//! A stream keeps what it was started for: input and a take-over check `may_watch_page` again
//! each time, an acknowledgement at most every [`RECHECK_EVERY`]. A stream whose plugin was
//! removed from the workspace, lost its `browser` grant or whose view is no longer declared is
//! stopped there and not found (`-32001`); frames are paced by the acknowledgements, so at most
//! the frame in flight follows the loss.
//!
//! The person's input goes back over the stream (piece 10): `screencast.mouse`, `.key` and `.text`
//! send it to the stream's page, only from the connection that holds the stream and only to the
//! person's page, or to an agent's page this stream took over (`screencast.takeOver`, piece
//! 13; stopping the stream or closing the connection releases it). Coordinates are the
//! page's viewport CSS pixels, mapped by the shell from the drawn frame's `meta`.
//!
//! Codes: `-32602` bad params or a view the manifest does not declare; `-32001` (`not-added`,
//! `unknown-conversation`, `unknown-workspace`) for what is not found, and for a stream this
//! connection does not hold or that may no longer watch; `-32002` a view that may not show the
//! page, input to an agent's page, or a page not taking input. A browser shortcut is `-32602`.

use crate::error_data::{NotFoundData, data};
use crate::hub::{ConnId, Outbox};
use crate::methods::App;
use crate::rpc::{RpcError, codes, notification, parse_params, to_json};
use crate::screencast_rpc::{
    SCREENCAST_FRAME, SCREENCAST_LIVE, ScreencastAckParams, ScreencastLiveParams,
    ScreencastStartParams, ScreencastStartResult, ScreencastStopParams, ScreencastStopResult,
    ScreencastTakeOverParams, ScreencastTakeOverResult,
};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::browser::screencast::relay::{
    ScreencastKeyParams, ScreencastMouseParams, ScreencastTextParams,
};
use papote_core::plugin::browser::screencast::{
    CastSettings, FRAME_MIME, Frame, FrameMeta, FrameSink, NoScreencasts, RelayInput, Screencasts,
    StreamId, WatchRefusal, may_relay,
};
use papote_core::plugin::browser::{BrowserFailure, PageOwner};
use papote_core::plugin::view_ref::ViewRef;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long an acknowledged stream goes before its right to watch is checked again.
pub const RECHECK_EVERY: Duration = Duration::from_secs(1);

/// What a stream was let watch, checked again while it runs.
#[derive(Clone)]
struct Watch {
    workspace: WorkspaceSlug,
    plugin: String,
    view: ViewRef,
    page: PageOwner,
}

/// Who holds a stream, what it watches, and when that was last checked.
struct Held {
    conn: ConnId,
    watch: Watch,
    checked: Instant,
}

/// The server's streams: the browser's [`Screencasts`], which connection holds each stream and
/// whose page it shows (the person's input goes only to the person's page, piece 10).
pub struct Streams {
    source: Arc<dyn Screencasts>,
    held: Mutex<HashMap<StreamId, Held>>,
}

impl Default for Streams {
    /// No browser: every `screencast.start` is refused.
    fn default() -> Self {
        Self::new(Arc::new(NoScreencasts))
    }
}

impl Streams {
    /// The streams of `source`'s pages.
    pub fn new(source: Arc<dyn Screencasts>) -> Self {
        Self {
            source,
            held: Mutex::new(HashMap::new()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<StreamId, Held>> {
        self.held.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn holds(&self, conn: ConnId, stream: StreamId) -> bool {
        self.lock().get(&stream).is_some_and(|h| h.conn == conn)
    }

    /// What `stream` watches, when `conn` holds it, and whether its last check is `every` old
    /// (then counted as checked now).
    fn held(&self, conn: ConnId, stream: StreamId, every: Duration) -> Option<(Watch, bool)> {
        let mut held = self.lock();
        let h = held.get_mut(&stream).filter(|h| h.conn == conn)?;
        let due = h.checked.elapsed() >= every;
        if due {
            h.checked = Instant::now();
        }
        Some((h.watch.clone(), due))
    }

    /// Stops `stream`, held or not.
    fn end(&self, stream: StreamId) -> bool {
        self.lock().remove(&stream);
        self.source.stop(stream)
    }

    /// Stops every stream of `conn`: its connection closed.
    pub fn release(&self, conn: ConnId) {
        let mine: Vec<StreamId> = {
            let mut held = self.lock();
            let mine = held
                .iter()
                .filter(|(_, h)| h.conn == conn)
                .map(|(s, _)| *s)
                .collect();
            held.retain(|_, h| h.conn != conn);
            mine
        };
        for stream in mine {
            self.source.stop(stream);
        }
    }
}

/// A connection, as the viewer of its streams.
struct ConnSink(Outbox);

/// `screencast.frame`'s params, borrowed: the frame's base64 is written once, never copied.
/// Serializes as [`crate::screencast_rpc::ScreencastFrameParams`].
#[derive(Serialize)]
struct FrameOut<'a> {
    stream: StreamId,
    frame: u64,
    mime: &'static str,
    data: &'a str,
    meta: &'a FrameMeta,
}

impl FrameSink for ConnSink {
    fn frame(&self, stream: StreamId, frame: &Frame) -> bool {
        let params = FrameOut {
            stream,
            frame: frame.number,
            mime: FRAME_MIME,
            data: &frame.data,
            meta: &frame.meta,
        };
        self.0.send(notification(SCREENCAST_FRAME, &params)).is_ok()
    }

    fn live(&self, stream: StreamId, live: bool) -> bool {
        let params = ScreencastLiveParams { stream, live };
        self.0.send(notification(SCREENCAST_LIVE, &params)).is_ok()
    }
}

impl From<WatchRefusal> for RpcError {
    fn from(refusal: WatchRefusal) -> Self {
        match refusal {
            WatchRefusal::Invalid(why) => RpcError::new(codes::INVALID_PARAMS, why),
            WatchRefusal::NotFound(reason, what) => RpcError {
                code: codes::NOT_FOUND,
                message: format!("not found: {what}"),
                data: data(&NotFoundData { reason }),
            },
            WatchRefusal::Refused(why) => RpcError::new(codes::CONFLICT, why),
        }
    }
}

/// A stream this connection does not hold: `-32001`, with no reason of the shared list.
fn no_stream(stream: StreamId) -> RpcError {
    RpcError::new(
        codes::NOT_FOUND,
        format!("not found: {stream} (stopped, or not this connection's)"),
    )
}

impl App {
    /// `screencast.*` methods, answered for the connection `conn`, whose `outbox` gets the
    /// frames; `None` for another method.
    pub(crate) async fn call_screencast_method(
        &self,
        conn: ConnId,
        outbox: &Outbox,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "screencast.start" => self.screencast_start(conn, outbox, params).await,
            "screencast.ack" => self.screencast_ack(conn, params).await,
            "screencast.stop" => self.screencast_stop(conn, params),
            "screencast.mouse" => {
                self.screencast_input(conn, params, |p: ScreencastMouseParams| {
                    (p.stream, RelayInput::mouse(p))
                })
                .await
            }
            "screencast.key" => {
                self.screencast_input(conn, params, |p: ScreencastKeyParams| {
                    (p.stream, RelayInput::key(p))
                })
                .await
            }
            "screencast.text" => {
                self.screencast_input(conn, params, |p: ScreencastTextParams| {
                    (p.stream, RelayInput::text(p))
                })
                .await
            }
            "screencast.takeOver" => self.screencast_take_over(conn, params).await,
            _ => return None,
        })
    }

    async fn screencast_start(
        &self,
        conn: ConnId,
        outbox: &Outbox,
        params: Value,
    ) -> Result<Value, RpcError> {
        let p: ScreencastStartParams = parse_params(params)?;
        let settings = CastSettings::new(p.max_width, p.max_height, p.quality)
            .map_err(browser_error)?
            .following(p.device_pixel_ratio.unwrap_or(1.0))
            .themed(p.color_scheme);
        self.plugins
            .may_watch_page(&p.workspace, &p.plugin, &p.view, &p.page)
            .await??;
        let streams = &self.screencasts;
        let sink = Arc::new(ConnSink(outbox.clone()));
        // For the workspace it was allowed in: the person's page is that workspace's active
        // tab, and another workspace's tab is refused as one not open.
        let watching = streams
            .source
            .watch_for(&p.workspace, p.page.clone(), settings, sink)
            .map_err(browser_error)?;
        let watch = Watch {
            workspace: p.workspace,
            plugin: p.plugin,
            view: p.view,
            page: p.page,
        };
        let held = Held {
            conn,
            watch,
            checked: Instant::now(),
        };
        streams.lock().insert(watching.stream, held);
        to_json(ScreencastStartResult {
            stream: watching.stream,
            live: watching.live,
        })
    }

    /// The page `conn`'s `stream` shows, once its right to watch is checked again (when the
    /// last check is `every` old). A stream that may no longer watch is stopped: `-32001`, as
    /// one this connection does not hold.
    async fn watched_page(
        &self,
        conn: ConnId,
        stream: StreamId,
        every: Duration,
    ) -> Result<PageOwner, RpcError> {
        let streams = &self.screencasts;
        let (watch, due) = streams
            .held(conn, stream, every)
            .ok_or_else(|| no_stream(stream))?;
        if due {
            let may = self
                .plugins
                .may_watch_page(&watch.workspace, &watch.plugin, &watch.view, &watch.page)
                .await;
            if !matches!(may, Ok(Ok(()))) {
                streams.end(stream);
                return Err(no_stream(stream));
            }
        }
        Ok(watch.page)
    }

    async fn screencast_ack(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        let p: ScreencastAckParams = parse_params(params)?;
        self.watched_page(conn, p.stream, RECHECK_EVERY).await?;
        if !self.screencasts.source.ack(p.stream, p.frame) {
            return Err(no_stream(p.stream));
        }
        Ok(json!({}))
    }

    /// `screencast.mouse`, `.key` and `.text`: the person's input to the stream's page, checked by
    /// `check`, queued in order (the connection sends these on one lane) and answered `{}` once
    /// queued. Only the connection that holds the stream may send it input, and only to the
    /// person's page ([`may_relay`]).
    async fn screencast_input<P: DeserializeOwned>(
        &self,
        conn: ConnId,
        params: Value,
        check: impl FnOnce(P) -> (StreamId, Result<RelayInput, BrowserFailure>),
    ) -> Result<Value, RpcError> {
        let (stream, input) = check(parse_params(params)?);
        let input = input.map_err(browser_error)?;
        let page = self.watched_page(conn, stream, Duration::ZERO).await?;
        let streams = &self.screencasts;
        may_relay(&page, streams.source.holds_page(stream))
            .map_err(|refusal| RpcError::new(codes::CONFLICT, refusal.0))?;
        streams.source.input(stream, input).map_err(browser_error)?;
        Ok(json!({}))
    }

    /// `screencast.takeOver`: the person takes over the agent's page this connection's stream
    /// watches, or releases it (piece 13). The stream was allowed to watch that page
    /// (`may_watch`); stopping it, or closing the connection, releases the page.
    async fn screencast_take_over(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        let p: ScreencastTakeOverParams = parse_params(params)?;
        self.watched_page(conn, p.stream, Duration::ZERO).await?;
        let held = self
            .screencasts
            .source
            .take_over(p.stream, p.on)
            .map_err(browser_error)?;
        to_json(ScreencastTakeOverResult { held })
    }

    fn screencast_stop(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        let p: ScreencastStopParams = parse_params(params)?;
        let streams = &self.screencasts;
        if !streams.holds(conn, p.stream) {
            return Err(no_stream(p.stream));
        }
        let stopped = streams.end(p.stream);
        to_json(ScreencastStopResult { stopped })
    }
}

fn browser_error(failure: BrowserFailure) -> RpcError {
    match failure {
        BrowserFailure::Invalid(why) => RpcError::new(codes::INVALID_PARAMS, why),
        BrowserFailure::Failed(why) => RpcError::new(codes::CONFLICT, why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screencast_rpc::ScreencastFrameParams;

    #[test]
    fn a_frame_is_written_as_its_typescript_twin_says() {
        let meta = FrameMeta {
            device_width: 1280.0,
            device_height: 800.0,
            page_scale_factor: 1.0,
            ..FrameMeta::default()
        };
        let borrowed = FrameOut {
            stream: StreamId(3),
            frame: 9,
            mime: FRAME_MIME,
            data: "/9j/",
            meta: &meta,
        };
        let owned = ScreencastFrameParams {
            stream: StreamId(3),
            frame: 9,
            mime: FRAME_MIME.into(),
            data: "/9j/".into(),
            meta,
        };
        assert_eq!(
            serde_json::to_value(&borrowed).expect("json"),
            serde_json::to_value(&owned).expect("json")
        );
        assert_eq!(
            serde_json::to_value(&owned).expect("json")["meta"]["deviceWidth"],
            json!(1280.0)
        );
    }
}
