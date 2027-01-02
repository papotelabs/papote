//! Who may use a person's tab besides the person (wiki: Browser plugin redesign, "Sharing
//! model"): the shares, and the site permissions the person gave for the Papote session.
//!
//! - A **share** gives a conversation an [`AccessLevel`] on one tab, for the **site** the tab was on
//!   when it was made. Several conversations may read a tab; only **one controls** it
//!   ([`TabAccess::share`] refuses a second controller).
//! - A **site permission** is what the person allowed with *Allow on <site> until restart*: that
//!   conversation is not asked again for that site, on any tab, until Papote restarts (the
//!   registry lives in memory only).
//! - The host calls [`TabAccess::check`] at **each call** of an agent that names a tab; a tab that
//!   moved to another site ends the share there ([`AccessRefusal::SiteChanged`]).
//! - **Revoking** stops access at once: [`TabAccess::revoked`] resolves when a share is gone,
//!   and [`TabAccess::below`] when it no longer allows what a call needs (lowered from control
//!   to read), so a call under way can be dropped.
//! - A conversation's end revokes everything it held ([`TabAccess::end_conversation`]).

use super::tabs::{AccessLevel, ShareDuration, TabId, TabShare};
use crate::ids::ConversationId;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

/// Why a call on a shared tab is not allowed. Each message is written for the agent.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AccessRefusal {
    /// The conversation holds no share of the tab.
    #[error(
        "this conversation has no access to {tab}: call request_access with that tab to ask the person"
    )]
    NoShare {
        /// The tab.
        tab: TabId,
    },
    /// The share is read only and the call acts on the page.
    #[error(
        "this conversation may only read {tab}: call request_access with level control to ask the person for more"
    )]
    ReadOnly {
        /// The tab.
        tab: TabId,
    },
    /// The tab went to another site: the share ended.
    #[error(
        "{tab} is no longer on {site}, the site the person allowed: the access ended; call request_access again"
    )]
    SiteChanged {
        /// The tab.
        tab: TabId,
        /// The site the share covered.
        site: String,
    },
    /// Another conversation controls the tab.
    #[error("another conversation controls {tab}; ask again once it has released it")]
    ControllerBusy {
        /// The tab.
        tab: TabId,
    },
}

#[derive(Debug, Default)]
struct State {
    shares: Vec<Share>,
    /// The sites the person allowed until restart, by conversation: the highest level.
    sites: HashMap<(ConversationId, String), AccessLevel>,
}

#[derive(Debug, Clone)]
struct Share {
    tab: TabId,
    share: TabShare,
}

/// The shares of the person's tabs and the sites allowed for the session. Shared by the host
/// (which checks and makes them) and the engine (which ends them); in memory only.
#[derive(Debug, Default)]
pub struct TabAccess {
    state: Mutex<State>,
    /// The calls waiting for a share to go ([`TabAccess::revoked`]); the core runs no runtime,
    /// so it keeps wakers, as the call desk does.
    waiting: Mutex<Vec<Waker>>,
}

impl TabAccess {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A share went or changed: the calls waiting on one re-read whether theirs still allows
    /// them.
    fn removed(&self) {
        let wakers = std::mem::take(&mut *self.waiting.lock().unwrap_or_else(|p| p.into_inner()));
        for waker in wakers {
            waker.wake();
        }
    }

