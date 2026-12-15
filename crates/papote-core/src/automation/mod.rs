//! Automations (wiki: Automated notes): a prompt a plugin lists with `automation.sync`, which
//! the core runs unattended as a turn of an agent, on a trigger, on the computers where the
//! person approved it.
//!
//! This module is the domain only, with no IO: the wire types ([`Automation`], [`Trigger`],
//! [`AutomationState`]), the checks that refuse one entry of a list ([`check_list`]), the
//! approval hash ([`Automation::hash`]) and the port the approvals, runs and schedule are kept
//! through ([`AutomationStore`]); and [`Automations`], what the core does with a plugin's
//! requests and the person's presses, reaching the plugin, the scheduler and the unattended
//! run through ports ([`AutomationBackend`], [`RunStarter`], [`RunStopper`]).
//!
//! **Approval** follows a `sensitive` setting's (wiki: Threat model): the automation may come
//! from a file a clone brings, so whether it runs here is the person's approval, kept in
//! SQLite as a hash of what they approved. A changed automation has another hash and is not
//! approved until they approve it again.

mod check;
mod launch;
#[cfg(any(test, feature = "fakes"))]
pub mod memory;
mod ports;
pub mod schedule;
mod service;
mod store;
pub mod unattended;

#[cfg(test)]
mod tests;

pub use check::{AutomationRefusal, check_list, parse_time_of_day};
pub use launch::{NoRunLauncher, OpenedRun, RunFacts, RunLauncher, RunOpened, RunOutcome};
pub use ports::{
    AUTOMATION_CHANGED, AUTOMATION_CURRENT, AUTOMATION_FINISHED, AUTOMATION_PREFIX,
    AUTOMATION_STATE, AUTOMATION_STOP, AUTOMATION_SYNC, AutomationAgents, AutomationBackend,
    AutomationError, AutomationFinished, AutomationRefused, ENTRY_REFUSED_CODE, NoAutomations,
    NoRunStarter, NoRunStopper, PluginAutomations, RunStarter, RunStopper,
};
pub use service::{Automations, Synced, ToTell};
pub use store::{AutomationRef, AutomationRun, AutomationSchedule, AutomationStore, RunEnd};
pub use unattended::{AutomationTag, MonthBudget, NoMonthBudget};

use crate::choice::Effort;
use crate::ids::ConversationId;
use crate::plugin::settings::value_hash;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::json;
use ts_rs::TS;

/// The longest prompt of an automation, in characters.
pub const MAX_PROMPT_CHARS: usize = 4_000;
/// The longest key of an automation, in UTF-16 units: what a view's `approveAutomation`,
/// `runAutomation` and `revokeAutomation` accept (`AUTOMATION_KEY_MAX` of `@papote/plugin`,
/// a JavaScript string's length), so every key listed can be acted on.
pub const MAX_KEY_UNITS: usize = 200;
/// The most automations one plugin lists in one workspace.
pub const MAX_AUTOMATIONS: usize = 100;
/// The longest period of [`Trigger::Every`], in hours (a week).
pub const MAX_EVERY_HOURS: u32 = 168;
/// The error of a run that was open when Papote closed.
pub const CLOSED_DURING_RUN: &str = "Papote closed during the run";

/// One automation as its plugin lists it (`automation.sync`): what each run sends, to which
/// agent, and when. `key` names it within its workspace and plugin (the Dashboard's panel id).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Automation {
    /// Its name within the workspace and plugin; never part of the hash.
    pub key: String,
    /// What the person calls it; shown, never part of the hash.
    pub title: String,
    /// The message each run sends: 1 to [`MAX_PROMPT_CHARS`] characters.
    pub prompt: String,
    /// An agent of the workspace, as the chip names it (`assistant`, `wiki.writer`).
    pub agent: String,
    /// A provider's id; absent: resolved as for a new conversation of the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub provider: Option<String>,
    /// A model of the provider, or a tier (`balanced`); absent: resolved likewise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<String>,
    /// The effort; absent: resolved likewise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub effort: Option<Effort>,
    /// When it runs.
    pub trigger: Trigger,
    /// The most a run's output may be, in KB, as the plugin holds it to when it writes it (the
    /// Dashboard's `maxOutputKB`): the run's agent is told it. Absent: 32. Never part of the
    /// hash: it changes what the agent is told, not what it may do.
    #[serde(
        default,
        rename = "maxOutputKB",
        skip_serializing_if = "Option::is_none"
    )]
    #[ts(optional)]
    pub max_output_kb: Option<u32>,
}

