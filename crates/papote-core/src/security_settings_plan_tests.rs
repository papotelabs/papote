//! A `papote.set_security_settings` call planned over settings written by hand: what a
//! change of a level, of the Always deny list and of the Risk sizes widens and narrows,
//! the names it refuses with the valid ones, and what changes nothing. The secrets (and the
//! refused `papotePermissions` section): `security_settings_reach_tests`; the card and the
//! results: `security_settings_card_tests`.

use super::*;
use crate::approval_levels::all;
use crate::permission_items::{Rule, Size, SizeCondition, State};
use crate::secret_store::service::PluginSecret;
use crate::secret_store::{KeyMode, SecretStoreStatus};
use crate::security_settings::{DeclaredSecrets, SecretsNow};
use crate::security_settings_tool::parse_set;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) fn item(text: &str) -> Item {
    Item::parse(text).unwrap()
}

pub(crate) fn rule(text: &str, state: State) -> Rule {
    Rule {
        item: item(text),
        size: SizeCondition::Any,
        state,
        once_a_turn: false,
    }
}

/// Papote's four levels and `mine` (Only most important, with two rows); no change in the
/// workspace; Papote's sizes, `git.push` declared large; GitHub's `token` set and `other` not,
/// and a link's secret no plugin declares.
pub(crate) fn now() -> SecurityNow {
    let mut mine = ApprovalLevel::preset(Preset::OnlyMostImportant);
    mine.id = "mine".into();
    mine.name = "Mine".into();
    mine.rules = vec![
        rule("program:bash", State::Ask),
        rule("tool:git.push", State::Deny),
    ];
    let secret = |id: &str, label: &str, set: bool| PluginSecret {
        id: id.into(),
        label: label.into(),
        description: "To call the API.".into(),
        set: Some(set),
    };
    SecurityNow {
        target: Default::default(),
        levels: all(&[mine]),
        always_deny: Vec::new(),
        sizes: RiskSizes::shipped(),
        declared: BTreeMap::from([("git.push".to_owned(), Size::Large)]),
        secrets: Some(SecretsNow {
            status: SecretStoreStatus {
                mode: KeyMode::Vault,
                locked: false,
                vault_available: true,
                created: true,
                problem: None,
            },
            plugins: vec![DeclaredSecrets {
                plugin: "github".into(),
                name: "GitHub".into(),
                secrets: vec![
                    secret("token", "Token", true),
                    secret("other", "Other", false),
                ],
            }],
            undeclared: vec!["secret:mcp/docs.token".into()],
            unread: None,
        }),
    }
}

pub(crate) fn planned(now: &SecurityNow, input: Value) -> Result<Plan, String> {
    plan(now, &parse_set(&input)?)
}

/// The lines of the plan's only step, as the card writes them.
pub(crate) fn lines(plan: &Plan) -> Vec<String> {
    assert_eq!(plan.steps.len(), 1, "{plan:?}");
    plan.steps[0]
        .lines
        .iter()
        .map(|l| format!("{}: {}", l.effect.word(), l.text))
        .collect()
}