    /// Gives `conversation` `level` on `tab` for `site`, replacing the share it had there. A
    /// share it replaces wakes the calls waiting on it ([`TabAccess::below`]): one lowered to
    /// read stops the control call under way.
    ///
    /// # Errors
    /// [`AccessRefusal::ControllerBusy`] when `level` is control and another conversation
    /// controls the tab.
    pub fn share(
        &self,
        tab: TabId,
        conversation: &ConversationId,
        level: AccessLevel,
        site: &str,
        duration: ShareDuration,
    ) -> Result<(), AccessRefusal> {
        let mut state = self.lock();
        if level == AccessLevel::Control
            && state.shares.iter().any(|s| {
                s.tab == tab && &s.share.conversation != conversation && s.share.level == level
            })
        {
            return Err(AccessRefusal::ControllerBusy { tab });
        }
        let before = state.shares.len();
        state
            .shares
            .retain(|s| !(s.tab == tab && &s.share.conversation == conversation));
        let replaced = state.shares.len() != before;
        state.shares.push(Share {
            tab,
            share: TabShare {
                conversation: conversation.clone(),
                level,
                site: site.to_owned(),
                duration,
            },
        });
        drop(state);
        if replaced {
            self.removed();
        }
        Ok(())
    }

    /// Whether `conversation` may do what `need` says on `tab`, which is on `site` now.
    ///
    /// # Errors
    /// Why not ([`AccessRefusal`]). A share whose site is not `site` any more is removed.
    pub fn check(
        &self,
        conversation: &ConversationId,
        tab: TabId,
        need: AccessLevel,
        site: &str,
    ) -> Result<(), AccessRefusal> {
        let mut state = self.lock();
        let held = state
            .shares
            .iter()
            .position(|s| s.tab == tab && &s.share.conversation == conversation)
            .ok_or(AccessRefusal::NoShare { tab })?;
        let share = &state.shares[held].share;
        if share.site != site {
            let site = share.site.clone();
            state.shares.remove(held);
            drop(state);
            self.removed();
            return Err(AccessRefusal::SiteChanged { tab, site });
        }
        if share.level < need {
            return Err(AccessRefusal::ReadOnly { tab });
        }
        Ok(())
    }

    /// What `conversation` holds on `tab`, if anything.
    pub fn level_of(&self, conversation: &ConversationId, tab: TabId) -> Option<AccessLevel> {
        self.lock()
            .shares
            .iter()
            .find(|s| s.tab == tab && &s.share.conversation == conversation)
            .map(|s| s.share.level)
    }

    /// The conversation that controls `tab`, if one does.
    pub fn controller_of(&self, tab: TabId) -> Option<ConversationId> {
        self.lock()
            .shares
            .iter()
            .find(|s| s.tab == tab && s.share.level == AccessLevel::Control)
            .map(|s| s.share.conversation.clone())
    }

    /// Who may see or control `tab` besides the person.
    pub fn shares_of(&self, tab: TabId) -> Vec<TabShare> {
        self.lock()
            .shares
            .iter()
            .filter(|s| s.tab == tab)
            .map(|s| s.share.clone())
            .collect()
    }

    /// Whether `conversation`'s share of `tab` covers `url`'s site. Changes nothing: a share
    /// ends when the tab commits another site ([`TabAccess::check`]), not when it asks for one.
    pub fn covers(&self, conversation: &ConversationId, tab: TabId, url: &str) -> bool {
        let Some(site) = super::site_of(url) else {
            return false;
        };
        self.lock()
            .shares
            .iter()
            .any(|s| s.tab == tab && &s.share.conversation == conversation && s.share.site == site)
    }

    /// The tabs `conversation` holds, with its level on each.
    pub fn held_by(&self, conversation: &ConversationId) -> Vec<(TabId, AccessLevel)> {
        self.lock()
            .shares
            .iter()
            .filter(|s| &s.share.conversation == conversation)
            .map(|s| (s.tab, s.share.level))
            .collect()
    }

    /// Remembers that the person allowed `conversation` on `site` until restart, up to `level`.
    pub fn allow_site(&self, conversation: &ConversationId, site: &str, level: AccessLevel) {
        let mut state = self.lock();
        let held = state
            .sites
            .entry((conversation.clone(), site.to_owned()))
            .or_insert(level);
        *held = (*held).max(level);
    }

    /// The level the person allowed `conversation` on `site` until restart.
    pub fn site_level(&self, conversation: &ConversationId, site: &str) -> Option<AccessLevel> {
        self.lock()
            .sites
            .get(&(conversation.clone(), site.to_owned()))
            .copied()
    }

