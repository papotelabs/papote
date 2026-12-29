//! The port of a sign-in's browser coming back: [`LoopbackListener`], a one-shot listener on
//! `127.0.0.1` (the adapter is `papote-oauth`'s), and what it hands over. Shared by every
//! sign-in that goes through the browser, an MCP link's ([`crate::link::SignInDesk`]) first.

use crate::link::LinkError;
use async_trait::async_trait;

/// A future the sign-in's ports hand over, boxed so the ports stay object-safe.
pub type BoxedFuture<T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send>>;

/// Runs a sign-in's wait for the browser in the background: the server hands it to its runtime.
/// The core spawns nothing itself (as with [`crate::engine::LinkRefreshHook`]).
pub type SignInSpawn = std::sync::Arc<dyn Fn(BoxedFuture<()>) + Send + Sync>;

/// Opens the loopback listener a sign-in's browser comes back to.
#[async_trait]
pub trait LoopbackListener: Send + Sync {
    /// Opens a listener on `127.0.0.1` for one sign-in: it takes one callback, then closes;
    /// it also closes after its time is up or when cancelled.
    async fn listen(&self) -> Result<SignInRedirect, LinkError>;
}

/// A listener open for one sign-in.
pub struct SignInRedirect {
    /// `http://127.0.0.1:<port>/callback`.
    pub uri: String,
    /// Resolves with the one callback, or why none came. Dropping it closes the listener.
    pub callback: BoxedFuture<Result<SignInCallback, SignInEnd>>,
    /// Closes the listener: `callback` then resolves with [`SignInEnd::Cancelled`].
    pub cancel: std::sync::Arc<dyn Fn() + Send + Sync>,
    /// Gives the listener the `state` of the sign-in once it is drawn (the address is built
    /// after the listener opens): from then on a callback with another `state` is answered
    /// with an error and the wait goes on, so a page of the computer cannot end the sign-in
    /// with a callback of its own. Not called: any callback carrying a `state` is taken.
    pub expect_state: std::sync::Arc<dyn Fn(String) + Send + Sync>,
}

/// The browser's callback, its connection held open until [`SignInCallback::answer`] tells it
/// how the sign-in ended.
pub struct SignInCallback {
    /// The query string of `GET /callback?…`, as sent.
    pub query: String,
    /// Shows the browser the outcome: `Ok`, or the failure's words. Dropping it shows a
    /// failure without words.
    pub answer: Box<dyn FnOnce(Result<(), String>) + Send>,
}

/// Why a listener closed without a callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInEnd {
    /// No callback within the listener's time (5 minutes).
    TimedOut,
    /// The sign-in was cancelled ([`SignInRedirect::cancel`]).
    Cancelled,
    /// The listener failed, in words for the person.
    Failed(String),
}
