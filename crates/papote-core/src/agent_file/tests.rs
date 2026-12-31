use super::*;
use std::collections::BTreeMap;

fn text(path: &str, body: &str) -> AgentText {
    AgentText {
        path: path.to_owned(),
        text: Ok(body.to_owned()),
    }
}

const GIT_ENGINEER: &str = "---
name: engineer
description: Reviews changes and writes commit messages.
model: balanced
effort: medium
tools: [git.*, files.read, files.search, papote.ask]
disallowedTools: [git.push]
---
You are a careful Git engineer.
";

const CLAUDE_REVIEWER: &str = "---\r
name: reviewer\r
description: Reviews code for bugs and style.\r
model: sonnet\r
tools: Read, Grep, Glob, NotebookEdit\r
color: blue\r
permissionMode: plan\r
---\r
Review the code the person points at.\r
";

#[test]
fn reads_the_wiki_example() {
    let a = parse(GIT_ENGINEER).unwrap();
    assert_eq!(a.name, "engineer");
    assert_eq!(
        a.model,
        Some(AgentModel::Tier {
            tier: Tier::Balanced
        })
    );
    assert_eq!(a.effort, Some(Effort::Medium));
    assert_eq!(
        a.tools.as_deref(),
        Some(&["git.*", "files.read", "files.search", "papote.ask"].map(String::from)[..])
    );
    assert_eq!(a.disallowed_tools, vec!["git.push".to_owned()]);
    assert_eq!(a.body, "You are a careful Git engineer.");
    assert!(a.ignored.is_empty() && a.unmapped_tools.is_empty());
}

#[test]
fn maps_a_claude_code_file_and_warns_of_the_rest() {
    let a = parse(CLAUDE_REVIEWER).unwrap();
    assert_eq!(
        a.model,
        Some(AgentModel::Tier {
            tier: Tier::Balanced
        })
    );
    assert_eq!(
        a.tools,
        Some(vec!["files.read".to_owned(), "files.search".to_owned()])
    );
    assert_eq!(a.ignored, vec!["permissionMode".to_owned()]);
    // Claude Code's own `color` is not one of Papote's: dropped with a warning, not a problem.
    assert_eq!(a.color, None);
    assert_eq!(a.ignored_values.len(), 1);
    assert_eq!(a.ignored_values[0].field.as_deref(), Some("color"));
    assert_eq!(a.unmapped_tools, vec!["NotebookEdit".to_owned()]);
    assert_eq!(a.body, "Review the code the person points at.");
}

#[test]
fn reads_models() {
    let model = |m: &str| parse(&format!("---\nname: a\ndescription: d\nmodel: {m}\n---\n"));
    assert_eq!(model("inherit").unwrap().model, None);
    assert_eq!(
        model("haiku").unwrap().model,
        Some(AgentModel::Tier { tier: Tier::Fast })
    );
    assert_eq!(
        model("ollama/qwen3:32b").unwrap().model,
        Some(AgentModel::Exact {
            provider: "ollama".into(),
            model: "qwen3:32b".into()
        })
    );
    assert_eq!(model("inherit").unwrap().ignored_model, None);
    // A bare model id loads, ignored with a warning.
    let bare = model("claude-opus-4-6").unwrap();
    assert_eq!(bare.model, None);
    assert_eq!(bare.ignored_model.as_deref(), Some("claude-opus-4-6"));
    // A malformed provider/model still does not.
    assert_eq!(
        model("ollama/").unwrap_err().field.as_deref(),
        Some("model")
    );
}

#[test]
fn a_bare_model_id_is_listed_as_a_warning_on_a_loaded_agent() {
    let agents = assemble(
        vec![text(
            ".papote/agents/r.md",
            "---
name: r
description: d
model: claude-opus-4-6
---
Body
",
        )],
        BTreeMap::new(),
    );
    let entry = &agents[4].entry;
    assert!(entry.loaded());
    assert_eq!(entry.ignored_model.as_deref(), Some("claude-opus-4-6"));
    assert_eq!(entry.file_choice(), FileChoice::default());
    let json = serde_json::to_value(entry).unwrap();
    assert_eq!(json["ignoredModel"], "claude-opus-4-6");
}

