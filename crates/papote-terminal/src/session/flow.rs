//! Flow control: the reader stops reading the terminal while a widget has too much output it
//! has not acknowledged, so a flood (`yes`, a huge `cat`) grows no memory in the core or the
//! shell (wiki: Terminal widget, Attaching, Flow control; Terminal plugin, Decisions, 15).
//!
//! Each [`Seat`] counts the output sent to it and not yet acked, two ways: the bytes the
//! session read since the seat's start ([`Seat::attach`]) less what the widget acked
//! ([`Seat::ack`]), which xterm.js does once it has **parsed** them; and the `pty.data`
//! messages those bytes went out in, one per chunk read (or per [`CHUNK_BYTES`] of a replay),
//! a message being acked once the ack reaches its end. Over [`FLOW_PAUSE_BYTES`] or over
//! [`FLOW_PAUSE_MESSAGES`] the seat holds the reader; it lets go once it is back to
//! [`FLOW_RESUME_BYTES`] and [`FLOW_RESUME_MESSAGES`] or less, or leaves. The messages are
//! counted because a stalled window sent many small chunks would otherwise fill its
//! connection's outbox (8,192 messages, closed when full) long before 1 MiB.
//!
//! The reader waits while any seat holds it: the PTY's buffer then fills and the program
//! blocks on its own write, as on a real terminal, while its input (Ctrl C) still reaches it.
//! Nothing read is lost: the gate stops the next read, never a chunk already read, so the
//! emulator, the ring and the log stay whole.

use super::Session;
use super::handle::{Attach, AttachStart, attach_locked};
use super::run::{CHUNK_BYTES, Shared, State};
use super::seats::{Seat, SeatId};
use std::collections::{BTreeMap, VecDeque};

/// Un-acked output, in bytes, past which a seat stops the reader: 1 MiB.
pub const FLOW_PAUSE_BYTES: u64 = 1024 * 1024;
/// Un-acked output, in bytes, at or under which a seat that stopped the reader lets it go:
/// 256 KiB.
pub const FLOW_RESUME_BYTES: u64 = 256 * 1024;
/// Un-acked `pty.data` messages past which a seat stops the reader: 256. It binds only when
/// the chunks average under 4 KiB (256 × 4 KiB is the byte limit), so a fast stream of full
/// chunks still paces by bytes; and 16 stalled widgets on one window fill about half of their
/// connection's 8,192-message outbox, leaving the rest to their snapshots, `pty.state`s and
/// the connection's other topics. A widget acks once per animation frame, everything it got,
/// so 256 in flight never slows a live window.
pub const FLOW_PAUSE_MESSAGES: usize = 256;
/// Un-acked `pty.data` messages at or under which a seat that stopped the reader lets it go:
/// 64, the same quarter of the limit as the bytes.
pub const FLOW_RESUME_MESSAGES: usize = 64;

/// Where each seat is in the output, under the session's lock.
#[derive(Debug, Default)]
pub(crate) struct Flow {
    marks: BTreeMap<SeatId, Mark>,
    /// The session is being closed: no seat holds the reader any more, so the program's last
    /// output is read and the close never waits on a widget that stopped acking.
    off: bool,
}

#[derive(Debug)]
struct Mark {
    /// The offset acked so far: every byte before it is parsed (or was never sent: before the
    /// seat's start).
    acked: u64,
    /// The end offset of each message sent past `acked`, oldest first. Bounded: the reader
    /// stops once there are more than [`FLOW_PAUSE_MESSAGES`] (a replay adds at most its
    /// ring's size in [`CHUNK_BYTES`] pieces).
    sent: VecDeque<u64>,
    /// Whether this seat holds the reader.
    over: bool,
}

impl Mark {
    /// Past either limit.
    fn past_pause(&self, end: u64) -> bool {
        end.saturating_sub(self.acked) > FLOW_PAUSE_BYTES || self.sent.len() > FLOW_PAUSE_MESSAGES
    }

    /// Back under both lower marks.
    fn under_resume(&self, end: u64) -> bool {
        end.saturating_sub(self.acked) <= FLOW_RESUME_BYTES
            && self.sent.len() <= FLOW_RESUME_MESSAGES
    }
}

/// The end offsets of the messages a replay of `at..end` goes out in: [`CHUNK_BYTES`] pieces
/// from `at`, as the server cuts it.
fn replay_messages(at: u64, end: u64) -> VecDeque<u64> {
    let step = CHUNK_BYTES as u64;
    let count = end.saturating_sub(at).div_ceil(step);
    (1..=count).map(|i| (at + i * step).min(end)).collect()
}

impl Flow {
    /// A seat counted from offset `at`.
    pub(crate) fn join(&mut self, seat: SeatId, at: u64) {
        self.marks.insert(
            seat,
            Mark {
                acked: at,
                sent: VecDeque::new(),
                over: false,
            },
        );
    }

