//! The `pty.*` methods, stream half (wiki: Terminal widget, Attaching; Terminal plugin, step 9
//! of the build order): a `ui-terminal` widget attaches to a session the core holds and gets
//! its output, paced by its acks. The sending task is [`crate::pty_sender`]; input, resize
//! and the hold (step 10) are [`crate::pty_input`].
//!
//! **Who may attach** is the gateway's check ([`PluginGateway::may_attach_terminal`]): the
//! plugin added and granted `terminal`, the view declared, and a view of the plugin open on
//! this connection. The session is looked up in **that plugin's** registry of that workspace
//! only, so a session of another plugin or workspace is not found (`-32001`).
//!
//! **A stream** belongs to the connection that attached it, as a screencast does: only it acks
//! or detaches it, its messages go to that connection's outbox alone, and its streams end when
//! it closes ([`PtyStreams::release`]). Each stream holds a [`Seat`] on the session: detaching
//! or closing drops it, which frees the hold and the reader (flow control). A session closed
//! under its streams ends them with `pty.detached`.
//!
//! **Checked again.** What let a stream attach is checked again before each act on the session
//! (`pty.input`, `pty.resize`, `pty.hold`), and when a view of its plugin closes on its
//! connection: a stream whose plugin lost `terminal`, left the workspace or has no view open
//! there any more ends with `pty.detached`. A connection holds at most
//! [`MAX_STREAMS_PER_CONNECTION`] streams; past that an attach is refused `-32602`.
//!
//! [`PluginGateway::may_attach_terminal`]: papote_core::plugin::gateway::PluginGateway::may_attach_terminal

use crate::error_data::{NotFoundData, data};
use crate::hub::{ConnId, Outbox};
use crate::methods::App;
use crate::pty_rpc::{
    MAX_WINDOW_ID, PTY_DETACHED, PtyAckParams, PtyAttachParams, PtyAttachResult, PtyDetachParams,
    PtyDetachedParams, PtyMode, PtyStreamId, window_id_ok,
};
use crate::pty_sender::{Sender, hold_of, run_state};
use crate::rpc::{Request, RpcError, codes, notification, parse_params, response, to_json};
use papote_core::ids::{TerminalSessionId, WorkspaceSlug};
use papote_core::plugin::gateway::terminal::AttachRefusal;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::view_ref::ViewRef;
use papote_terminal::session::{Seat, SeatId, Session};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::task::AbortHandle;

pub use crate::pty_sender::PTY_CHUNK_BYTES;

/// The streams by id, shared with their sending tasks (a closed session's stream removes
/// itself).
pub(crate) type StreamMap = Arc<Mutex<HashMap<PtyStreamId, Held>>>;

/// Locks the streams; a poisoned lock is taken as is (the map stays consistent: every change
/// is one insert or remove).
pub(crate) fn lock(map: &StreamMap) -> MutexGuard<'_, HashMap<PtyStreamId, Held>> {
    map.lock().unwrap_or_else(|p| p.into_inner())
}

/// Most streams one connection may hold at once: a window shows a few terminals; past this a
/// reattach loop, not a widget.
pub const MAX_STREAMS_PER_CONNECTION: usize = 64;

/// A stream: the connection that holds it, its seat, the task that sends its output, and what
/// it was attached for.
pub(crate) struct Held {
    conn: ConnId,
    seat: Arc<Seat>,
    task: AbortHandle,
    outbox: Outbox,
    whose: Whose,
    /// The window that attached it, and the session, for [`PtyStreams::held_by_window`].
    window: Option<String>,
    session: TerminalSessionId,
}

/// The view a stream was attached for: checked again before each act ([`App::acting_seat`]).
#[derive(Clone)]
pub(crate) struct Whose {
    workspace: WorkspaceSlug,
    plugin: String,
    view: ViewRef,
}

/// The server's terminal streams, by id.
#[derive(Default)]
pub struct PtyStreams {
    next: AtomicU64,
    held: StreamMap,
}

