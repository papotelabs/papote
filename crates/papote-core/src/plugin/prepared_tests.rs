//! `prepared` on a `shell.menu` entry: read, served, and each kind of refusal.

use super::manifest::{Manifest, ManifestError, parse};
use super::prepared::{PreparedConversation, placeholders};
use crate::choice::{ChoicePatch, Effort};
use crate::prepared_template::TemplateSyntax;
use serde_json::{Value, json};

/// A plugin with no backend shipping two presets: one at its own menu, one at a core place.
fn files_like() -> Value {
    json!({
        "id": "files",
        "name": "Files",
        "version": "0.1.0",
        "api": 1,
        "offer": {
            "editor-selection": {
                "kind": "menu",
                "context": { "path": "string", "lines": "string", "selection": "string" }
            }
        },
        "contribute": {
            "shell.menu": [
                { "id": "explain-lines", "place": "files.editor-selection",
                  "title": "Explain these lines", "group": "ask",
                  "prepared": {
                      "prompt": "Explain what these lines of {path} ({lines}) do in {workspace}:\n\n{selection}",
                      "choice": { "effort": "medium" }
                  } },
                { "id": "plan", "place": "start", "title": "Plan a feature",
                  "prepared": { "prompt": "Plan a feature for {workspace}. {{Keep it short}}" } }
            ]
        }
    })
}

/// An edit of the manifest that must be refused.
type Edit = Box<dyn FnOnce(&mut Value)>;

fn with(edit: impl FnOnce(&mut Value)) -> Result<Manifest, ManifestError> {
    let mut v = files_like();
    edit(&mut v);
    parse(&v.to_string())
}