#[test]
fn refuses_what_breaks_a_rule() {
    let field = |t: &str| parse(t).unwrap_err().field;
    assert_eq!(field("no header"), None);
    assert_eq!(field("---\nname: a\n"), None, "never closed");
    assert_eq!(field("---\n: [\n---\n"), None, "bad YAML");
    assert_eq!(field("---\ndescription: d\n---\n").as_deref(), Some("name"));
    assert_eq!(field("---\nname: a\n---\n").as_deref(), Some("description"));
    assert_eq!(
        field("---\nname: Big.One\ndescription: d\n---\n").as_deref(),
        Some("name")
    );
    assert_eq!(
        field("---\nname: a\ndescription: d\neffort: huge\n---\n").as_deref(),
        Some("effort")
    );
    assert_eq!(
        field("---\nname: a\ndescription: d\ntools: 3\n---\n").as_deref(),
        Some("tools")
    );
}

#[test]
fn filter_denies_over_allows_and_keeps_the_core_three() {
    let a = parse(GIT_ENGINEER).unwrap();
    let f = ToolFilter::new(a.tools, a.disallowed_tools);
    assert!(f.allows("git.commit"));
    assert!(!f.allows("git.push"));
    assert!(f.allows("files.read"));
    assert!(!f.allows("files.write"));
    assert!(f.allows("papote.confirm") && f.allows("papote.notify"));
    assert!(!f.allows("papote.run_trimmed"));
    let none = ToolFilter::always_present_only();
    assert!(none.allows("papote.ask") && !none.allows("papote.guide"));
    assert!(ToolFilter::default().allows("anything.at_all"));
}

#[test]
fn lists_the_assistant_then_files_then_plugins_and_settles_clashes() {
    let workspace = vec![
        text(".papote/agents/z.md", CLAUDE_REVIEWER),
        text(".papote/agents/a.md", CLAUDE_REVIEWER),
        text(
            ".papote/agents/assistant.md",
            "---\nname: assistant\ndescription: d\n---\n",
        ),
        AgentText {
            path: ".papote/agents/broken.md".into(),
            text: Err("not UTF-8".into()),
        },
    ];
    let mut plugins = BTreeMap::new();
    plugins.insert(
        "git".to_owned(),
        vec![
            text("agents/engineer.md", GIT_ENGINEER),
            text("agents/again.md", GIT_ENGINEER),
        ],
    );
    let agents = assemble(workspace, plugins);
    let rows: Vec<(&str, bool)> = agents
        .iter()
        .map(|a| (a.entry.name.as_str(), a.entry.loaded()))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("assistant", true),
            ("papote.agent-writer", true),
            ("papote.settings", true),
            ("papote.workspace-configurator", true),
            ("reviewer", true),
            ("assistant (.papote/agents/assistant.md)", false),
            ("broken", false),
            ("reviewer (.papote/agents/z.md)", false),
            ("git.engineer", true),
            ("git.engineer (agents/engineer.md)", false),
        ]
    );
    assert_eq!(agents[4].entry.path.as_deref(), Some(".papote/agents/a.md"));
    assert!(
        agents[7]
            .entry
            .problem
            .as_ref()
            .unwrap()
            .message
            .contains("a.md")
    );
    assert_eq!(
        agents[8].entry.origin,
        AgentOrigin::Plugin {
            plugin: "git".into()
        }
    );
    assert_eq!(agents[8].entry.path.as_deref(), Some("agents/again.md"));
    assert_eq!(agents[8].instructions, "You are a careful Git engineer.");
    assert!(agents[9].instructions.is_empty());
}

#[test]
fn a_broken_file_never_lists_a_loaded_agents_name() {
    let workspace = vec![
        AgentText {
            path: ".papote/agents/assistant.md".into(),
            text: Err("not UTF-8".into()),
        },
        text(".papote/agents/X.md", "no header"),
        text(".papote/agents/x.md", "no header"),
        text(".papote/agents/y.md", "---\nname: x\ndescription: d\n---\n"),
    ];
    let names: Vec<String> = assemble(workspace, BTreeMap::new())
        .into_iter()
        .map(|a| a.entry.name)
        .collect();
    assert_eq!(
        names,
        [
            "assistant",
            "papote.agent-writer",
            "papote.settings",
            "papote.workspace-configurator",
            "X",
            "assistant (.papote/agents/assistant.md)",
            "x (.papote/agents/x.md)",
            "x",
        ]
    );
}