impl PtyStreams {
    fn lock(&self) -> MutexGuard<'_, HashMap<PtyStreamId, Held>> {
        lock(&self.held)
    }

    /// The seat of `stream`, if `conn` holds it.
    pub(crate) fn seat(&self, conn: ConnId, stream: &PtyStreamId) -> Option<Arc<Seat>> {
        self.lock()
            .get(stream)
            .filter(|h| h.conn == conn)
            .map(|h| h.seat.clone())
    }

    /// Whether `holder` is the seat of a stream of another connection, attached by the window
    /// `window` for the same session of the same plugin and workspace as `p`.
    fn held_by_window(
        &self,
        conn: ConnId,
        p: &PtyAttachParams,
        window: &str,
        holder: Option<SeatId>,
    ) -> bool {
        let Some(holder) = holder else { return false };
        self.lock().values().any(|h| {
            h.conn != conn
                && h.seat.id() == holder
                && h.window.as_deref() == Some(window)
                && h.session == p.session
                && h.whose.workspace == p.workspace
                && h.whose.plugin == p.plugin
        })
    }

    /// The seat of `stream` and what it was attached for, if `conn` holds it.
    fn held(&self, conn: ConnId, stream: &PtyStreamId) -> Option<(Arc<Seat>, Whose)> {
        self.lock()
            .get(stream)
            .filter(|h| h.conn == conn)
            .map(|h| (h.seat.clone(), h.whose.clone()))
    }

    /// The streams of `conn` attached for `plugin` in `workspace`.
    fn of_plugin(
        &self,
        conn: ConnId,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Vec<(PtyStreamId, Whose)> {
        self.lock()
            .iter()
            .filter(|(_, h)| {
                h.conn == conn && h.whose.workspace == *workspace && h.whose.plugin == plugin
            })
            .map(|(id, h)| (id.clone(), h.whose.clone()))
            .collect()
    }

    /// Ends `stream` of `conn` from the server's side: its seat given up and the widget told
    /// `pty.detached`.
    fn end(&self, conn: ConnId, stream: &PtyStreamId) {
        let gone = {
            let mut held = self.lock();
            match held.get(stream) {
                Some(h) if h.conn == conn => held.remove(stream),
                _ => None,
            }
        };
        if let Some(gone) = gone {
            gone.task.abort();
            let detached = PtyDetachedParams {
                stream: stream.clone(),
            };
            let _ = gone.outbox.send(notification(PTY_DETACHED, &detached));
        }
    }

    /// Ends every stream of `conn`, giving their seats up: its connection closed.
    pub fn release(&self, conn: ConnId) {
        let gone: Vec<Held> = {
            let mut held = self.lock();
            let mine: Vec<PtyStreamId> = held
                .iter()
                .filter(|(_, h)| h.conn == conn)
                .map(|(id, _)| id.clone())
                .collect();
            mine.iter().filter_map(|id| held.remove(id)).collect()
        };
        for stream in gone {
            stream.task.abort();
        }
    }

    /// How many streams are attached, over every connection (the tests check a closed
    /// connection left none).
    pub fn count(&self) -> usize {
        self.lock().len()
    }
}

/// A stream this connection does not hold, or a session that is not the view's plugin's:
/// `-32001`, with no reason of the shared list.
fn not_found(what: impl std::fmt::Display) -> RpcError {
    RpcError::new(codes::NOT_FOUND, format!("not found: {what}"))
}

impl From<AttachRefusal> for RpcError {
    fn from(refusal: AttachRefusal) -> Self {
        match refusal {
            AttachRefusal::Invalid(why) => RpcError::new(codes::INVALID_PARAMS, why),
            AttachRefusal::NotFound(reason, what) => RpcError {
                code: codes::NOT_FOUND,
                message: format!("not found: {what}"),
                data: data(&NotFoundData { reason }),
            },
            AttachRefusal::NotYours(why) => RpcError::new(codes::NOT_FOUND, why),
        }
    }
}

