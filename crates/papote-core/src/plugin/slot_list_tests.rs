//! `slot.list`: who may ask, which contributions are offered and in what order, what an entry
//! carries, why one is left out, and the plugins that are unavailable; `filled_by` for
//! `slot.changed`.

use super::*;
use crate::plugin::manifest::parse;
use crate::plugin::slot_plan::Contributor;
use serde_json::json;

fn manifest(id: &str, extra: Value) -> Manifest {
    let mut m = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1 });
    if let (Some(m), Some(extra)) = (m.as_object_mut(), extra.as_object()) {
        m.extend(extra.clone());
    }
    match parse(&m.to_string()) {
        Ok(m) => m,
        Err(e) => panic!("{id}: {e}"),
    }
}

/// The Dashboard of the wiki's manifest sketch, with a data slot and a menu besides.
fn dashboard() -> Manifest {
    manifest(
        "dashboard",
        json!({
            "backend": { "kind": "wasm", "component": "b.wasm" },
            "offer": {
                "panel": { "kind": "many", "accepts": "view",
                    "context": { "instance": "string", "dashboard": "string",
                        "columns": "number", "rows": "string", "config": "object" },
                    "entry": { "description": "string", "width": "integer",
                        "height": ["integer", "string"] } },
                "sources": { "kind": "many", "accepts": "data" },
                "panel-menu": { "kind": "menu" }
            }
        }),
    )
}

fn lending(id: &str, entries: Value) -> Manifest {
    manifest(id, json!({ "contribute": { "dashboard.panel": entries } }))
}

/// Has a `.git` folder: `workspaceHas` judged on it.
fn has_git(p: &str) -> bool {
    p == ".git/"
}

fn ask(
    owner: &Manifest,
    params: Value,
    plugins: &[(&Manifest, Option<&str>)],
    settings: &Map<String, Value>,
) -> Result<SlotListAnswer, SlotCallRefusal> {
    let added: Vec<Listed<'_>> = plugins
        .iter()
        .map(|(m, failure)| Listed {
            contributor: Contributor {
                manifest: m,
                settings,
                workspace_has: &has_git,
            },
            failure: *failure,
        })
        .collect();
    list(owner, params, &added)
}

fn names(answer: &SlotListAnswer) -> Vec<String> {
    answer
        .contributions
        .iter()
        .map(|c| format!("{}.{}", c.plugin, c.id))
        .collect()
}

#[test]
fn only_the_owner_lists_a_view_slot_it_offers() {
    let d = dashboard();
    let runner = lending("runner", json!([{ "id": "runs", "view": "p/runs.js" }]));
    let none = Map::new();
    let added = [(&d, None), (&runner, None)];
    let not_owner = ask(&runner, json!({ "slot": "dashboard.panel" }), &added, &none);
    assert!(matches!(not_owner, Err(SlotCallRefusal::NotOwner { .. })));
    assert_eq!(not_owner.err().map(|e| e.code()), Some(-32001));
    // A prefix that only starts like the owner's id is not its own.
    let lookalike = ask(&d, json!({ "slot": "dashboardx.panel" }), &added, &none);
    assert!(matches!(lookalike, Err(SlotCallRefusal::NotOwner { .. })));
    let unknown = ask(&d, json!({ "slot": "dashboard.tiles" }), &added, &none);
    assert!(matches!(unknown, Err(SlotCallRefusal::NotOffered(_))));
    for slot in ["dashboard.sources", "dashboard.panel-menu"] {
        let refused = ask(&d, json!({ "slot": slot }), &added, &none);
        assert!(
            matches!(&refused, Err(SlotCallRefusal::NotView(s)) if s == slot),
            "{slot}: {refused:?}"
        );
        assert_eq!(refused.err().map(|e| e.code()), Some(-32602));
    }
    for bad in [
        json!({}),
        json!({ "slot": 3 }),
        json!({ "slot": "dashboard.panel", "x": 1 }),
    ] {
        let refused = ask(&d, bad.clone(), &added, &none);
        assert!(
            matches!(&refused, Err(SlotCallRefusal::Invalid(m)) if m.starts_with("slot.list:")),
            "{bad}: {refused:?}"
        );
    }
    assert!(ask(&d, json!({ "slot": "dashboard.panel" }), &added, &none).is_ok());
}

