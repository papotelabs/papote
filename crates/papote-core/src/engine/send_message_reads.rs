//! Which turn read each queued message a `papote.send_message` wait follows
//! ([`super::Waits`]). A message counts as read only once the turn that reads it is saved:
//!
//! - **Being read.** Before the save that reads them ([`Waits::reading`]), the messages of a
//!   followed conversation are marked so; a wait that looks then keeps waiting. The save is
//!   one transaction: until it lands the message stays queued, and once it lands the queue no
//!   longer holds it, so the mark covers the moment a wait would find neither.
//! - **Read by a turn.** Once the save succeeded, [`ReadMarks::saved`] names the turn.
//! - **Neither.** A save that failed removes its reading's marks: the message is still queued,
//!   and the turn that reads it later is the one followed.
//! - **Perhaps read.** A reading dropped before its save answered (the request's connection
//!   closed) does not know: the store may finish the save on its own (SQLite commits on a
//!   thread of its own). Its marks name the turn and the read copy that save would have stored;
//!   the wait then asks the store ([`Perhaps`]). When that save never lands, the message stays
//!   queued in the store but taken on the queue desk until a restart (only a save that answers
//!   an error gives it back), so a wait on it runs to its limit: given back, a save landing late
//!   would have it read twice.
//!
//! A mark is only ever changed by the reading that made it, or replaced by a later reading
//! unless confirmed. Each change of a mark bumps [`Waits::moved`], so a wait that saw a
//! message being read looks again, whichever way its reading ended.

use super::{Waits, lock};
use crate::ids::{ConversationId, MessageId, RunId};
use crate::message::Message;
use std::collections::HashMap;

/// How many waits follow each conversation's queue, and where each of its queued messages
/// stands since.
#[derive(Debug, Default)]
pub(super) struct Followed {
    /// The waits following each conversation's queue.
    pub count: HashMap<ConversationId, usize>,
    /// The queued messages of followed conversations being read or read.
    pub read: HashMap<MessageId, (ConversationId, Mark)>,
    /// The next reading's own number.
    next: u64,
}

/// Where a followed queued message stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Mark {
    /// The save of the reading numbered so runs: not read yet, not to be given up on.
    Being(u64),
    /// The reading was dropped before its save answered: read only if that save landed.
    Perhaps(Perhaps),
    /// Read by this turn, saved.
    By(RunId),
}

/// The save a dropped reading may have landed: the store holds `copy` exactly when it did,
/// since the copy is saved in the transaction that removes the queued row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Perhaps {
    /// The turn that read it, if the save landed.
    pub turn: RunId,
    /// The id of its read copy ([`crate::engine::Engine::read_copy`]).
    pub copy: MessageId,
}

/// Who read a queued message, as a wait sees it ([`Waits::read_by`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ReadBy {
    /// No reading known: still queued, or taken back.
    Nobody,
    /// A save that reads it runs: keep waiting.
    Being,
    /// Read by this turn if the store holds the copy; else as [`ReadBy::Nobody`].
    Perhaps(Perhaps),
    /// This turn read it.
    Turn(RunId),
}

impl Waits {
    /// Marks `queued` being read, those of a followed conversation, until the returned marks
    /// learn how their save ended. `read` are their read copies, in the same order: each names
    /// the reading's turn. Call it before the save that reads them.
    pub fn reading(&self, queued: &[Message], read: &[Message]) -> ReadMarks<'_> {
        let mut reads = lock(&self.reads);
        let token = reads.next;
        reads.next += 1;
        let mut marked = Vec::new();
        for (m, copy) in queued.iter().zip(read) {
            if !reads.count.contains_key(&m.conversation_id)
                || matches!(reads.read.get(&m.id), Some((_, Mark::By(_))))
            {
                continue;
            }
            let entry = (m.conversation_id.clone(), Mark::Being(token));
            reads.read.insert(m.id.clone(), entry);
            let perhaps = Perhaps {
                turn: copy.turn_id.clone(),
                copy: copy.id.clone(),
            };
            marked.push((m.id.clone(), perhaps));
        }
        ReadMarks {
            waits: self,
            token,
            marked,
        }
    }

    /// Where the queued message `m` stands.
    pub(super) fn read_by(&self, m: &MessageId) -> ReadBy {
        match lock(&self.reads).read.get(m) {
            None => ReadBy::Nobody,
            Some((_, Mark::Being(_))) => ReadBy::Being,
            Some((_, Mark::Perhaps(p))) => ReadBy::Perhaps(p.clone()),
            Some((_, Mark::By(turn))) => ReadBy::Turn(turn.clone()),
        }
    }
}

/// The marks of one reading ([`Waits::reading`]): confirmed once its save succeeded, removed
/// when it failed, left "perhaps read" when dropped before either.
#[must_use = "dropped, the marks say perhaps read: give them the save's result"]
pub(in crate::engine) struct ReadMarks<'a> {
    waits: &'a Waits,
    token: u64,
    /// The messages this reading marked, still unsettled, with what its save stores.
    marked: Vec<(MessageId, Perhaps)>,
}

/// How a reading ended, for its marks.
enum Ended {
    Saved,
    Failed,
    Dropped,
}

impl ReadMarks<'_> {
    /// Settles the marks by the save's result, which it passes on: read by the reading's turn
    /// on `Ok`, no longer marked on `Err`.
    pub fn saved<T, E>(mut self, saved: Result<T, E>) -> Result<T, E> {
        self.settle(if saved.is_ok() {
            Ended::Saved
        } else {
            Ended::Failed
        });
        saved
    }

    /// Changes this reading's own marks as `ended` says, then wakes the waits.
    fn settle(&mut self, ended: Ended) {
        if self.marked.is_empty() {
            return;
        }
        {
            let mut reads = lock(&self.waits.reads);
            for (m, perhaps) in std::mem::take(&mut self.marked) {
                let Some((_, mark)) = reads.read.get_mut(&m) else {
                    continue;
                };
                if *mark != Mark::Being(self.token) {
                    continue;
                }
                match ended {
                    Ended::Saved => *mark = Mark::By(perhaps.turn),
                    Ended::Dropped => *mark = Mark::Perhaps(perhaps),
                    Ended::Failed => {
                        reads.read.remove(&m);
                    }
                }
            }
        }
        self.waits.moved.bump();
    }
}

