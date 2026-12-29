use super::{label_in, option_of, source_hint, unique_labels};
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

/// The labels `unique_labels` gives `(name, label, origin, plugin's display name)`, after
/// checking the names and their order are kept.
fn unique(agents: &[(&str, &str, AgentOrigin, Option<&str>)]) -> Vec<String> {
    let options = agents
        .iter()
        .map(|(name, label, origin, plugin_name)| {
            let mut entry = assistant_agent().entry;
            entry.name = (*name).to_owned();
            entry.origin = origin.clone();
            let option = AgentOption {
                name: (*name).to_owned(),
                label: (*label).to_owned(),
            };
            (option, source_hint(&entry, *plugin_name))
        })
        .collect();
    let out = unique_labels(options);
    let names: Vec<&str> = out.iter().map(|o| o.name.as_str()).collect();
    let want: Vec<&str> = agents.iter().map(|a| a.0).collect();
    assert_eq!(names, want, "names and order kept");
    let mut keys: Vec<String> = out.iter().map(|o| o.label.trim().to_lowercase()).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), out.len(), "no two labels alike: {out:?}");
    out.into_iter().map(|o| o.label).collect()
}

fn rust() -> AgentOrigin {
    AgentOrigin::Plugin {
        plugin: "rust".into(),
    }
}

#[test]
fn papotes_own_agent_keeps_its_label_and_the_others_take_their_source() {
    let ws = AgentOrigin::Workspace;
    assert_eq!(
        unique(&[
            ("papote.settings", "Settings", AgentOrigin::Papote, None),
            ("settings", "settings ", ws.clone(), None),
            ("rust.settings", "Settings", rust(), Some("Rust")),
            ("helper", "Helper", ws, None),
        ]),
        [
            "Settings",
            "settings (workspace)",
            "Settings (Rust plugin)",
            "Helper"
        ]
    );
}

#[test]
fn a_plugin_agent_and_a_workspace_one_both_take_their_source() {
    let ws = AgentOrigin::Workspace;
    assert_eq!(
        unique(&[
            ("rust-debugger", "Rust debugger", ws.clone(), None),
            ("rust.debugger", "Rust debugger", rust(), Some("Rust")),
        ]),
        ["Rust debugger (workspace)", "Rust debugger (Rust plugin)"]
    );
    // Without its display name, the plugin's id.
    assert_eq!(
        unique(&[
            ("rust-debugger", "Rust debugger", ws, None),
            ("rust.debugger", "Rust debugger", rust(), None),
        ]),
        ["Rust debugger (workspace)", "Rust debugger (rust plugin)"]
    );
}

#[test]
fn two_workspace_agents_alike_take_their_names() {
    let ws = AgentOrigin::Workspace;
    assert_eq!(
        unique(&[
            ("ts-engineer", "Ts engineer", ws.clone(), None),
            ("ts_engineer", "Ts engineer", ws.clone(), None),
            ("other", "Other", ws, None),
        ]),
        [
            "Ts engineer (ts-engineer)",
            "Ts engineer (ts_engineer)",
            "Other"
        ]
    );
}

#[test]
fn a_label_that_already_looks_hinted_keeps_it_and_the_hinted_one_takes_its_name() {
    let ws = AgentOrigin::Workspace;
    assert_eq!(
        unique(&[
            ("rust-debugger", "Rust debugger", ws.clone(), None),
            ("rust.debugger", "Rust debugger", rust(), Some("Rust")),
            (
                "rust-debugger-(workspace)",
                "Rust debugger (workspace)",
                ws.clone(),
                None
            ),
        ]),
        [
            "Rust debugger (rust-debugger)",
            "Rust debugger (Rust plugin)",
            "Rust debugger (workspace)"
        ]
    );
    // Names alike but for their case, and a label that already looks like the name hint: a
    // number settles it.
    assert_eq!(
        unique(&[
            ("Ts-engineer", "Ts engineer", ws.clone(), None),
            ("ts-engineer", "Ts engineer", ws.clone(), None),
            ("ts-engineer-x", "Ts engineer (ts-engineer)", ws, None),
        ]),
        [
            "Ts engineer (Ts-engineer) 2",
            "Ts engineer (ts-engineer) 3",
            "Ts engineer (ts-engineer)"
        ]
    );
}

#[test]
fn two_of_papotes_own_alike_leave_the_first_its_label() {
    let papote = AgentOrigin::Papote;
    assert_eq!(
        unique(&[
            (
                "papote.release-notes",
                "Release notes",
                papote.clone(),
                None
            ),
            ("papote.release_notes", "Release notes", papote, None),
        ]),
        ["Release notes", "Release notes (Papote)"]
    );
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
