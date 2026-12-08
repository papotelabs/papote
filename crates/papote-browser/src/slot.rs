//! One owner's place in the engine: its page while open, the size kept across pages, when it
//! was last used and, once the page went without its owner closing it, why.

use crate::page::Page;
use papote_core::plugin::browser::{BrowserFailure, Size};
use std::time::Duration;
use tokio::time::Instant;

/// Why an owner's page went without the owner closing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Closed {
    /// Its engine stopped (the engine's idle stop, a crash) or the page crashed.
    Died,
    /// A conversation's page went unused for this long ([`crate::PAGE_IDLE`]).
    Idle(Duration),
}

/// One owner's page, and what is kept for it across pages.
#[derive(Debug)]
pub(crate) struct Slot {
    pub(crate) page: Option<Page>,
    pub(crate) size: Size,
    /// The page went and its owner was not told yet: the owner's next call says it closed,
    /// once, as if the page were still kept.
    pub(crate) closed: Option<Closed>,
    /// When a call of the owner last used the slot: its start and its end. A conversation's
    /// page closes after [`crate::PAGE_IDLE`] of it ([`crate::page_idle`]).
    pub(crate) used: Instant,
}

impl Default for Slot {
    fn default() -> Self {
        Self {
            page: None,
            size: Size::default(),
            closed: None,
            used: Instant::now(),
        }
    }
}

impl Slot {
    /// Marks the slot as used now.
    pub(crate) fn touch(&mut self) {
        self.used = Instant::now();
    }

    /// Lets go of the page when its engine is gone, remembering to say so.
    pub(crate) fn drop_dead(&mut self) {
        if self.page.as_ref().is_some_and(|p| !p.is_alive()) {
            self.page = None;
            self.closed = Some(Closed::Died);
        }
    }

    /// Lets go of the page as idle, remembering to say so; the page, for the caller to close.
    pub(crate) fn take_idle(&mut self, idle: Duration) -> Option<Page> {
        let page = self.page.take()?;
        self.closed = Some(Closed::Idle(idle));
        Some(page)
    }

    /// The page when it is still there, without telling that it closed: for a look that is not
    /// the owner's call (the person's list of pages, a status).
    pub(crate) fn open_page(&mut self) -> Option<&mut Page> {
        self.drop_dead();
        self.page.as_mut()
    }

    /// The page, when it is still there; that it closed, once, when it went.
    pub(crate) fn page(&mut self) -> Result<&mut Page, BrowserFailure> {
        self.drop_dead();
        if let Some(closed) = self.closed.take() {
            return Err(BrowserFailure::Failed(closed_message(closed)));
        }
        self.page
            .as_mut()
            .ok_or_else(|| BrowserFailure::Failed("no page is open: `open` one first".into()))
    }
}

/// What the owner's next call is told after its page went.
fn closed_message(closed: Closed) -> String {
    match closed {
        Closed::Died => {
            "the page has closed (the browser stopped or the page crashed); `open` it again".into()
        }
        Closed::Idle(idle) => format!(
            "the page has closed: this conversation made no browser call for {}; `open` it again",
            in_words(idle)
        ),
    }
}

/// `idle` as the message says it: whole minutes, else seconds, else milliseconds.
fn in_words(idle: Duration) -> String {
    let secs = idle.as_secs();
    match secs {
        60 => "1 minute".into(),
        s if s > 60 && s % 60 == 0 => format!("{} minutes", s / 60),
        s if s >= 1 && idle.subsec_millis() == 0 => format!("{s} s"),
        _ => format!("{} ms", idle.as_millis()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(slot: &mut Slot) -> String {
        match slot.page() {
            Ok(_) => "a page".into(),
            Err(e) => e.to_string(),
        }
    }

    #[test]
    fn an_idle_close_is_told_once_then_no_page_is_open() {
        let mut slot = Slot {
            closed: Some(Closed::Idle(crate::PAGE_IDLE)),
            ..Slot::default()
        };
        assert!(slot.open_page().is_none());
        let first = told(&mut slot);
        assert!(first.contains("has closed"), "{first}");
        assert!(first.contains("10 minutes"), "{first}");
        let again = told(&mut slot);
        assert!(again.contains("no page is open"), "{again}");
    }

    #[test]
    fn the_idle_time_reads_in_words() {
        assert_eq!(in_words(Duration::from_secs(600)), "10 minutes");
        assert_eq!(in_words(Duration::from_secs(60)), "1 minute");
        assert_eq!(in_words(Duration::from_secs(3)), "3 s");
        assert_eq!(in_words(Duration::from_millis(1500)), "1500 ms");
    }
}
