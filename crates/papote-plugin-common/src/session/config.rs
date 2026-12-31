//! The server's configuration: what the plugin's settings give it, what the plugin pinned over
//! them for the session's life, and what it lends for one pull.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Failure, Session};
use crate::server::Server;

/// How long a configuration lent with [`Session::lend_config`] waits for the server's pull: past
/// that, it is withdrawn, so a pull made for another reason, later, cannot get it. rust-analyzer
/// pulls within milliseconds of being told.
const LEND_FOR: Duration = Duration::from_secs(2);

/// How long the server has, once it pulled a lent configuration, to pull the kept one back
/// ([`Lend::Unreturned`]): a plugin that lends stops the server past it, since what the lent
/// configuration turned on may stay on. rust-analyzer 1.88 pulls it back within milliseconds.
pub const RETURN_WITHIN: Duration = Duration::from_secs(2);

/// A configuration lent for one pull.
pub(super) struct Lent {
    state: State,
    at: Instant,
    /// Whether the server said it works (a status not quiescent) since it was served. A status
    /// read before then does not count: written before the server got the lent configuration, it
    /// says nothing of what that started.
    worked: bool,
}

enum State {
    /// Not pulled yet: what goes over the kept configuration for that pull.
    Waiting(Value),
    /// Pulled at that time; the server was told to pull the kept one back, and has not yet.
    Served(Instant),
    /// The kept one was pulled back.
    Returned,
}

/// Where a configuration lent with [`Session::lend_config`] is ([`Session::lend`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lend {
    /// Waiting for the server's pull, less than [`LEND_FOR`] since it was lent.
    Waiting,
    /// Served to one pull that long ago; the server was told to pull the kept configuration back
    /// and has not yet.
    Unreturned(Duration),
    /// The kept configuration was pulled back: what the lent one started may still run (a load).
    Returned,
}

impl<S: Server> Session<S> {
    /// Fixes `pinned` over the configuration for the rest of the session: merged into the one
    /// it has now and into every one [`Session::configure`] is given later, so a change of the
    /// plugin's settings cannot drop what the plugin read when it started the server (the Rust
    /// plugin's toolchain, while the project is not trusted). Merged by [`pinned_over`].
    pub fn pin_config(&mut self, pinned: Value) {
        self.pinned = pinned;
        let config = self.config.clone();
        self.configure(config);
    }

    /// What [`Session::pin_config`] fixed; null: nothing.
    pub fn pinned(&self) -> &Value {
        &self.pinned
    }

    /// New configuration, with what [`Session::pin_config`] fixed over it: kept, and, for a
    /// server that pulls its configuration ([`Server::CONFIG_SECTION`]), told so (it asks for
    /// it again).
    pub fn configure(&mut self, config: Value) {
        let config = pinned_over(config, &self.pinned);
        if S::CONFIG_SECTION.is_none() {
            self.config = config;
        } else if config != self.config {
            self.config = config;
            let _ = self.notify(
                "workspace/didChangeConfiguration",
                json!({ "settings": null }),
            );
        }
    }

    /// Lends `patch` over the kept configuration, pins included, for the server's next pull
    /// only: the server is told the configuration changed, its next `workspace/configuration`
    /// is answered with the patch over it, and right after that answer it is told again, so it
    /// pulls the kept one back. What a server does only while a setting is on, it can so be
    /// let do once: rust-analyzer starts a workspace reload it was asked for only while its
    /// `cargo.autoreload` is on. Withdrawn when not pulled within [`LEND_FOR`]. Where it is,
    /// [`Session::lend`]: the lender reads what it pumps until the kept one is back, and ends it
    /// with [`Session::end_lend`]. Counted in [`Session::lends`]. `Err` for a server that does
    /// not pull its configuration.
    pub fn lend_config(&mut self, patch: Value) -> Result<(), Failure> {
        if S::CONFIG_SECTION.is_none() {
            return Err(Failure::Error(format!(
                "{} reads its configuration once: none can be lent",
                S::NAME
            )));
        }
        self.lends = self.lends.saturating_add(1);
        self.lent = Some(Lent {
            state: State::Waiting(patch),
            at: Instant::now(),
            worked: false,
        });
        self.notify(
            "workspace/didChangeConfiguration",
            json!({ "settings": null }),
        )
    }

    /// The configurations lent since the project was last [`Readiness::Ready`](super::Readiness).
    pub fn lends(&self) -> u32 {
        self.lends
    }

    /// Where the last lent configuration is; `None` when none is lent, or it was ended
    /// ([`Session::end_lend`]), or withdrawn unpulled past [`LEND_FOR`].
    pub fn lend(&self) -> Option<Lend> {
        match &self.lent.as_ref()?.state {
            State::Waiting(_) => self.lend_waiting().then_some(Lend::Waiting),
            State::Served(at) => Some(Lend::Unreturned(at.elapsed())),
            State::Returned => Some(Lend::Returned),
        }
    }

    /// Forgets the last lent configuration: unpulled, it is withdrawn (a later pull gets the
    /// kept one); pulled, its lender is done with it.
    pub fn end_lend(&mut self) {
        self.lent = None;
    }

    /// Whether the last lent configuration is still waiting for the server's pull.
    pub fn lend_waiting(&self) -> bool {
        self.lent.as_ref().is_some_and(|lent| {
            matches!(lent.state, State::Waiting(_)) && lent.at.elapsed() < LEND_FOR
        })
    }

    /// How long ago the last configuration was lent, while the server has not said it works
    /// (an `experimental/serverStatus` not quiescent) since it was served: what the lent
    /// configuration was to start has not shown. A status read before it was served, even one
    /// read after it was lent, does not count: the server wrote it before it got the lent one.
    pub fn lend_unworked(&self) -> Option<Duration> {
        self.lent
            .as_ref()
            .filter(|lent| !lent.worked)
            .map(|lent| lent.at.elapsed())
    }

    /// A status saying the server works: counted for the lent configuration once served.
    pub(super) fn lent_works(&mut self) {
        if let Some(lent) = self.lent.as_mut()
            && !matches!(lent.state, State::Waiting(_))
        {
            lent.worked = true;
        }
    }

    /// The configuration a pull is answered with now when it is not the kept one: the lent one,
    /// taken, while it waits (it is then served). A pull while it is served gets the kept one,
    /// and so returns it.
    pub(super) fn take_lent(&mut self) -> Option<Value> {
        let waiting = self.lend_waiting();
        let lent = self.lent.as_mut()?;
        match &lent.state {
            State::Waiting(_) if waiting => {
                let State::Waiting(patch) =
                    std::mem::replace(&mut lent.state, State::Served(Instant::now()))
                else {
                    return None;
                };
                Some(pinned_over(self.config.clone(), &patch))
            }
            State::Served(_) => {
                lent.state = State::Returned;
                None
            }
            _ => None,
        }
    }
}

/// `config` with `pinned` over it: objects merged key by key, any other value of `pinned`
/// taking the place of the configuration's, a null in `pinned` leaving it as it is. What
/// [`Session::configure`] keeps; also the configuration a plugin starts the server with, so its
/// `initializationOptions` hold the pins too.
pub fn pinned_over(mut config: Value, pinned: &Value) -> Value {
    merge(&mut config, pinned);
    config
}

fn merge(into: &mut Value, over: &Value) {
    match (into, over) {
        (_, Value::Null) => {}
        (Value::Object(into), Value::Object(over)) => {
            for (key, value) in over {
                merge(into.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (into, over) => *into = over.clone(),
    }
}