#[test]
fn a_levels_new_rules_say_what_they_widen_and_narrow() {
    // Ask for shells keeps a row that asks (`network:*`): the locked rows still answer.
    let input = json!({ "approvalLevels": { "levels": [ { "id": "ask-large", "rules": [
        { "item": "program:bash", "state": "deny" },
        { "item": "tool:*", "size": "medium-or-large", "state": "allow" },
        { "item": "network:*", "state": "ask" } ] } ] } });
    let plan = planned(&now(), input).unwrap();
    assert_eq!(plan.areas(), [Area::ApprovalLevels]);
    let step = &plan.steps[0];
    assert_eq!(
        step.title,
        "Approval level Ask for shells (`ask-large`), in this workspace only"
    );
    let Op::SaveLevel(saved) = &step.op else {
        panic!("{:?}", step.op)
    };
    assert_eq!((saved.id.as_str(), saved.rules.len()), ("ask-large", 3));
    assert_eq!(saved.name, "Ask for shells", "the name is kept");
    let lines = lines(&plan);
    for line in [
        "Widens: `tool:*` · medium or large: ask → allow",
        "Widens: `agent.call:*`: ask → allow",
        "Widens: `settings.change:*`: ask → allow",
        "Widens: `plugin.add:*`: ask → allow",
        // A large one still asks: the locked row answers it first.
        "Widens: `tool.add:*` · small: ask → allow",
        "Widens: `tool.add:*` · medium: ask → allow",
        "Widens: `plugin.grant:*` · medium: ask → allow",
        "Narrows: `program:bash` (large): ask, once a turn → deny",
    ] {
        assert!(lines.contains(&line.to_owned()), "{line}: {lines:#?}");
    }
    assert!(!lines.iter().any(|l| l.contains("· large: ask → allow")));
    assert!(!lines.iter().any(|l| l.contains("never asks")));

    // Its last Ask row removed, Only most important never asks: said as a widening.
    let input = json!({ "approvalLevels": { "levels": [
        { "id": "important-only", "rules": [] } ] } });
    let plan = planned(&now(), input).unwrap();
    let quiet = self::lines(&plan);
    assert!(
        quiet.contains(&"Widens: `network:*`: ask → allow".to_owned()),
        "{quiet:#?}"
    );
    assert!(
        quiet.iter().any(|l| l.starts_with(
            "Widens: no row asks any more, so the level never asks: giving a plugin a large \
             permission"
        )),
        "{quiet:#?}"
    );
    // Everything else alone, and a row that changes no answer.
    let input = json!({ "approvalLevels": { "levels": [
        { "id": "never", "everythingElse": "ask" },
        { "id": "ask-every", "rules": [ { "item": "program:ffmpeg", "state": "ask" } ] } ] } });
    let plan = planned(&now(), input).unwrap();
    let said = |at: usize| -> Vec<&str> {
        let lines = plan.steps[at].lines.iter();
        lines.map(|l| l.text.as_str()).collect()
    };
    assert_eq!(
        said(0),
        [
            "Everything else: allow → ask",
            "a row asks again: giving a plugin a large permission, adding a large tool, deleting \
             a workspace and the person's own cards ask again",
        ]
    );
    assert_eq!(plan.steps[0].lines[0].effect, Effect::Narrows);
    assert_eq!(plan.steps[0].lines[1].effect, Effect::Narrows);
    assert_eq!(
        said(1),
        ["the rows change, but no act they name is answered differently"]
    );
    assert_eq!(plan.steps[1].lines[0].effect, Effect::Same);
}

#[test]
fn a_level_is_reset_only_when_it_is_papotes_and_differs() {
    let mut now = now();
    let reset =
        |id: &str| json!({ "approvalLevels": { "levels": [ { "id": id, "reset": true } ] } });
    assert!(planned(&now, reset("never")).unwrap().unchanged());
    assert_eq!(
        planned(&now, reset("mine")).unwrap_err(),
        "\"mine\" is not one of Papote's levels: it has nothing to go back to; Papote's \
         levels: ask-every (Ask every), ask-large (Ask for shells), important-only (Only most \
         important), never (Never ask)"
    );
    assert_eq!(
        planned(&now, reset("strict")).unwrap_err(),
        "unknown approval level \"strict\"; the levels: ask-every (Ask every), ask-large (Ask \
         for shells), important-only (Only most important), never (Never ask), mine (Mine)"
    );
    // Edited: Never ask asks before a shell. The reset widens it again, and it never asks.
    now.levels[3]
        .rules
        .insert(0, rule("program:bash", State::Ask));
    let plan = planned(&now, reset("never")).unwrap();
    assert_eq!(plan.steps[0].op, Op::ResetLevel("never".into()));
    let lines = lines(&plan);
    assert_eq!(lines[0], "Widens: `program:bash` (large): ask → allow");
    assert!(
        lines[1].starts_with("Widens: no row asks any more"),
        "{lines:?}"
    );
    assert_eq!(lines.len(), 2);
    // The rules it has already: nothing to do.
    let same = json!({ "approvalLevels": { "levels": [ { "id": "never", "rules": [
        { "item": "program:bash", "state": "ask" } ], "everythingElse": "allow" } ] } });
    assert!(planned(&now, same).unwrap().unchanged());
}

