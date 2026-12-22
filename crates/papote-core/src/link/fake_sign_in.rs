//! A fake of the sign-in port ([`OAuthSignIn`]) for tests here and in other crates (feature
//! `fakes`): its listeners come back when the test says so, its flow answers from a script, and
//! it records what the browser was told.

use super::id::LinkId;
use super::ports::{
    LinkError, LoopbackListener, OAuthSignIn, SignInBegun, SignInCallback, SignInEnd,
    SignInRedirect, SignInSession,
};
use super::record::Link;
use async_trait::async_trait;
use std::future::poll_fn;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Poll, Waker};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A test that panicked while holding the lock already failed; keep going with the data.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The address a fake sign-in opens.
pub const FAKE_ADDRESS: &str = "https://auth.example/authorize?client_id=papote";

/// The `state` every fake session sent.
pub const FAKE_STATE: &str = "fake-state";

/// One listener of the fake: the test makes the browser come back, or ends it.
#[derive(Debug, Default)]
pub struct FakeRedirect {
    outcome: Mutex<Option<Result<String, SignInEnd>>>,
    waker: Mutex<Option<Waker>>,
    cancelled: AtomicBool,
    expected: Mutex<Option<String>>,
}

impl FakeRedirect {
    /// The `state` the sign-in gave this listener to expect ([`FAKE_STATE`] for a fake
    /// session), if it gave one.
    pub fn expected_state(&self) -> Option<String> {
        lock(&self.expected).clone()
    }

    /// The browser comes back with `query`.
    pub fn come_back(&self, query: &str) {
        self.end_with(Ok(query.to_owned()));
    }

    /// The listener closes without a callback, for `end`.
    pub fn end(&self, end: SignInEnd) {
        self.end_with(Err(end));
    }

    /// Whether the listener was closed by a cancel.
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    fn end_with(&self, outcome: Result<String, SignInEnd>) {
        lock(&self.outcome).get_or_insert(outcome);
        if let Some(waker) = lock(&self.waker).take() {
            waker.wake();
        }
    }
}

/// Answers [`OAuthSignIn`] from a script: [`FAKE_ADDRESS`] and a finish that succeeds unless
/// the test sets otherwise.
#[derive(Default)]
pub struct FakeOAuthSignIn {
    /// `None` in the script: the server asks for no sign-in.
    begin: Mutex<Option<Result<Option<String>, LinkError>>>,
    finish: Arc<Mutex<Option<LinkError>>>,
    listen_error: Mutex<Option<LinkError>>,
    redirects: Mutex<Vec<Arc<FakeRedirect>>>,
    begun: Mutex<Vec<(LinkId, String)>>,
    finished: Arc<Mutex<Vec<String>>>,
    told: Arc<Mutex<Vec<Result<(), String>>>>,
}

impl FakeOAuthSignIn {
    /// What the next [`OAuthSignIn::begin`]s answer: an address to open, `None` for a server
    /// that asks for no sign-in, or an error.
    pub fn set_begin(&self, begin: Result<Option<String>, LinkError>) {
        *lock(&self.begin) = Some(begin);
    }

    /// Every finish fails with `error`.
    pub fn fail_finish(&self, error: LinkError) {
        *lock(&self.finish) = Some(error);
    }

    /// Every listen fails with `error`.
    pub fn fail_listen(&self, error: LinkError) {
        *lock(&self.listen_error) = Some(error);
    }

    /// The `n`th listener opened.
    pub fn redirect(&self, n: usize) -> Option<Arc<FakeRedirect>> {
        lock(&self.redirects).get(n).cloned()
    }

    /// How many listeners were opened.
    pub fn listened(&self) -> usize {
        lock(&self.redirects).len()
    }

    /// The links begun, each with the redirect address it was given.
    pub fn begun(&self) -> Vec<(LinkId, String)> {
        lock(&self.begun).clone()
    }

    /// The callbacks' queries handed to a finish, in order.
    pub fn finished(&self) -> Vec<String> {
        lock(&self.finished).clone()
    }

    /// What each browser was told, in order.
    pub fn told(&self) -> Vec<Result<(), String>> {
        lock(&self.told).clone()
    }
}

#[async_trait]
impl LoopbackListener for FakeOAuthSignIn {
    async fn listen(&self) -> Result<SignInRedirect, LinkError> {
        if let Some(error) = lock(&self.listen_error).clone() {
            return Err(error);
        }
        let redirect = Arc::new(FakeRedirect::default());
        let n = {
            let mut redirects = lock(&self.redirects);
            redirects.push(redirect.clone());
            redirects.len()
        };
        let cancel = {
            let redirect = redirect.clone();
            Arc::new(move || {
                redirect.cancelled.store(true, Ordering::SeqCst);
                redirect.end(SignInEnd::Cancelled);
            })
        };
        let told = self.told.clone();
        let waiting = redirect.clone();
        let callback = Box::pin(async move {
            let outcome = poll_fn(|cx| match lock(&waiting.outcome).clone() {
                Some(outcome) => Poll::Ready(outcome),
                None => {
                    *lock(&waiting.waker) = Some(cx.waker().clone());
                    Poll::Pending
                }
            })
            .await;
            outcome.map(|query| SignInCallback {
                query,
                answer: Box::new(move |said| lock(&told).push(said)),
            })
        });
        let given = redirect.clone();
        Ok(SignInRedirect {
            uri: format!("http://127.0.0.1:{}/callback", 50_000 + n),
            callback,
            cancel,
            expect_state: Arc::new(move |state| *lock(&given.expected) = Some(state)),
        })
    }
}

#[async_trait]
impl OAuthSignIn for FakeOAuthSignIn {
    async fn begin(&self, link: &Link, redirect_uri: &str) -> Result<SignInBegun, LinkError> {
        lock(&self.begun).push((link.id.clone(), redirect_uri.to_owned()));
        let script = lock(&self.begin).clone();
        match script.unwrap_or_else(|| Ok(Some(FAKE_ADDRESS.into()))) {
            Ok(Some(address)) => Ok(SignInBegun::Open(Box::new(FakeSession {
                address,
                finish: self.finish.clone(),
                finished: self.finished.clone(),
            }))),
            Ok(None) => Ok(SignInBegun::NotNeeded),
            Err(e) => Err(e),
        }
    }
}

struct FakeSession {
    address: String,
    finish: Arc<Mutex<Option<LinkError>>>,
    finished: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl SignInSession for FakeSession {
    fn address(&self) -> &str {
        &self.address
    }

    fn state(&self) -> Option<&str> {
        Some(FAKE_STATE)
    }

    async fn finish(&self, query: &str) -> Result<(), LinkError> {
        lock(&self.finished).push(query.to_owned());
        match lock(&self.finish).clone() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}
