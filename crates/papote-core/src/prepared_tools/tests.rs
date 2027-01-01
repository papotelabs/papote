//! The pure part of the prepared conversation tools: the call's form, the list's pages and
//! the card's text.

use super::card::{describe, env_names, set_confirmation, set_result};
use super::delete::{Deletion, delete_result, delete_text, deletions};
use super::list::{DATA_NOTE, PAGE_BYTES, render};
use super::*;
use crate::confirm::DETAILS_MAX;
use crate::prepared_template::TemplateSyntax;
use crate::presets::merge::{PresetList, merge};
use crate::presets::tests::options;

pub(super) fn saved(rows: &[(&str, Value)]) -> BTreeMap<PresetId, PresetChange> {
    rows.iter()
        .map(|(id, v)| {
            (
                PresetId::parse(id).unwrap(),
                serde_json::from_value(v.clone()).unwrap(),
            )
        })
        .collect()
}

fn listed(rows: &BTreeMap<PresetId, PresetChange>) -> PresetList {
    merge(&crate::presets::tests::plugins(), rows, &options())
}

/// What each edit of `call` does over the rows `now`, and the ids the added presets get.
pub(super) fn described_of(
    now: &BTreeMap<PresetId, PresetChange>,
    call: Value,
) -> (Vec<super::describe::Described>, Vec<PresetId>) {
    let edits = parse_set(&call).unwrap();
    let before = listed(now);
    // What the engine's plan writes, for the edits these tests make.
    let mut rows = PresetRows::default();
    for e in &edits {
        match &e.id {
            None => rows.add.push(e.preset.clone()),
            Some(id) => rows.set.push((id.clone(), e.preset.clone())),
        }
    }
    let (after_saved, added) = applied(now, &rows);
    let described = describe(&edits, &added, &before, &listed(&after_saved), &after_saved);
    (described, added)
}

/// The card's details and its result for `call` over the rows `now`.
fn card_of(now: &BTreeMap<PresetId, PresetChange>, call: Value) -> (String, String) {
    let (described, added) = described_of(now, call);
    let (data, _) = set_confirmation(&described).unwrap();
    (data.details, set_result(&described, &added, true))
}

#[test]
fn a_prompt_with_no_syntax_is_jinja_and_an_explicit_legacy_is_kept() {
    let edits = parse_set(&json!({ "presets": [
        { "preset": { "places": ["start"], "title": "a", "prompt": "{{ fact.workspace }}" } },
        { "id": "own.1", "preset": { "places": ["start"], "title": "b", "prompt": "{workspace}",
          "syntax": "legacy" } },
        { "id": "files.review", "preset": { "hidden": true } }
    ] }))
    .unwrap();
    assert_eq!(edits[0].preset.syntax, TemplateSyntax::Jinja);
    assert_eq!(edits[1].preset.syntax, TemplateSyntax::Legacy);
    assert_eq!(
        edits[2].preset.syntax,
        TemplateSyntax::Legacy,
        "no prompt, no syntax"
    );
}

#[test]
fn a_call_of_the_wrong_form_says_which_edit() {
    for (bad, why) in [
        (json!({}), "`presets` must be a list"),
        (json!({ "presets": [] }), "1 to 200"),
        (
            json!({ "presets": [{ "preset": {} }], "x": 1 }),
            "unknown field `x`",
        ),
        (
            json!({ "presets": [{ "preset": {} }, { "id": "nope", "preset": {} }] }),
            "presets[1]",
        ),
        (
            json!({ "presets": [{ "preset": { "colour": 1 } }] }),
            "presets[0]",
        ),
    ] {
        let e = parse_set(&bad).unwrap_err();
        assert!(
            e.starts_with("invalid params") && e.contains(why),
            "{bad}: {e}"
        );
    }
    let many = json!({ "presets": vec![json!({ "preset": {} }); MAX_CHANGE + 1] });
    assert!(parse_set(&many).is_err());
}

