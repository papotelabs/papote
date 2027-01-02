//! The person's tabs in the engine: which exist, in what order, which is active, and what each
//! looked like when last read (so the list answers while an agent's call holds a tab's page).
//!
//! A tab's page lives in a [`crate::slot::Slot`] under [`PageOwner::Tab`], like any owner's page;
//! this registry only knows the tabs. [`PageOwner::Person`] is the alias for the active tab.

use crate::page::lock;
use papote_core::plugin::browser::{BrowserFailure, MAX_TABS, PageOwner, TabId};
use std::collections::HashMap;
use std::sync::Mutex;

/// What a page looked like the last time the list could read it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) url: String,
    pub(crate) title: String,
    pub(crate) favicon: Option<String>,
    pub(crate) loading: bool,
    /// The code of the engine's error page, when the page shows it ([`crate::load_error`]).
    pub(crate) load_error: Option<String>,
    /// Where the main frame's navigation under way goes, while it loads
    /// ([`crate::load_error::LoadError::loading_url`]).
    pub(crate) loading_url: Option<String>,
}

#[derive(Debug, Default)]
struct State {
    /// The next tab's number: never reused during the session.
    next: u32,
    order: Vec<TabId>,
    active: Option<TabId>,
    seen: HashMap<PageOwner, Seen>,
}

/// The tabs of the person, in order, with the active one.
#[derive(Debug, Default)]
pub(crate) struct Tabs {
    state: Mutex<State>,
}

impl Tabs {
    /// The tab `owner` names: `Tab(n)` as it is, `Person` as the active tab. When the person
    /// has none and `creating`, one is made (the first `open`, or a stream started before it);
    /// else `Person` stays, which no page ever opens under. An agent's page as it is.
    pub(crate) fn resolve(&self, owner: &PageOwner, creating: bool) -> PageOwner {
        if *owner != PageOwner::Person {
            return owner.clone();
        }
        let mut state = lock(&self.state);
        if let Some(active) = state.active {
            return PageOwner::Tab(active);
        }
        if !creating {
            return PageOwner::Person;
        }
        let id = Self::push(&mut state, None, true);
        PageOwner::Tab(id)
    }

    /// Makes a tab after `after` (at the end when `None` or not there), the active one when
    /// `activate`.
    ///
    /// # Errors
    /// [`BrowserFailure::Failed`] when [`MAX_TABS`] tabs are open.
    pub(crate) fn create(
        &self,
        after: Option<TabId>,
        activate: bool,
    ) -> Result<TabId, BrowserFailure> {
        let mut state = lock(&self.state);
        if state.order.len() >= MAX_TABS {
            return Err(BrowserFailure::Failed(format!(
                "{MAX_TABS} tabs are open: close one first"
            )));
        }
        Ok(Self::push(&mut state, after, activate))
    }

    fn push(state: &mut State, after: Option<TabId>, activate: bool) -> TabId {
        state.next += 1;
        let id = TabId(state.next);
        let at = after
            .and_then(|a| state.order.iter().position(|t| *t == a))
            .map_or(state.order.len(), |i| i + 1);
        state.order.insert(at, id);
        if activate || state.active.is_none() {
            state.active = Some(id);
        }
        id
    }

    /// Whether `id` is one of the tabs.
    pub(crate) fn contains(&self, id: TabId) -> bool {
        lock(&self.state).order.contains(&id)
    }

    /// Makes `id` the active tab; `false` when there is no such tab.
    pub(crate) fn activate(&self, id: TabId) -> bool {
        let mut state = lock(&self.state);
        let known = state.order.contains(&id);
        if known {
            state.active = Some(id);
        }
        known
    }

    /// Forgets `id`; when it was the active tab, its neighbour (the next, else the previous)
    /// becomes it. `false` when there was no such tab.
    pub(crate) fn remove(&self, id: TabId) -> bool {
        let mut state = lock(&self.state);
        let Some(at) = state.order.iter().position(|t| *t == id) else {
            return false;
        };
        state.order.remove(at);
        state.seen.remove(&PageOwner::Tab(id));
        if state.active == Some(id) {
            state.active = state
                .order
                .get(at)
                .or_else(|| at.checked_sub(1).and_then(|i| state.order.get(i)))
                .copied();
        }
        true
    }