#[test]
fn an_item_added_to_always_deny_narrows_and_one_removed_widens() {
    let mut now = now();
    let deny = |items: Value| json!({ "approvalLevels": { "alwaysDeny": items } });
    let plan = planned(&now, deny(json!(["program:docker", " program:docker "]))).unwrap();
    assert_eq!(plan.areas(), [Area::ApprovalLevels]);
    assert_eq!(plan.steps[0].title, "Always deny, in this workspace only");
    assert_eq!(
        plan.steps[0].op,
        Op::SaveAlwaysDeny(vec![item("program:docker")]),
        "each item once"
    );
    assert_eq!(
        lines(&plan),
        ["Narrows: `program:docker`: always denied, with no card, whatever the level says"]
    );
    now.always_deny = vec![
        item("program:docker"),
        item("network:https://*.example.com"),
    ];
    // Removing a row widens: the levels answer it again.
    let plan = planned(&now, deny(json!(["network:https://*.example.com"]))).unwrap();
    assert_eq!(
        lines(&plan),
        ["Widens: `program:docker`: no longer always denied; the levels answer it again"]
    );
    // The same list: nothing to do; another order: saved, nothing answered otherwise.
    let same = deny(json!(["program:docker", "network:https://*.example.com"]));
    assert!(planned(&now, same).unwrap().unchanged());
    let turned = deny(json!(["network:https://*.example.com", "program:docker"]));
    assert_eq!(
        planned(&now, turned).unwrap().steps[0].lines[0].effect,
        Effect::Same
    );
    // An item that is none is refused with the kinds.
    assert!(planned(&now, deny(json!(["nope:x"]))).is_err());
}

#[test]
fn the_template_is_named_in_every_title_of_a_change_aimed_at_it() {
    let mut now = now();
    now.target = crate::security_settings_tool::LevelsTarget::Template;
    let input = json!({ "approvalLevels": { "target": "template",
        "levels": [ { "id": "never", "everythingElse": "ask" } ],
        "alwaysDeny": ["program:docker"] } });
    let plan = planned(&now, input).unwrap();
    let titles: Vec<&str> = plan.steps.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Approval level Never ask (`never`), in the template for new workspaces (no \
             workspace made before changes)",
            "Always deny, in the template for new workspaces (no workspace made before changes)",
        ]
    );
    let unknown = json!({ "approvalLevels": { "target": "everywhere", "alwaysDeny": [] } });
    assert_eq!(
        planned(&now, unknown).unwrap_err(),
        "unknown target \"everywhere\"; the targets: workspace, template"
    );
    let alone = json!({ "approvalLevels": { "target": "template" } });
    assert!(
        planned(&now, alone)
            .unwrap_err()
            .starts_with("invalid params: ")
    );
}

#[test]
fn a_size_is_judged_by_the_levels_as_the_same_call_leaves_them() {
    // Mine now denies all but large `ffmpeg`, which the same call makes large: the size step,
    // applied after the level's, lets `ffmpeg` through in Mine.
    let input = json!({
        "approvalLevels": { "levels": [ { "id": "mine", "everythingElse": "deny",
            "rules": [ { "item": "program:ffmpeg", "size": "large", "state": "allow" } ] } ] },
        "riskSizes": { "rows": [ { "item": "program:ffmpeg", "size": "large" } ] } });
    let plan = planned(&now(), input).unwrap();
    assert_eq!(plan.areas(), [Area::ApprovalLevels, Area::RiskSizes]);
    let sizes = &plan.steps[1];
    let widens = sizes
        .lines
        .iter()
        .find(|l| l.effect == Effect::Widens && l.text.contains("Mine: deny → allow"));
    assert!(widens.is_some(), "{:?}", sizes.lines);
}

