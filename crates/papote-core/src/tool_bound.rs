//! The bound on a conversation's tools that outlives a turn (wiki: Agent protocol › Calling
//! another agent): a conversation that `papote.call_agent` prepared or started, or that a
//! handoff moved to another agent, is offered only the tools the agent that did it had then.
//!
//! What it had is recorded when the bound is set ([`BoundAgent::tools`]), never read again from
//! the agent files: a file edited or deleted later neither widens nor empties the bound.
//!
//! **A prepared task the person sends** (mode `new`) is theirs: the person's own send of its
//! first message lifts the bound recorded at preparation, whole, in the commit that saves that
//! message ([`lift_on_send`]), so the conversation has its own agent's tools. Until then its
//! Tools list shows it unbound ([`awaits_the_persons_send`]). Sent first by anything else (an
//! agent's `papote.send_message`), it stays bounded for good.

use crate::agent_file::ToolFilter;
use crate::conversation::Conversation;
use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

/// One layer of tool lists, as an agent file writes them: a tool passes when `tools` lets it
/// through (absent: every tool) and `disallowedTools` does not name it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BoundTools {
    /// Names and globs allowed (`git.*`); absent: every tool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tools: Option<Vec<String>>,
    /// Names and globs refused, whatever `tools` says.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub disallowed_tools: Vec<String>,
}

impl BoundTools {
    /// The layer as a filter, which a conversation's own changes are put on as on any layer.
    pub fn filter(&self) -> ToolFilter {
        ToolFilter::new(self.tools.clone(), self.disallowed_tools.clone())
    }

    /// Whether it lets every tool through, so bounds nothing.
    pub fn is_open(&self) -> bool {
        self.tools.is_none() && self.disallowed_tools.is_empty()
    }
}

/// An agent whose tools bound a conversation's
/// ([`crate::conversation::Conversation::tool_bound`]): for good, but for a task prepared with
/// `new` that the person sends themselves ([`lift_on_send`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BoundAgent {
    /// The agent that set the bound (`rust.writer`): the one that prepared or started the
    /// conversation, or that a handoff left.
    pub agent: String,
    /// The tools it had when the bound was set, as layers that all must let a tool through:
    /// its own file's lists and those of every agent bounding it then (its callers, the agents
    /// it was handed over from, its own conversation's bound). Absent on a row written before
    /// they were recorded: the agent's file is read at each turn instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tools: Option<Vec<BoundTools>>,
}

impl BoundAgent {
    /// `agent`, bounded by `filter` (the tools a run of it could be offered then).
    pub fn recorded(agent: impl Into<String>, filter: &ToolFilter) -> Self {
        let mut layers: Vec<BoundTools> = Vec::new();
        for layer in filter.bound_layers() {
            if !layer.is_open() && !layers.contains(&layer) {
                layers.push(layer);
            }
        }
        BoundAgent {
            agent: agent.into(),
            tools: Some(layers),
        }
    }
}

/// A row may hold a bare agent name: written before the tools were recorded.
impl<'de> Deserialize<'de> for BoundAgent {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Full {
            agent: String,
            #[serde(default)]
            tools: Option<Vec<BoundTools>>,
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Wire {
            Name(String),
            Full(Full),
        }
        Ok(match Wire::deserialize(d)? {
            Wire::Name(agent) => BoundAgent { agent, tools: None },
            Wire::Full(f) => BoundAgent {
                agent: f.agent,
                tools: f.tools,
            },
        })
    }
}

/// Adds each of `agents` to `bound` that it does not hold yet, keeping the order.
pub fn bind_to(bound: &mut Vec<BoundAgent>, agents: impl IntoIterator<Item = BoundAgent>) {
    for agent in agents {
        if !bound.contains(&agent) {
            bound.push(agent);
        }
    }
}

/// Who sends a message that starts a turn. Only [`SentBy::Person`] may lift a bound
/// ([`lift_on_send`]); every other sender leaves it, so a path that is not the person's says so
/// and cannot widen a conversation's tools by saying nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SentBy {
    /// The person, from the composer (`conversation.send`, `prepared.start`).
    Person,
    /// An agent: `papote.send_message`, or `papote.call_agent` in mode `start`.
    Agent,
    /// Papote itself: a notice to a parent, an automation's prompt, a plugin's start after the
    /// person's go-ahead, a teacher's first message, a turn that only reads the messages left
    /// queued (whoever sent them).
    Papote,
}

/// Whether `conv` is a task an agent prepared (`papote.call_agent` in mode `new`) that waits
/// for the person to send it: prepared, not started, holding no message yet. Its recorded bound
/// does not apply to it then (the person's send lifts it, [`lift_on_send`]); once any message is
/// saved this is `false` for good, as no path removes a conversation's last read message.
pub fn awaits_the_persons_send(conv: &Conversation) -> bool {
    conv.message_count == 0 && conv.prepared_by.as_ref().is_some_and(|by| !by.started)
}

/// Clears `conv`'s bound when `by` is the person sending the task an agent prepared there
/// ([`awaits_the_persons_send`]), the caller's inherited layers included: the conversation then
/// has its own agent's tools. To be called on the record saved with that first message, so a
/// failed save leaves it bound. Any other sender, or a later message, leaves the bound as it is.
pub fn lift_on_send(conv: &mut Conversation, by: SentBy) {
    if by == SentBy::Person && awaits_the_persons_send(conv) {
        conv.tool_bound.clear();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_row_with_a_bare_name_reads_as_unrecorded_and_a_full_one_round_trips() {
        let old: Vec<BoundAgent> = serde_json::from_value(json!(["narrow"])).unwrap();
        assert_eq!(
            old,
            vec![BoundAgent {
                agent: "narrow".into(),
                tools: None
            }]
        );
        let filter = ToolFilter::new(Some(vec!["files.*".into()]), vec!["files.write".into()])
            .within(ToolFilter::new(None, vec!["git.push".into()]));
        let bound = BoundAgent::recorded("narrow", &filter);
        let wire = serde_json::to_value(&bound).unwrap();
        assert_eq!(
            wire,
            json!({ "agent": "narrow", "tools": [
                { "tools": ["files.*"], "disallowedTools": ["files.write"] },
                { "disallowedTools": ["git.push"] },
            ] })
        );
        let back: BoundAgent = serde_json::from_value(wire).unwrap();
        assert_eq!(back, bound);
    }

    #[test]
    fn the_recorded_layers_bound_as_the_filter_did() {
        let filter = ToolFilter::new(Some(vec!["files.*".into(), "git.*".into()]), Vec::new())
            .with_changes(Vec::new(), vec!["git.push".into()])
            .within(ToolFilter::new(None, vec!["files.write".into()]));
        let bound = BoundAgent::recorded("a", &filter);
        let layers = bound.tools.unwrap();
        let passes = |name: &str| layers.iter().all(|l| l.filter().allows(name));
        assert!(passes("files.read") && passes("git.status"));
        // The person's removal and the outer layer's deny both hold.
        assert!(!passes("git.push") && !passes("files.write"));
        assert!(!passes("docker.run"));
    }
}