impl Drop for ReadMarks<'_> {
    fn drop(&mut self) {
        // Neither result known: the save may still land.
        self.settle(Ended::Dropped);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use crate::message::{MessageStatus, Role};
    use crate::time::Timestamp;

    fn conv(n: u8) -> ConversationId {
        ConversationId::parse(&format!("c_{n:026}")).unwrap()
    }

    fn turn(n: u8) -> RunId {
        RunId::parse(&format!("r_{n:026}")).unwrap()
    }

    fn queued(conv: &ConversationId, n: u8) -> Message {
        Message {
            id: MessageId::parse(&format!("m_{n:026}")).unwrap(),
            conversation_id: conv.clone(),
            turn_id: turn(1),
            role: Role::User,
            status: MessageStatus::Queued,
            created_at: Timestamp(0),
            blocks: Vec::new(),
            prompt_sources: None,
            agent: None,
        }
    }

    /// The read copies of `queued` by turn `t`: ids 100 up.
    fn copies(queued: &[Message], t: u8) -> Vec<Message> {
        (100u8..)
            .zip(queued)
            .map(|(n, m)| Message {
                id: MessageId::parse(&format!("m_{n:026}")).unwrap(),
                turn_id: turn(t),
                status: MessageStatus::Complete,
                ..m.clone()
            })
            .collect()
    }

    fn reading<'a>(waits: &'a Waits, queued: &[Message], t: u8) -> ReadMarks<'a> {
        waits.reading(queued, &copies(queued, t))
    }

    const OK: Result<(), ()> = Ok(());
    const FAILED: Result<(), ()> = Err(());

    #[test]
    fn reads_are_kept_only_while_a_wait_follows_the_conversation() {
        let waits = Waits::default();
        let (a, b) = (conv(1), conv(2));
        let m = [queued(&b, 9)];
        reading(&waits, &m, 9).saved(OK).unwrap();
        assert_eq!(waits.read_by(&m[0].id), ReadBy::Nobody, "nobody follows b");
        let guard = waits.begin(&a, &b).unwrap();
        reading(&waits, &m, 9).saved(OK).unwrap();
        assert_eq!(waits.read_by(&m[0].id), ReadBy::Turn(turn(9)));
        drop(guard);
        assert_eq!(
            waits.read_by(&m[0].id),
            ReadBy::Nobody,
            "forgotten with the wait"
        );
    }

    #[test]
    fn a_message_is_being_read_until_saved_and_freed_when_its_save_fails() {
        let waits = Waits::default();
        let b = conv(2);
        let _follow = waits.begin(&conv(1), &b).unwrap();
        let m = [queued(&b, 9)];
        let moved = waits.moved.count();
        let marks = reading(&waits, &m, 3);
        assert_eq!(waits.read_by(&m[0].id), ReadBy::Being);
        marks.saved(FAILED).unwrap_err();
        assert_eq!(waits.read_by(&m[0].id), ReadBy::Nobody, "the save failed");
        assert!(
            waits.moved.count() > moved,
            "a wait that saw it being read looks again"
        );
        let moved = waits.moved.count();
        reading(&waits, &m, 3).saved(OK).unwrap();
        assert_eq!(waits.read_by(&m[0].id), ReadBy::Turn(turn(3)));
        assert!(waits.moved.count() > moved);
    }

    #[test]
    fn a_dropped_reading_leaves_perhaps_read_which_a_later_reading_replaces() {
        let waits = Waits::default();
        let b = conv(2);
        let _follow = waits.begin(&conv(1), &b).unwrap();
        let m = [queued(&b, 9)];
        let moved = waits.moved.count();
        drop(reading(&waits, &m, 3));
        let perhaps = Perhaps {
            turn: turn(3),
            copy: copies(&m, 3)[0].id.clone(),
        };
        assert_eq!(waits.read_by(&m[0].id), ReadBy::Perhaps(perhaps));
        assert!(waits.moved.count() > moved, "a wait looks again");
        reading(&waits, &m, 4).saved(OK).unwrap();
        assert_eq!(waits.read_by(&m[0].id), ReadBy::Turn(turn(4)));
    }

    #[test]
    fn a_reading_never_changes_another_readings_mark_nor_a_confirmed_read() {
        let waits = Waits::default();
        let b = conv(2);
        let _follow = waits.begin(&conv(1), &b).unwrap();
        let (m, n) = (queued(&b, 8), queued(&b, 9));
        // A first reading of m, then another that takes m over and marks n too.
        let first = reading(&waits, std::slice::from_ref(&m), 4);
        let second = reading(&waits, &[m.clone(), n.clone()], 5);
        drop(first);
        assert_eq!(
            waits.read_by(&m.id),
            ReadBy::Being,
            "the second reading's mark"
        );
        second.saved(OK).unwrap();
        // A later reading neither marks over a confirmed read nor changes it.
        drop(reading(&waits, std::slice::from_ref(&m), 6));
        reading(&waits, std::slice::from_ref(&n), 6)
            .saved(FAILED)
            .unwrap_err();
        assert_eq!(waits.read_by(&m.id), ReadBy::Turn(turn(5)));
        assert_eq!(waits.read_by(&n.id), ReadBy::Turn(turn(5)));
    }
}
