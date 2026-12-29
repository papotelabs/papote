//! A link's OAuth sign-in, from **Sign in** to the link connected (wiki: External MCP servers ›
//! OAuth 2.1, Statuses): [`SignInDesk`] opens the one-shot listener, begins the flow, hands the
//! address back at once, and waits for the browser in the background (through the server's
//! [`SignInSpawn`]); then it reads the link again with its token, or saves why the sign-in
//! failed as the link's status, *needs sign-in*, so the page says why.
//!
//! **One sign-in per link.** A second **Sign in** replaces the first, whose listener closes
//! and which then writes nothing; so do removing the link and changing what its tokens depend
//! on. Only the person's **Cancel** ([`SignInDesk::cancel`]) leaves its words on the link.

use super::id::LinkId;
use super::ports::{
    LinkError, LinkStore, OAuthSignIn, SignInBegun, SignInCallback, SignInEnd, SignInSession,
    SignInSpawn,
};
use super::record::{Link, LinkStatus};
use super::registry::LinkRegistry;
use crate::time::Clock;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// The status's words when the browser did not come back in time.
pub const TIMED_OUT: &str = "no answer from the browser within 5 minutes";

/// The status's words after the person's **Cancel**.
pub const CANCELLED: &str = "the sign-in was cancelled";

/// What **Sign in** answers for a server that asks for no token: the link's kind is wrong.
pub const NOT_NEEDED: &str =
    "this server asks for no sign-in: set the link's authentication to None";

/// A sign-in waiting for the browser.
struct Running {
    /// Which sign-in of the link this is: a replaced one finds another here and writes nothing.
    generation: u64,
    /// Closes its listener.
    cancel: Arc<dyn Fn() + Send + Sync>,
}

type RunningMap = Arc<Mutex<HashMap<LinkId, Running>>>;

/// What the wait reaches once the browser came back, or did not.
#[derive(Clone)]
pub(super) struct SignInWorld {
    /// Where the status is saved (publishing the topic).
    pub store: Arc<dyn LinkStore>,
    /// Reads the link again with its new token.
    pub registry: Arc<LinkRegistry>,
    /// When the outcome was found.
    pub clock: Arc<dyn Clock>,
}

/// The sign-ins running, one per link at most, over the [`OAuthSignIn`] port.
pub struct SignInDesk {
    oauth: Arc<dyn OAuthSignIn>,
    spawn: SignInSpawn,
    running: RunningMap,
    next: AtomicU64,
}

impl SignInDesk {
    /// Sign-ins through `oauth`, their waits run by `spawn`.
    pub fn new(oauth: Arc<dyn OAuthSignIn>, spawn: SignInSpawn) -> Self {
        Self {
            oauth,
            spawn,
            running: Arc::default(),
            next: AtomicU64::new(0),
        }
    }

    /// Starts signing `link` in, replacing a sign-in of it already running, and answers the
    /// address to open; `None` when its server asks for no token. Errors are the listener's
    /// and the flow's ([`OAuthSignIn::begin`]), in words for the person; nothing is left open
    /// after one.
    pub(super) async fn start(
        &self,
        link: &Link,
        world: SignInWorld,
    ) -> Result<Option<String>, LinkError> {
        self.stop(&link.id);
        let redirect = self.oauth.listen().await?;
        let session = match self.oauth.begin(link, &redirect.uri).await {
            Ok(SignInBegun::Open(session)) => session,
            Ok(SignInBegun::NotNeeded) => {
                (redirect.cancel)();
                return Ok(None);
            }
            Err(e) => {
                (redirect.cancel)();
                return Err(e);
            }
        };
        if let Some(state) = session.state() {
            (redirect.expect_state)(state.to_owned());
        }
        let address = session.address().to_owned();
        let generation = self.next.fetch_add(1, Ordering::Relaxed);
        let id = link.id.clone();
        let replaced = lock(&self.running).insert(
            id.clone(),
            Running {
                generation,
                cancel: redirect.cancel.clone(),
            },
        );
        // Two **Sign in** at once: the one recorded first is the one replaced.
        if let Some(old) = replaced {
            (old.cancel)();
        }
        let running = self.running.clone();
        let callback = redirect.callback;
        (self.spawn)(Box::pin(async move {
            let ended = wait(callback.await, session.as_ref()).await;
            if take_if_current(&running, &id, generation) {
                world.settle(&id, ended).await;
            }
        }));
        Ok(Some(address))
    }

    /// The person's **Cancel**: closes the listener of `id`'s sign-in, which then saves
    /// [`CANCELLED`] as the link's status. No sign-in running is no error.
    pub fn cancel(&self, id: &LinkId) {
        if let Some(running) = lock(&self.running).get(id) {
            (running.cancel)();
        }
    }

    /// Ends `id`'s sign-in without a word on the link: it was removed, or what its tokens
    /// depend on changed.
    pub fn stop(&self, id: &LinkId) {
        let running = lock(&self.running).remove(id);
        if let Some(running) = running {
            (running.cancel)();
        }
    }

    /// Whether a sign-in of `id` is waiting for the browser.
    pub fn is_running(&self, id: &LinkId) -> bool {
        lock(&self.running).contains_key(id)
    }
}

/// How the browser's coming back ended: the tokens kept, or why not in words. The browser is
/// told the same.
async fn wait(
    callback: Result<SignInCallback, SignInEnd>,
    session: &dyn SignInSession,
) -> Result<(), String> {
    match callback {
        Ok(SignInCallback { query, answer }) => {
            let finished = session.finish(&query).await.map_err(|e| e.to_string());
            answer(finished.clone());
            finished
        }
        Err(SignInEnd::TimedOut) => Err(TIMED_OUT.into()),
        Err(SignInEnd::Cancelled) => Err(CANCELLED.into()),
        Err(SignInEnd::Failed(words)) => Err(words),
    }
}

/// Forgets `id`'s sign-in when it is still `generation`: whether its outcome is to be saved.
fn take_if_current(running: &RunningMap, id: &LinkId, generation: u64) -> bool {
    let mut running = lock(running);
    if running.get(id).is_some_and(|r| r.generation == generation) {
        running.remove(id);
        return true;
    }
    false
}

impl SignInWorld {
    /// Saves the sign-in's outcome: signed in, the link is read again with its token (the
    /// registry saves the status it finds); else the status becomes *needs sign-in* with
    /// `ended`'s words. A link removed meanwhile is left alone.
    async fn settle(&self, id: &LinkId, ended: Result<(), String>) {
        match ended {
            // Whatever the reading finds is the link's status, saved by the registry.
            Ok(()) => drop(self.registry.refresh(id).await),
            Err(reason) => {
                let Ok(Some(mut link)) = self.store.link(id).await else {
                    return;
                };
                link.status = LinkStatus::NeedsSignIn { reason };
                link.checked_at = Some(self.clock.now());
                // Best effort: a failing store leaves the status as it was.
                let _ = self.store.put(link).await;
            }
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // Plain data: still usable after a panic while it was held.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[cfg(test)]
#[path = "sign_in_tests.rs"]
mod tests;
