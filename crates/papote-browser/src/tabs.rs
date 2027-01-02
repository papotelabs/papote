//! The person's tabs in the engine: which exist, whose workspace each is, in what order, which
//! is active, and what each looked like when last read (so the list answers while an agent's
//! call holds a tab's page).
//!
//! A tab's page lives in a [`crate::slot::Slot`] under [`PageOwner::Tab`], like any owner's page;
//! this registry only knows the tabs. [`PageOwner::Person`] is the alias for the active tab.
//!
//! **Each workspace has its own tabs** (decided 2027-01-02): the engine and its profile are
//! shared, but a tab belongs to the workspace it was opened in, and each workspace has its own
//! order and active tab. Every call names the workspace it is made for (`None`: a caller of no
//! workspace's, which no view is); a tab of another workspace is answered exactly as one that
//! does not exist ([`no_tab`]). Tab numbers are the engine's, never reused, so a number names one
//! tab whoever asks. At most [`MAX_TABS`] are open **for the whole engine**: each is a page of
//! the one browser, whose memory does not grow with the number of workspaces.

use crate::page::lock;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::browser::{BrowserFailure, MAX_TABS, PageOwner, TabId, no_tab};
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

/// The workspace a tab is of; `None` for the tabs of callers of no workspace.
type Home = Option<WorkspaceSlug>;

/// One workspace's tabs: in order, and its active one.
#[derive(Debug, Default)]
struct Desk {
    order: Vec<TabId>,
    active: Option<TabId>,
}

#[derive(Debug, Default)]
struct State {
    /// The next tab's number: never reused during the session, whatever the workspace.
    next: u32,
    desks: HashMap<Home, Desk>,
    /// The workspace of each open tab.
    homes: HashMap<TabId, Home>,
    seen: HashMap<PageOwner, Seen>,
}

impl State {
    /// Whether `id` is open and of `ws`.
    fn holds(&self, ws: Option<&WorkspaceSlug>, id: TabId) -> bool {
        self.homes.get(&id).is_some_and(|home| home.as_ref() == ws)
    }

    fn desk(&mut self, ws: Option<&WorkspaceSlug>) -> &mut Desk {
        self.desks.entry(ws.cloned()).or_default()
    }
}

/// The tabs of the person, by workspace, in order, with each workspace's active one.
#[derive(Debug, Default)]
pub(crate) struct Tabs {
    state: Mutex<State>,
}

impl Tabs {
    /// The page `owner` names for a call of `ws`: `Tab(n)` when it is one of `ws`'s tabs,
    /// `Person` as `ws`'s active tab. When `ws` has none and `creating`, one is made in `ws`
    /// (the first `open`, or a stream started before it); else `Person` stays, which no page
    /// ever opens under. An agent's page as it is (the host decides who reaches it).
    ///
    /// # Errors
    /// [`no_tab`] for a `Tab(n)` that is not open, or is another workspace's.
    pub(crate) fn resolve(
        &self,
        ws: Option<&WorkspaceSlug>,
        owner: &PageOwner,
        creating: bool,
    ) -> Result<PageOwner, BrowserFailure> {
        let mut state = lock(&self.state);
        match owner {
            PageOwner::Conversation(_) => Ok(owner.clone()),
            PageOwner::Tab(id) if state.holds(ws, *id) => Ok(owner.clone()),
            PageOwner::Tab(id) => Err(no_tab(*id)),
            PageOwner::Person => {
                if let Some(active) = state.desk(ws).active {
                    return Ok(PageOwner::Tab(active));
                }
                if !creating {
                    return Ok(PageOwner::Person);
                }
                Self::push(&mut state, ws, None, true).map(PageOwner::Tab)
            }
        }
    }

    /// Makes a tab of `ws` after `after` (at the end when `None` or not there), its active one
    /// when `activate`.
    ///
    /// # Errors
    /// [`BrowserFailure::Failed`] when [`MAX_TABS`] tabs are open in the engine, every
    /// workspace's counted.
    pub(crate) fn create(
        &self,
        ws: Option<&WorkspaceSlug>,
        after: Option<TabId>,
        activate: bool,
    ) -> Result<TabId, BrowserFailure> {
        Self::push(&mut lock(&self.state), ws, after, activate)
    }

    fn push(
        state: &mut State,
        ws: Option<&WorkspaceSlug>,
        after: Option<TabId>,
        activate: bool,
    ) -> Result<TabId, BrowserFailure> {
        if state.homes.len() >= MAX_TABS {
            // Said so that a workspace showing fewer tabs understands: the others count too.
            return Err(BrowserFailure::Failed(format!(
                "the browser has {MAX_TABS} tabs open, counting every workspace's: close one \
                 here or in another workspace's Browser tab first"
            )));
        }
        state.next += 1;
        let id = TabId(state.next);
        state.homes.insert(id, ws.cloned());
        let desk = state.desk(ws);
        let at = after
            .and_then(|a| desk.order.iter().position(|t| *t == a))
            .map_or(desk.order.len(), |i| i + 1);
        desk.order.insert(at, id);
        if activate || desk.active.is_none() {
            desk.active = Some(id);
        }
        Ok(id)
    }

    /// Whether `id` is one of `ws`'s tabs.
    pub(crate) fn contains(&self, ws: Option<&WorkspaceSlug>, id: TabId) -> bool {
        lock(&self.state).holds(ws, id)
    }

    /// Makes `id` `ws`'s active tab; `false` when `ws` has no such tab. Another workspace's
    /// active tab never changes.
    pub(crate) fn activate(&self, ws: Option<&WorkspaceSlug>, id: TabId) -> bool {
        let mut state = lock(&self.state);
        let known = state.holds(ws, id);
        if known {
            state.desk(ws).active = Some(id);
        }
        known
    }

    /// Forgets `ws`'s tab `id`; when it was `ws`'s active tab, its neighbour (the next, else the
    /// previous) becomes it. `false` when `ws` had no such tab.
    pub(crate) fn remove(&self, ws: Option<&WorkspaceSlug>, id: TabId) -> bool {
        let mut state = lock(&self.state);
        if !state.holds(ws, id) {
            return false;
        }
        state.homes.remove(&id);
        state.seen.remove(&PageOwner::Tab(id));
        let desk = state.desk(ws);
        let Some(at) = desk.order.iter().position(|t| *t == id) else {
            return true;
        };
        desk.order.remove(at);
        if desk.active == Some(id) {
            desk.active = desk
                .order
                .get(at)
                .or_else(|| at.checked_sub(1).and_then(|i| desk.order.get(i)))
                .copied();
        }
        true
    }

    /// Forgets every tab of `ws` (the workspace was deleted), and answers them, in order, for
    /// their pages to be closed.
    pub(crate) fn remove_workspace(&self, ws: &WorkspaceSlug) -> Vec<TabId> {
        let mut state = lock(&self.state);
        let Some(desk) = state.desks.remove(&Some(ws.clone())) else {
            return Vec::new();
        };
        for id in &desk.order {
            state.homes.remove(id);
            state.seen.remove(&PageOwner::Tab(*id));
        }
        desk.order
    }

    /// `ws`'s tabs in order, and its active one.
    pub(crate) fn snapshot(&self, ws: Option<&WorkspaceSlug>) -> (Vec<TabId>, Option<TabId>) {
        let state = lock(&self.state);
        state
            .desks
            .get(&ws.cloned())
            .map_or((Vec::new(), None), |d| (d.order.clone(), d.active))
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
#[path = "tabs_tests.rs"]
mod tests;