    /// The tabs in order, and the active one.
    pub(crate) fn snapshot(&self) -> (Vec<TabId>, Option<TabId>) {
        let state = lock(&self.state);
        (state.order.clone(), state.active)
    }

    /// Remembers how `owner`'s page looked now.
    pub(crate) fn remember(&self, owner: &PageOwner, seen: Seen) {
        lock(&self.state).seen.insert(owner.clone(), seen);
    }

    /// How `owner`'s page looked the last time it could be read.
    pub(crate) fn last_seen(&self, owner: &PageOwner) -> Seen {
        lock(&self.state)
            .seen
            .get(owner)
            .cloned()
            .unwrap_or_default()
    }

    /// Forgets what was seen of `owner`'s page (its conversation's page closed).
    pub(crate) fn forget(&self, owner: &PageOwner) {
        lock(&self.state).seen.remove(owner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_person_alias_follows_the_active_tab_and_makes_one_only_to_open() {
        let tabs = Tabs::default();
        assert_eq!(tabs.resolve(&PageOwner::Person, false), PageOwner::Person);
        assert_eq!(tabs.snapshot().0, vec![], "nothing made by a look");
        let first = tabs.resolve(&PageOwner::Person, true);
        assert_eq!(first, PageOwner::Tab(TabId(1)));
        assert_eq!(tabs.resolve(&PageOwner::Person, false), first);
        let second = tabs.create(None, true).expect("a second tab");
        assert_eq!(
            tabs.resolve(&PageOwner::Person, false),
            PageOwner::Tab(second)
        );
        let adopted = tabs.create(None, false).expect("a tab behind");
        assert_ne!(
            tabs.resolve(&PageOwner::Person, false),
            PageOwner::Tab(adopted),
            "a tab made in the background leaves the active one"
        );
        assert_eq!(
            tabs.resolve(&PageOwner::Tab(TabId(1)), false),
            PageOwner::Tab(TabId(1)),
            "a named tab is as it is"
        );
    }

    #[test]
    fn closing_the_active_tab_activates_a_neighbour_and_numbers_are_not_reused() {
        let tabs = Tabs::default();
        let a = tabs.create(None, true).expect("a");
        let b = tabs.create(None, true).expect("b");
        let c = tabs.create(Some(a), true).expect("c, right after a");
        assert_eq!(tabs.snapshot(), (vec![a, c, b], Some(c)));
        assert!(tabs.remove(c));
        assert_eq!(tabs.snapshot(), (vec![a, b], Some(b)), "the next one");
        assert!(tabs.remove(b));
        assert_eq!(tabs.snapshot(), (vec![a], Some(a)), "else the previous one");
        assert!(!tabs.remove(b));
        assert!(tabs.activate(a));
        assert!(!tabs.activate(c));
        assert!(tabs.remove(a));
        assert_eq!(tabs.snapshot(), (vec![], None));
        assert_eq!(tabs.create(None, true).expect("d"), TabId(4));
    }

    #[test]
    fn the_tabs_are_at_most_twenty() {
        let tabs = Tabs::default();
        for _ in 0..MAX_TABS {
            tabs.create(None, true).expect("a tab");
        }
        let refused = tabs.create(None, true).expect_err("one too many");
        assert!(refused.to_string().contains("close one first"), "{refused}");
    }

    #[test]
    fn what_was_seen_is_kept_until_forgotten() {
        let tabs = Tabs::default();
        let owner = PageOwner::Tab(TabId(1));
        assert_eq!(tabs.last_seen(&owner), Seen::default());
        let seen = Seen {
            url: "https://docs.rs/".into(),
            ..Seen::default()
        };
        tabs.remember(&owner, seen.clone());
        assert_eq!(tabs.last_seen(&owner), seen);
        tabs.forget(&owner);
        assert_eq!(tabs.last_seen(&owner), Seen::default());
    }
}
