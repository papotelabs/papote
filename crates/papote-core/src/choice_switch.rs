//! What of a PAME change a running turn takes ("hot switch"), and what waits for the
//! conversation's next turn.
//!
//! - The approval level is always taken: every gate of the turn reads the conversation's latest
//!   level, from its next decision on (not a card already shown).
//! - The model and the effort are taken from the turn's next model call, on Papote's own loop,
//!   when the agent and the provider stay the same: the history is sent whole at every step.
//! - A change of provider or of agent waits for the next turn, and so do the model and the
//!   effort that come with it: the turn's tool loop stays with one provider and one agent.
//! - On an outside agent (Claude Code, Codex, Gemini CLI) the model and the effort wait too:
//!   the agent runs the turn in its own session, started with them.

use crate::choice::Choice;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One of the PAME fields a change can leave to the next turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ChoiceField {
    /// The agent.
    Agent,
    /// The provider.
    Provider,
    /// The model.
    Model,
    /// The effort.
    Effort,
}

/// Whether a turn running on `running` takes `next`'s model and effort at its next model call:
/// same agent, same provider, on Papote's own loop (`running_outside`: the provider is an
/// outside agent, or is not configured).
pub fn takes_now(running: &Choice, next: &Choice, running_outside: bool) -> bool {
    !running_outside && running.agent == next.agent && running.provider == next.provider
}

/// The fields of `next` that differ from `running` and that the turn running on `running` keeps
/// until the conversation's next turn ([`takes_now`]); empty when it takes them all.
pub fn waits_for_next_turn(
    running: &Choice,
    next: &Choice,
    running_outside: bool,
) -> Vec<ChoiceField> {
    if takes_now(running, next, running_outside) {
        return Vec::new();
    }
    [
        (ChoiceField::Agent, running.agent != next.agent),
        (ChoiceField::Provider, running.provider != next.provider),
        (ChoiceField::Model, running.model != next.model),
        (ChoiceField::Effort, running.effort != next.effort),
    ]
    .into_iter()
    .filter_map(|(field, changed)| changed.then_some(field))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::choice::Effort;

    fn choice(agent: &str, provider: &str, model: &str, effort: Option<Effort>) -> Choice {
        Choice {
            agent: agent.into(),
            provider: provider.into(),
            model: model.into(),
            effort,
            approval_mode: Default::default(),
            model_chosen: false,
            effort_chosen: false,
        }
    }

    #[test]
    fn a_model_or_effort_change_on_papotes_loop_is_taken_now() {
        let running = choice("assistant", "anthropic", "a", None);
        let next = choice("assistant", "anthropic", "b", Some(Effort::High));
        assert!(takes_now(&running, &next, false));
        assert!(waits_for_next_turn(&running, &next, false).is_empty());
    }

    #[test]
    fn a_provider_or_agent_change_waits_with_what_came_with_it() {
        let running = choice("assistant", "anthropic", "a", None);
        let other = choice("assistant", "openai", "b", None);
        assert_eq!(
            waits_for_next_turn(&running, &other, false),
            [ChoiceField::Provider, ChoiceField::Model]
        );
        let agent = choice("writer", "anthropic", "a", Some(Effort::Low));
        assert_eq!(
            waits_for_next_turn(&running, &agent, false),
            [ChoiceField::Agent, ChoiceField::Effort]
        );
    }

    #[test]
    fn an_outside_agent_keeps_its_model_and_effort_until_the_next_turn() {
        let running = choice("assistant", "claude-code", "a", None);
        let next = choice("assistant", "claude-code", "b", Some(Effort::High));
        assert!(!takes_now(&running, &next, true));
        assert_eq!(
            waits_for_next_turn(&running, &next, true),
            [ChoiceField::Model, ChoiceField::Effort]
        );
        // The level alone changed: nothing waits.
        assert!(waits_for_next_turn(&running, &running, true).is_empty());
    }
}