#[test]
fn an_override_may_leave_its_name_out() {
    let agents = assemble_with(
        Vec::new(),
        BTreeMap::new(),
        vec![text(
            ".papote/agents/overrides/assistant.md",
            "---\ndescription: Mine.\n---\nBe brief.\n",
        )],
    );
    let a = &agents[0];
    assert_eq!(a.entry.override_problem, None);
    assert_eq!(
        (a.entry.name.as_str(), a.entry.description.as_str()),
        ("assistant", "Mine.")
    );
    assert_eq!(a.instructions, "Be brief.");
}

/// The filter of the one agent `plugin` lends, its file being `body`.
fn lent_filter(plugin: &str, body: &str) -> ToolFilter {
    let mut plugins = BTreeMap::new();
    plugins.insert(plugin.to_owned(), vec![text("agents/a.md", body)]);
    let agents = assemble(Vec::new(), plugins);
    let agent = agents
        .iter()
        .find(|a| a.entry.loaded() && matches!(a.entry.origin, AgentOrigin::Plugin { .. }));
    agent.expect("the lent agent loads").filter()
}

#[test]
fn a_lent_agent_without_tools_has_its_plugins_own_only() {
    let f = lent_filter(
        "docker",
        "---\nname: engineer\ndescription: d\n---\nBuild.\n",
    );
    assert!(f.allows("docker.build"));
    assert!(f.allows("papote.ask"), "always present");
    for other in [
        "files.write",
        "browser.open",
        "papote.run_trimmed",
        "git.push",
    ] {
        assert!(!f.allows(other), "{other}");
    }
    // A workspace's own file without `tools` still has every tool: the person wrote it.
    let mine = assemble(
        vec![text(
            ".papote/agents/w.md",
            "---\nname: w\ndescription: d\n---\nGo.\n",
        )],
        BTreeMap::new(),
    );
    assert!(mine[4].filter().allows("files.write"));
}

#[test]
fn a_lent_agent_has_what_it_names_and_never_a_glob_over_plugins() {
    let f = lent_filter(
        "docker",
        "---\nname: engineer\ndescription: d\ntools: [files.*, Bash, '*', '*.write', 'br*.open']\n---\nBuild.\n",
    );
    assert!(f.allows("docker.build"), "its own, unlisted");
    assert!(f.allows("files.write"), "files.* names one plugin");
    assert!(f.allows("papote.run_trimmed"), "Bash, named");
    assert!(
        !f.allows("browser.open"),
        "neither `*` nor `br*.open` reach it"
    );
    assert!(!f.allows("git.push"));
    assert_eq!(
        lent_allowlist(
            "docker",
            Some(&["*".into(), "git.log".into(), "*.write".into()])
        ),
        ["docker.*", "git.log"]
    );
    // The core's tools only one by one: a glob would reach every one of them.
    let core = ["papote.*", "papote.de*", "papote.ask", "papote.run_trimmed"];
    assert_eq!(
        lent_allowlist("docker", Some(&core.map(String::from))),
        ["docker.*", "papote.ask", "papote.run_trimmed"]
    );
    // The git engineer of the wiki's example: its list, plus git's own (already listed).
    let git = lent_filter("git", GIT_ENGINEER);
    assert!(git.allows("files.read") && git.allows("git.log"));
    assert!(!git.allows("git.push"), "its denylist still wins");
    assert!(!git.allows("files.write"));
}

