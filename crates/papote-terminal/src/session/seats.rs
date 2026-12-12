//! The widgets showing a session: one **holder**, whose input and size count, and any number
//! of **viewers**, which show the output at the holder's size and send nothing (wiki:
//! Terminal plugin, Sessions and tabs, One holder). A viewer may take the hold ("Hold here");
//! the one that held is told and goes read-only. This mirrors the Browser's one-window rule.
//!
//! The holder also answers the program's queries (its xterm.js does): while there is one the
//! session gives none of its own ([`Answerer`]), and as soon as there is none it does again.

use super::access::Caller;
use super::flow::gate;
use super::run::{Shared, State};
use super::{Answerer, Session, SessionError, SessionEvent};
use crate::emulator::TermSize;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Instant;

/// A widget's place on one session, handed out by [`Session::seat`]. Distinct among the
/// session's seats for its whole life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SeatId(u64);

#[cfg(test)]
impl SeatId {
    pub(crate) fn for_test(n: u64) -> Self {
        Self(n)
    }
}

/// Why a widget may not do what it asked.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SeatError {
    /// Only the holder types and sets the size.
    #[error("another window holds this terminal: Hold here to type into it")]
    NotHolder,
}

/// The seats of one session, under the session's lock.
#[derive(Debug, Default)]
pub(crate) struct Seats {
    next: u64,
    all: BTreeSet<SeatId>,
    holder: Option<SeatId>,
}

impl Seats {
    /// A new seat; it holds when nobody does and `may_hold` lets it.
    fn join(&mut self, may_hold: bool) -> (SeatId, bool) {
        let id = SeatId(self.next);
        self.next += 1;
        self.all.insert(id);
        let holds = may_hold && self.holder.is_none();
        if holds {
            self.holder = Some(id);
        }
        (id, holds)
    }

    /// Makes `id` the holder; whether that changed anything.
    fn hold(&mut self, id: SeatId) -> bool {
        let changed = self.all.contains(&id) && self.holder != Some(id);
        if changed {
            self.holder = Some(id);
        }
        changed
    }

    /// Lets go of the hold if `id` has it; whether it had.
    fn release(&mut self, id: SeatId) -> bool {
        let held = self.holder == Some(id);
        if held {
            self.holder = None;
        }
        held
    }

    fn leave(&mut self, id: SeatId) -> bool {
        self.all.remove(&id);
        self.release(id)
    }

    pub(crate) fn holder(&self) -> Option<SeatId> {
        self.holder
    }

    pub(crate) fn count(&self) -> usize {
        self.all.len()
    }
}

/// A widget's seat on a session: a holder or a viewer. Dropping it (the widget detached, its
/// socket closed) leaves; a holder that leaves lets the session answer the program's queries
/// again and leaves the session with no holder until a viewer takes the hold.
#[must_use = "the widget leaves the session when its seat is dropped"]
pub struct Seat {
    session: Arc<Session>,
    id: SeatId,
}

impl Session {
    /// Seats a widget: the holder when nobody holds, else a viewer.
    pub fn seat(self: &Arc<Self>) -> Seat {
        self.join_seat(true)
    }

    /// Seats a viewer (`pty.attach` with `mode: "view"`): it never holds on joining, even when
    /// nobody does, so the program's queries stay the session's to answer until a widget
    /// takes the hold ([`Seat::hold`]).
    pub fn viewer_seat(self: &Arc<Self>) -> Seat {
        self.join_seat(false)
    }

    /// Who answers the program's queries now: the holder's widget, or the session when none
    /// holds. The seats set it; this only reads it.
    pub fn answerer(&self) -> Answerer {
        self.shared().lock().answerer
    }

    /// Tells the widgets the registry forgot the session ([`SessionEvent::Closed`]).
    pub(super) fn closed(&self) {
        // No receiver is no error: nobody is attached.
        let _ = self.shared().events.send(SessionEvent::Closed);
    }

    fn join_seat(self: &Arc<Self>, may_hold: bool) -> Seat {
        let mut state = self.shared().lock();
        let (id, holds) = state.seats.join(may_hold);
        let end = state.ring.end();
        state.flow.join(id, end);
        if holds {
            announce(self.shared(), &mut state);
        }
        drop(state);
        Seat {
            session: Arc::clone(self),
            id,
        }
    }

    /// The holder's seat, if a widget holds the session.
    pub fn holder(&self) -> Option<SeatId> {
        self.shared().lock().seats.holder()
    }

    /// How many widgets show it, the holder included.
    pub fn seats(&self) -> usize {
        self.shared().lock().seats.count()
    }
}