impl Automation {
    /// The approval hash: the SHA-256 (lowercase hex) of the canonical JSON of everything that
    /// decides what a run does and when: prompt, agent, provider, model, effort and trigger.
    /// An absent option is written `null`, so it never collides with a set one, and the key
    /// and title are left out: renaming a note does not ask for a new approval.
    pub fn hash(&self) -> String {
        value_hash(&json!({
            "prompt": self.prompt,
            "agent": self.agent,
            "provider": self.provider,
            "model": self.model,
            "effort": self.effort,
            "trigger": self.trigger,
        }))
    }
}

/// When an automation runs. **Run now** works for every one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum Trigger {
    /// Only on **Run now**.
    Manual,
    /// `hours` hours after the last run started.
    Every {
        /// A whole number, 1 to [`MAX_EVERY_HOURS`].
        hours: u32,
    },
    /// Once per start of the Papote server.
    Start,
    /// Every day at a time of this computer's local clock.
    Daily {
        /// `HH:MM`, 24-hour, both parts two digits ([`parse_time_of_day`]).
        at: String,
    },
}

/// What the core knows of one automation on this computer, as `automation.state` answers it
/// and `automation.changed` sends it. Never in a workspace file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AutomationState {
    /// The automation's key.
    pub key: String,
    /// Whether the person approved **this** hash on this computer.
    pub approved: bool,
    /// [`Automation::hash`] of the automation the core holds: what an approval must name.
    pub hash: String,
    /// The run going on now; absent: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub running: Option<AutomationRunning>,
    /// The last run that ended; absent: never run here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last: Option<AutomationLastRun>,
    /// When the trigger is next due; absent: manual, at start, not approved or blocked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub next_due: Option<Timestamp>,
    /// Why it cannot run at all now; absent: it can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub blocked: Option<AutomationBlocked>,
    /// The due time of the last run skipped because the previous one was still going, while
    /// no run has started since; absent: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub skipped: Option<Timestamp>,
}

impl AutomationState {
    /// The state of `automation` from what the store holds: the hash approved here (if any),
    /// its runs newest first ([`AutomationStore::automation_runs`]) and its schedule.
    pub fn of(
        automation: &Automation,
        approved_hash: Option<&str>,
        runs: &[AutomationRun],
        schedule: Option<&AutomationSchedule>,
        blocked: Option<AutomationBlocked>,
    ) -> Self {
        let hash = automation.hash();
        let running = runs
            .iter()
            .find(|r| r.end.is_none())
            .map(|r| AutomationRunning {
                started_at: r.started_at,
                conversation: r.conversation.clone(),
            });
        let last = runs.iter().find_map(|r| {
            let end = r.end.as_ref()?;
            Some(AutomationLastRun {
                started_at: r.started_at,
                ended_at: end.at,
                ok: end.ok,
                error: end.error.clone(),
                conversation: r.conversation.clone(),
            })
        });
        let newest_start = runs.iter().map(|r| r.started_at).max();
        let approved = approved_hash == Some(hash.as_str());
        // The scheduler keeps a blocked automation's due time to try it again then; it is not
        // when it runs, so it is not told; nor one a manual or start trigger kept from an
        // earlier definition whose reset could not be written.
        let periodic = matches!(
            automation.trigger,
            Trigger::Every { .. } | Trigger::Daily { .. }
        );
        let next_due = schedule
            .and_then(|s| s.next_due)
            .filter(|_| periodic && approved && blocked.is_none());
        Self {
            key: automation.key.clone(),
            approved,
            hash,
            running,
            last,
            next_due,
            blocked,
            skipped: schedule
                .and_then(|s| s.last_skipped)
                .filter(|at| newest_start.is_none_or(|started| started < *at)),
        }
    }
}

/// The run of an automation that is going on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AutomationRunning {
    /// When it started.
    pub started_at: Timestamp,
    /// The run's conversation, which a `conversation:` link opens read only.
    pub conversation: ConversationId,
}

/// The last run of an automation that ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AutomationLastRun {
    /// When it started.
    pub started_at: Timestamp,
    /// When it ended.
    pub ended_at: Timestamp,
    /// Whether it gave an output.
    pub ok: bool,
    /// Why it failed, for the person (`Stopped`, [`CLOSED_DURING_RUN`]); absent when `ok`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
    /// The run's conversation.
    pub conversation: ConversationId,
}

/// Why an automation is not run at all now; the scheduler tries again at the next due time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AutomationBlocked {
    /// Which rule holds it back.
    pub reason: AutomationBlockedReason,
    /// What the reason is about, for the panel's sentence: the agent's name, the provider's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
}

/// The rules that hold an automation back (wiki: Automated notes › Triggers and the schedule).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AutomationBlockedReason {
    /// The workspace has no folder, or it is gone.
    NoFolder,
    /// The plugin is not added to the workspace, or failed.
    PluginUnavailable,
    /// The plugin's grant lacks `capability:automation`.
    NoCapability,
    /// The agent is not in the workspace.
    UnknownAgent,
    /// The provider is not configured.
    ProviderNotConfigured,
}