    /// The seat is gone: it holds nothing.
    pub(crate) fn leave(&mut self, seat: SeatId) {
        self.marks.remove(&seat);
    }

    /// The seat starts again from `at` (an attach): what it was sent before no longer counts,
    /// and the ring's replay of `at..end` is sent to it (none when `at` is `end`, a snapshot).
    /// `end` is the session's output so far.
    pub(crate) fn restart(&mut self, seat: SeatId, at: u64, end: u64) {
        if let Some(mark) = self.marks.get_mut(&seat) {
            mark.acked = at;
            mark.sent = replay_messages(at, end);
            mark.over = mark.past_pause(end);
        }
    }

    /// The widget parsed the output up to `seq`. An offset past `end` counts as `end` (the
    /// widget cannot have parsed more than was read), an older one changes nothing. Every
    /// message that ends at or before it is acked.
    pub(crate) fn ack(&mut self, seat: SeatId, seq: u64, end: u64) {
        if let Some(mark) = self.marks.get_mut(&seat) {
            mark.acked = mark.acked.max(seq.min(end));
            while mark.sent.front().is_some_and(|&e| e <= mark.acked) {
                mark.sent.pop_front();
            }
            if mark.over && mark.under_resume(end) {
                mark.over = false;
            }
        }
    }

    /// A chunk was read, and the output now ends at `end`: one more message to every seat, and
    /// the seats that fell too far behind hold the reader.
    pub(crate) fn output(&mut self, end: u64) {
        for mark in self.marks.values_mut() {
            if end > mark.acked {
                mark.sent.push_back(end);
            }
            if mark.past_pause(end) {
                mark.over = true;
            }
        }
    }

    /// The most un-acked messages of a seat, for the tests telling which limit stopped it.
    #[cfg(test)]
    pub(crate) fn most_unacked_messages(&self) -> usize {
        self.marks.values().map(|m| m.sent.len()).max().unwrap_or(0)
    }

    /// Whether any seat holds the reader.
    pub(crate) fn paused(&self) -> bool {
        !self.off && self.marks.values().any(|m| m.over)
    }

    /// Flow control ends for good (the session is being closed): the reader is never held
    /// again, whatever the seats ack.
    pub(crate) fn turn_off(&mut self) {
        self.off = true;
    }
}

/// Opens or closes the reader's gate as the seats now ask. Called under the lock after every
/// change of [`Flow`], so the gate never disagrees with it for long.
pub(crate) fn gate(shared: &Shared, state: &State) {
    let paused = state.flow.paused();
    shared.pause.send_if_modified(|was| {
        let changed = *was != paused;
        *was = paused;
        changed
    });
}

impl Session {
    /// Whether the reader is stopped because a widget has too much output un-acked.
    pub fn reading_paused(&self) -> bool {
        *self.shared().pause.borrow()
    }

    /// Lets the reader go for good, before a close waits on the program: a window that stopped
    /// acking (a background tab runs no animation frames) must not keep the close, or the
    /// program's end, waiting. What is read from then on is bounded by the close's own grace.
    pub(super) fn stop_flow_control(&self) {
        let shared = self.shared();
        let mut state = shared.lock();
        state.flow.turn_off();
        gate(shared, &state);
    }
}

impl Seat {
    /// Starts this seat's stream ([`Session::attach`]) and counts its flow from there: from
    /// `from` when the ring replays it, else from the offset live output continues at (a
    /// snapshot is not output: it costs no ack).
    pub fn attach(&self, from: Option<u64>) -> Attach {
        let shared = self.shared();
        let mut state = shared.lock();
        let attach = attach_locked(shared, &mut state, from);
        let at = match &attach.start {
            AttachStart::Replay(bytes) => attach.seq - bytes.len() as u64,
            AttachStart::Snapshot(_) => attach.seq,
        };
        let end = state.ring.end();
        state.flow.restart(self.id(), at, end);
        gate(shared, &state);
        attach
    }

