//! The person's presets: ids, the checks of a change, and the merged list.

use super::merge::{MissingSetup, SetupField, merge, missing, narrow};
use super::*;
use crate::choice::{AgentOption, ChoiceOptions, ModelOption, ProviderKind, ProviderOption};
use crate::plugin::view::PluginsSnapshot;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn change(v: Value) -> PresetChange {
    serde_json::from_value(v).unwrap()
}

fn id(s: &str) -> PresetId {
    PresetId::parse(s).unwrap()
}

/// A workspace with the Assistant and one provider `fake` offering `fake-model`.
pub(crate) fn options() -> ChoiceOptions {
    ChoiceOptions {
        agents: vec![AgentOption {
            name: "assistant".into(),
            label: "Assistant".into(),
        }],
        providers: vec![ProviderOption {
            id: "fake".into(),
            label: "Fake".into(),
            kind: ProviderKind::Demo,
            reason: None,
            default_model: "fake-model".into(),
            models: vec![ModelOption::unnamed("fake-model", true)],
            tier_defaults: Default::default(),
        }],
    }
}

/// Plugins `files` (presets `explain-lines` and `review`, and a plain menu item) and `wiki`
/// (`update-page`, which names an agent the workspace lacks).
pub(crate) fn plugins() -> PluginsSnapshot {
    let view = |id: &str, menus: Value| {
        json!({
            "id": id, "name": id, "version": "1.0.0", "description": "",
            "keywords": [], "warnings": [], "added": null, "host": [], "unusableHere": [],
            "requiredBy": [], "state": "idle", "error": null, "tabs": [], "status": [],
            "cards": [], "panes": [], "commands": [], "menus": menus, "viewers": [],
            "search": [], "links": [], "workspaceHas": {}, "settings": null
        })
    };
    let files = view(
        "files",
        json!([
            { "id": "copy", "place": "files.tree-row", "title": "Copy", "handler": "copy" },
            { "id": "explain-lines", "place": "files.editor-selection", "title": "Explain these lines",
              "group": "ask", "priority": 2,
              "prepared": { "prompt": "Explain {lines} of {path}", "choice": { "effort": "medium" } } },
            { "id": "review", "place": "files.tree-row", "title": "Review",
              "prepared": { "prompt": "Review {path}" } }
        ]),
    );
    let wiki = view(
        "wiki",
        json!([{ "id": "update-page", "place": "wiki.page", "title": "Update this page",
                 "prepared": { "prompt": "Update {name}", "choice": { "agent": "wiki.writer" } } }]),
    );
    serde_json::from_value(json!({ "plugins": { "files": files, "wiki": wiki } })).unwrap()
}

#[test]
fn ids_are_a_plugin_entry_or_an_own_number() {
    assert_eq!(id("files.explain-lines").own_number(), None);
    assert_eq!(id("own.12").own_number(), Some(12));
    for bad in [
        "", "files", "own.0", "own.01", "own.x", "Files.a", "papote.a", "files.A", "own.-1",
    ] {
        assert!(PresetId::parse(bad).is_err(), "{bad:?} is refused");
    }
    let parsed: Result<PresetId, _> = serde_json::from_value(json!("own.3"));
    assert_eq!(parsed.unwrap(), PresetId::own(3));
    assert!(serde_json::from_value::<PresetId>(json!("nope")).is_err());
    // A place row names a place a preset may sit at: never a conversation's own menu.
    assert_eq!(
        id("place:conversation/message").place(),
        Some("conversation/message")
    );
    let item = PresetId::parse("place:conversation/item").unwrap_err();
    assert!(item.contains("takes no preset"), "{item}");
}

#[test]
fn a_plugin_cannot_take_the_source_of_the_persons_own_presets() {
    // A plugin `own` would give its preset #1 the id of the person's own preset #1.
    assert!(crate::plugin::names::PluginId::parse(OWN).is_err());
}

