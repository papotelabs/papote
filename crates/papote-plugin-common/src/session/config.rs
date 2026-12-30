//! The server's configuration: what the plugin's settings give it, what the plugin pinned over
//! them for the session's life, and what it lends for one pull.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Failure, Session};
use crate::server::Server;

/// How long a configuration lent with [`Session::lend_config`] waits for the server's pull: past
/// that, it is withdrawn, so a pull made for another reason, later, cannot get it.
const LEND_FOR: Duration = Duration::from_secs(5);

/// A configuration lent for one pull.
pub(super) struct Lent {
    /// What goes over the kept configuration for that pull; `None` once pulled.
    patch: Option<Value>,
    at: Instant,
    /// How many statuses the server had sent when it was lent.
    statuses: u64,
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
    /// `cargo.autoreload` is on. Withdrawn when not pulled within [`LEND_FOR`]. Counted in
    /// [`Session::lends`]. `Err` for a server that does not pull its configuration.
    pub fn lend_config(&mut self, patch: Value) -> Result<(), Failure> {
        if S::CONFIG_SECTION.is_none() {
            return Err(Failure::Error(format!(
                "{} reads its configuration once: none can be lent",
                S::NAME
            )));
        }
        self.lends = self.lends.saturating_add(1);
        self.lent = Some(Lent {
            patch: Some(patch),
            at: Instant::now(),
            statuses: self.statuses,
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

    /// Whether the last lent configuration is still waiting for the server's pull.
    pub fn lend_waiting(&self) -> bool {
        self.lent
            .as_ref()
            .is_some_and(|lent| lent.patch.is_some() && lent.at.elapsed() < LEND_FOR)
    }

    /// How long ago the last configuration was lent, while the server has sent no status since
    /// (`experimental/serverStatus`): the status it had sent before is about what it did before.
    pub fn lend_unanswered(&self) -> Option<Duration> {
        self.lent
            .as_ref()
            .filter(|lent| lent.statuses == self.statuses)
            .map(|lent| lent.at.elapsed())
    }

    /// The configuration a pull is answered with now: the lent one, taken, while it waits.
    pub(super) fn take_lent(&mut self) -> Option<Value> {
        if !self.lend_waiting() {
            return None;
        }
        let patch = self.lent.as_mut()?.patch.take()?;
        Some(pinned_over(self.config.clone(), &patch))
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