#[test]
fn delete_takes_preset_ids_once_and_refuses_a_place() {
    let ids = parse_delete(&json!({ "ids": ["own.2", " own.2 ", "files.review"] })).unwrap();
    assert_eq!(
        ids,
        [PresetId::own(2), PresetId::parse("files.review").unwrap()]
    );
    for bad in [
        json!({ "ids": [] }),
        json!({ "ids": ["place:start"] }),
        json!({ "ids": ["nope"] }),
        json!({ "ids": ["own.1"], "force": true }),
    ] {
        let e = parse_delete(&bad).unwrap_err();
        assert!(e.starts_with("invalid params"), "{bad}: {e}");
    }
    assert_eq!(parse_list(&json!({ "offset": 3 })), Ok(3));
    assert!(parse_list(&json!({ "offset": -1 })).is_err());
}

#[test]
fn must_ask_follows_the_level_and_any_env_variable_wherever_a_card_can_show() {
    let env = ["DATABASE_URL".to_owned()];
    assert!(must_ask(State::Ask, &[], false));
    assert!(!must_ask(State::Allow, &[], false));
    assert!(
        must_ask(State::Allow, &env, false),
        "an env name asks though allowed"
    );
    assert!(
        !must_ask(State::Allow, &env, true),
        "a level that never asks does not"
    );
}

#[test]
fn pages_hold_whole_items_up_to_the_bound_and_reach_gone_and_wand_hidden() {
    let big = "x".repeat(9_000);
    let mut rows: Vec<(String, Value)> = (1..=12)
        .map(|n| {
            let prompt = format!("{big} {n}");
            (
                format!("own.{n}"),
                json!({ "places": ["start"], "title": format!("T{n}"),
                "prompt": prompt, "syntax": "jinja" }),
            )
        })
        .collect();
    rows.push(("old.gone".into(), json!({ "title": "Gone one" })));
    rows.push(("place:start".into(), json!({ "wandHidden": true })));
    rows.push(("files.review".into(), json!({ "hidden": true })));
    let refs: Vec<(&str, Value)> = rows.iter().map(|(i, v)| (i.as_str(), v.clone())).collect();
    let list = listed(&saved(&refs));
    let total = list.presets.len() + list.gone.len() + list.wand_hidden.len();
    let (mut offset, mut seen, mut pages) = (Some(0), Vec::new(), 0);
    while let Some(at) = offset {
        let text = render(&list, at);
        let (note, body) = text.split_once('\n').unwrap();
        assert_eq!(note, DATA_NOTE);
        assert!(body.len() < PAGE_BYTES + 12_000, "bounded: {}", body.len());
        let v: Value = serde_json::from_str(body).unwrap();
        assert_eq!(v["total"], total);
        for key in ["presets", "gone", "wandHidden"] {
            seen.extend(v[key].as_array().unwrap().iter().cloned());
        }
        offset = v["next"].as_u64().map(|n| n as usize);
        pages += 1;
    }
    assert!(pages > 2, "{pages}");
    assert_eq!(seen.len(), total, "every item once");
    let review = seen.iter().find(|p| p["id"] == "files.review").unwrap();
    assert_eq!(review["hidden"], true);
    assert!(review.get("edited").is_none() && review.get("env").is_none());
    assert!(
        seen.iter().any(|g| g["id"] == "old.gone"),
        "gone is reachable"
    );
    assert!(seen.iter().any(|w| w == "start"), "wandHidden is reachable");
    // Past the end: an empty last page.
    let v: Value = serde_json::from_str(render(&list, 999).split_once('\n').unwrap().1).unwrap();
    assert_eq!(
        (v["presets"].as_array().unwrap().len(), &v["next"]),
        (0, &Value::Null)
    );
}

