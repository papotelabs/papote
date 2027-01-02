//! Which of an agent's tools have their definitions sent at the start of a request, the
//! others deferred: named there, loaded by the model when it needs one (Claude Code's tool
//! search). It only moves where a definition is read: what is offered, permitted and judged is
//! [`super::ToolFilter`]'s and the gates', whatever this says.
//!
//! An agent file that leaves out `upfrontTools` has every tool upfront, as before the key
//! existed: an agent with a short fixed list keeps it whole. One that writes it has upfront the
//! tools it names (globs as in `tools`) and the tools their plugin marks essential
//! (`"tools": {"read": {"upfront": true}}` in its `plugin.json`, [`crate::plugin::Manifest`]);
//! every other tool it is offered is deferred: the core's not named, an MCP link's (no mark).

use super::filter::glob;
use crate::provider::ToolSpec;
use crate::tools::dotted_name;

/// Whether the tool of dotted name `name` is sent upfront to an agent whose file's
/// `upfrontTools` is `listed`, `marked` saying whether its plugin marks it so.
pub fn upfront(listed: Option<&[String]>, name: &str, marked: bool) -> bool {
    match listed {
        None => true,
        Some(list) => marked || list.iter().any(|pattern| glob(pattern, name)),
    }
}

/// `tools` with each one's [`ToolSpec::deferred`] set for an agent whose `upfrontTools` is
/// `listed`: `marked` answers for a dotted name whether its plugin marks it upfront. With no
/// list, every tool is left as it is (upfront).
pub fn mark_deferred(
    tools: Vec<ToolSpec>,
    listed: Option<&[String]>,
    marked: impl Fn(&str) -> bool,
) -> Vec<ToolSpec> {
    if listed.is_none() {
        return tools;
    }
    tools
        .into_iter()
        .map(|tool| {
            let name = dotted_name(&tool.name);
            let sent = upfront(listed, &name, marked(&name));
            tool.with_deferred(!sent)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tool(wire: &str) -> ToolSpec {
        ToolSpec::new(wire, "", json!({ "type": "object" }))
    }

    fn deferred(tools: &[ToolSpec]) -> Vec<&str> {
        tools
            .iter()
            .filter(|t| t.deferred)
            .map(|t| t.name.as_str())
            .collect()
    }

    #[test]
    fn no_list_is_every_tool_upfront_marked_or_not() {
        assert!(upfront(None, "git.push", false));
        assert!(upfront(None, "acme.search", true));
        let tools = vec![tool("papote__ask"), tool("git__push"), tool("acme__search")];
        let marked = mark_deferred(tools.clone(), None, |_| false);
        assert_eq!(marked, tools, "unchanged");
    }

    #[test]
    fn a_list_keeps_upfront_what_it_names_or_globs_and_what_a_plugin_marks() {
        let list = vec!["papote.ask".to_owned(), "git.st*".to_owned()];
        let tools = vec![
            tool("papote__ask"),
            tool("papote__confirm"),
            tool("git__status"),
            tool("git__push"),
            tool("files__read"),
            tool("files__write"),
            // An MCP link's tool: no plugin marks it.
            tool("acme__search"),
        ];
        let marked = |name: &str| name == "files.read";
        let out = mark_deferred(tools, Some(&list), marked);
        assert_eq!(
            deferred(&out),
            [
                "papote__confirm",
                "git__push",
                "files__write",
                "acme__search"
            ]
        );
        assert_eq!(out.len(), 7, "every tool is still offered");
    }

    fn parsed(upfront: &str) -> Result<super::super::ParsedAgent, super::super::AgentProblem> {
        super::super::parse(&format!(
            "---\nname: a\ndescription: d\n{upfront}\n---\nBody."
        ))
    }

    #[test]
    fn the_front_matter_reads_upfront_tools_as_it_reads_tools() {
        assert_eq!(
            parsed("").unwrap().upfront_tools,
            None,
            "absent: every tool"
        );
        assert_eq!(parsed("upfrontTools:").unwrap().upfront_tools, None);
        let list = parsed("upfrontTools: [papote.ask, git.*, Read]").unwrap();
        assert_eq!(
            list.upfront_tools.as_deref(),
            Some(&["papote.ask", "git.*", "files.read"].map(String::from)[..]),
            "globs kept, Claude Code's names mapped"
        );
        assert!(list.ignored.is_empty(), "a known key");
        let text = parsed("upfrontTools: papote.ask, NotebookEdit").unwrap();
        assert_eq!(text.upfront_tools, Some(vec!["papote.ask".to_owned()]));
        assert_eq!(text.unmapped_tools, ["NotebookEdit"]);
        for bad in [
            "upfrontTools: 3",
            "upfrontTools: [1]",
            "upfrontTools: {a: b}",
        ] {
            let problem = parsed(bad).unwrap_err();
            assert_eq!(problem.field.as_deref(), Some("upfrontTools"), "{bad}");
        }
    }

    #[test]
    fn an_override_sets_the_assistants_upfront_tools_or_leaves_every_tool_upfront() {
        use super::super::{AgentText, assemble_with, assistant_entry};
        assert!(
            assistant_entry().upfront_tools.is_some(),
            "the shipped file names them"
        );
        let over = |front: &str| {
            let file = AgentText {
                path: format!("{}/assistant.md", super::super::OVERRIDES_DIR),
                text: Ok(format!("---\ndescription: Mine.\n{front}---\nMine.")),
            };
            let agents = assemble_with(Vec::new(), Default::default(), vec![file]);
            agents[0].entry.upfront_tools.clone()
        };
        // Like `tools`: an override replaces the list, and one that leaves it out has none.
        assert_eq!(over(""), None);
        assert_eq!(
            over("upfrontTools: [files.read]\n"),
            Some(vec!["files.read".to_owned()])
        );
    }

    #[test]
    fn an_empty_list_defers_all_but_the_marked_ones() {
        let out = mark_deferred(
            vec![tool("papote__ask"), tool("files__read")],
            Some(&[]),
            |name| name == "files.read",
        );
        assert_eq!(deferred(&out), ["papote__ask"]);
    }
}
