//! The bounds on what a turn's agent is offered beyond its own file (wiki: Agent protocol ›
//! Calling another agent): the agents its turn was handed over from, and the bound its
//! conversation records ([`Conversation::tool_bound`]: the agent that prepared or started it,
//! each agent a handoff left), with the tools each had then. The bound holds for good, except
//! on a task prepared with `new` that the person sends: their first send clears it
//! ([`crate::tool_bound::lift_on_send`]) before any turn reads it here.

use super::agents::RunAgent;
use super::{Engine, EngineError};
use crate::conversation::{Conversation, Turn};
use crate::ids::WorkspaceSlug;
use crate::tool_bound::BoundTools;

impl Engine {
    /// What `turn` runs with when its agent is `agent`: [`Engine::run_agent`], its tools
    /// bounded by the conversation's recorded bound ([`Engine::conversation_agent`]) on every
    /// turn, and by those of each agent the turn was handed over from
    /// ([`Turn::handed_from`]), so a handoff never widens the caller's tools. Those agents are
    /// read from their files as they are now (the conversation's recorded bound holds what they
    /// had at the handoff, so an edit never widens it): one no longer loaded leaves only the
    /// always-present tools, and the agent is told why.
    pub(super) async fn turn_agent(
        &self,
        slug: Option<&WorkspaceSlug>,
        conv: &Conversation,
        turn: &Turn,
        agent: &str,
    ) -> Result<RunAgent, EngineError> {
        let mut own = self.conversation_agent(slug, conv, agent).await?;
        for from in &turn.handed_from {
            let why = "this turn was handed over from it";
            self.bound_by_file(slug, &mut own, from, why).await?;
        }
        Ok(own)
    }

    /// What a run of `agent` in `conv` takes, outside a turn's handoffs: [`Engine::run_agent`]
    /// within the bound the conversation records ([`Conversation::tool_bound`]), each layer
    /// taking the conversation's own changes as a handoff's does. A bound written before the
    /// tools were recorded reads the agent's file now, as it did then.
    pub(super) async fn conversation_agent(
        &self,
        slug: Option<&WorkspaceSlug>,
        conv: &Conversation,
        agent: &str,
    ) -> Result<RunAgent, EngineError> {
        let mut own = self.run_agent(slug, agent).await?;
        for bound in &conv.tool_bound {
            match &bound.tools {
                Some(layers) => own.handed.extend(layers.iter().map(BoundTools::filter)),
                None => {
                    let why = "it bounds this conversation's tools";
                    self.bound_by_file(slug, &mut own, &bound.agent, why)
                        .await?;
                }
            }
        }
        Ok(own)
    }

    /// Bounds `own` by the file of agent `from` as it is now. When it no longer loads, only the
    /// always-present tools are left, and `own`'s instructions say so and why (`why`): the
    /// agent then tells the person rather than fail without a reason.
    async fn bound_by_file(
        &self,
        slug: Option<&WorkspaceSlug>,
        own: &mut RunAgent,
        from: &str,
        why: &str,
    ) -> Result<(), EngineError> {
        let bound = self.run_agent(slug, from).await?;
        if bound.source.is_none() {
            let note = format!(
                "The agent `{from}` ({why}) is no longer found or no longer loads, so you have \
                 only papote__ask, papote__confirm and papote__notify here. Tell the person: a \
                 new conversation has the tools of its own agent."
            );
            own.instructions = Some(match own.instructions.take() {
                Some(text) => format!("{text}\n\n{note}"),
                None => note,
            });
        }
        own.handed.push(bound.own);
        Ok(())
    }
}
