//! The seam between the scheduler and the unattended run (wiki: Automated notes › A run):
//! [`RunLauncher`], which the engine's unattended turn implements (slice 1d) and the
//! scheduler calls for each run it gives a place to; and [`RunFacts`], what the scheduler
//! found of the place an automation would run in, which tells why one cannot run at all.

use super::{Automation, AutomationBlocked, AutomationBlockedReason, AutomationRef};
use crate::ids::{ConversationId, RunId};
use async_trait::async_trait;
use std::collections::BTreeSet;

/// The run a launcher opened: its turn and the hidden conversation it runs in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedRun {
    /// The run's id: the turn's.
    pub run: RunId,
    /// The hidden conversation.
    pub conversation: ConversationId,
}

/// How a run ended, as its launcher saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    /// It gave an output: the text of its last assistant message, for the plugin to write.
    Done {
        /// The output, Markdown.
        text: String,
    },
    /// It gave none.
    Failed {
        /// Why, for the person (`Stopped`, `Turn cap reached: 100 of 100 steps`).
        error: String,
    },
}

/// Where a launcher tells that its run is open. The scheduler's: it records the run as
/// started and tells the plugin.
#[async_trait]
pub trait RunOpened: Send + Sync {
    /// Records `run` as started now. `false` when it could not be (the automation already
    /// has a run going, the store failed): the launcher then disposes of the conversation
    /// and returns without calling a model.
    async fn opened(&self, run: OpenedRun) -> bool;
}

/// What runs an automation once, unattended. The engine's unattended turn implements it
/// (slice 1d); the scheduler is its only caller and owns the rest: the places, the store's
/// record of the run, `automation.finished` to the plugin, the purge and
/// `automation.changed`.
#[async_trait]
pub trait RunLauncher: Send + Sync {
    /// Runs `automation` once and returns when the run has ended, however it ended.
    ///
    /// The contract:
    /// - it makes the hidden conversation and the turn's id, then calls `opened` **once**,
    ///   before any model call; when that answers `false` it runs nothing and returns
    ///   [`RunOutcome::Failed`];
    /// - a failure the person should see (monthly budget reached, a cap, the provider's
    ///   error, `Stopped`) comes **after** `opened`, as [`RunOutcome::Failed`]: only an opened
    ///   run is recorded and shown. One returned without `opened` is logged, and told to a
    ///   waiting **Run now**;
    /// - it never waits for the person: what would ask is refused;
    /// - it records nothing in the automations' store and sends the plugin nothing.
    async fn launch(
        &self,
        at: &AutomationRef,
        automation: &Automation,
        opened: &dyn RunOpened,
    ) -> RunOutcome;
}

/// No unattended run in this build: every launch fails unopened.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoRunLauncher;

#[async_trait]
impl RunLauncher for NoRunLauncher {
    async fn launch(&self, _: &AutomationRef, _: &Automation, _: &dyn RunOpened) -> RunOutcome {
        RunOutcome::Failed {
            error: "this Papote cannot run automations yet".to_owned(),
        }
    }
}

/// What the scheduler found of where the automations of one plugin in one workspace would
/// run: the rules that hold a run back, as facts (wiki: Automated notes › Triggers and the
/// schedule, "Not run at all").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunFacts {
    /// Whether the workspace has a folder, and it is there.
    pub folder: bool,
    /// Whether the plugin is added to the workspace and has not failed.
    pub plugin: bool,
    /// Whether the plugin's recorded grant holds `capability:automation`.
    pub capability: bool,
    /// The agents loaded in the workspace; `None` when they cannot be read, which holds no
    /// automation back.
    pub agents: Option<BTreeSet<String>>,
    /// The ids of the providers configured.
    pub providers: BTreeSet<String>,
}