#[test]
fn lists_every_added_contributor_by_priority_with_its_entry_fields() -> Result<(), String> {
    let d = dashboard();
    let runner = lending(
        "runner",
        json!([
            { "id": "runs", "title": "Runs", "icon": "play", "view": "panels/runs.js",
              "description": "The latest runs and their state.", "width": 2, "height": 3,
              "undeclared": "dropped" },
            { "id": "last", "view": "panels/last.js", "height": "fit", "priority": 5 }
        ]),
    );
    let git = lending(
        "git",
        json!([{ "id": "branch", "view": "b.js", "priority": 5 }]),
    );
    let quiet = manifest("quiet", json!({}));
    // Its own entries are listed too: listing calls no one, so nothing waits on the owner.
    let own = manifest(
        "dashboard",
        json!({ "offer": dashboard().offer, "contribute": { "dashboard.panel": [
            { "id": "clock", "view": "clock.js" } ] } }),
    );
    let none = Map::new();
    let added = [(&own, None), (&runner, None), (&quiet, None), (&git, None)];
    let answer =
        ask(&d, json!({ "slot": "dashboard.panel" }), &added, &none).map_err(|e| e.to_string())?;
    // Priority first; ties in the order added, then the manifest's.
    assert_eq!(
        names(&answer),
        [
            "runner.last",
            "git.branch",
            "dashboard.clock",
            "runner.runs"
        ]
    );
    assert!(
        answer.unavailable.is_empty() && answer.errors.is_empty(),
        "{answer:?}"
    );
    let runs = &answer.contributions[3];
    assert_eq!(runs.title.as_deref(), Some("Runs"));
    assert_eq!(runs.icon.as_deref(), Some("play"));
    assert_eq!(runs.view, "panels/runs.js");
    assert_eq!(runs.priority, 0);
    assert_eq!(
        Value::Object(runs.entry.clone()),
        json!({ "description": "The latest runs and their state.", "width": 2, "height": 3 })
    );
    assert_eq!(
        Value::Object(answer.contributions[0].entry.clone()),
        json!({ "height": "fit" })
    );
    // The shape the owner gets on the wire.
    let wire = serde_json::to_value(&answer).map_err(|e| e.to_string())?;
    assert_eq!(
        wire["contributions"][3],
        json!({ "plugin": "runner", "id": "runs", "title": "Runs", "icon": "play",
            "view": "panels/runs.js", "priority": 0,
            "entry": { "description": "The latest runs and their state.", "width": 2,
                "height": 3 } })
    );
    assert_eq!(
        wire["contributions"][1],
        json!({ "plugin": "git", "id": "branch", "view": "b.js", "priority": 5, "entry": {} })
    );
    Ok(())
}

