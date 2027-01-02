//! `papote.list_prepared`, `papote.set_prepared` and `papote.delete_prepared`: the
//! conversation's own workspace's presets, listed, added, changed, hidden, split and deleted
//! through the same checks and writes as `prepared.set` and `prepared.delete`; offered only
//! where an agent's file names them, and never outside a workspace. How the level judges a
//! change is in [`super::prepared_core_tools_gate`].

use super::agents::start_with;
use super::confirm_notify::result_of;
use super::request_tool::offered;
use super::set_conversation_state::agents_naming;
use super::tag_other::{new_conversation, result_in};
use super::{World, world};
use crate::approval_levels::{LevelStore, MemoryLevels};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmWhy};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::path;
use crate::permission_items::ApprovalLevel;
use crate::prepared_template::TemplateSyntax;
use crate::prepared_tools::list::DATA_NOTE;
use crate::prepared_tools::{DELETE_PREPARED, LIST_PREPARED, SET_PREPARED};
use crate::presets::{PresetChange, PresetEdit};
use crate::view::{PatchOp, Topic};
use serde_json::{Value, json};
use std::sync::Arc;

/// The three tools, as an agent file names them.
const TOOLS: &str = "papote.list_prepared, papote.set_prepared, papote.delete_prepared";

/// A conversation of an agent naming the three tools, on the level `mode` (from `levels`),
/// in a workspace whose plugins ship `files.explain-lines`, `files.review` and
/// `wiki.update-page`.
pub(super) fn world_on(mode: ApprovalMode, levels: Arc<MemoryLevels>) -> World {
    on_levels(mode, levels, None)
}

