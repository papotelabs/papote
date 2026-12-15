//! A `papote.set_security_settings` call planned over settings written by hand: what a
//! change of a level, of a workspace's part of one and of the Risk sizes widens and narrows,
//! the names it refuses with the valid ones, and what changes nothing. Papote's own
//! permissions and the secrets: `security_settings_reach_tests`; the card and the results:
//! `security_settings_card_tests`.

use super::*;
use crate::approval_levels::all;
use crate::command::grant::CoreGrant;
use crate::permission_items::{Rule, Size, SizeCondition, State, StateOverride};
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

/// Papote's four levels and `mine` (Never ask, with two rows); no change in the workspace;
/// Papote's sizes, `git.push` declared large; `cargo` and crates.io granted, `docker` blocked;
/// GitHub's `token` set and `other` not, and a link's secret no plugin declares.
pub(crate) fn now() -> SecurityNow {
    let mut mine = ApprovalLevel::preset(Preset::NeverAsk);
    mine.id = "mine".into();
    mine.name = "Mine".into();
    mine.rules = vec![
        rule("program:bash", State::Ask),
        rule("tool:git.push", State::Deny),
    ];
    let mut grant = CoreGrant::default();
    grant.add_program("cargo", None).unwrap();
    grant.add_host("https://crates.io").unwrap();
    grant.block_item(item("program:docker"));
    let secret = |id: &str, label: &str, set: bool| PluginSecret {
        id: id.into(),
        label: label.into(),
        description: "To call the API.".into(),
        set: Some(set),
    };
    SecurityNow {
        levels: all(&[mine]),
        overrides: Vec::new(),
        sizes: RiskSizes::shipped(),
        declared: BTreeMap::from([("git.push".to_owned(), Size::Large)]),
        grant: Some(grant),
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
    let input = json!({ "approvalLevels": { "levels": [ { "id": "important-only", "rules": [
        { "item": "program:bash", "state": "deny" },
        { "item": "tool:*", "size": "medium-or-large", "state": "allow" } ] } ] } });
    let plan = planned(&now(), input).unwrap();
    assert_eq!(plan.areas(), [Area::ApprovalLevels]);
    let step = &plan.steps[0];
    assert_eq!(
        step.title,
        "Approval level Only most important (`important-only`), in every workspace"
    );
    let Op::SaveLevel(saved) = &step.op else {
        panic!("{:?}", step.op)
    };
    assert_eq!(
        (saved.id.as_str(), saved.rules.len()),
        ("important-only", 2)
    );
    assert_eq!(saved.name, "Only most important", "the name is kept");
    let lines = lines(&plan);
    for line in [
        "Widens: `tool:*` · medium or large: ask → allow",
        "Widens: `agent.call:*`: ask → allow",
        "Widens: `settings.change:*`: ask → allow",
        "Widens: `page:*`: ask → allow",
        // A large one still asks: the locked row answers it first.
        "Widens: `tool.add:*` · small: ask → allow",
        "Widens: `tool.add:*` · medium: ask → allow",
        "Widens: `plugin.grant:*` · medium: ask → allow",
        "Narrows: `program:bash` (large): allow → deny",
    ] {
        assert!(lines.contains(&line.to_owned()), "{line}: {lines:#?}");
    }
    assert!(!lines.iter().any(|l| l.contains("· large: ask → allow")));

    // Everything else alone, and a row that changes no answer.
    let input = json!({ "approvalLevels": { "levels": [
        { "id": "never", "everythingElse": "ask" },
        { "id": "ask-every", "rules": [ { "item": "program:cargo", "state": "ask" } ] } ] } });
    let plan = planned(&now(), input).unwrap();
    let said = |at: usize| -> Vec<&str> {
        let lines = plan.steps[at].lines.iter();
        lines.map(|l| l.text.as_str()).collect()
    };
    assert_eq!(said(0), ["Everything else: allow → ask"]);
    assert_eq!(plan.steps[0].lines[0].effect, Effect::Narrows);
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
    // Edited: Never ask asks before a shell. The reset widens it again.
    now.levels[3].rules = vec![rule("program:bash", State::Ask)];
    let plan = planned(&now, reset("never")).unwrap();
    assert_eq!(plan.steps[0].op, Op::ResetLevel("never".into()));
    assert_eq!(
        lines(&plan),
        ["Widens: `program:bash` (large): ask → allow"]
    );
    // The rules it has already: nothing to do.
    let same = json!({ "approvalLevels": { "levels": [ { "id": "never", "rules": [
        { "item": "program:bash", "state": "ask" } ], "everythingElse": "allow" } ] } });
    assert!(planned(&now, same).unwrap().unchanged());
}

#[test]
fn a_workspaces_change_is_read_against_the_level_and_names_its_rows() {
    let mut now = now();
    let change = |what: Value| {
        let mut entry = json!({ "level": "important-only" });
        entry
            .as_object_mut()
            .unwrap()
            .extend(what.as_object().unwrap().clone());
        json!({ "approvalLevels": { "workspaceChanges": [entry] } })
    };
    let states = change(
        json!({ "states": [ { "item": "page:*", "state": "allow" } ],
        "added": [ { "item": "program:cargo", "state": "deny" } ] }),
    );
    let plan = planned(&now, states).unwrap();
    assert_eq!(
        plan.steps[0].title,
        "Approval level Only most important (`important-only`), in this workspace only"
    );
    assert_eq!(
        lines(&plan),
        [
            "Widens: `page:*`: ask → allow",
            "Narrows: `program:cargo` (medium): allow → deny",
        ]
    );
    let Op::SaveOverride(saved) = plan.steps[0].op.clone() else {
        panic!("{:?}", plan.steps[0].op)
    };
    assert_eq!(saved.added, [rule("program:cargo", State::Deny)]);
    assert_eq!(
        saved.states,
        [StateOverride {
            item: item("page:*"),
            size: SizeCondition::Any,
            state: State::Allow
        }]
    );

    // A row the level has not is refused with its rows.
    let missing = change(json!({ "states": [ { "item": "program:*", "state": "allow" } ] }));
    assert_eq!(
        planned(&now, missing).unwrap_err(),
        "the level \"important-only\" has no row `program:*`; its rows: `tool:*` · medium or \
         large, `agent.call:*`, `settings.change:*`, `plugin.add:*`, `tool.add:*`, \
         `plugin.grant:*`, `page:*`"
    );
    let unknown = json!({ "approvalLevels": { "workspaceChanges": [
        { "level": "strict", "revert": true } ] } });
    assert!(
        planned(&now, unknown)
            .unwrap_err()
            .starts_with("unknown approval level \"strict\"")
    );

    // Nothing to revert; then, once saved, the revert narrows what the change widened, and
    // only the part given is replaced.
    assert!(
        planned(&now, change(json!({ "revert": true })))
            .unwrap()
            .unchanged()
    );
    now.overrides = vec![saved.clone()];
    let plan = planned(&now, change(json!({ "revert": true }))).unwrap();
    assert_eq!(
        plan.steps[0].op,
        Op::RevertOverride("important-only".into())
    );
    assert_eq!(
        lines(&plan),
        [
            "Widens: `program:cargo` (medium): deny → allow",
            "Narrows: `page:*`: allow → ask",
        ]
    );
    let plan = planned(
        &now,
        change(json!({ "added": [], "everythingElse": "ask" })),
    )
    .unwrap();
    let Op::SaveOverride(kept) = &plan.steps[0].op else {
        panic!("{:?}", plan.steps[0].op)
    };
    assert!(kept.added.is_empty());
    assert_eq!(kept.states, saved.states, "what was not named is kept");
    assert_eq!(kept.everything_else, Some(State::Ask));
    // Emptied whole, it is a revert.
    let emptied = change(json!({ "added": [], "states": [], "everythingElse": null }));
    let plan = planned(&now, emptied).unwrap();
    assert_eq!(
        plan.steps[0].op,
        Op::RevertOverride("important-only".into())
    );
}

#[test]
fn a_workspaces_change_is_read_against_the_level_as_the_same_call_leaves_it() {
    // The level stops asking for pages; the workspace's row then asks again, there only.
    let input = json!({ "approvalLevels": {
        "levels": [ { "id": "never", "rules": [ { "item": "page:*", "state": "deny" } ] } ],
        "workspaceChanges": [ { "level": "never",
            "states": [ { "item": "page:*", "state": "ask" } ] } ] } });
    let plan = planned(&now(), input).unwrap();
    assert_eq!(plan.steps.len(), 2);
    assert_eq!(plan.areas(), [Area::ApprovalLevels], "one act for both");
    let texts = |at: usize| plan.steps[at].lines[0].text.clone();
    assert_eq!(texts(0), "`page:*`: allow → deny");
    assert_eq!(texts(1), "`page:*`: deny → ask");
    assert_eq!(plan.steps[1].lines[0].effect, Effect::Widens);
}

#[test]
fn a_size_is_judged_by_the_levels_as_the_same_call_leaves_them() {
    // Mine now denies all but large `cargo`, which the same call makes large: the size step,
    // applied after the level's, lets `cargo` through in Mine.
    let input = json!({
        "approvalLevels": { "levels": [ { "id": "mine", "everythingElse": "deny",
            "rules": [ { "item": "program:cargo", "size": "large", "state": "allow" } ] } ] },
        "riskSizes": { "rows": [ { "item": "program:cargo", "size": "large" } ] } });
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
fn a_size_is_judged_by_the_workspaces_change_as_the_same_call_leaves_it() {
    let input = json!({
        "approvalLevels": { "workspaceChanges": [ { "level": "mine", "everythingElse": "deny",
            "added": [ { "item": "program:cargo", "size": "large", "state": "allow" } ] } ] },
        "riskSizes": { "rows": [ { "item": "program:cargo", "size": "large" } ] } });
    let plan = planned(&now(), input).unwrap();
    let sizes = plan.steps.last().unwrap();
    assert_eq!(sizes.area, Area::RiskSizes);
    let here = "Mine in this workspace: deny → allow";
    assert!(
        sizes
            .lines
            .iter()
            .any(|l| l.effect == Effect::Widens && l.text.contains(here)),
        "{:?}",
        sizes.lines
    );
}

#[test]
fn a_size_made_smaller_widens_and_a_larger_one_narrows() {
    let now = now();
    let rows = |rows: Value| json!({ "riskSizes": { "rows": rows } });
    let plan = planned(
        &now,
        rows(json!([
            { "item": "program:bash", "size": "small" },
            { "item": "program:cargo", "size": "large" },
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
             small: Never ask: ask → allow, Mine: ask → allow",
            // A core tool with no row takes Papote's size for it.
            "No effect: `tool:papote.set_settings`, its row removed: stays large",
            "Narrows: `program:cargo`, a new row: medium → large; Ask for shells: allow → ask, \
             once a turn",
            "Narrows: `program:cargo`, a new row: medium → large; `plugin.grant:*:program:cargo`, \
             medium → large: Never ask: allow → ask, Mine: allow → ask",
            // Its plugin declares it large: the row overrides that. Mine denies it at any size.
            "Widens: `tool:git.push`, a new row: large → small; Ask for shells: ask → allow, \
             Only most important: ask → allow",
            // Adding it to a conversation is judged at its size, past the locked
            // `tool.add:*` · large.
            "Widens: `tool:git.push`, a new row: large → small; `tool.add:git.push`, large → \
             small: Never ask: ask → allow, Mine: ask → allow",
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
         capability:clipboard.write, capability:capture.window"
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
             large: Never ask: allow → ask, Mine: allow → ask",
            // No level answers a host by its size, but granting it is judged at its size.
            "Widens: `network:https://crates.io`, its row removed: large → small; \
             `plugin.grant:*:network:https://crates.io`, large → small: Never ask: ask → allow, \
             Mine: ask → allow",
        ]
    );
}

#[test]
fn a_levels_change_says_what_it_does_under_this_workspaces_own_changes() {
    // The workspace denies bash in Mine; Mine drops its bash row, so bash is allowed there
    // too, from deny rather than from ask.
    let mut now = now();
    now.overrides = vec![LevelOverride {
        level: "mine".into(),
        states: vec![StateOverride {
            item: item("program:bash"),
            size: SizeCondition::Any,
            state: State::Deny,
        }],
        ..Default::default()
    }];
    let input = json!({ "approvalLevels": { "levels": [ { "id": "mine", "rules": [
        { "item": "tool:git.push", "state": "deny" } ] } ] } });
    let plan = planned(&now, input).unwrap();
    assert_eq!(
        lines(&plan),
        [
            "Widens: `program:bash` (large): ask → allow",
            "Widens: in this workspace, with its own changes: `program:bash` (large): deny → \
             allow",
        ]
    );
    // A workspace whose change the level's change does not reach adds nothing.
    now.overrides[0].states[0].item = item("tool:git.push");
    let input = json!({ "approvalLevels": { "levels": [ { "id": "mine", "rules": [
        { "item": "program:bash", "state": "deny" },
        { "item": "tool:git.push", "state": "deny" } ] } ] } });
    let plan = planned(&now, input).unwrap();
    assert_eq!(
        lines(&plan),
        ["Narrows: `program:bash` (large): ask → deny"]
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
    let workspace = json!({ "approvalLevels": { "workspaceChanges": [
        { "level": "mine", "added": many(201) } ] } });
    assert_eq!(
        planned(&now(), workspace).unwrap_err(),
        "a workspace changes at most 200 rows"
    );
    let rows: Vec<Value> = (0..470)
        .map(|i| json!({ "item": format!("program:p{i}"), "size": "small" }))
        .collect();
    assert_eq!(
        planned(&now(), json!({ "riskSizes": { "rows": rows } })).unwrap_err(),
        "the Risk sizes table has at most 500 rows"
    );
}