#[test]
fn an_entry_the_core_cannot_use_is_named_and_the_others_stand() -> Result<(), String> {
    let d = dashboard();
    let messy = lending(
        "messy",
        json!([
            { "id": "good", "view": "good.js" },
            { "view": "no-id.js" },
            { "id": "no-view" },
            // A bad `view` path refuses the whole manifest instead (slot_view_tests).
            { "id": "wide", "view": "w.js", "width": "2" },
            { "id": "tall", "view": "t.js", "height": true },
            { "id": "said", "view": "s.js", "description": 3 },
            { "id": "titled", "view": "t.js", "title": " " },
            { "id": "icon", "view": "i.js", "icon": "../x.svg" },
            { "id": "first", "view": "p.js", "priority": "high" },
            { "id": "good", "view": "again.js" },
            { "id": "file", "view": "f.js", "when": { "file": "**/*.rs" } },
            { "id": "context", "view": "c.js", "when": { "context": { "dir": true } } },
            { "id": "Bad Id", "view": "b.js" }
        ]),
    );
    let none = Map::new();
    let answer = ask(
        &d,
        json!({ "slot": "dashboard.panel" }),
        &[(&d, None), (&messy, None)],
        &none,
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(names(&answer), ["messy.good"]);
    let errors: Vec<(&str, &str)> = answer
        .errors
        .iter()
        .map(|e| (e.contribution.as_str(), e.message.as_str()))
        .collect();
    let why = |name: &str| -> String {
        errors.iter().find(|(n, _)| *n == name).map_or_else(
            || format!("{name}: not in {errors:?}"),
            |(_, m)| (*m).to_owned(),
        )
    };
    assert!(why("#1").contains("no `id`"), "{}", why("#1"));
    assert!(why("no-view").contains("no `view`"), "{}", why("no-view"));
    assert_eq!(why("wide"), "\"width\" must be integer");
    assert_eq!(why("tall"), "\"height\" must be integer or string");
    assert_eq!(why("said"), "\"description\" must be string");
    assert!(why("titled").contains("empty"), "{}", why("titled"));
    assert!(why("icon").contains(".."), "{}", why("icon"));
    assert!(why("first").contains("integer"), "{}", why("first"));
    assert!(why("good").contains("twice"), "{}", why("good"));
    assert!(why("file").contains("shell"), "{}", why("file"));
    assert!(why("context").contains("context"), "{}", why("context"));
    assert!(!why("Bad Id").contains("not in"), "{}", why("Bad Id"));
    assert_eq!(answer.errors.len(), 12, "{errors:?}");
    assert!(answer.errors.iter().all(|e| e.plugin.as_str() == "messy"));
    Ok(())
}

#[test]
fn when_is_judged_on_settings_and_the_workspace_folder() -> Result<(), String> {
    let d = dashboard();
    let git = lending(
        "git",
        json!([
            { "id": "branch", "view": "b.js", "when": { "workspaceHas": [".git/"] } },
            { "id": "svn", "view": "s.js", "when": { "workspaceHas": [".svn/"] } },
            { "id": "shown", "view": "c.js", "when": { "setting": { "panels": true } } }
        ]),
    );
    let on = Map::from_iter([("panels".to_owned(), json!(true))]);
    let off = Map::from_iter([("panels".to_owned(), json!(false))]);
    let slot = json!({ "slot": "dashboard.panel" });
    let with_on = ask(&d, slot.clone(), &[(&git, None)], &on).map_err(|e| e.to_string())?;
    assert_eq!(names(&with_on), ["git.branch", "git.shown"]);
    let with_off = ask(&d, slot, &[(&git, None)], &off).map_err(|e| e.to_string())?;
    assert_eq!(names(&with_off), ["git.branch"]);
    // A `when` that is false is not an error: the contribution is withheld, with why.
    assert!(with_off.errors.is_empty());
    let withheld = |plugin: &str, id: &str| -> Result<SlotWithheld, String> {
        Ok(SlotWithheld {
            plugin: PluginId::parse(plugin)?,
            id: id.into(),
            reason: SlotWithheldReason::When,
        })
    };
    assert_eq!(with_on.withheld, [withheld("git", "svn")?]);
    assert_eq!(
        with_off.withheld,
        [withheld("git", "svn")?, withheld("git", "shown")?]
    );
    let wire = serde_json::to_value(&with_off.withheld[0]).map_err(|e| e.to_string())?;
    assert_eq!(
        wire,
        json!({ "plugin": "git", "id": "svn", "reason": "when" })
    );
    Ok(())
}

#[test]
fn a_failed_contributor_is_unavailable_with_its_reason() -> Result<(), String> {
    let d = dashboard();
    let runner = lending("runner", json!([{ "id": "runs", "view": "r.js" }]));
    let git = lending("git", json!([{ "id": "branch", "view": "b.js" }]));
    let unrelated = manifest("unrelated", json!({}));
    let none = Map::new();
    let added = [
        (&runner, Some("exited with code 1: boom")),
        (&unrelated, Some("crashed too")),
        (&git, None),
    ];
    let answer =
        ask(&d, json!({ "slot": "dashboard.panel" }), &added, &none).map_err(|e| e.to_string())?;
    assert_eq!(names(&answer), ["git.branch"]);
    // Only a plugin that contributes to the slot is named: the chooser has no group for others.
    assert_eq!(
        answer.unavailable,
        vec![SlotUnavailable {
            plugin: PluginId::parse("runner")?,
            reason: SlotUnavailableReason::Failed,
            message: "exited with code 1: boom".into(),
        }]
    );
    let wire = serde_json::to_value(&answer.unavailable[0]).map_err(|e| e.to_string())?;
    assert_eq!(
        wire,
        json!({ "plugin": "runner", "reason": "failed", "message": "exited with code 1: boom" })
    );
    Ok(())
}

#[test]
fn nothing_added_lends_a_panel_is_an_empty_answer() -> Result<(), String> {
    let d = dashboard();
    let answer = ask(
        &d,
        json!({ "slot": "dashboard.panel" }),
        &[(&d, None)],
        &Map::new(),
    )
    .map_err(|e| e.to_string())?;
    let wire = serde_json::to_value(&answer).map_err(|e| e.to_string())?;
    assert_eq!(
        wire,
        json!({ "contributions": [], "unavailable": [], "errors": [],
            "plugins": [{ "id": "dashboard", "name": "dashboard" }], "withheld": [],
            "notAdded": [] })
    );
    // An answer of before `plugins` and `withheld` still reads.
    let old: SlotListAnswer =
        serde_json::from_value(json!({ "contributions": [], "unavailable": [], "errors": [] }))
            .map_err(|e| e.to_string())?;
    assert_eq!(old, SlotListAnswer::default());
    Ok(())
}

#[test]
fn filled_by_names_the_view_slots_a_contributor_fills() {
    let d = dashboard();
    let runner = lending("runner", json!([{ "id": "runs", "view": "r.js" }]));
    assert_eq!(filled_by(&d, &runner), ["dashboard.panel"]);
    // A data slot, a menu, an empty list, another owner's slot: no `slot.changed`.
    let data = manifest(
        "data",
        json!({ "contribute": { "dashboard.sources": [{ "handler": "h" }],
            "dashboard.panel": [], "files.editor.gutter": [{ "handler": "g" }] } }),
    );
    assert!(filled_by(&d, &data).is_empty());
    assert!(filled_by(&runner, &d).is_empty());
}

#[test]
fn every_added_plugin_is_named_in_the_order_added() -> Result<(), String> {
    let d = dashboard();
    let runner = manifest(
        "runner",
        json!({ "name": "Runner", "contribute": { "dashboard.panel": [
            { "id": "runs", "view": "r.js" } ] } }),
    );
    let quiet = manifest("quiet", json!({ "name": "Quiet one" }));
    let added = [(&runner, Some("boom")), (&d, None), (&quiet, None)];
    let answer = ask(
        &d,
        json!({ "slot": "dashboard.panel" }),
        &added,
        &Map::new(),
    )
    .map_err(|e| e.to_string())?;
    let wire = serde_json::to_value(&answer.plugins).map_err(|e| e.to_string())?;
    // A failed plugin and one that lends nothing are named too: only `added` decides.
    assert_eq!(
        wire,
        json!([
            { "id": "runner", "name": "Runner" },
            { "id": "dashboard", "name": "dashboard" },
            { "id": "quiet", "name": "Quiet one" }
        ])
    );
    Ok(())
}

/// What the Dashboard's Panel states read off one answer for a saved `<plugin>.<id>`.
fn state_of(answer: &SlotListAnswer, plugin: &str, id: &str) -> &'static str {
    let is = |p: &PluginId, i: &str| p.as_str() == plugin && i == id;
    if !answer.plugins.iter().any(|p| p.id.as_str() == plugin) {
        "not added"
    } else if answer
        .unavailable
        .iter()
        .any(|u| u.plugin.as_str() == plugin)
    {
        "failed"
    } else if answer.contributions.iter().any(|c| is(&c.plugin, &c.id)) {
        "offered"
    } else if answer.withheld.iter().any(|w| is(&w.plugin, &w.id)) {
        "withheld"
    } else if answer.errors.iter().any(|e| is(&e.plugin, &e.contribution)) {
        "broken"
    } else {
        "no longer offered"
    }
}

