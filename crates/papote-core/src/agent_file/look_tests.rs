//! `icon` and `color` read from each source of agents: valid, absent, bad and reserved values.

use super::super::{AgentColor, AgentProblem, AgentText, assemble_with, parse, parse_override};
use std::collections::BTreeMap;

fn text(path: &str, body: &str) -> AgentText {
    AgentText {
        path: path.to_owned(),
        text: Ok(body.to_owned()),
    }
}

/// An agent file named `name` whose front matter adds `extra` lines.
fn file(name: &str, extra: &str) -> String {
    format!("---\nname: {name}\ndescription: Does a job.\n{extra}---\nWork.\n")
}

fn fields(problems: &[AgentProblem]) -> Vec<&str> {
    problems.iter().filter_map(|p| p.field.as_deref()).collect()
}

#[test]
fn a_valid_icon_and_color_are_read_each_on_its_own() {
    let both = parse(&file("a", "icon: search-check\ncolor: sage\n")).unwrap();
    assert_eq!(both.icon.as_deref(), Some("search-check"));
    assert_eq!(both.color, Some(AgentColor::Sage));
    assert!(both.ignored.is_empty() && both.ignored_values.is_empty());

    let icon = parse(&file("a", "icon: '  bug  '\n")).unwrap();
    assert_eq!((icon.icon.as_deref(), icon.color), (Some("bug"), None));
    let color = parse(&file("a", "color: neutral\n")).unwrap();
    assert_eq!((color.icon, color.color), (None, Some(AgentColor::Neutral)));

    for (word, color) in [
        ("fig", AgentColor::Fig),
        ("lagoon", AgentColor::Lagoon),
        ("iris", AgentColor::Iris),
        ("honey", AgentColor::Honey),
    ] {
        let p = parse(&file("a", &format!("color: {word}\n"))).unwrap();
        assert_eq!(p.color, Some(color), "{word}");
        assert_eq!(serde_json::to_value(color).unwrap(), word);
    }
}

#[test]
fn absent_null_or_blank_is_none() {
    for extra in [
        "",
        "icon:\ncolor:\n",
        "icon: ''\ncolor: '  '\n",
        "icon: null\n",
    ] {
        let p = parse(&file("a", extra)).unwrap();
        assert_eq!((p.icon.as_deref(), p.color), (None, None), "{extra:?}");
        assert!(p.ignored_values.is_empty(), "{extra:?}");
    }
}

/// A bad value is dropped with a warning naming the field and the values accepted; the file
/// still loads, its other fields read.
#[test]
fn a_bad_value_is_dropped_with_a_warning_and_the_file_loads() {
    let long = "a".repeat(65);
    for bad in [
        "Settings",
        "a--b",
        "-x",
        "icons/x.svg",
        "two words",
        long.as_str(),
    ] {
        let p = parse(&file("a", &format!("icon: '{bad}'\ncolor: iris\n"))).unwrap();
        assert_eq!(p.icon, None, "{bad}");
        assert_eq!(
            p.color,
            Some(AgentColor::Iris),
            "{bad}: the other field stays"
        );
        assert_eq!(fields(&p.ignored_values), ["icon"], "{bad}");
        let message = &p.ignored_values[0].message;
        assert!(
            message.contains(bad) && message.contains("Lucide"),
            "{message}"
        );
        assert!(message.contains("64"), "{message}");
    }
    let p = parse(&file("a", "icon: [a]\ncolor: 3\n")).unwrap();
    assert_eq!((p.icon, p.color), (None, None));
    assert_eq!(fields(&p.ignored_values), ["icon", "color"]);
    assert!(p.ignored_values[0].message.contains("not text"));

    let p = parse(&file("a", "color: blue\n")).unwrap();
    assert_eq!(p.color, None);
    assert_eq!(
        p.ignored_values[0].message,
        "“color: blue” is ignored: write fig, lagoon, sage, iris, honey or neutral."
    );
    assert!(p.ignored.is_empty(), "a known key, so not an unknown one");
}

#[test]
fn papotes_own_colouring_is_reserved() {
    let p = parse(&file("a", "color: papote\n")).unwrap();
    assert_eq!(p.color, None);
    assert_eq!(fields(&p.ignored_values), ["color"]);
    let message = &p.ignored_values[0].message;
    assert!(
        message.contains("Assistant") && message.contains("neutral"),
        "{message}"
    );
}

#[test]
fn an_override_reads_them_as_a_file_does() {
    let p = parse_override("---\ndescription: d\nicon: wrench\ncolor: papote\n---\nx").unwrap();
    assert_eq!(p.icon.as_deref(), Some("wrench"));
    assert_eq!(p.color, None);
    assert_eq!(fields(&p.ignored_values), ["color"]);
}

/// Each source carries them to its entry: a workspace file, a plugin's, an override of a
/// plugin's or of Papote's own; the Assistant never wears one, even when its override sets it.
#[test]
fn every_source_but_the_assistant_carries_them_to_its_entry() {
    let mut plugins = BTreeMap::new();
    plugins.insert(
        "git".to_owned(),
        vec![
            text("agents/engineer.md", &file("engineer", "color: honey\n")),
            text("agents/helper.md", &file("helper", "icon: Bad\n")),
        ],
    );
    let overrides = vec![
        text(
            ".papote/agents/overrides/assistant.md",
            "---\ndescription: Mine.\nicon: star\ncolor: fig\n---\nBe brief.\n",
        ),
        text(
            ".papote/agents/overrides/papote.agent-writer.md",
            "---\ndescription: Ours.\nicon: pen-line\n---\nWrite.\n",
        ),
        text(
            ".papote/agents/overrides/git.engineer.md",
            "---\ndescription: Ours.\nicon: git-commit-horizontal\n---\nCommit.\n",
        ),
    ];
    let workspace = vec![text(
        ".papote/agents/reviewer.md",
        &file("reviewer", "icon: search-check\ncolor: lagoon\n"),
    )];
    let agents = assemble_with(workspace, plugins, overrides);
    let entry = |name: &str| {
        &agents
            .iter()
            .find(|a| a.entry.name == name)
            .unwrap_or_else(|| panic!("{name}"))
            .entry
    };

    let assistant = entry("assistant");
    assert!(assistant.loaded() && assistant.override_problem.is_none());
    assert_eq!((assistant.icon.as_deref(), assistant.color), (None, None));
    assert_eq!(fields(&assistant.ignored_values), ["icon", "color"]);
    assert!(
        assistant.ignored_values[0]
            .message
            .contains("Papote's own mark")
    );

    let writer = entry("papote.agent-writer");
    assert_eq!(
        (writer.icon.as_deref(), writer.color),
        (Some("pen-line"), None)
    );
    let reviewer = entry("reviewer");
    assert_eq!(
        (reviewer.icon.as_deref(), reviewer.color),
        (Some("search-check"), Some(AgentColor::Lagoon))
    );
    // The override replaces the plugin file's look whole: its colour is gone with it.
    let engineer = entry("git.engineer");
    assert_eq!(
        (engineer.icon.as_deref(), engineer.color),
        (Some("git-commit-horizontal"), None)
    );
    let helper = entry("git.helper");
    assert!(helper.loaded(), "a bad icon never stops a plugin's agent");
    assert_eq!(helper.icon, None);
    assert_eq!(fields(&helper.ignored_values), ["icon"]);

    let json = serde_json::to_value(reviewer).unwrap();
    assert_eq!(
        (&json["icon"], &json["color"]),
        (&"search-check".into(), &"lagoon".into())
    );
    assert!(json.get("ignoredValues").is_none(), "absent when empty");
}