fn refused(edit: impl FnOnce(&mut Value)) -> String {
    match with(edit) {
        Err(ManifestError::Invalid(t)) => t,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

fn menu0(v: &mut Value) -> &mut Value {
    &mut v["contribute"]["shell.menu"][0]
}

#[test]
fn a_preset_is_read_and_served_as_written() {
    let m = with(|_| {}).unwrap();
    let explain = &m.contribute.menus[0];
    assert_eq!(
        explain.prepared,
        Some(PreparedConversation {
            prompt:
                "Explain what these lines of {path} ({lines}) do in {workspace}:\n\n{selection}"
                    .into(),
            syntax: TemplateSyntax::Legacy,
            choice: Some(ChoicePatch {
                effort: Some(Some(Effort::Medium)),
                ..ChoicePatch::default()
            }),
            inputs: Vec::new(),
        })
    );
    assert!(explain.command.is_none() && explain.handler.is_none());
    let served = serde_json::to_value(explain).unwrap();
    assert_eq!(served["prepared"]["choice"], json!({ "effort": "medium" }));
    assert_eq!(m.contribute.menus[1].place, "start");
    assert!(
        m.contribute.handlers().is_empty(),
        "a preset needs no backend"
    );
}

#[test]
fn an_item_without_prepared_serves_no_field() {
    let mut v = files_like();
    v["contribute"]["shell.menu"] = json!([
        { "id": "copy", "place": "files.editor-selection", "title": "Copy", "submenu": "core:viewers" }
    ]);
    let m = parse(&v.to_string()).unwrap();
    let served = serde_json::to_value(&m.contribute.menus[0]).unwrap();
    assert!(served.get("prepared").is_none(), "{served}");
}

#[test]
fn effort_null_means_the_providers_default() {
    let m =
        with(|v| menu0(v)["prepared"]["choice"] = json!({ "effort": null, "agent": "x" })).unwrap();
    let choice = m.contribute.menus[0]
        .prepared
        .as_ref()
        .unwrap()
        .choice
        .clone();
    assert_eq!(choice.unwrap().effort, Some(None));
}

#[test]
fn placeholders_read_escapes_and_refuse_bad_braces() {
    assert_eq!(
        placeholders("{a} {{b}} {c-d}{a}").unwrap(),
        ["a", "c-d", "a"]
    );
    assert_eq!(placeholders("no facts").unwrap(), Vec::<&str>::new());
    assert_eq!(placeholders("{{}}").unwrap(), Vec::<&str>::new());
    for (bad, needle) in [
        ("open { here", "not closed"),
        ("a {b{c}", "not closed"),
        ("a } alone", "lone `}`"),
        ("{}", "must name a fact"),
        ("{Path}", "must name a fact"),
        ("{ \"json\": 1 }", "must name a fact"),
    ] {
        let e = placeholders(bad).unwrap_err();
        assert!(e.contains(needle), "{bad}: {e}");
    }
}

#[test]
fn each_fault_of_a_preset_is_refused() {
    let cases: Vec<(&str, Edit)> = vec![
        (
            "exactly one of `command`, `handler`, `submenu`, `prepared` and `copy`",
            Box::new(|v| menu0(v)["submenu"] = json!("core:viewers")),
        ),
        (
            "needs a `title`",
            Box::new(|v| {
                menu0(v).as_object_mut().unwrap().remove("title");
            }),
        ),
        ("no `keys`", Box::new(|v| menu0(v)["keys"] = json!("F2"))),
        (
            "never `danger`",
            Box::new(|v| menu0(v)["danger"] = json!(true)),
        ),
        (
            "`prepared.prompt` is empty",
            Box::new(|v| menu0(v)["prepared"]["prompt"] = json!("  \n")),
        ),
        (
            "at most 10000",
            Box::new(|v| menu0(v)["prepared"]["prompt"] = json!("é".repeat(10_001))),
        ),
        (
            "not closed",
            Box::new(|v| menu0(v)["prepared"]["prompt"] = json!("Explain {path")),
        ),
        (
            "not `approvalMode`",
            Box::new(|v| menu0(v)["prepared"]["choice"] = json!({ "approvalMode": "never" })),
        ),
        (
            "unknown field",
            Box::new(|v| menu0(v)["prepared"]["send"] = json!(true)),
        ),
        (
            "unknown field",
            Box::new(|v| menu0(v)["prepared"]["choice"] = json!({ "temperature": 1 })),
        ),
        (
            "takes only `prepared` items",
            Box::new(|v| {
                v["contribute"]["shell.menu"][1] = json!({ "id": "plan", "place": "start", "title": "Plan", "submenu": "core:viewers" });
            }),
        ),
    ];
    for (needle, edit) in cases {
        let e = refused(edit);
        assert!(e.contains(needle), "{needle}: {e}");
    }
}

#[test]
fn a_prompt_of_exactly_the_cap_is_read() {
    with(|v| menu0(v)["prepared"]["prompt"] = json!("é".repeat(10_000))).unwrap();
}

#[test]
fn a_placeholder_unknown_to_a_known_place_is_refused() {
    let own = refused(|v| menu0(v)["prepared"]["prompt"] = json!("Explain {link}"));
    assert!(
        own.contains("{link}") && own.contains("files.editor-selection"),
        "{own}"
    );
    assert!(
        own.contains("lines, path, plugin, selection, workspace"),
        "{own}"
    );
    let start = refused(|v| {
        v["contribute"]["shell.menu"][1]["prepared"]["prompt"] = json!("Review {path}");
    });
    assert!(
        start.contains("\"start\"") && start.contains("plugin, workspace"),
        "{start}"
    );
    let message = refused(|v| {
        *menu0(v) = json!({ "id": "q", "place": "conversation/message", "title": "Q",
                            "prepared": { "prompt": "{message} {path}" } });
    });
    assert!(message.contains("{path}"), "{message}");
    let tab = refused(|v| {
        *menu0(v) = json!({ "id": "q", "place": "tab:files/title", "title": "Q",
                            "prepared": { "prompt": "{pane}" } });
    });
    assert!(tab.contains("{pane}"), "{tab}");
}

#[test]
fn the_facts_of_known_places_are_accepted() {
    for (place, prompt) in [
        (
            "conversation/message",
            "{conversation} {message} {role} {plugin}",
        ),
        ("tab:files/title", "{tab} {workspace}"),
        ("pane:explorer/title", "{pane}"),
    ] {
        with(|v| {
            *menu0(v) = json!({ "id": "q", "place": place, "title": "Q",
                                     "prepared": { "prompt": prompt } })
        })
        .unwrap_or_else(|e| panic!("{place}: {e}"));
    }
}

#[test]
fn a_conversations_own_menu_gives_its_facts_and_takes_no_preset() {
    use super::prepared::{CONVERSATION_ITEM_PLACE, check_preset_place, core_place_facts};
    let facts = core_place_facts(CONVERSATION_ITEM_PLACE).unwrap();
    assert_eq!(
        facts.into_iter().collect::<Vec<_>>(),
        [
            "conversation",
            "folder",
            "plugin",
            "title",
            "workPlace",
            "workspace"
        ]
    );
    // Neither a person's preset (nor its place row) nor a plugin's may sit there.
    let own = check_preset_place(CONVERSATION_ITEM_PLACE).unwrap_err();
    assert!(own.contains("takes no preset"), "{own}");
    check_preset_place("conversation/message").unwrap();
    let shipped = refused(|v| {
        *menu0(v) = json!({ "id": "q", "place": "conversation/item", "title": "Q",
                            "prepared": { "prompt": "Review {title}" } });
    });
    assert!(shipped.contains("takes only `handler`"), "{shipped}");
}

#[test]
fn a_place_whose_facts_are_unknown_here_is_not_checked() {
    for place in ["pane:explorer/item", "git.changes", "files.undeclared"] {
        with(|v| {
            *menu0(v) = json!({ "id": "q", "place": place, "title": "Q",
                                     "prepared": { "prompt": "{anything}" } })
        })
        .unwrap_or_else(|e| panic!("{place}: {e}"));
    }
}

#[test]
fn the_syntax_marker_is_read_and_served_only_when_set() {
    let legacy = with(|_| {}).unwrap();
    let served = serde_json::to_value(&legacy.contribute.menus[0]).unwrap();
    assert!(served["prepared"].get("syntax").is_none(), "{served}");
    let jinja = with(|v| {
        menu0(v)["prepared"]["syntax"] = json!("jinja");
        menu0(v)["prepared"]["prompt"] = json!(
            "{% if fact.selection %}Explain {{ fact.selection | trim }}{% endif %} in {{ fact.workspace }}"
        );
    })
    .unwrap();
    let p = jinja.contribute.menus[0].prepared.as_ref().unwrap();
    assert_eq!(p.syntax, TemplateSyntax::Jinja);
    let served = serde_json::to_value(&jinja.contribute.menus[0]).unwrap();
    assert_eq!(served["prepared"]["syntax"], "jinja");
    let e = refused(|v| menu0(v)["prepared"]["syntax"] = json!("mustache"));
    assert!(e.contains("unknown variant"), "{e}");
}

#[test]
fn a_jinja_preset_is_checked_as_jinja_at_its_place() {
    let jinja = |prompt: &str| {
        let prompt = prompt.to_owned();
        move |v: &mut Value| {
            menu0(v)["prepared"]["syntax"] = json!("jinja");
            menu0(v)["prepared"]["prompt"] = json!(prompt);
        }
    };
    let e = refused(jinja("Explain\n{% if fact.path %}\n{{ fact.path }}"));
    assert!(e.contains("`prepared.prompt`: line "), "{e}");
    let e = refused(jinja("Explain {{ fact.link }}"));
    assert!(
        e.contains("{link}") && e.contains("files.editor-selection"),
        "{e}"
    );
    let e = refused(jinja("{{ range(3) }}"));
    assert!(e.contains("not defined here"), "{e}");
    // The facts of the place, in a block and through a filter.
    with(jinja(
        "{% for l in fact.lines | split(',') %}{{ l | upper }}{% endfor %}",
    ))
    .unwrap();
}

#[test]
fn a_plugins_preset_may_not_read_the_environment() {
    let e = refused(|v| {
        menu0(v)["prepared"]["syntax"] = json!("jinja");
        menu0(v)["prepared"]["prompt"] = json!("I am {{ env.GITHUB_USER | default('?') }}");
    });
    assert_eq!(
        e,
        "prepared conversation explain-lines of plugin files uses env.GITHUB_USER: only your own \
         prepared conversations may read your machine's variables"
    );
    // A computed lookup is refused for any reader.
    let e = refused(|v| {
        menu0(v)["prepared"]["syntax"] = json!("jinja");
        menu0(v)["prepared"]["prompt"] = json!("{{ env[fact.path] }}");
    });
    assert!(e.contains("computed name"), "{e}");
    // Legacy text cannot name env: this is a literal `{env.X}`.
    with(|v| menu0(v)["prepared"]["prompt"] = json!("{{env.GITHUB_USER}}")).unwrap();
}

#[test]
fn the_cap_counts_the_authors_text_not_its_conversion() {
    // 9,999 literal braces are 4,999 `{{`: the converted template is far longer.
    with(|v| menu0(v)["prepared"]["prompt"] = json!("{{".repeat(4_999) + "x")).unwrap();
}

#[test]
fn the_shipped_plugins_still_load() {
    let manifests = [
        include_str!("../../../../plugins/claude/plugin.json"),
        include_str!("../../../../plugins/dashboard/plugin.json"),
        include_str!("../../../../plugins/docker/plugin.json"),
        include_str!("../../../../plugins/files/plugin.json"),
        include_str!("../../../../plugins/git/plugin.json"),
        include_str!("../../../../plugins/rust/plugin.json"),
        include_str!("../../../../plugins/screenshot/plugin.json"),
        include_str!("../../../../plugins/security/plugin.json"),
        include_str!("../../../../plugins/typescript/plugin.json"),
        include_str!("../../../../plugins/wiki/plugin.json"),
    ];
    let mut presets = Vec::new();
    for text in manifests {
        let m = parse(text).unwrap_or_else(|e| panic!("{e}\n{}", &text[..80.min(text.len())]));
        presets.extend(
            m.contribute
                .menus
                .iter()
                .filter(|e| e.prepared.is_some())
                .map(|e| format!("{}:{}@{}", m.id.as_str(), e.id, e.place)),
        );
    }
    presets.sort();
    assert_eq!(
        presets,
        [
            "docker:debug-log@docker.log",
            "files:explain-file@files.editor",
            "files:explain-lines@files.editor-selection",
            "files:write-tests@files.editor-selection",
            "security:fix-scan@security.scan-failure",
            "security:investigate-all@security.findings",
            "wiki:summarise-page@wiki.page",
            "wiki:update-page@wiki.page",
            "wiki:write-page@wiki.page",
        ]
    );
}

#[test]
fn a_plugins_own_menu_places_are_listed_with_their_facts() {
    use super::view::MenuPlace;
    let m = parse(&files_like().to_string()).unwrap();
    assert_eq!(
        MenuPlace::offered_by(&m),
        [MenuPlace {
            place: "files.editor-selection".into(),
            context: vec!["lines".into(), "path".into(), "selection".into()],
        }]
    );
    let wiki = parse(include_str!("../../../../plugins/wiki/plugin.json")).unwrap();
    assert_eq!(
        MenuPlace::offered_by(&wiki),
        [MenuPlace {
            place: "wiki.page".into(),
            context: ["dir", "folder", "id", "name", "path"]
                .map(String::from)
                .to_vec(),
        }]
    );
}