impl App {
    /// `pty.*` methods for the connection `conn`, whose `outbox` gets the streams' output.
    /// `None` when the answer was sent already: `pty.attach` sends its own, so that it comes
    /// before the stream's first `pty.data`.
    pub(crate) async fn call_pty_method(
        &self,
        conn: ConnId,
        outbox: &Outbox,
        req: &Request,
    ) -> Option<Result<Value, RpcError>> {
        let params = req.params.clone();
        Some(match req.method.as_str() {
            "pty.attach" => return self.pty_attach(conn, outbox, req).await.err().map(Err),
            "pty.ack" => self.pty_ack(conn, params),
            "pty.detach" => self.pty_detach(conn, params),
            "pty.input" => self.pty_input(conn, params).await,
            "pty.resize" => self.pty_resize(conn, params).await,
            "pty.hold" => self.pty_hold(conn, params).await,
            other => Err(RpcError::new(
                codes::METHOD_NOT_FOUND,
                format!("unknown method {other}"),
            )),
        })
    }

    async fn pty_attach(
        &self,
        conn: ConnId,
        outbox: &Outbox,
        req: &Request,
    ) -> Result<(), RpcError> {
        let p: PtyAttachParams = parse_params(req.params.clone())?;
        let plugin =
            PluginId::parse(&p.plugin).map_err(|why| RpcError::new(codes::INVALID_PARAMS, why))?;
        if p.window.as_deref().is_some_and(|w| !window_id_ok(w)) {
            return Err(RpcError::new(
                codes::INVALID_PARAMS,
                format!("window: 1 to {MAX_WINDOW_ID} characters of letters, digits, _ and -"),
            ));
        }
        self.plugins
            .may_attach_terminal(conn, &p.workspace, &p.plugin, &p.view)
            .await??;
        // Before the session is made (which may spawn a terminal) and a seat taken: a
        // connection at its limit costs nothing. Checked again under the lock below, which is
        // what stops attaches at once from passing it.
        if at_stream_limit(&self.pty.lock(), conn) {
            return Err(too_many_streams());
        }
        let session = self.pty_session(&p, &plugin)?;
        // A viewer never holds on joining, even with nobody else there: `pty.hold` takes it.
        // A `hold` that finds another widget holding is seated as a viewer, not refused: a
        // reconnect may arrive before the server has seen its old socket close.
        let seat = Arc::new(match p.mode {
            PtyMode::Hold => session.seat(),
            PtyMode::View => session.viewer_seat(),
        });
        // The same window's old connection still holds (a reload): its seat gives way.
        if p.mode == PtyMode::Hold
            && !seat.holds()
            && p.window
                .as_deref()
                .is_some_and(|w| self.pty.held_by_window(conn, &p, w, session.holder()))
        {
            seat.hold();
        }
        let attach = seat.attach(p.from);
        let (state, exit_code) = run_state(attach.state);
        let size = session.size();
        let streams = &self.pty;
        let stream = PtyStreamId::numbered(streams.next.fetch_add(1, Ordering::Relaxed) + 1);
        let (holder, held_elsewhere) = hold_of(session.holder(), seat.id());
        let answer = to_json(PtyAttachResult {
            stream: stream.clone(),
            holder,
            held_elsewhere,
            seq: attach.seq,
            state,
            exit_code,
            cols: size.cols(),
            rows: size.rows(),
        });
        // Under the lock, so a `pty.detach` sent as soon as the answer arrives finds the stream;
        // the answer before the task, so it precedes the stream's first `pty.data`.
        let mut held = streams.lock();
        // Counted under the same lock as the insert, so attaches at once cannot pass it.
        if at_stream_limit(&held, conn) {
            return Err(too_many_streams());
        }
        let _ = outbox.send(response(&req.id, answer));
        let sender = Sender {
            stream: stream.clone(),
            outbox: outbox.clone(),
            seat: seat.clone(),
            session,
            streams: streams.held.clone(),
        };
        let task = tokio::spawn(sender.run(attach)).abort_handle();
        let whose = Whose {
            workspace: p.workspace,
            plugin: p.plugin,
            view: p.view,
        };
        let outbox = outbox.clone();
        held.insert(
            stream,
            Held {
                conn,
                seat,
                task,
                outbox,
                whose,
                window: p.window,
                session: p.session,
            },
        );
        Ok(())
    }

