use super::{label_in, option_of};
use crate::agent_file::{AgentOrigin, assistant_agent};
use crate::choice::{AgentOption, ChoiceOptions};

/// The label `option_of` gives `name` from `origin`, checking the name is kept as it is.
fn label(name: &str, origin: AgentOrigin, plugin_name: Option<&str>) -> String {
    let mut entry = assistant_agent().entry;
    entry.name = name.to_owned();
    entry.origin = origin;
    let option = option_of(&entry, plugin_name);
    assert_eq!(option.name, name);
    option.label
}

#[test]
fn papote_agents_take_their_labels_and_others_their_name_made_readable() {
    let (papote, ws) = (AgentOrigin::Papote, AgentOrigin::Workspace);
    let cases = [
        (&papote, "assistant", "Assistant"),
        (&papote, "papote.agent-writer", "Agent writer"),
        (&papote, "papote.settings", "Settings"),
        (
            &papote,
            "papote.workspace-configurator",
            "Workspace configurator",
        ),
        (&papote, "papote.teacher", "Teacher"),
        (&papote, "papote.release-notes", "Release notes"),
        (&ws, "ts-engineer", "Ts engineer"),
        (&ws, "a--b__c..d", "A b c d"),
        (&ws, "-lead-and-trail-", "Lead and trail"),
        (&ws, "évaluateur", "Évaluateur"),
        (&ws, "._-", "._-"),
        (&ws, "", ""),
    ];
    for (origin, name, want) in cases {
        // A plugin's name is ignored for an agent no plugin lends.
        assert_eq!(label(name, origin.clone(), Some("Git")), want, "{name}");
    }
}

#[test]
fn a_plugin_agent_takes_its_plugin_name_when_known() {
    let cases = [
        ("ts.debugger", Some("TypeScript"), "TypeScript debugger"),
        ("ts.Engineer", Some("TypeScript"), "TypeScript engineer"),
        ("ts.SQL-expert", Some("TypeScript"), "TypeScript SQL expert"),
        ("ts.Élan", Some("TypeScript"), "TypeScript élan"),
        ("ts", Some("TypeScript"), "TypeScript"),
        ("ts.debugger", None, "Ts debugger"),
        ("ts.debugger", Some("  "), "Ts debugger"),
    ];
    for (name, plugin_name, want) in cases {
        let origin = AgentOrigin::Plugin {
            plugin: "ts".into(),
        };
        assert_eq!(label(name, origin, plugin_name), want, "{name}");
    }
}

#[test]
fn label_in_takes_the_listed_label_else_the_rule() {
    let options = ChoiceOptions {
        agents: vec![AgentOption {
            name: "ts.debugger".into(),
            label: "TypeScript debugger".into(),
        }],
        providers: Vec::new(),
    };
    for (name, want) in [
        ("ts.debugger", "TypeScript debugger"),
        ("papote.teacher", "Teacher"),
        ("assistant", "Assistant"),
        ("ts-engineer", "Ts engineer"),
    ] {
        assert_eq!(label_in(&options, name), want);
    }
}