#[test]
fn the_next_own_number_follows_the_highest() {
    assert_eq!(next_own([]), 1);
    let ids = [id("own.2"), id("files.review"), id("own.7")];
    assert_eq!(next_own(&ids), 8);
}

/// Spoils one field of a valid own preset.
type Spoil = fn(&mut Value);

#[test]
fn an_own_preset_needs_a_place_a_title_and_a_valid_prompt() {
    let ok = json!({ "place": "start", "title": "Plan", "prompt": "Plan for {workspace}" });
    check_own(&change(ok.clone())).unwrap();
    let cases: [(&str, Spoil); 10] = [
        ("needs 1 to 8 `places`", |v| v["place"] = Value::Null),
        ("takes no preset", |v| {
            v["place"] = json!("conversation/item")
        }),
        ("needs a `title`", |v| v["title"] = Value::Null),
        ("needs a `prompt`", |v| v["prompt"] = Value::Null),
        ("must be tab:", |v| v["place"] = json!("nowhere")),
        ("`title` must be", |v| v["title"] = json!("  ")),
        ("`prompt` is empty", |v| v["prompt"] = json!(" ")),
        ("is not closed", |v| v["prompt"] = json!("Plan {x")),
        (
            "names {path}, which the place \"start\" does not give",
            |v| v["prompt"] = json!("Review {path}"),
        ),
        ("not `approvalMode`", |v| {
            v["choice"] = json!({ "approvalMode": "never" })
        }),
    ];
    for (why, edit) in cases {
        let mut v = ok.clone();
        edit(&mut v);
        let err = check_own(&change(v)).unwrap_err();
        assert!(err.contains(why), "{err:?} should say {why:?}");
    }
    let long = json!({ "place": "start", "title": "é".repeat(121), "prompt": "x" });
    assert!(check_own(&change(long)).is_err());
    let icon = json!({ "place": "start", "title": "t", "prompt": "x", "icon": "../a.svg" });
    assert!(check_own(&change(icon)).unwrap_err().contains("icon name"));
}

#[test]
fn an_owner_named_place_is_not_judged_by_its_facts() {
    let c = change(json!({ "place": "files.tree-row", "title": "t", "prompt": "Look at {path}" }));
    check_own(&c).unwrap();
}

#[test]
fn an_override_keeps_the_place_of_its_plugin() {
    check_override(&change(json!({ "title": "Mine", "hidden": true }))).unwrap();
    let err = check_override(&change(json!({ "place": "start" }))).unwrap_err();
    assert!(err.contains("keeps its `places`"), "{err}");
}

#[test]
fn an_override_keeps_only_what_differs_from_the_plugin() {
    let snapshot = plugins();
    let shipped = merge::plugin_presets(&snapshot);
    let (_, entry) = shipped[&id("files.explain-lines")];
    let same = change(json!({
        "title": "Explain these lines", "prompt": "Explain {lines} of {path}",
        "choice": { "effort": "medium" }
    }));
    assert!(narrow(same, entry).is_empty());
    let differs = change(json!({ "title": "Explain", "prompt": "Explain {lines} of {path}" }));
    assert_eq!(
        narrow(differs, entry),
        change(json!({ "title": "Explain" }))
    );
    let (_, review) = shipped[&id("files.review")];
    assert!(narrow(change(json!({ "choice": {} })), review).is_empty());
    // The list shows the legacy prompt converted; saved back as shown, it is no change.
    let shown = change(
        json!({ "prompt": "Explain {{ fact.lines }} of {{ fact.path }}",
                               "syntax": "jinja" }),
    );
    let (_, explain) = shipped[&id("files.explain-lines")];
    assert!(narrow(shown, explain).is_empty());
    let edited = change(json!({ "prompt": "Explain {{ fact.path }}", "syntax": "jinja" }));
    assert!(narrow(edited, explain).prompt.is_some());
}