    /// The agent gives up `tab` (every tab when `None`): its shares go, the site permissions
    /// stay. The tabs it released.
    pub fn release(&self, conversation: &ConversationId, tab: Option<TabId>) -> Vec<TabId> {
        let mut released = Vec::new();
        self.lock().shares.retain(|s| {
            let gone = &s.share.conversation == conversation && tab.is_none_or(|t| t == s.tab);
            if gone {
                released.push(s.tab);
            }
            !gone
        });
        if !released.is_empty() {
            self.removed();
        }
        released
    }

    /// The person stops sharing `tab` with `conversation` (with every conversation when `None`):
    /// the shares go **and** the site permissions they were made on, so the agent asks again.
    /// How many shares ended.
    pub fn unshare(&self, tab: TabId, conversation: Option<&ConversationId>) -> usize {
        let mut state = self.lock();
        let mut ended = Vec::new();
        state.shares.retain(|s| {
            let gone = s.tab == tab && conversation.is_none_or(|c| c == &s.share.conversation);
            if gone {
                ended.push((s.share.conversation.clone(), s.share.site.clone()));
            }
            !gone
        });
        for key in &ended {
            state.sites.remove(key);
        }
        drop(state);
        if !ended.is_empty() {
            self.removed();
        }
        ended.len()
    }

    /// `tab` was closed: its shares end.
    pub fn forget_tab(&self, tab: TabId) {
        let mut ended = false;
        self.lock().shares.retain(|s| {
            ended |= s.tab == tab;
            s.tab != tab
        });
        if ended {
            self.removed();
        }
    }

    /// The agent's turn ended: the shares made for the turn end.
    pub fn end_turn(&self, conversation: &ConversationId) {
        let mut ended = false;
        self.lock().shares.retain(|s| {
            let gone =
                &s.share.conversation == conversation && s.share.duration == ShareDuration::Turn;
            ended |= gone;
            !gone
        });
        if ended {
            self.removed();
        }
    }

    /// `conversation` ended or was purged: its shares and site permissions go.
    pub fn end_conversation(&self, conversation: &ConversationId) {
        let mut state = self.lock();
        let before = state.shares.len();
        state
            .shares
            .retain(|s| &s.share.conversation != conversation);
        state.sites.retain(|(c, _), _| c != conversation);
        let ended = state.shares.len() != before;
        drop(state);
        if ended {
            self.removed();
        }
    }

    /// Resolves once `conversation` no longer holds `tab` (at once when it does not). Drop it
    /// to stop waiting.
    pub fn revoked<'a>(&'a self, conversation: &'a ConversationId, tab: TabId) -> Revoked<'a> {
        self.below(conversation, tab, AccessLevel::Read)
    }

    /// Resolves once what `conversation` holds on `tab` no longer allows `need`: the share
    /// gone, or lowered under it (control to read). At once when it does not allow it now.
    /// Drop it to stop waiting.
    pub fn below<'a>(
        &'a self,
        conversation: &'a ConversationId,
        tab: TabId,
        need: AccessLevel,
    ) -> Revoked<'a> {
        Revoked {
            access: self,
            conversation,
            tab,
            need,
        }
    }
}

/// The future of [`TabAccess::revoked`] and [`TabAccess::below`].
pub struct Revoked<'a> {
    access: &'a TabAccess,
    conversation: &'a ConversationId,
    tab: TabId,
    need: AccessLevel,
}

impl Future for Revoked<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        // Registered before the read: a share removed in between wakes this poll's waker.
        let mut waiting = self
            .access
            .waiting
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let held = self.access.level_of(self.conversation, self.tab);
        if held.is_none_or(|level| level < self.need) {
            return Poll::Ready(());
        }
        waiting.push(cx.waker().clone());
        Poll::Pending
    }
}

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
