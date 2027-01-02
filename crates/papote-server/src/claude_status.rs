//! `claude.status` as the sidecar answers it (wiki: Claude plugin › The core request): the
//! provider admin's last check of `claude` and the plan's usage. The plan comes from
//! `claude -p /usage` ([`papote_provider_claude_code::usage`]), read at most every
//! [`USAGE_EVERY`] (and on `refresh`, at most every [`REFRESH_EVERY`]), with the windows it
//! lacks filled from the latest plan
//! reports among the store's conversations; when `/usage` gives nothing, those reports alone.
//! The host asks it for a wasm plugin's runner ([`papote_plugin_host::ClaudeSource`]), and
//! for `anthropic.status` too: where the Anthropic API key is, from the same provider admin.
//!
//! The reading and a refresh's Detect each run in a task of their own ([`crate::joined_task`]),
//! one at a time, joined by whoever asks meanwhile. A plugin's handler calls queue one after
//! another (the Claude tab's `cli.inspect`, then its `quota.read`), so each wait holds the calls
//! behind it: when a plan is known already (the last `/usage` plan, or else the conversations'
//! reports), a request does not wait for the reading and answers that plan with `planPending`,
//! a later request getting the new one. It waits for a refresh's Detect, and for a reading only
//! when no plan is known at all, at most until [`STATUS_BUDGET`] after the work it waits for
//! started (for a reading a refresh brought, the refresh's start), not after it arrived, then
//! answers what is known with `planPending`: the plugin host ends a handler call 15 s after it
//! was sent, and a late result would be lost with the call.

use crate::claude_reading::{Inner, Refreshed};
use crate::provider_admin::{AdminError, ProviderAdmin};
use async_trait::async_trait;
use papote_core::outside::PlanUsage;
use papote_core::plugin::anthropic_status::AnthropicStatus;
use papote_core::plugin::claude_status::{
    ClaudeCli, ClaudeStatus, ClaudeStatusSource, ClaudeStatusUnavailable, latest_plan,
};
use papote_core::store::Store;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

/// How long a `/usage` reading is reused before `status` runs the command again.
pub const USAGE_EVERY: Duration = Duration::from_secs(120);

/// The least time between two refreshes that run `claude`: a `refresh` sooner than this after
/// the last one answers what that one found. A plugin holding `claude.status` could otherwise
/// have the server run `claude` in a loop, the other callers waiting behind it.
pub const REFRESH_EVERY: Duration = Duration::from_secs(10);

/// The longest one `claude.status` waits, a refresh's Detect and `/usage` together, before it
/// answers what is known with `planPending` (`/usage` is waited for only while no plan is
/// known). A plugin asks it from a handler call (the Claude
/// plugin's `quota.read`, `cli.inspect`), which the plugin host ends after 15 s
/// ([`papote_plugin_host::Timeouts::handler`]; the runner's own limit is
/// [`HANDLER_CALL_MS`](papote_core::plugin::sandbox::HANDLER_CALL_MS) plus 1 s for a host wait):
/// 4 s are left for the relay between the runner and the core, the store's reads and the
/// plugin's own work. A Detect takes about 10 s at most, so a refresh still fits.
///
/// It counts from when the work waited for started, not from each request: a wasm plugin runs
/// one handler call at a time, so a call queued behind the one that started a reading has
/// waited since then, and two calls each waiting a whole budget would end the second past the
/// host's limit.
pub const STATUS_BUDGET: Duration =
    Duration::from_millis(papote_core::plugin::sandbox::HANDLER_CALL_MS - 4_000);

/// Reads the plan with `claude -p /usage`; faked in tests.
#[async_trait]
pub trait UsageReader: Send + Sync {
    /// The plan `claude` at `program` reports, `None` when it could not be read.
    async fn read(&self, program: &Path) -> Option<PlanUsage>;
}

/// The real thing: runs `claude`.
struct RunClaude;

#[async_trait]
impl UsageReader for RunClaude {
    async fn read(&self, program: &Path) -> Option<PlanUsage> {
        papote_provider_claude_code::usage::read_plan(
            program,
            papote_provider_claude_code::usage::USAGE_TIMEOUT,
        )
        .await
    }
}

/// Reads `claude.status` from the store and the provider admin.
pub struct ServerClaudeStatus {
    /// Shared with the reading's and the refresh's tasks, which outlive a request.
    inner: Arc<Inner>,
}

impl ServerClaudeStatus {
    /// Over `store`'s conversations and `providers`' detection, reading `/usage` from `claude`.
    pub fn new(store: Arc<dyn Store>, providers: Arc<ProviderAdmin>) -> Self {
        Self::with_reader(store, providers, Arc::new(RunClaude))
    }

    /// As [`Self::new`], with another way to read `/usage`.
    pub fn with_reader(
        store: Arc<dyn Store>,
        providers: Arc<ProviderAdmin>,
        reader: Arc<dyn UsageReader>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner::new(store, providers, reader)),
        }
    }
}

#[async_trait]
impl ClaudeStatusSource for ServerClaudeStatus {
    async fn status(&self, refresh: bool) -> Result<ClaudeStatus, ClaudeStatusUnavailable> {
        let deadline = Instant::now() + STATUS_BUDGET;
        let refreshed = if refresh {
            self.inner.refresh(deadline).await?
        } else {
            Refreshed::Skipped
        };
        let (check, detected_at) = self.inner.providers.claude().await;
        // Headers only, never messages; those pending deletion are left out by the store.
        let conversations = self.inner.store.all_conversations().await.map_err(|e| {
            ClaudeStatusUnavailable(format!("the conversations could not be read: {e}"))
        })?;
        let reported = latest_plan(&conversations);
        let program = crate::claude_reading::program_of(&check);
        let (plan, reading) = self
            .inner
            .usage_plan(
                program.as_deref(),
                refreshed.started(),
                reported.is_some(),
                deadline,
            )
            .await;
        let plan = match plan {
            Some(mut plan) => {
                if let Some(older) = &reported {
                    plan.fill_from(older);
                }
                Some(plan)
            }
            None => reported,
        };
        // A Detect still running reads the plan again once it ends.
        let pending = reading || matches!(refreshed, Refreshed::Late);
        Ok(
            ClaudeStatus::new(ClaudeCli::from_check(&check, detected_at), plan)
                .with_plan_pending(pending),
        )
    }

    /// Checks the key's place now (cheap: the store's names and the environment), applying a
    /// move as a secret change does.
    async fn anthropic_status(&self) -> Result<AnthropicStatus, ClaudeStatusUnavailable> {
        let (api_key, _) = self
            .inner
            .providers
            .refresh_anthropic_key()
            .await
            .map_err(detect_failed)?;
        Ok(AnthropicStatus { api_key })
    }
}

pub(crate) fn detect_failed(e: AdminError) -> ClaudeStatusUnavailable {
    ClaudeStatusUnavailable(format!("the detection could not be applied: {e}"))
}

#[cfg(test)]
#[path = "claude_status_tests.rs"]
mod tests;
