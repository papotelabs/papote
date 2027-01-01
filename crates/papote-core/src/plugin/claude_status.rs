//! `claude.status`: what the Claude Code provider knows, for a wasm plugin (wiki: Claude
//! plugin › The core request). Read-only and ungated, as `settings.get` is: the answer holds no
//! credential, only the provider's detection of `claude` and the plan's latest usage report.
//!
//! The plan's quota belongs to the person's account, not to a workspace, so the report answered
//! is the latest across every conversation of every workspace; the answer names none of them.
//! The host reaches the data through a [`ClaudeStatusSource`], which the server implements over
//! its store and its provider admin; this module holds the answer's shape and the pure parts.

use crate::conversation::Conversation;
use crate::outside::PlanUsage;
use crate::plugin::anthropic_status::AnthropicStatus;
use crate::provider_list::ClaudeCheck;
use crate::time::Timestamp;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The request a wasm plugin's runner relays from `papote:plugin/claude.status`: params
/// `{ "refresh"?: boolean }` ([`refresh_param`]), result a [`ClaudeStatus`]. A native plugin is
/// answered `-32601`.
pub const CLAUDE_STATUS: &str = "claude.status";

/// The answer of [`CLAUDE_STATUS`]. Times are [`Timestamp`]s (milliseconds) but the plan's
/// `resetsAt`, which stays in Unix seconds as the agent reports it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClaudeStatus {
    /// The provider's last detection of `claude`.
    pub cli: ClaudeCli,
    /// The plan's usage as last reported by any conversation ([`latest_plan`]), its
    /// `reportedAt` always set; `null` before any turn ran on Claude Code.
    pub plan: Option<PlanUsage>,
    /// `true` while a reading of the plan (`claude -p /usage`, or the refresh's Detect it
    /// follows) is still running as this answers, not waited for since a plan was known or
    /// past what this answer could wait: `plan` is what was known before it, and asking again
    /// later gets its result. Absent once nothing runs, a reading that ended without a plan
    /// included.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub plan_pending: bool,
}

impl ClaudeStatus {
    /// The answer of `cli` and `plan`, no reading pending: what code outside papote-core
    /// builds, so a field added here breaks none of it.
    pub fn new(cli: ClaudeCli, plan: Option<PlanUsage>) -> Self {
        Self {
            cli,
            plan,
            plan_pending: false,
        }
    }

    /// This answer with [`ClaudeStatus::plan_pending`] set to `pending`.
    pub fn with_plan_pending(self, pending: bool) -> Self {
        Self {
            plan_pending: pending,
            ..self
        }
    }
}

/// The provider's last detection of `claude` ([`ClaudeCheck`]), in the answer's words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClaudeCli {
    /// A `claude` was found; when not, `path`, `version`, `signInMethod`, `subscription`,
    /// `email` and `orgName` are `null`.
    pub found: bool,
    /// The `claude` the provider runs.
    pub path: Option<String>,
    /// What `--version` printed (`2.1.319`).
    pub version: Option<String>,
    /// `claude auth status` said it is signed in.
    pub signed_in: bool,
    /// Its `authMethod` (`claude.ai`), when signed in.
    pub sign_in_method: Option<String>,
    /// Its `subscriptionType` (`max`), when signed in and said.
    pub subscription: Option<String>,
    /// The account signed in, its `email`, when signed in and said; `null` otherwise. The
    /// person's own address, for their screen: a plugin must not send or log it.
    pub email: Option<String>,
    /// The account's organization, its `orgName`, when signed in and said; `null` otherwise.
    pub org_name: Option<String>,
    /// Why it is not usable, in a few words (`not signed in`); `null` when nothing is wrong.
    pub problem: Option<String>,
    /// The sidecar's `CLAUDE_CONFIG_DIR`, which the provider's runs inherit; `null` when unset.
    pub config_dir: Option<String>,
    /// When the detection finished; `null` only for an embedder that never detected.
    pub detected_at: Option<Timestamp>,
}

