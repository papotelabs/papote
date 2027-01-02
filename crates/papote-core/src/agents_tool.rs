//! `papote.list_agents`: the agents of the conversation's workspace, as Settings › Agents lists
//! them: Papote's own, the workspace's `.papote/agents/*.md` and those its added plugins lend
//! (the Mockups plugin's `mockups.designer`…). Read-only, no card. The list tells the model
//! which agent fits a task, for `papote.call_agent` ([`crate::call_agent`]).

use crate::agent_file::{AgentEntry, AgentModel, AgentOrigin};
use serde_json::{Map, Value, json};

/// Dotted name of the tool.
pub const LIST_AGENTS: &str = "papote.list_agents";

/// Description of `papote.list_agents`.
pub const LIST_AGENTS_DESCRIPTION: &str = "The agents of this workspace: Papote's own (the \
Assistant, the agent writer), the workspace's own (.papote/agents/*.md) and those its plugins \
lend (named <plugin>.<name>). Each \
with its name, description (when to use it), where it comes from, its file, model, effort, \
tools, icon and color when its file sets them, `current` on the one running this conversation, and `problem` on \
a file that does not load. Call it before a task: when an agent fits the task better than you, \
give it the task with papote__call_agent.";

/// The `inputSchema`: no parameters.
pub fn list_agents_schema() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

/// Checks a call: it takes no parameters.
pub fn parse_list(input: &Value) -> Result<(), String> {
    crate::housekeeping::no_params(input, "papote.list_agents")
}

/// The result: a JSON list, one object per agent, in Settings › Agents' order. `current` names
/// the agent running the conversation. What only Settings needs (ignored front-matter keys,
/// unmapped tool names) is left out.
pub fn listed(agents: &[AgentEntry], current: &str) -> String {
    let rows: Vec<Value> = agents.iter().map(|a| row(a, current)).collect();
    serde_json::to_string_pretty(&rows).unwrap_or_default()
}

fn row(a: &AgentEntry, current: &str) -> Value {
    let mut o = Map::new();
    o.insert("name".into(), a.name.clone().into());
    o.insert("description".into(), a.description.clone().into());
    let from = match &a.origin {
        AgentOrigin::Papote => "papote".to_owned(),
        AgentOrigin::Workspace => "workspace".to_owned(),
        AgentOrigin::Plugin { plugin } => format!("plugin {plugin}"),
    };
    o.insert("from".into(), from.into());
    if let Some(path) = &a.path {
        o.insert("file".into(), path.clone().into());
    }
    if let Some(model) = &a.model {
        let model = match model {
            AgentModel::Tier { tier } => format!("tier {}", word(tier)),
            AgentModel::Exact { provider, model } => format!("{provider}/{model}"),
        };
        o.insert("model".into(), model.into());
    }
    if let Some(effort) = &a.effort {
        o.insert("effort".into(), word(effort).into());
    }
    if let Some(tools) = &a.tools {
        o.insert("tools".into(), json!(tools));
    }
    if !a.disallowed_tools.is_empty() {
        o.insert("disallowedTools".into(), json!(a.disallowed_tools));
    }
    if let Some(icon) = &a.icon {
        o.insert("icon".into(), icon.clone().into());
    }
    if let Some(color) = &a.color {
        o.insert("color".into(), word(color).into());
    }
    if a.name == current && a.loaded() {
        o.insert("current".into(), true.into());
    }
    if let Some(problem) = &a.problem {
        o.insert("problem".into(), problem.message.clone().into());
    }
    Value::Object(o)
}

/// A unit enum's serialized word (`best`, `high`), as agent files write it.
fn word(value: &impl serde::Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(s)) => s,
        _ => "?".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_file::{AgentProblem, Tier};

    fn entry(name: &str, origin: AgentOrigin) -> AgentEntry {
        AgentEntry {
            name: name.into(),
            description: format!("{name}'s job."),
            origin,
            path: None,
            model: None,
            effort: None,
            tools: None,
            disallowed_tools: Vec::new(),
            upfront_tools: None,
            ignored_model: None,
            ignored: vec!["color".into()],
            unmapped_tools: Vec::new(),
            icon: None,
            color: None,
            ignored_values: Vec::new(),
            problem: None,
            override_path: None,
            override_problem: None,
        }
    }

    #[test]
    fn takes_no_parameters() {
        assert!(parse_list(&json!({})).is_ok());
        assert!(parse_list(&json!({ "x": 1 })).is_err());
    }

    #[test]
    fn lists_origin_file_model_current_and_problem() {
        let assistant = entry("assistant", AgentOrigin::Papote);
        let mut designer = entry(
            "mockups.designer",
            AgentOrigin::Plugin {
                plugin: "mockups".into(),
            },
        );
        designer.path = Some("agents/designer.md".into());
        designer.model = Some(AgentModel::Tier { tier: Tier::Best });
        designer.tools = Some(vec!["mockups.*".into()]);
        designer.icon = Some("palette".into());
        designer.color = Some(crate::agent_file::AgentColor::Iris);
        let mut broken = entry("broken", AgentOrigin::Workspace);
        broken.problem = Some(AgentProblem::file("No front matter."));

        let text = listed(&[assistant, designer, broken], "assistant");
        let rows: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert_eq!(rows[0]["from"], "papote");
        assert_eq!(rows[0]["current"], true);
        assert_eq!(rows[1]["from"], "plugin mockups");
        assert_eq!(rows[1]["file"], "agents/designer.md");
        assert_eq!(rows[1]["model"], "tier best");
        assert_eq!(rows[1]["tools"], json!(["mockups.*"]));
        assert!(rows[1].get("current").is_none());
        assert_eq!(
            (&rows[1]["icon"], &rows[1]["color"]),
            (&json!("palette"), &json!("iris"))
        );
        assert!(rows[0].get("icon").is_none() && rows[0].get("color").is_none());
        assert_eq!(rows[2]["problem"], "No front matter.");
        assert!(
            rows[2].get("ignored").is_none(),
            "Settings-only fields left out"
        );
    }
}