#[test]
fn an_override_replaces_the_assistant_and_a_plugin_agent_but_keeps_name_and_bounds() {
    let mut plugins = BTreeMap::new();
    plugins.insert(
        "git".to_owned(),
        vec![text("agents/engineer.md", GIT_ENGINEER)],
    );
    let overrides = vec![
        text(
            ".papote/agents/overrides/assistant.md",
            "---\nname: renamed\ndescription: Mine.\neffort: high\n---\nBe brief.\n",
        ),
        text(
            ".papote/agents/overrides/git.engineer.md",
            "---\nname: engineer\ndescription: Ours.\ntools: [browser.open]\n---\nOur way.\n",
        ),
        text(
            ".papote/agents/overrides/nobody.md",
            "---\nname: x\ndescription: d\n---\n",
        ),
    ];
    let agents = assemble_with(Vec::new(), plugins, overrides);
    assert_eq!(agents.len(), 5, "an override of no agent is not listed");
    assert_eq!(agents[1], agent_writer_agent(), "no override of its own");
    assert_eq!(agents[2], settings_agent(), "nor the Settings agent");
    assert_eq!(
        agents[3],
        workspace_configurator_agent(),
        "nor the configurator"
    );
    let a = &agents[0];
    assert_eq!(a.entry.name, "assistant");
    assert_eq!(a.entry.origin, AgentOrigin::Papote);
    assert_eq!(a.entry.description, "Mine.");
    assert_eq!(a.instructions, "Be brief.");
    assert_eq!(
        a.entry.override_path.as_deref(),
        Some(".papote/agents/overrides/assistant.md")
    );
    assert!(a.filter().allows("files.write"), "no tools: every tool");
    let g = &agents[4];
    assert_eq!(g.entry.name, "git.engineer");
    assert_eq!(g.entry.path.as_deref(), Some("agents/engineer.md"));
    assert_eq!(g.instructions, "Our way.");
    assert!(g.filter().allows("git.log") && g.filter().allows("browser.open"));
    assert!(
        !g.filter().allows("files.write"),
        "the file's list replaced, still bounded"
    );
}

#[test]
fn a_broken_override_leaves_the_original_running() {
    let agents = assemble_with(
        Vec::new(),
        BTreeMap::new(),
        vec![text(
            ".papote/agents/overrides/assistant.md",
            "no front matter",
        )],
    );
    let a = &agents[0];
    assert!(a.entry.loaded());
    assert_eq!(
        a.instructions,
        crate::agents::assistant().body,
        "the shipped file runs"
    );
    assert!(a.entry.override_problem.is_some());
    assert!(a.entry.override_path.is_some());
}

#[test]
fn papotes_own_agents_are_their_shipped_files() {
    let shipped = crate::agents::assistant();
    let agents = assemble(Vec::new(), BTreeMap::new());
    let a = &agents[0];
    assert_eq!(a, &assistant_agent());
    assert_eq!(a.entry, assistant_entry());
    assert_eq!(a.entry.name, "assistant");
    assert_eq!(a.entry.origin, AgentOrigin::Papote);
    assert_eq!(a.entry.path, None);
    // Settings › Agents shows the file's description; a turn runs its body, with its tools.
    assert_eq!(a.entry.description, shipped.description);
    assert_eq!(a.instructions, shipped.body);
    assert_eq!(a.entry.tools, shipped.tools);
    assert_eq!(a.entry.file_choice(), FileChoice::default());
    assert!(a.filter().allows("files.write"), "no tools: every tool");

    // The Teacher's file names its tier; its entry is listed nowhere.
    let t = teacher_agent();
    assert_eq!(t.entry.name, crate::learn::TEACHER);
    assert_eq!(t.entry.origin, AgentOrigin::Papote);
    assert_eq!(t.entry.file_choice().tier, Some(Tier::Best));
    assert_eq!(t.instructions, crate::agents::teacher().body);
    assert!(agents.iter().all(|a| a.entry.name != t.entry.name));
}

#[test]
fn the_entry_serializes_as_the_shell_reads_it() {
    let agents = assemble(
        vec![text(".papote/agents/r.md", CLAUDE_REVIEWER)],
        BTreeMap::new(),
    );
    let json = serde_json::to_value(&agents[4].entry).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "name": "reviewer",
            "description": "Reviews code for bugs and style.",
            "origin": { "kind": "workspace" },
            "path": ".papote/agents/r.md",
            "model": { "kind": "tier", "tier": "balanced" },
            "tools": ["files.read", "files.search"],
            "disallowedTools": [],
            "ignored": ["permissionMode"],
            "unmappedTools": ["NotebookEdit"],
            "ignoredValues": [{
                "field": "color",
                "message": "“color: blue” is ignored: write fig, lagoon, sage, iris, honey or neutral.",
            }],
        })
    );
}