#[test]
fn a_size_made_smaller_widens_and_a_larger_one_narrows() {
    let now = now();
    let rows = |rows: Value| json!({ "riskSizes": { "rows": rows } });
    let plan = planned(
        &now,
        rows(json!([
            { "item": "program:bash", "size": "small" },
            { "item": "program:ffmpeg", "size": "large" },
            { "item": "tool:papote.set_settings", "size": null },
            { "item": "tool:git.push", "size": "small" },
            { "item": "settings.change:riskSizes", "size": "small" },
            { "item": "program:sh", "size": "large" }
        ])),
    )
    .unwrap();
    assert_eq!(plan.areas(), [Area::RiskSizes]);
    assert_eq!(plan.steps[0].title, "Risk sizes");
    // Each judged by the levels whose answer it moves, and only by them.
    assert_eq!(
        lines(&plan),
        [
            "Widens: `program:bash`: large → small; Ask for shells: ask, once a turn → allow",
            // Granting a program is judged at its size: past the locked `plugin.grant:*` ·
            // large.
            "Widens: `program:bash`: large → small; `plugin.grant:*:program:bash`, large → \
             small: Only most important: ask → allow, Mine: ask → allow",
            // A core tool with no row takes Papote's size for it.
            "No effect: `tool:papote.set_settings`, its row removed: stays large",
            "Narrows: `program:ffmpeg`, a new row: medium → large; Ask for shells: allow → ask, \
             once a turn",
            "Narrows: `program:ffmpeg`, a new row: medium → large; `plugin.grant:*:program:ffmpeg`, \
             medium → large: Only most important: allow → ask, Mine: allow → ask",
            // Its plugin declares it large: the row overrides that. Mine denies it at any size.
            "Widens: `tool:git.push`, a new row: large → small; Ask for shells: ask → allow",
            // Adding it to a conversation is judged at its size, past the locked
            // `tool.add:*` · large.
            "Widens: `tool:git.push`, a new row: large → small; `tool.add:git.push`, large → \
             small: Only most important: ask → allow, Mine: ask → allow",
            // No row makes a security setting's change smaller.
            "No effect: `settings.change:riskSizes`, a new row: stays large",
        ]
    );
    let Op::SaveSizes(saved) = &plan.steps[0].op else {
        panic!("{:?}", plan.steps[0].op)
    };
    assert_eq!(saved.len(), now.sizes.rows().len() + 2);
    let size = |text: &str| saved.iter().find(|r| r.item == item(text)).map(|r| r.size);
    assert_eq!(size("program:bash"), Some(Size::Small));
    assert_eq!(size("tool:papote.set_settings"), None);
    assert_eq!(size("program:sh"), Some(Size::Large), "unchanged, kept");

    // The size it has, and Papote's table over Papote's table: nothing to do.
    let same = rows(json!([ { "item": "program:bash", "size": "large" } ]));
    assert!(planned(&now, same).unwrap().unchanged());
    let reset = json!({ "riskSizes": { "reset": true } });
    assert!(planned(&now, reset.clone()).unwrap().unchanged());
    // A row to remove that is not there is refused with the rows of its kind.
    let gone = rows(json!([ { "item": "capability:terminal", "size": null } ]));
    assert_eq!(
        planned(&now, gone).unwrap_err(),
        "the Risk sizes table has no row capability:terminal; its capability rows: \
         capability:clipboard.write, capability:capture.window, capability:conversations.read, \
         capability:provider.detect"
    );

    // Edited, then reset: each row that differs from Papote's is said.
    let mut edited = now.clone();
    edited.sizes.set(item("program:bash"), Size::Small);
    edited
        .sizes
        .set(item("network:https://crates.io"), Size::Large);
    let plan = planned(&edited, reset).unwrap();
    assert_eq!(plan.steps[0].op, Op::ResetSizes);
    assert_eq!(plan.steps[0].title, "Risk sizes, Papote's table again");
    assert_eq!(
        lines(&plan),
        [
            "Narrows: `program:bash`: small → large; Ask for shells: allow → ask, once a turn",
            "Narrows: `program:bash`: small → large; `plugin.grant:*:program:bash`, small → \
             large: Only most important: allow → ask, Mine: allow → ask",
            // No level answers a host by its size, but granting it is judged at its size.
            "Widens: `network:https://crates.io`, its row removed: large → small; \
             `plugin.grant:*:network:https://crates.io`, large → small: Only most important: \
             ask → allow, Mine: ask → allow",
        ]
    );
}

#[test]
fn a_list_too_long_is_refused_before_any_card() {
    let many = |n: usize| -> Vec<Value> {
        (0..n)
            .map(|i| json!({ "item": format!("program:p{i}"), "state": "ask" }))
            .collect()
    };
    let level = json!({ "approvalLevels": { "levels": [ { "id": "mine", "rules": many(201) } ] } });
    assert_eq!(
        planned(&now(), level).unwrap_err(),
        "a level has at most 200 rows"
    );
    let items: Vec<String> = (0..201).map(|i| format!("program:p{i}")).collect();
    let denied = json!({ "approvalLevels": { "alwaysDeny": items } });
    assert_eq!(
        planned(&now(), denied).unwrap_err(),
        "the Always deny list has at most 200 rows"
    );
    let rows: Vec<Value> = (0..470)
        .map(|i| json!({ "item": format!("program:p{i}"), "size": "small" }))
        .collect();
    assert_eq!(
        planned(&now(), json!({ "riskSizes": { "rows": rows } })).unwrap_err(),
        "the Risk sizes table has at most 500 rows"
    );
}