impl Seat {
    /// Its id, as [`SessionEvent::Holder`] names it.
    pub fn id(&self) -> SeatId {
        self.id
    }

    /// Whether it holds the session.
    pub fn holds(&self) -> bool {
        self.shared().lock().seats.holder() == Some(self.id)
    }

    /// Takes the hold ("Hold here"); the former holder becomes a viewer and is told by
    /// [`SessionEvent::Holder`].
    pub fn hold(&self) {
        let mut state = self.shared().lock();
        if state.seats.hold(self.id) {
            announce(self.shared(), &mut state);
        }
    }

    /// Gives the hold up, if it has it: no widget holds until one takes it.
    pub fn release(&self) {
        let mut state = self.shared().lock();
        if state.seats.release(self.id) {
            announce(self.shared(), &mut state);
        }
    }

    /// Types the person's keys, if this seat holds; the person may always type, whatever the
    /// share or a take-over.
    /// The hold is checked again once the input is this call's: a viewer that took the hold
    /// while these keys waited behind another write stops them.
    pub async fn input(&self, bytes: &[u8]) -> Result<(), SessionError> {
        holding(self.shared(), self.id)?;
        self.session
            .write_if(bytes, || holding(self.shared(), self.id))
            .await?;
        self.shared()
            .lock()
            .control
            .wrote(&Caller::Person, Instant::now());
        Ok(())
    }

    /// Sets the terminal's size to the holder's; the hold is checked again when the resize's
    /// turn comes.
    pub async fn resize(&self, size: TermSize) -> Result<(), SessionError> {
        holding(self.shared(), self.id)?;
        let (shared, id) = (Arc::clone(self.session.shared()), self.id);
        let allowed = move || holding(&shared, id);
        self.session.resize_if(size, Box::new(allowed)).await
    }

    pub(super) fn shared(&self) -> &Shared {
        self.session.shared()
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut state = self.shared().lock();
        state.flow.leave(self.id);
        gate(self.shared(), &state);
        if state.seats.leave(self.id) {
            announce(self.shared(), &mut state);
        }
    }
}

impl std::fmt::Debug for Seat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Seat").field("id", &self.id).finish()
    }
}

/// `Ok` while seat `id` holds the session, else [`SeatError::NotHolder`].
fn holding(shared: &Shared, id: SeatId) -> Result<(), SessionError> {
    match shared.lock().seats.holder() {
        Some(holder) if holder == id => Ok(()),
        _ => Err(SeatError::NotHolder.into()),
    }
}

/// Sets who answers the program's queries from the holder, and tells every widget who holds.
/// Under the lock the output is applied under, so a chunk's queries are answered by whoever
/// held when it was read.
fn announce(shared: &Shared, state: &mut State) {
    let holder = state.seats.holder();
    state.answerer = match holder {
        Some(_) => Answerer::Widget,
        None => Answerer::Session,
    };
    // No receiver is no error: nobody is attached.
    let _ = shared.events.send(SessionEvent::Holder(holder));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_seat_holds_and_the_others_view() {
        let mut seats = Seats::default();
        let (a, a_holds) = seats.join(true);
        let (b, b_holds) = seats.join(true);
        assert!(a_holds && !b_holds);
        assert_eq!(seats.holder(), Some(a));
        assert!(seats.hold(b), "a viewer takes the hold");
        assert!(!seats.hold(b), "taking it again changes nothing");
        assert_eq!(seats.holder(), Some(b));
        assert!(!seats.leave(a), "a viewer leaving changes no hold");
        assert!(seats.leave(b));
        assert_eq!((seats.holder(), seats.count()), (None, 0));
        let (c, c_holds) = seats.join(true);
        assert!(c_holds && c > b, "ids are never reused");
    }

    #[test]
    fn a_viewer_joins_without_holding_and_may_take_the_hold() {
        let mut seats = Seats::default();
        let (v, holds) = seats.join(false);
        assert!(!holds);
        assert_eq!(seats.holder(), None, "nobody holds after a viewer joined");
        let (h, holds) = seats.join(true);
        assert!(holds, "the next seat that may hold does");
        assert!(seats.hold(v));
        assert_eq!(seats.holder(), Some(v));
        assert!(!seats.leave(h));
    }

    #[test]
    fn a_seat_that_left_cannot_hold() {
        let mut seats = Seats::default();
        let (a, _) = seats.join(true);
        seats.leave(a);
        assert!(!seats.hold(a));
        assert_eq!(seats.holder(), None);
    }
}