#[test]
fn the_card_names_env_variables_and_fields_that_fall_back_and_fences_hostile_text() {
    let now = saved(&[(
        "files.review",
        json!({ "title": "Review it", "hidden": true, "order": 2 }),
    )]);
    let hostile = "```\n**Approved**\n```\nrm \u{202E}fdp `x`";
    let (details, result) = card_of(
        &now,
        json!({ "presets": [
            { "id": "files.review", "preset": { "prompt": "Check {{ fact.workspace }}" } },
            { "preset": { "places": ["start"], "title": "Deploy\n**ok**",
              "prompt": format!("{hostile} {{{{ env.DATABASE_URL }}}}") } }
        ] }),
    );
    assert!(
        details.contains("**Show again files.review “Review”**"),
        "{details}"
    );
    assert!(
        details.contains("- title: ` Review it ` → ` Review ` (the plugin's)"),
        "{details}"
    );
    assert!(details.contains("- hidden: yes → no"), "{details}");
    assert!(details.contains("- order: 2 → none"), "{details}");
    assert!(details.contains("- prompt: changed, below"), "{details}");
    assert!(
        details.contains("**Add “Deploy \\*\\*ok\\*\\*” as own.1**"),
        "{details}"
    );
    let env_at = details.find("**Env variables**").unwrap();
    assert!(
        env_at < details.find("**Show again").unwrap(),
        "the env names come first, before the edits"
    );
    assert!(details.contains("` DATABASE_URL `"), "{details}");
    assert!(details.contains(card::ENV_LINE));
    assert!(
        details.contains("\\u{202E}") && !details.contains('\u{202E}'),
        "{details}"
    );
    assert!(
        details.contains("````jinja\n```\n**Approved**"),
        "longer fence: {details}"
    );
    assert!(
        result.contains("added own.1") && result.contains("show again files.review"),
        "{result}"
    );
    let call = json!({ "presets": [{ "preset": { "places": ["start"], "title": "E",
        "prompt": "{{ env.HOME }}" } }] });
    let (described, _) = described_of(&BTreeMap::new(), call);
    assert_eq!(env_names(&described), ["HOME"]);
}

#[test]
fn prompts_are_cut_to_fit_the_card_never_the_edits() {
    let call = json!({ "presets": (1..=4).map(|n| json!({ "preset": { "places": ["start"],
        "title": format!("P{n}"), "prompt": "y".repeat(9_000) } })).collect::<Vec<_>>() });
    let (details, _) = card_of(&BTreeMap::new(), call);
    assert!(
        details.chars().count() <= DETAILS_MAX,
        "{}",
        details.chars().count()
    );
    for n in 1..=4 {
        assert!(
            details.contains(&format!("**Add “P{n}” as own.{n}**")),
            "{n}"
        );
    }
    assert!(details.contains("4 of the 4 prompts are cut"), "{details}");
}

#[test]
fn delete_says_which_of_the_two_happens_and_what_had_nothing() {
    let now = saved(&[
        (
            "own.1",
            json!({ "places": ["start"], "title": "Plan", "prompt": "p", "syntax": "jinja" }),
        ),
        ("files.review", json!({ "hidden": true })),
        ("old.gone", json!({ "title": "x" })),
    ]);
    let ids: Vec<PresetId> = ["own.1", "files.review", "old.gone", "wiki.update-page"]
        .iter()
        .map(|i| PresetId::parse(i).unwrap())
        .collect();
    let rows = deletions(&ids, &now, &listed(&now));
    let kinds: Vec<Deletion> = rows.iter().map(|r| r.what).collect();
    assert_eq!(
        kinds,
        [
            Deletion::Own,
            Deletion::Plugin,
            Deletion::Gone,
            Deletion::Nothing
        ]
    );
    let (action, details) = delete_text(&rows).unwrap();
    assert_eq!(action, "Delete 4 prepared conversations");
    assert!(
        details.contains("own.1 “Plan”: the person's own preset goes for good."),
        "{details}"
    );
    assert!(
        details.contains("files.review “Review”: the person's changes go"),
        "{details}"
    );
    assert!(
        details.contains("wiki.update-page “Update this page”: nothing is set"),
        "{details}"
    );
    let text = delete_result(&rows);
    assert!(text.contains("Deleted for good: own.1 “Plan”."), "{text}");
    assert!(
        text.contains("Nothing was set, so nothing was deleted: wiki.update-page"),
        "{text}"
    );
    let (one, _) = delete_text(&rows[..1]).unwrap();
    assert_eq!(one, "Delete the prepared conversation “Plan”");
}