/// [`world_on`], `level` saved among the workspace's levels first.
fn on_levels(
    mode: ApprovalMode,
    levels: Arc<MemoryLevels>,
    level: Option<&ApprovalLevel>,
) -> World {
    let (mut w, files) = agents_naming(TOOLS);
    if let Some(level) = level {
        block_on(levels.save_level(&w.scope(), level)).unwrap();
    }
    w.engine = w.restarted().with_agent_files(files).with_levels(levels);
    w.plugins.set_snapshot(crate::presets::tests::plugins());
    start_with(&mut w, "named");
    let patch = ChoicePatch {
        approval_mode: Some(mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w
}

/// [`world_on`] a level Papote ships.
pub(super) fn world_in(mode: ApprovalMode) -> World {
    world_on(mode, Arc::default())
}

/// A world on the level `level` of the person's own, saved in the workspace.
pub(super) fn world_with_level(level: ApprovalLevel) -> (World, Arc<MemoryLevels>) {
    let levels = Arc::new(MemoryLevels::default());
    let mode = ApprovalMode::new(&level.id).unwrap();
    (on_levels(mode, levels.clone(), Some(&level)), levels)
}

/// The turn calls `tool` with `input` as `id`, then ends.
pub(super) fn call(w: &World, id: &str, tool: &str, input: Value) {
    w.provider
        .push_tool_call(id, &crate::tools::wire_name(tool), input);
}

/// Answers the pending card with `choice` and drives the turn on.
pub(super) fn answer(w: &World, choice: ConfirmChoice, reason: Option<&str>) {
    let card = w.pending_card();
    let answer = CardAnswer::Confirmation {
        choice,
        reason: reason.map(str::to_owned),
        typed: None,
        pick: None,
        options: None,
    };
    let run = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
}

/// What the workspace stores now, by id.
pub(super) fn stored(w: &World) -> Vec<(String, Option<PresetChange>)> {
    let snapshot = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    let mut rows: Vec<_> = snapshot
        .prepared
        .into_iter()
        .map(|(id, c)| (id.to_string(), c))
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows
}

fn row(w: &World, id: &str) -> Option<PresetChange> {
    stored(w)
        .into_iter()
        .find(|(i, _)| i == id)
        .and_then(|(_, c)| c)
}

pub(super) fn seed(w: &World, edits: Value) {
    let edits: Vec<PresetEdit> = serde_json::from_value(edits).unwrap();
    block_on(w.engine.set_prepared(&w.slug, edits)).unwrap();
}

#[test]
fn it_lists_own_and_lent_presets_with_env_names_never_values() {
    let w = world_in(ApprovalMode::AskEvery);
    seed(
        &w,
        json!([
            { "preset": { "places": ["start"], "title": "Db", "syntax": "jinja",
              "prompt": "Check {{ env.DATABASE_URL }}" } },
            { "id": "files.review", "preset": { "hidden": true } }
        ]),
    );
    call(&w, "t1", LIST_PREPARED, json!({}));
    w.provider.push_text("Listed.");
    w.send("Show them.");

    assert!(w.cards().is_empty(), "not judged: no card at Ask every");
    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error, "{text}");
    let (note, body) = text.split_once('\n').unwrap();
    assert_eq!(note, DATA_NOTE);
    let v: Value = serde_json::from_str(body).unwrap();
    let presets = v["presets"].as_array().unwrap();
    let ids: Vec<&str> = presets.iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert_eq!(
        ids,
        [
            "files.explain-lines",
            "files.review",
            "wiki.update-page",
            "own.1"
        ]
    );
    assert_eq!(presets[1]["hidden"], true);
    assert_eq!(presets[1]["plugin"], "files");
    assert!(
        presets[0].get("hidden").is_none(),
        "empty fields are left out"
    );
    assert_eq!(presets[3]["plugin"], "own");
    assert_eq!(presets[3]["env"], json!(["DATABASE_URL"]));
    assert_eq!(presets[3]["needsDialog"], true);
    assert_eq!(presets[2]["missing"][0]["field"], "agent");
    assert_eq!((v["total"].as_u64(), &v["next"]), (Some(4), &Value::Null));
}

#[test]
fn an_added_preset_defaults_to_jinja_and_is_published_as_prepared_set_does() {
    let w = world_in(ApprovalMode::Never);
    let plan =
        json!({ "places": ["start"], "title": "Plan", "prompt": "Plan {{ fact.workspace }}" });
    call(
        &w,
        "t1",
        SET_PREPARED,
        json!({ "presets": [{ "preset": plan }] }),
    );
    w.provider.push_text("Added.");
    w.send("Add a plan preset.");

    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error, "{text}");
    assert!(
        text.starts_with("Prepared conversations saved: added own.1 “Plan”."),
        "{text}"
    );
    assert!(text.contains("Not asked"), "{text}");
    let saved = row(&w, "own.1").unwrap();
    assert_eq!(
        saved.syntax,
        TemplateSyntax::Jinja,
        "no syntax is jinja here"
    );
    let published = w.sink.ops().into_iter().any(|(t, op)| {
        t == Topic::Workspace(w.slug.clone())
            && op == PatchOp::set(path!["prepared", "own.1"], &saved)
    });
    assert!(published, "every window on the workspace sees it");
}

#[test]
fn an_own_preset_is_replaced_whole_after_the_card() {
    let w = world_in(ApprovalMode::AskEvery);
    seed(
        &w,
        json!([{ "preset": { "places": ["start"], "title": "Old", "icon": "bug",
            "syntax": "jinja", "prompt": "old" } }]),
    );
    call(
        &w,
        "t1",
        SET_PREPARED,
        json!({ "presets": [{ "id": "own.1", "preset": { "places": ["start", "new-menu"],
            "title": "New", "prompt": "new" } }] }),
    );
    w.provider.push_text("Changed.");
    w.send("Rename it.");

    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.tool.as_deref(), Some(SET_PREPARED));
    assert_eq!(data.why, ConfirmWhy::ChangesWorkspace);
    for part in [
        "**Change own.1 “New”**",
        "- title: ` Old ` → ` New `",
        "- icon: ` bug ` → the wand",
        "- places: ` start ` → ` start, new-menu `",
        "```jinja\nnew\n```",
    ] {
        assert!(data.details.contains(part), "{part}: {}", data.details);
    }
    assert_eq!(row(&w, "own.1").unwrap().title.as_deref(), Some("Old"));
    answer(&w, ConfirmChoice::Confirm, None);
    let now = row(&w, "own.1").unwrap();
    assert_eq!(
        (now.title.as_deref(), now.icon.as_deref()),
        (Some("New"), None),
        "whole"
    );
    let (text, _) = result_of(&w, "t1");
    assert!(
        text.contains("change own.1 “New” (title, places, icon, prompt)"),
        "{text}"
    );
    assert!(!text.contains("Not asked"), "{text}");
}