#[test]
fn a_saved_panel_s_state_is_told_apart_including_a_removed_plugin() -> Result<(), String> {
    let d = dashboard();
    let runner = lending(
        "runner",
        json!([
            { "id": "runs", "view": "r.js" },
            { "id": "svn", "view": "s.js", "when": { "workspaceHas": [".svn/"] } },
            { "id": "bad", "view": "b.js", "width": "wide" }
        ]),
    );
    let flaky = lending("flaky", json!([{ "id": "status", "view": "s.js" }]));
    // Added, but an update took its panel away: it lends nothing to the slot now.
    let git = manifest("git", json!({}));
    let none = Map::new();
    let slot = json!({ "slot": "dashboard.panel" });
    let all = [
        (&d, None),
        (&runner, None),
        (&flaky, Some("boom")),
        (&git, None),
    ];
    let answer = ask(&d, slot.clone(), &all, &none).map_err(|e| e.to_string())?;
    let saved = [
        ("runner", "runs", "offered"),
        ("runner", "svn", "withheld"),
        ("runner", "bad", "broken"),
        ("runner", "gone", "no longer offered"),
        ("git", "branch", "no longer offered"),
        ("flaky", "status", "failed"),
        ("notes", "today", "not added"),
    ];
    for (plugin, id, state) in saved {
        assert_eq!(state_of(&answer, plugin, id), state, "{plugin}.{id}");
    }
    // The runner removed from the workspace while its panel is saved: not added, no error.
    let removed = [(&d, None), (&flaky, Some("boom")), (&git, None)];
    let answer = ask(&d, slot, &removed, &none).map_err(|e| e.to_string())?;
    assert_eq!(state_of(&answer, "runner", "runs"), "not added");
    assert!(answer.errors.is_empty() && answer.withheld.is_empty());
    Ok(())
}

#[test]
fn hostile_entries_are_named_by_index_and_a_failed_plugin_lending_nothing_is_not_listed()
-> Result<(), String> {
    let d = dashboard();
    let odd = lending(
        "odd",
        json!([
            { "id": 7, "view": "n.js" },
            { "id": "hid", "view": "h.js", "when": { "workspaceHas": ["nope/"] } },
            { "id": "hid", "view": "h2.js" }
        ]),
    );
    let quiet = lending("quiet", json!([]));
    let none = Map::new();
    let answer = ask(
        &d,
        json!({ "slot": "dashboard.panel" }),
        &[(&odd, None), (&quiet, Some("crashed"))],
        &none,
    )
    .map_err(|e| e.to_string())?;
    let errors: Vec<&str> = answer
        .errors
        .iter()
        .map(|e| e.contribution.as_str())
        .collect();
    // An id that is not text is named by its place; an id withheld by its `when` is still seen.
    assert_eq!(errors, ["#0", "hid"], "{:?}", answer.errors);
    assert_eq!(answer.withheld.len(), 1);
    assert!(answer.unavailable.is_empty(), "quiet lends nothing");
    assert_eq!(answer.plugins.len(), 2);
    Ok(())
}