impl RunFacts {
    /// Why `automation` cannot run at all now, the first rule that holds in the wiki's
    /// order; `None`: it can. An automation that names no provider runs on the default one,
    /// so it needs any.
    pub fn blocked(&self, automation: &Automation) -> Option<AutomationBlocked> {
        let because = |reason, name: Option<&str>| {
            Some(AutomationBlocked {
                reason,
                name: name.map(str::to_owned),
            })
        };
        if !self.folder {
            return because(AutomationBlockedReason::NoFolder, None);
        }
        if !self.plugin {
            return because(AutomationBlockedReason::PluginUnavailable, None);
        }
        if !self.capability {
            return because(AutomationBlockedReason::NoCapability, None);
        }
        let agent = &automation.agent;
        if self.agents.as_ref().is_some_and(|all| !all.contains(agent)) {
            return because(AutomationBlockedReason::UnknownAgent, Some(agent.as_str()));
        }
        let provider = automation.provider.as_deref();
        let configured = match provider {
            Some(id) => self.providers.contains(id),
            None => !self.providers.is_empty(),
        };
        if !configured {
            return because(AutomationBlockedReason::ProviderNotConfigured, provider);
        }
        None
    }
}

impl std::fmt::Display for AutomationBlocked {
    /// The reason in words, for the answer to a **Run now** that cannot run.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = self.name.as_deref();
        match (self.reason, name) {
            (AutomationBlockedReason::NoFolder, _) => {
                f.write_str("the workspace has no folder, or it is gone")
            }
            (AutomationBlockedReason::PluginUnavailable, _) => {
                f.write_str("the plugin is not added to this workspace, or it failed")
            }
            (AutomationBlockedReason::NoCapability, _) => {
                f.write_str("the plugin may not run agents: grant it capability:automation")
            }
            (AutomationBlockedReason::UnknownAgent, Some(agent)) => {
                write!(f, "the agent {agent} is not in this workspace")
            }
            (AutomationBlockedReason::UnknownAgent, None) => {
                f.write_str("the agent is not in this workspace")
            }
            (AutomationBlockedReason::ProviderNotConfigured, Some(provider)) => {
                write!(f, "the provider {provider} is not configured")
            }
            (AutomationBlockedReason::ProviderNotConfigured, None) => {
                f.write_str("no provider is configured")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::Trigger;

    fn automation(provider: Option<&str>) -> Automation {
        Automation {
            key: "p1".into(),
            title: "Markets".into(),
            prompt: "Recap the news".into(),
            agent: "assistant".into(),
            provider: provider.map(str::to_owned),
            model: None,
            effort: None,
            trigger: Trigger::Manual,
            max_output_kb: None,
        }
    }

    fn all_good() -> RunFacts {
        RunFacts {
            folder: true,
            plugin: true,
            capability: true,
            agents: Some(BTreeSet::from(["assistant".to_owned()])),
            providers: BTreeSet::from(["anthropic".to_owned()]),
        }
    }

    #[test]
    fn each_rule_holds_a_run_back_in_the_wikis_order() {
        use AutomationBlockedReason::*;
        let reason = |facts: &RunFacts, provider: Option<&str>| {
            let blocked = facts.blocked(&automation(provider));
            blocked.map(|b| (b.reason, b.name))
        };
        let mut facts = all_good();
        assert_eq!(reason(&facts, None), None);
        assert_eq!(reason(&facts, Some("anthropic")), None);

        // The last rule first, then each earlier one hides those after it.
        assert_eq!(
            reason(&facts, Some("openai")),
            Some((ProviderNotConfigured, Some("openai".to_owned())))
        );
        facts.providers.clear();
        assert_eq!(reason(&facts, None), Some((ProviderNotConfigured, None)));
        facts.agents = Some(BTreeSet::new());
        assert_eq!(
            reason(&facts, None),
            Some((UnknownAgent, Some("assistant".to_owned())))
        );
        facts.capability = false;
        assert_eq!(reason(&facts, None), Some((NoCapability, None)));
        facts.plugin = false;
        assert_eq!(reason(&facts, None), Some((PluginUnavailable, None)));
        facts.folder = false;
        assert_eq!(reason(&facts, None), Some((NoFolder, None)));

        // Agents that cannot be read hold nothing back.
        let unread = RunFacts {
            agents: None,
            ..all_good()
        };
        assert_eq!(reason(&unread, None), None);
    }

    #[test]
    fn a_reason_reads_as_a_sentence() {
        let facts = RunFacts {
            agents: Some(BTreeSet::new()),
            ..all_good()
        };
        let blocked = facts.blocked(&automation(None)).map(|b| b.to_string());
        assert_eq!(
            blocked.as_deref(),
            Some("the agent assistant is not in this workspace")
        );
    }
}