impl ClaudeCli {
    /// `check`, finished at `detected_at`.
    pub fn from_check(check: &ClaudeCheck, detected_at: Option<Timestamp>) -> Self {
        let text = |p: &std::path::Path| p.display().to_string();
        Self {
            found: check.path.is_some(),
            path: check.path.as_deref().map(text),
            version: check.version.clone(),
            signed_in: check.sign_in.is_some(),
            sign_in_method: check.sign_in.clone(),
            subscription: check.subscription.clone(),
            email: check.email.clone(),
            org_name: check.org_name.clone(),
            problem: check.problem.as_ref().map(ToString::to_string),
            config_dir: check.config_dir.as_deref().map(text),
            detected_at,
        }
    }
}

/// The plan report with the latest `reportedAt` among `conversations` (the caller passes
/// those not pending deletion), with `reportedAt` set. A report saved before the field existed
/// dates from its conversation's `updatedAt`, which is never earlier than the report.
pub fn latest_plan(conversations: &[Conversation]) -> Option<PlanUsage> {
    let mut plans: Vec<_> = conversations
        .iter()
        .filter_map(|c| {
            let plan = c.outside_session.as_ref()?.plan.as_ref()?;
            Some((plan.reported_at.unwrap_or(c.updated_at), plan))
        })
        .collect();
    plans.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    let mut plans = plans.into_iter();
    let (at, newest) = plans.next()?;
    let mut plan = PlanUsage {
        reported_at: Some(at),
        ..newest.clone()
    };
    // The agent reports one window per event: windows the newest lacks come from older ones.
    for (_, older) in plans {
        plan.fill_from(older);
    }
    Some(plan)
}

/// `refresh` of the params: `false` when absent (or no params at all); an error, for
/// `-32602`, when it is not a boolean or the params are not an object. Other keys are ignored.
pub fn refresh_param(params: &Value) -> Result<bool, String> {
    let fields = match params {
        Value::Null => return Ok(false),
        Value::Object(fields) => fields,
        _ => return Err(format!("{CLAUDE_STATUS}: the params must be an object")),
    };
    match fields.get("refresh") {
        None => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(format!("{CLAUDE_STATUS}: refresh must be a boolean")),
    }
}

/// Why no [`ClaudeStatus`] could be given: answered `-32001` with this message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ClaudeStatusUnavailable(pub String);

/// Where the host reads [`CLAUDE_STATUS`]'s answer: the server's store and provider admin;
/// [`NoClaudeStatus`] where there is none.
#[async_trait]
pub trait ClaudeStatusSource: Send + Sync {
    /// The detection held and the latest plan report. With `refresh`, runs the provider's
    /// Detect first (joining one already running) and answers its result; that Detect also
    /// chooses the default provider again and replaces the engine's set, as Settings' Detect
    /// does. Either way the source may read the plan anew (the server: `claude -p /usage`,
    /// at most every two minutes); a reading not waited for (the server waits only while no
    /// plan is known) or slower than the answer can wait is reported with
    /// [`ClaudeStatus::plan_pending`] and goes on, for a later call.
    async fn status(&self, refresh: bool) -> Result<ClaudeStatus, ClaudeStatusUnavailable>;

    /// `anthropic.status` ([`crate::plugin::anthropic_status`]): where the Anthropic API key
    /// is, checked now. Refused unless the source holds the provider admin.
    async fn anthropic_status(&self) -> Result<AnthropicStatus, ClaudeStatusUnavailable> {
        Err(ClaudeStatusUnavailable(
            "this Papote does not hold the Anthropic provider's status".into(),
        ))
    }
}

/// No provider admin: every `claude.status` is refused. Tests and a host without a server.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoClaudeStatus;

#[async_trait]
impl ClaudeStatusSource for NoClaudeStatus {
    async fn status(&self, _refresh: bool) -> Result<ClaudeStatus, ClaudeStatusUnavailable> {
        Err(ClaudeStatusUnavailable(
            "this Papote does not hold the Claude Code provider's status".into(),
        ))
    }
}

#[cfg(test)]
#[path = "claude_status_tests.rs"]
mod tests;
