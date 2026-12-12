//! The task that sends one `pty.*` stream's output and state to its connection (wiki: Terminal
//! widget, Attaching): the start (snapshot or replay) then `pty.replayed`, then live output,
//! and `pty.state` for every change of the session's state, holder or size. A stream that
//! falls behind the session's events starts over from the last byte it sent and is given the
//! whole state again; a session closed under it ends the stream with `pty.detached`.

use crate::hub::Outbox;
use crate::pty_methods::StreamMap;
use crate::pty_rpc::{
    PTY_DATA, PTY_DETACHED, PTY_REPLAYED, PTY_STATE, PtyDataParams, PtyDetachedParams,
    PtyReplayedParams, PtyRunState, PtyStateParams, PtyStreamId,
};
use crate::rpc::notification;
use base64::Engine as _;
use papote_terminal::emulator::TermSize;
use papote_terminal::session::{
    Attach, AttachStart, Seat, SeatId, Session, SessionEvent, SessionState,
};
use std::sync::Arc;
use tokio::sync::broadcast::error::RecvError;

/// The most bytes in one `pty.data`: the reader's chunk, and the spec's. A replay is cut in
/// pieces of this size, as the core's flow control counts them.
pub const PTY_CHUNK_BYTES: usize = papote_terminal::session::CHUNK_BYTES;

/// `pty.state`'s run state and exit code of a session's state.
pub(crate) fn run_state(state: SessionState) -> (PtyRunState, Option<i32>) {
    match state {
        SessionState::Running => (PtyRunState::Running, None),
        SessionState::Ended { exit_code } => (PtyRunState::Ended, exit_code),
    }
}

/// The offset of a replay's first byte, the replay of `len` bytes ending at `seq`. `None` when
/// it would start before offset 0, which `papote_terminal`'s ring (counted from 0) never gives:
/// checked rather than trusted, so a broken invariant sends a snapshot, not wrapped offsets.
fn replay_start(seq: u64, len: usize) -> Option<u64> {
    seq.checked_sub(u64::try_from(len).ok()?)
}

/// Whether `seat` holds, and whether another seat does, when `holder` holds.
pub(crate) fn hold_of(holder: Option<SeatId>, seat: SeatId) -> (bool, bool) {
    let mine = holder == Some(seat);
    (mine, holder.is_some() && !mine)
}

/// Sends one stream's output to its connection until the connection is gone, the stream is
/// detached (the task is aborted) or the session is closed.
pub(crate) struct Sender {
    pub(crate) stream: PtyStreamId,
    pub(crate) outbox: Outbox,
    pub(crate) seat: Arc<Seat>,
    pub(crate) session: Arc<Session>,
    /// The server's streams, so a closed session's stream leaves them itself.
    pub(crate) streams: StreamMap,
}

impl Sender {
    pub(crate) async fn run(self, mut attach: Attach) {
        let mut again = false;
        loop {
            if !self.sound(&attach) {
                // Sent as a snapshot rather than at wrong offsets.
                attach = self.seat.attach(None);
            }
            if !self.start(&attach) || (again && !self.whole_state()) {
                return;
            }
            let mut next = attach.seq;
            loop {
                let sent = match attach.events.recv().await {
                    Ok(SessionEvent::Output { seq, bytes }) => {
                        next = seq + bytes.len() as u64;
                        self.data(seq, &bytes, false)
                    }
                    Ok(SessionEvent::Ended { exit_code }) => self.state(PtyStateParams {
                        exit_code,
                        ..self.blank(PtyRunState::Ended)
                    }),
                    Ok(SessionEvent::Holder(holder)) => self.holder(holder),
                    Ok(SessionEvent::Resized(size)) => self.size(size),
                    Ok(SessionEvent::Closed) => return self.detached(),
                    // Fell behind the session's events: start over from the last byte sent.
                    Err(RecvError::Lagged(_)) => break,
                    Err(RecvError::Closed) => return,
                };
                if !sent {
                    return;
                }
            }
            attach = self.seat.attach(Some(next));
            again = true;
        }
    }

