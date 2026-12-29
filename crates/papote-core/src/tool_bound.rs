//! The bound on a conversation's tools that outlives a turn (wiki: Agent protocol › Calling
//! another agent): a conversation that `papote.call_agent` prepared or started, or that a
//! handoff moved to another agent, is offered only the tools the agent that did it had then.
//!
//! What it had is recorded when the bound is set ([`BoundAgent::tools`]), never read again from
//! the agent files: a file edited or deleted later neither widens nor empties the bound.

use crate::agent_file::ToolFilter;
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

/// An agent whose tools bound a conversation's for good
/// ([`crate::conversation::Conversation::tool_bound`]).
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