    /// The widget has parsed the output up to `seq` (exclusive): the reader may go on once
    /// every seat is close enough behind.
    pub fn ack(&self, seq: u64) {
        let shared = self.shared();
        let mut state = shared.lock();
        let end = state.ring.end();
        state.flow.ack(self.id(), seq, end);
        gate(shared, &state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seat(n: u64) -> SeatId {
        SeatId::for_test(n)
    }

    #[test]
    fn a_seat_past_the_limit_pauses_until_it_acks_under_the_lower_mark() {
        let mut flow = Flow::default();
        flow.join(seat(0), 0);
        flow.output(FLOW_PAUSE_BYTES);
        assert!(!flow.paused(), "at the limit is not over it");
        let end = FLOW_PAUSE_BYTES + 1;
        flow.output(end);
        assert!(flow.paused());
        flow.ack(seat(0), end - FLOW_RESUME_BYTES - 1, end);
        assert!(flow.paused(), "between the marks it stays paused");
        flow.ack(seat(0), end - FLOW_RESUME_BYTES, end);
        assert!(!flow.paused());
    }

    #[test]
    fn any_seat_pauses_and_one_that_leaves_lets_go() {
        let mut flow = Flow::default();
        flow.join(seat(0), 0);
        flow.join(seat(1), 0);
        let end = 2 * FLOW_PAUSE_BYTES;
        flow.output(end);
        flow.ack(seat(0), end, end);
        assert!(flow.paused(), "the other is still behind");
        flow.leave(seat(1));
        assert!(!flow.paused());
    }

    #[test]
    fn acks_past_the_end_or_backwards_change_nothing_wrong() {
        let mut flow = Flow::default();
        flow.join(seat(0), 100);
        flow.ack(seat(0), 10_000_000, 200);
        flow.ack(seat(0), 50, 200);
        flow.output(200 + FLOW_PAUSE_BYTES);
        assert!(!flow.paused(), "acked up to 200, not past it, nor back");
        flow.output(201 + FLOW_PAUSE_BYTES);
        assert!(flow.paused());
    }

    #[test]
    fn once_turned_off_no_seat_holds_the_reader() {
        let mut flow = Flow::default();
        flow.join(seat(0), 0);
        flow.output(2 * FLOW_PAUSE_BYTES);
        assert!(flow.paused());
        flow.turn_off();
        assert!(!flow.paused());
        flow.join(seat(1), 0);
        flow.output(4 * FLOW_PAUSE_BYTES);
        assert!(!flow.paused(), "nothing pauses it again");
    }

    #[test]
    fn a_restart_counts_from_its_new_start() {
        let mut flow = Flow::default();
        flow.join(seat(0), 0);
        let end = 3 * FLOW_PAUSE_BYTES;
        flow.output(end);
        assert!(flow.paused());
        flow.restart(seat(0), end, end);
        assert!(!flow.paused(), "a snapshot at the end owes nothing");
        flow.restart(seat(0), 0, end);
        assert!(flow.paused(), "a replay from 0 owes all of it");
    }

    /// The connection's outbox (`OUTBOX_CAPACITY` in `papote-server`), which the message
    /// limit must stay well under.
    const OUTBOX: usize = 8192;

    #[test]
    fn many_tiny_messages_pause_long_before_the_outbox_fills_and_an_ack_resumes() {
        let mut flow = Flow::default();
        flow.join(seat(0), 0);
        let mut end = 0;
        let mut sent = 0;
        // One byte a message, never acked: what a stalled window is sent.
        while !flow.paused() {
            assert!(sent < OUTBOX, "the outbox filled before the reader stopped");
            end += 1;
            sent += 1;
            flow.output(end);
        }
        assert_eq!(sent, FLOW_PAUSE_MESSAGES + 1, "past the limit, not at it");
        assert!(
            16 * sent <= OUTBOX * 3 / 4,
            "16 stalled seats fill about half of it"
        );
        assert!(
            end < FLOW_RESUME_BYTES,
            "the bytes alone would never have paused"
        );

        // An ack inside a message does not ack it.
        let keep = FLOW_RESUME_MESSAGES as u64 + 1;
        flow.ack(seat(0), end - keep, end);
        assert!(flow.paused(), "{keep} messages still un-acked");
        flow.ack(seat(0), end - keep + 1, end);
        assert!(!flow.paused(), "back to the lower mark");
        flow.output(end + 1);
        assert!(!flow.paused());
    }

    #[test]
    fn an_ack_that_reaches_the_end_acks_every_message() {
        let mut flow = Flow::default();
        flow.join(seat(0), 0);
        for end in 1..=(FLOW_PAUSE_MESSAGES as u64 + 1) {
            flow.output(end);
        }
        assert!(flow.paused());
        let end = FLOW_PAUSE_MESSAGES as u64 + 1;
        flow.ack(seat(0), end, end);
        assert!(!flow.paused());
        for end in end + 1..=end + FLOW_PAUSE_MESSAGES as u64 {
            flow.output(end);
        }
        assert!(
            !flow.paused(),
            "counted from the ack, at the limit is not over it"
        );
    }

    #[test]
    fn a_replay_counts_its_pieces_as_messages() {
        let step = CHUNK_BYTES as u64;
        assert_eq!(replay_messages(10, 10), VecDeque::<u64>::new());
        assert_eq!(
            replay_messages(10, 10 + 2 * step + 1),
            VecDeque::from([10 + step, 10 + 2 * step, 10 + 2 * step + 1])
        );
        let mut flow = Flow::default();
        flow.join(seat(0), 0);
        let end = 3 * step;
        flow.restart(seat(0), step, end);
        // A replay of `step..end` is two pieces; acking the first leaves the second.
        flow.ack(seat(0), 2 * step, end);
        assert!(!flow.paused());
        assert_eq!(flow.marks[&seat(0)].sent, VecDeque::from([end]));
    }
}
