//! A connect, from the person's **Connect** or **Reconnect** to the account saved (design:
//! Connected accounts › 4.2): [`ConnectDesk`] opens the one-shot loopback listener, has the
//! service plan the sign-in and the adapter begin it, hands the address back at once, and
//! waits for the browser in the background (through the server's [`SignInSpawn`]); then the
//! adapter checks the callback, exchanges the code and asks who signed in, and the service
//! saves the account.
//!
//! **One sign-in per provider.** A second **Connect** of the same provider replaces the first,
//! whose listener closes and which then saves nothing. How a sign-in ended is kept per
//! provider ([`ConnectDesk::last_outcome`]); a failure leaves the account as it was, and a
//! first connect that fails leaves no row. Only the person's press starts one: no agent or
//! plugin reaches [`ConnectDesk::connect`].

use super::id::ProviderId;
use super::ports::{AccountError, AccountNews, AccountOAuth, ConnectSession};
use super::save::{ConnectOutcome, ConnectRequest, PendingConnect};
use super::service::{AccountService, lock};
use crate::ids::AccountId;
use crate::oauth::{LoopbackListener, SignInCallback, SignInEnd, SignInSpawn};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The words when the browser did not come back in time.
pub const TIMED_OUT: &str = "no answer from the browser within 5 minutes";

/// The words after the person's **Cancel**, or another **Connect** of the provider.
pub const CANCELLED: &str = "the sign-in was cancelled";

/// How a sign-in ended: the account saved, or why not.
pub type ConnectResult = Result<ConnectOutcome, AccountError>;

/// A sign-in waiting for the browser.
struct Running {
    /// Which sign-in of the provider this is: a replaced one finds another here.
    generation: u64,
    /// The account reconnected, if any: Settings shows it *connecting*.
    account: Option<AccountId>,
    /// Closes its listener.
    cancel: Arc<dyn Fn() + Send + Sync>,
}

type RunningMap = Arc<Mutex<HashMap<ProviderId, Running>>>;
type Outcomes = Arc<Mutex<HashMap<ProviderId, ConnectResult>>>;

/// The sign-ins running, one per provider at most.
pub struct ConnectDesk {
    listener: Arc<dyn LoopbackListener>,
    oauth: Arc<dyn AccountOAuth>,
    service: Arc<AccountService>,
    spawn: SignInSpawn,
    running: RunningMap,
    outcomes: Outcomes,
    next: AtomicU64,
}

impl ConnectDesk {
    /// Sign-ins through `listener` and `oauth`, saved by `service`, their waits run by `spawn`.
    pub fn new(
        listener: Arc<dyn LoopbackListener>,
        oauth: Arc<dyn AccountOAuth>,
        service: Arc<AccountService>,
        spawn: SignInSpawn,
    ) -> Self {
        Self {
            listener,
            oauth,
            service,
            spawn,
            running: Arc::default(),
            outcomes: Arc::default(),
            next: AtomicU64::new(0),
        }
    }

    /// Starts a sign-in of `request`, replacing one of the same provider already running, and
    /// answers the address the browser opens. A locked store, a provider that needs the
    /// person's own client, or a listener that cannot open refuse at once, leaving nothing
    /// open.
    pub async fn connect(&self, request: ConnectRequest) -> Result<String, AccountError> {
        let provider = request.provider.clone();
        self.stop(&provider);
        let redirect = self
            .listener
            .listen()
            .await
            .map_err(|e| AccountError::Failed(e.to_string()))?;
        let begun = async {
            let (plan, pending) = self
                .service
                .prepare_connect(&request, &redirect.uri)
                .await?;
            let session = self.oauth.begin(plan)?;
            Ok::<_, AccountError>((session, pending))
        };
        let (session, pending) = match begun.await {
            Ok(begun) => begun,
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
        let replaced = lock(&self.running).insert(
            provider.clone(),
            Running {
                generation,
                account: request.account.clone(),
                cancel: redirect.cancel.clone(),
            },
        );
        // Two **Connect** at once: the one recorded first is the one replaced.
        if let Some(old) = replaced {
            (old.cancel)();
        }
        lock(&self.outcomes).remove(&provider);
        let running = self.running.clone();
        let outcomes = self.outcomes.clone();
        let service = self.service.clone();
        let callback = redirect.callback;
        (self.spawn)(Box::pin(async move {
            let ended = wait(callback.await, session.as_ref(), &service, &pending).await;
            if take_if_current(&running, &provider, generation) {
                lock(&outcomes).insert(provider.clone(), ended);
                service.announce(AccountNews::ConnectEnded { provider });
            }
        }));
        Ok(address)
    }

    /// The person's **Cancel**: closes the listener of `provider`'s sign-in, which then ends
    /// [`CANCELLED`]. None running is no error.
    pub fn cancel(&self, provider: &ProviderId) {
        if let Some(running) = lock(&self.running).get(provider) {
            (running.cancel)();
        }
    }

    /// Ends `provider`'s sign-in without an outcome.
    pub fn stop(&self, provider: &ProviderId) {
        let running = lock(&self.running).remove(provider);
        if let Some(running) = running {
            (running.cancel)();
        }
    }

    /// Whether a sign-in of `provider` is waiting for the browser.
    pub fn is_running(&self, provider: &ProviderId) -> bool {
        lock(&self.running).contains_key(provider)
    }

    /// The sign-ins waiting, each with the account it reconnects: Settings shows them
    /// *connecting*.
    pub fn connecting(&self) -> Vec<(ProviderId, Option<AccountId>)> {
        let mut all: Vec<_> = lock(&self.running)
            .iter()
            .map(|(p, r)| (p.clone(), r.account.clone()))
            .collect();
        all.sort();
        all
    }

    /// How the last sign-in of `provider` ended, until the next one starts.
    pub fn last_outcome(&self, provider: &ProviderId) -> Option<ConnectResult> {
        lock(&self.outcomes).get(provider).cloned()
    }
}

/// How the browser's coming back ended. The browser is told the same, once the account is
/// saved (or why not).
async fn wait(
    callback: Result<SignInCallback, SignInEnd>,
    session: &dyn ConnectSession,
    service: &AccountService,
    pending: &PendingConnect,
) -> ConnectResult {
    match callback {
        Ok(SignInCallback { query, answer }) => {
            let now = service.ports.clock.now();
            let saved = match session.finish(&query, now).await {
                Ok(connected) => service.save_connected(pending, connected).await,
                Err(e) => Err(e),
            };
            answer(saved.as_ref().map(|_| ()).map_err(ToString::to_string));
            saved
        }
        Err(SignInEnd::TimedOut) => Err(AccountError::Failed(TIMED_OUT.into())),
        Err(SignInEnd::Cancelled) => Err(AccountError::Failed(CANCELLED.into())),
        Err(SignInEnd::Failed(words)) => Err(AccountError::Failed(words)),
    }
}

/// Forgets `provider`'s sign-in when it is still `generation`: whether its outcome is kept.
fn take_if_current(running: &RunningMap, provider: &ProviderId, generation: u64) -> bool {
    let mut running = lock(running);
    if running
        .get(provider)
        .is_some_and(|r| r.generation == generation)
    {
        running.remove(provider);
        return true;
    }
    false
}
