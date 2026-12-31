//! How [`FakePlugins`] answers a handler call (`call_handler`, `call_handler_within`): the answer
//! set for the method, else for the plugin, else the next queued outcome; under a timeout,
//! served one at a time when a test asks for it ([`super::super::fake_one_at_a_time`]). Also the
//! hook a test runs inside `stop_runs_under`. A child of [`super`], so it reaches the fake's
//! fields.

use super::{FakePlugins, lock, not_found};
use crate::not_found::NotFoundReason;
use crate::plugin::PluginError;
use serde_json::Value;
use std::time::Duration;

/// What the fake runs inside [`crate::plugin::PluginHost::stop_runs_under`], before it answers:
/// a test reads the engine's state at that moment (whether the filler was called, the card
/// answered).
#[derive(Clone)]
pub struct StopRunsHook(pub std::sync::Arc<dyn Fn() + Send + Sync>);

impl std::fmt::Debug for StopRunsHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StopRunsHook")
    }
}

impl FakePlugins {
    /// Records the call, then answers it as the module says.
    pub(super) fn serve_handler(
        &self,
        plugin: &str,
        handler: &str,
        args: Value,
    ) -> Result<Value, PluginError> {
        lock(&self.handler_calls).push((plugin.to_owned(), handler.to_owned(), args));
        let key = (plugin.to_owned(), handler.to_owned());
        if let Some(outcome) = lock(&self.method_answers).get(&key) {
            return outcome.clone();
        }
        if let Some(outcome) = lock(&self.handler_answers).get(plugin) {
            return outcome.clone();
        }
        lock(&self.handler_outcomes)
            .pop_front()
            .unwrap_or_else(|| not_found(NotFoundReason::Undeclared, format!("{plugin}.{handler}")))
    }

    /// Records `timeout`, waits the call's turn when calls are served one at a time, then
    /// answers it as [`FakePlugins::serve_handler`].
    pub(super) async fn serve_handler_within(
        &self,
        plugin: &str,
        handler: &str,
        args: Value,
        timeout: Duration,
    ) -> Result<Value, PluginError> {
        lock(&self.handler_timeouts).push((handler.to_owned(), timeout));
        self.one_at_a_time.serve(handler, timeout).await?;
        self.serve_handler(plugin, handler, args)
    }
}