#[test]
fn a_lent_preset_is_changed_and_hidden_and_its_plugin_is_never_altered() {
    let w = world_in(ApprovalMode::ImportantOnly);
    call(
        &w,
        "t1",
        SET_PREPARED,
        json!({ "presets": [{ "id": "files.review",
            "preset": { "title": "Review it", "hidden": true } }] }),
    );
    w.provider.push_text("Hidden.");
    w.send("Hide the review preset.");

    assert!(w.cards().is_empty(), "medium and no env: no card here");
    let (text, _) = result_of(&w, "t1");
    assert!(
        text.contains("hide files.review “Review it” (title, hidden)"),
        "{text}"
    );
    let kept = row(&w, "files.review").unwrap();
    assert!(kept.hidden && kept.title.as_deref() == Some("Review it"));
    assert_eq!(kept.prompt, None, "only what differs is kept");
    assert_eq!(
        crate::plugin::PluginHost::snapshot(w.plugins.as_ref(), &w.slug),
        crate::presets::tests::plugins(),
        "the manifest's snapshot is unchanged"
    );
}

#[test]
fn one_call_splits_a_preset_by_changing_it_and_adding_another() {
    let w = world_in(ApprovalMode::Never);
    call(
        &w,
        "t1",
        SET_PREPARED,
        json!({ "presets": [
            { "id": "files.review", "preset": { "prompt": "Review {{ fact.path }} for bugs" } },
            { "preset": { "places": ["files.tree-row"], "title": "Review style",
              "prompt": "Review {{ fact.path }} for style" } }
        ] }),
    );
    w.provider.push_text("Split.");
    w.send("Split the review.");

    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error, "{text}");
    assert!(text.contains("added own.1 “Review style”"), "{text}");
    let list = block_on(w.engine.prepared_list(&w.slug)).unwrap();
    let review = list
        .presets
        .iter()
        .find(|p| p.id.as_str() == "files.review")
        .unwrap();
    assert!(review.edited && review.prompt.ends_with("for bugs"));
    assert!(list.presets.iter().any(|p| p.id.as_str() == "own.1"));
}

#[test]
fn a_refused_template_answers_prepared_sets_message_with_no_card_and_no_write() {
    let w = world_in(ApprovalMode::AskEvery);
    let bad = json!({ "places": ["start"], "title": "t", "prompt": "{{ range(3) }}" });
    call(
        &w,
        "t1",
        SET_PREPARED,
        json!({ "presets": [{ "preset": bad.clone() }] }),
    );
    w.provider.push_text("Refused.");
    w.send("Add it.");

    let (text, is_error) = result_of(&w, "t1");
    assert!(is_error && text.starts_with("presets[0]: "), "{text}");
    assert!(
        w.cards().is_empty(),
        "no card for a call that would be refused"
    );
    assert!(stored(&w).is_empty(), "nothing written");
    let prepared_ops = w.sink.ops().into_iter().filter(|(t, op)| {
        *t == Topic::Workspace(w.slug.clone()) && format!("{op:?}").contains("prepared")
    });
    assert_eq!(prepared_ops.count(), 0, "nothing published");
    let mut preset: PresetChange = serde_json::from_value(bad).unwrap();
    preset.syntax = TemplateSyntax::Jinja;
    let shell = block_on(
        w.engine
            .set_prepared(&w.slug, vec![PresetEdit { id: None, preset }]),
    );
    let Err(EngineError::Invalid(message)) = shell else {
        panic!("prepared.set should refuse it too: {shell:?}")
    };
    assert_eq!(text, message, "the very message of prepared.set");
}