    /// Whether `attach`'s replay starts at an offset at all: logged when it does not.
    fn sound(&self, attach: &Attach) -> bool {
        match &attach.start {
            AttachStart::Replay(bytes) if replay_start(attach.seq, bytes.len()).is_none() => {
                eprintln!(
                    "papote-server: pty stream {}: a replay of {} bytes ends at {}: sent as a snapshot",
                    self.stream,
                    bytes.len(),
                    attach.seq
                );
                false
            }
            _ => true,
        }
    }

    /// Sends the start of the stream: the snapshot or the replayed bytes, then `pty.replayed`.
    /// `false` once the connection is gone. A replay that starts at no offset
    /// ([`Sender::sound`]) sends nothing but `pty.replayed`.
    fn start(&self, attach: &Attach) -> bool {
        let sent = match &attach.start {
            AttachStart::Snapshot(snapshot) => snapshot
                .bytes
                .chunks(PTY_CHUNK_BYTES)
                .all(|piece| self.data(attach.seq, piece, true)),
            AttachStart::Replay(bytes) => {
                let from = replay_start(attach.seq, bytes.len()).unwrap_or(attach.seq);
                bytes
                    .chunks(PTY_CHUNK_BYTES)
                    .enumerate()
                    .all(|(i, piece)| self.data(from + (i * PTY_CHUNK_BYTES) as u64, piece, false))
            }
        };
        sent && self.send(
            PTY_REPLAYED,
            &PtyReplayedParams {
                stream: self.stream.clone(),
                seq: attach.seq,
            },
        )
    }

    fn data(&self, seq: u64, bytes: &[u8], snapshot: bool) -> bool {
        let params = PtyDataParams {
            stream: self.stream.clone(),
            seq,
            data: base64::engine::general_purpose::STANDARD.encode(bytes),
            snapshot: snapshot.then_some(true),
        };
        self.send(PTY_DATA, &params)
    }

    /// A `pty.state` of the session's present run state, with nothing else.
    fn blank(&self, state: PtyRunState) -> PtyStateParams {
        PtyStateParams {
            stream: self.stream.clone(),
            state,
            exit_code: None,
            holder: None,
            held_elsewhere: None,
            cols: None,
            rows: None,
        }
    }

    /// A `pty.state` of the session as it is now: run state and exit code.
    fn now(&self) -> PtyStateParams {
        let (state, exit_code) = run_state(self.session.state());
        PtyStateParams {
            exit_code,
            ..self.blank(state)
        }
    }

    fn holder(&self, holder: Option<SeatId>) -> bool {
        let (mine, elsewhere) = hold_of(holder, self.seat.id());
        self.state(PtyStateParams {
            holder: Some(mine),
            held_elsewhere: Some(elsewhere),
            ..self.now()
        })
    }

    fn size(&self, size: TermSize) -> bool {
        self.state(PtyStateParams {
            cols: Some(size.cols()),
            rows: Some(size.rows()),
            ..self.now()
        })
    }

    /// Everything, after a start over: the events missed may have ended the session, moved
    /// the hold or resized it.
    fn whole_state(&self) -> bool {
        let (mine, elsewhere) = hold_of(self.session.holder(), self.seat.id());
        let size = self.session.size();
        self.state(PtyStateParams {
            holder: Some(mine),
            held_elsewhere: Some(elsewhere),
            cols: Some(size.cols()),
            rows: Some(size.rows()),
            ..self.now()
        })
    }

    /// The session was closed: leaves the server's streams, so its seat goes with this task,
    /// then tells the widget.
    fn detached(&self) {
        let gone = crate::pty_methods::lock(&self.streams).remove(&self.stream);
        if gone.is_some() {
            self.send(
                PTY_DETACHED,
                &PtyDetachedParams {
                    stream: self.stream.clone(),
                },
            );
        }
    }

    fn state(&self, params: PtyStateParams) -> bool {
        self.send(PTY_STATE, &params)
    }

    fn send(&self, method: &str, params: &impl serde::Serialize) -> bool {
        self.outbox.send(notification(method, params)).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replay_longer_than_its_end_starts_nowhere() {
        assert_eq!(replay_start(10, 4), Some(6));
        assert_eq!(replay_start(4, 4), Some(0));
        assert_eq!(replay_start(3, 4), None);
    }
}