    /// The seat of `stream` for an act on its session (input, size, hold), once what let it
    /// attach is checked again: a stream that may no longer attach is ended and not found.
    pub(crate) async fn acting_seat(
        &self,
        conn: ConnId,
        stream: &PtyStreamId,
    ) -> Result<Arc<Seat>, RpcError> {
        let (seat, whose) = self
            .pty
            .held(conn, stream)
            .ok_or_else(|| no_stream(stream))?;
        if !self.may_still_attach(conn, &whose).await {
            self.pty.end(conn, stream);
            return Err(no_stream(stream));
        }
        Ok(seat)
    }

    /// A view of `plugin` in `workspace` closed on `conn`: its streams there that may no
    /// longer attach (no view of the plugin left open) end.
    pub(crate) async fn pty_view_closed(
        &self,
        conn: ConnId,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) {
        for (stream, whose) in self.pty.of_plugin(conn, workspace, plugin) {
            if !self.may_still_attach(conn, &whose).await {
                self.pty.end(conn, &stream);
            }
        }
    }

    /// Whether `conn` may still attach as it did for `whose` ([`PluginGateway::may_attach_terminal`]).
    async fn may_still_attach(&self, conn: ConnId, whose: &Whose) -> bool {
        let checked = self
            .plugins
            .may_attach_terminal(conn, &whose.workspace, &whose.plugin, &whose.view)
            .await;
        matches!(checked, Ok(Ok(())))
    }

    /// The session `p` names, in the registry of `plugin` in its workspace only.
    fn pty_session(
        &self,
        p: &PtyAttachParams,
        plugin: &PluginId,
    ) -> Result<Arc<Session>, RpcError> {
        self.terminals
            .as_ref()
            .and_then(|t| t.existing(&p.workspace, plugin))
            .and_then(|sessions| sessions.get(&p.session).ok())
            .ok_or_else(|| no_session(&p.session, &p.plugin))
    }

    fn pty_ack(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        let p: PtyAckParams = parse_params(params)?;
        let seat = self
            .pty
            .seat(conn, &p.stream)
            .ok_or_else(|| no_stream(&p.stream))?;
        seat.ack(p.seq);
        Ok(json!({}))
    }

    fn pty_detach(&self, conn: ConnId, params: Value) -> Result<Value, RpcError> {
        let p: PtyDetachParams = parse_params(params)?;
        let mut held = self.pty.lock();
        if held.get(&p.stream).is_none_or(|h| h.conn != conn) {
            return Err(no_stream(&p.stream));
        }
        if let Some(gone) = held.remove(&p.stream) {
            gone.task.abort();
        }
        Ok(json!({}))
    }
}

/// Whether `conn` already holds [`MAX_STREAMS_PER_CONNECTION`] streams.
fn at_stream_limit(held: &HashMap<PtyStreamId, Held>, conn: ConnId) -> bool {
    held.values().filter(|h| h.conn == conn).count() >= MAX_STREAMS_PER_CONNECTION
}

fn too_many_streams() -> RpcError {
    RpcError::new(
        codes::INVALID_PARAMS,
        format!("at most {MAX_STREAMS_PER_CONNECTION} terminal streams per connection"),
    )
}

pub(crate) fn no_stream(stream: &PtyStreamId) -> RpcError {
    not_found(format!("{stream} (detached, or not this connection's)"))
}

fn no_session(session: &TerminalSessionId, plugin: &str) -> RpcError {
    not_found(format!("terminal session {session} of plugin {plugin}"))
}
