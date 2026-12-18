//! `claude.status` as the sidecar answers it (wiki: Claude plugin › The core request): the
//! provider admin's last check of `claude` and the plan's usage. The plan comes from
//! `claude -p /usage` ([`papote_provider_claude_code::usage`]), read at most every
//! [`USAGE_EVERY`] (and on `refresh`, at most every [`REFRESH_EVERY`]), with the windows it
//! lacks filled from the latest plan
//! reports among the store's conversations; when `/usage` gives nothing, those reports alone.
//! The host asks it for a wasm plugin's runner ([`papote_plugin_host::ClaudeSource`]), and
//! for `anthropic.status` too: where the Anthropic API key is, from the same provider admin.

use crate::provider_admin::{AdminError, ProviderAdmin};
use async_trait::async_trait;
use papote_core::outside::PlanUsage;
use papote_core::plugin::anthropic_status::AnthropicStatus;
use papote_core::plugin::claude_status::{
    ClaudeCli, ClaudeStatus, ClaudeStatusSource, ClaudeStatusUnavailable, latest_plan,
};
use papote_core::store::Store;
use papote_core::time::Timestamp;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

/// How long a `/usage` reading is reused before `status` runs the command again.
pub const USAGE_EVERY: Duration = Duration::from_secs(120);

/// The least time between two refreshes that run `claude`: a `refresh` sooner than this after
/// the last one answers what that one found. A plugin holding `claude.status` could otherwise
/// have the server run `claude` in a loop, the other callers waiting behind it.
pub const REFRESH_EVERY: Duration = Duration::from_secs(10);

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

/// The last `/usage` reading. Held locked while the command runs, so two never run at once.
#[derive(Default)]
struct Reading {
    /// When it was last tried, successful or not.
    tried: Option<Instant>,
    /// The last plan read, `reported_at` set.
    plan: Option<PlanUsage>,
    /// A failure was logged and no success since: not logged again.
    failure_logged: bool,
}

/// Reads `claude.status` from the store and the provider admin.
pub struct ServerClaudeStatus {
    store: Arc<dyn Store>,
    providers: Arc<ProviderAdmin>,
    reader: Arc<dyn UsageReader>,
    reading: Mutex<Reading>,
    /// When a refresh last ran. Held while it runs, so refreshes asked meanwhile wait for it
    /// and then answer what it found rather than run again.
    refreshed: Mutex<Option<Instant>>,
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
            store,
            providers,
            reader,
            reading: Mutex::default(),
            refreshed: Mutex::default(),
        }
    }

    /// Runs the provider Detect for a `refresh`, unless one ran less than [`REFRESH_EVERY`]
    /// ago (or while this one waited its turn). Answers when it started, if it ran: only then
    /// is `/usage` read again too.
    async fn refresh(&self) -> Result<Option<Instant>, ClaudeStatusUnavailable> {
        let mut refreshed = self.refreshed.lock().await;
        if refreshed.is_some_and(|t| t.elapsed() < REFRESH_EVERY) {
            return Ok(None);
        }
        let started = Instant::now();
        *refreshed = Some(started);
        self.providers.detect().await.map_err(detect_failed)?;
        Ok(Some(started))
    }

    /// The plan `/usage` last gave: read again when the reading is older than [`USAGE_EVERY`],
    /// or than the refresh that started at `refreshed`, and never without a signed-in `claude`.
    /// A reading another caller took after the refresh started answers it: callers asking at
    /// once run `/usage` once, whichever reaches it first. A failure keeps the previous plan
    /// and is logged once.
    async fn usage_plan(
        &self,
        program: Option<&Path>,
        refreshed: Option<Instant>,
    ) -> Option<PlanUsage> {
        let program = program?;
        let mut reading = self.reading.lock().await;
        let due = reading.tried.is_none_or(|t| match refreshed {
            Some(started) => t < started,
            None => t.elapsed() >= USAGE_EVERY,
        });
        if due {
            reading.tried = Some(Instant::now());
            match self.reader.read(program).await {
                Some(mut plan) => {
                    plan.reported_at = Some(now());
                    reading.plan = Some(plan);
                    reading.failure_logged = false;
                }
                None if !reading.failure_logged => {
                    reading.failure_logged = true;
                    eprintln!(
                        "papote-server: claude -p /usage gave no plan ({}); the plan comes from the conversations' reports",
                        program.display()
                    );
                }
                None => {}
            }
        }
        reading.plan.clone()
    }
}

fn now() -> Timestamp {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    Timestamp(i64::try_from(ms).unwrap_or(i64::MAX))
}

#[async_trait]
impl ClaudeStatusSource for ServerClaudeStatus {
    async fn status(&self, refresh: bool) -> Result<ClaudeStatus, ClaudeStatusUnavailable> {
        let refreshed = if refresh { self.refresh().await? } else { None };
        let (check, detected_at) = self.providers.claude().await;
        // Headers only, never messages; those pending deletion are left out by the store.
        let conversations = self.store.all_conversations().await.map_err(|e| {
            ClaudeStatusUnavailable(format!("the conversations could not be read: {e}"))
        })?;
        let usable = check.sign_in.is_some() && check.problem.is_none();
        let program = check.path.as_deref().filter(|_| usable);
        let reported = latest_plan(&conversations);
        let plan = match self.usage_plan(program, refreshed).await {
            Some(mut plan) => {
                if let Some(older) = &reported {
                    plan.fill_from(older);
                }
                Some(plan)
            }
            None => reported,
        };
        Ok(ClaudeStatus {
            cli: ClaudeCli::from_check(&check, detected_at),
            plan,
        })
    }

    /// Checks the key's place now (cheap: the store's names and the environment), applying a
    /// move as a secret change does.
    async fn anthropic_status(&self) -> Result<AnthropicStatus, ClaudeStatusUnavailable> {
        let (api_key, _) = self
            .providers
            .refresh_anthropic_key()
            .await
            .map_err(detect_failed)?;
        Ok(AnthropicStatus { api_key })
    }
}

fn detect_failed(e: AdminError) -> ClaudeStatusUnavailable {
    ClaudeStatusUnavailable(format!("the detection could not be applied: {e}"))
}

#[cfg(test)]
#[path = "claude_status_tests.rs"]
mod tests;