#[test]
fn delete_names_each_preset_and_says_what_had_nothing_set() {
    for mode in [
        ApprovalMode::AskEvery,
        ApprovalMode::AskLarge,
        ApprovalMode::ImportantOnly,
        ApprovalMode::Never,
    ] {
        let w = world_in(mode.clone());
        seed(
            &w,
            json!([
                { "preset": { "places": ["start"], "title": "Plan", "syntax": "jinja", "prompt": "p" } },
                { "id": "files.review", "preset": { "hidden": true } }
            ]),
        );
        call(
            &w,
            "t1",
            DELETE_PREPARED,
            json!({ "ids": ["own.1", "files.review", "wiki.update-page"] }),
        );
        w.provider.push_text("Deleted.");
        w.send("Delete them.");
        if mode != ApprovalMode::Never {
            let card = w.pending_card();
            let CardBody::Confirmation(data) = &card.body else {
                panic!("{mode:?}: not a confirmation")
            };
            assert_eq!(data.why, ConfirmWhy::HardToUndo, "{mode:?}");
            assert_eq!(data.tool.as_deref(), Some(DELETE_PREPARED));
            assert!(
                data.details
                    .contains("own.1 “Plan”: the person's own preset goes for good.")
            );
            assert!(
                data.details
                    .contains("files.review “Review”: the person's changes go")
            );
            assert_eq!(stored(&w).len(), 2, "{mode:?}: nothing before the answer");
            answer(&w, ConfirmChoice::Confirm, None);
        } else {
            assert!(w.cards().is_empty(), "never ask: no card");
        }
        assert!(stored(&w).is_empty(), "{mode:?}: {:?}", stored(&w));
        let (text, is_error) = result_of(&w, "t1");
        assert!(!is_error, "{mode:?}: {text}");
        assert!(text.contains("Deleted for good: own.1 “Plan”."), "{text}");
        assert!(
            text.contains("Nothing was set, so nothing was deleted: wiki.update-page"),
            "{text}"
        );
    }
}

#[test]
fn a_bad_delete_shows_no_card() {
    let w = world_in(ApprovalMode::AskEvery);
    call(&w, "t1", DELETE_PREPARED, json!({ "ids": ["place:start"] }));
    w.provider.push_text("No.");
    w.send("Delete the place.");
    let (text, is_error) = result_of(&w, "t1");
    assert!(
        is_error && text.contains("is a place, not a preset"),
        "{text}"
    );
    assert!(w.cards().is_empty());
}

#[test]
fn outside_any_workspace_they_are_not_offered_nor_served() {
    let w = world();
    let home = new_conversation(&w, None);
    call(&w, "t1", LIST_PREPARED, json!({}));
    w.provider.push_text("Done.");
    let run = block_on(w.engine.send(&home, "List.")).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    assert!(result_in(&w, &home, "t1").1);
    let tools = offered(&w.provider.requests()[0]);
    for name in [LIST_PREPARED, SET_PREPARED, DELETE_PREPARED] {
        assert!(!tools.contains(&name.to_owned()), "{name}");
    }
}

#[test]
fn they_are_offered_only_where_the_agents_file_names_them() {
    let sizes = crate::permission_items::RiskSizes::shipped();
    let size = |t: &str| sizes.size_of(&crate::permission_items::Item::parse(t).unwrap());
    use crate::permission_items::Size;
    assert_eq!(size("tool:papote.list_prepared"), Size::Small);
    assert_eq!(size("tool:papote.set_prepared"), Size::Medium);
    assert_eq!(size("tool:papote.delete_prepared"), Size::Large);
    for (agent, has) in [("globber", false), ("helper", false), ("named", true)] {
        let (mut w, _) = agents_naming(TOOLS);
        start_with(&mut w, agent);
        call(&w, "t1", LIST_PREPARED, json!({}));
        w.provider.push_text("Done.");
        w.send("List.");
        let tools = offered(&w.provider.requests()[0]);
        assert_eq!(tools.contains(&LIST_PREPARED.to_owned()), has, "{agent}");
        assert_eq!(result_of(&w, "t1").1, !has, "{agent}");
    }
}