#[test]
fn the_list_holds_plugin_presets_with_changes_then_own_ones() {
    let saved = BTreeMap::from([
        (
            id("files.review"),
            change(json!({ "title": "Review it", "hidden": true, "order": 1 })),
        ),
        (
            id("own.2"),
            change(json!({ "place": "start", "title": "Second", "prompt": "b" })),
        ),
        (
            id("own.1"),
            change(json!({ "place": "start", "title": "First", "prompt": "a",
                           "choice": { "model": "gone-model" } })),
        ),
        (id("git.commit"), change(json!({ "hidden": true }))),
    ]);
    let list = merge(&plugins(), &saved, &options());
    let ids: Vec<&str> = list.presets.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "files.explain-lines",
            "files.review",
            "wiki.update-page",
            "own.1",
            "own.2"
        ]
    );
    let explain = &list.presets[0];
    assert_eq!(
        (
            explain.title.as_str(),
            explain.plugin.as_str(),
            explain.edited
        ),
        ("Explain these lines", "files", false)
    );
    assert_eq!(
        (
            explain.group.as_deref(),
            explain.priority,
            explain.place.as_str()
        ),
        (Some("ask"), 2, "files.editor-selection")
    );
    let review = &list.presets[1];
    assert_eq!(
        (review.title.as_str(), review.prompt.as_str(), review.syntax),
        ("Review it", "Review {{ fact.path }}", TemplateSyntax::Jinja),
        "a plugin's legacy prompt is listed converted"
    );
    assert_eq!(review.uses.fact, ["path"]);
    assert!(review.hidden && review.edited);
    assert_eq!(review.order, Some(1));
    let own = &list.presets[3];
    assert_eq!((own.plugin.as_str(), own.title.as_str()), (OWN, "First"));
    assert_eq!(
        own.missing,
        [MissingSetup {
            field: SetupField::Model,
            value: "gone-model".into()
        }]
    );
    assert_eq!(list.gone.len(), 1);
    assert_eq!(list.gone[0].id, id("git.commit"));
}

#[test]
fn a_setup_the_workspace_lacks_is_flagged_not_refused() {
    let list = merge(&plugins(), &BTreeMap::new(), &options());
    let wiki = list
        .presets
        .iter()
        .find(|p| p.id.as_str() == "wiki.update-page")
        .unwrap();
    assert_eq!(
        wiki.missing,
        [MissingSetup {
            field: SetupField::Agent,
            value: "wiki.writer".into()
        }]
    );
    let c: crate::choice::ChoicePatch = serde_json::from_value(
        json!({ "agent": "assistant", "provider": "elsewhere", "model": "fake-model" }),
    )
    .unwrap();
    let flags = missing(Some(&c), &options());
    assert_eq!(
        flags.len(),
        1,
        "the model is offered by the default provider"
    );
    assert_eq!(flags[0].field, SetupField::Provider);
    let none = ChoiceOptions {
        providers: Vec::new(),
        ..options()
    };
    let c: crate::choice::ChoicePatch = serde_json::from_value(json!({ "model": "any" })).unwrap();
    assert!(missing(Some(&c), &none).is_empty());
}

#[test]
fn a_place_row_id_is_not_a_preset_id() {
    let place = id("place:files.tree-row");
    assert_eq!(place, PresetId::of_place("files.tree-row"));
    assert_eq!(place.place(), Some("files.tree-row"));
    assert_eq!(place.own_number(), None);
    assert_eq!(id("own.1").place(), None);
    assert_eq!(id("files.review").place(), None);
    assert!(PresetId::parse("place:").is_err());
    assert!(PresetId::parse("place:Not A Place").is_err());
}

#[test]
fn the_list_names_the_places_whose_wand_is_hidden_and_skips_place_rows() {
    let saved = BTreeMap::from([
        (id("place:start"), change(json!({ "wandHidden": true }))),
        (id("place:tab:files/title"), change(json!({}))),
    ]);
    let list = merge(&plugins(), &saved, &options());
    assert_eq!(list.wand_hidden, ["start"]);
    assert!(list.gone.is_empty());
    assert!(list.presets.iter().all(|p| p.id.place().is_none()));
}
