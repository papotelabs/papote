//! A `papote.set_prepared` or `papote.delete_prepared` card stands for the presets it showed:
//! when the person changes them while it waits, the confirmed call shows a new card and
//! writes nothing until that one is confirmed. An unattended run, which has no person to ask,
//! refuses a change whose card would show.

use super::confirm_notify::result_of;
use super::prepared_core_tools::{answer, call, seed, stored, world_in};
use crate::automation::unattended::UNATTENDED_REFUSAL;
use crate::automation::{Automation, AutomationRef};
use crate::choice::ApprovalMode;
use crate::confirm::ConfirmChoice;
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::plugin::names::PluginId;
use crate::prepared_tools::{DELETE_PREPARED, SET_PREPARED};
use crate::presets::PresetChange;
use serde_json::json;

fn title(w: &super::World, id: &str) -> Option<String> {
    let row: Option<PresetChange> = stored(w).into_iter().find(|(i, _)| i == id)?.1;
    row?.title
}

fn own(title: &str) -> serde_json::Value {
    json!({ "places": ["start"], "title": title, "prompt": "p", "syntax": "jinja" })
}

#[test]
fn a_set_whose_preset_changed_while_the_card_waited_asks_again() {
    let w = world_in(ApprovalMode::AskEvery);
    seed(&w, json!([{ "preset": own("Plan") }]));
    call(
        &w,
        "t1",
        SET_PREPARED,
        json!({ "presets": [{ "id": "own.1", "preset": own("Renamed") }] }),
    );
    w.provider.push_text("Renamed.");
    let run = w.send("Rename it.");
    let first = w.pending_card().id;

    // The person changes it in Settings meanwhile.
    seed(&w, json!([{ "id": "own.1", "preset": own("Mine") }]));
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "a new card");
    assert_ne!(w.pending_card().id, first);
    assert_eq!(
        title(&w, "own.1").as_deref(),
        Some("Mine"),
        "nothing written yet"
    );

    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(title(&w, "own.1").as_deref(), Some("Renamed"));
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn a_delete_whose_id_now_names_another_preset_asks_again() {
    let w = world_in(ApprovalMode::AskEvery);
    seed(&w, json!([{ "preset": own("Plan") }]));
    call(&w, "t1", DELETE_PREPARED, json!({ "ids": ["own.1"] }));
    w.provider.push_text("Deleted.");
    let run = w.send("Delete the plan.");
    let first = w.pending_card().id;

    // The person deletes it and adds another, which is given own.1 again.
    let ids = vec![crate::presets::PresetId::own(1)];
    block_on(w.engine.delete_prepared(&w.slug, ids)).unwrap();
    seed(&w, json!([{ "preset": own("Other") }]));
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting, "a new card");
    assert_ne!(w.pending_card().id, first);
    assert_eq!(
        title(&w, "own.1").as_deref(),
        Some("Other"),
        "nothing deleted"
    );
}

#[test]
fn an_unattended_run_refuses_an_env_preset_and_writes_nothing() {
    let mut w = world_in(ApprovalMode::ImportantOnly);
    let automation: Automation = serde_json::from_value(json!({ "key": "p_1",
        "title": "Presets", "prompt": "Add the preset.", "agent": "named",
        "trigger": { "kind": "manual" }, "maxOutputKB": 64 }))
    .unwrap();
    let at = AutomationRef {
        workspace: w.slug.clone(),
        plugin: PluginId::parse("dashboard").unwrap(),
        key: "p_1".into(),
    };
    let opened = block_on(w.engine.open_unattended(&at, &automation, "Presets")).unwrap();
    w.conv = opened.conversation.clone();
    let preset = json!({ "places": ["start"], "title": "Db",
        "prompt": "{{ env.DATABASE_URL }}" });
    call(
        &w,
        "t1",
        SET_PREPARED,
        json!({ "presets": [{ "preset": preset }] }),
    );
    w.provider.push_text("Could not.");
    block_on(w.engine.run_unattended(&opened));

    let (text, is_error) = result_of(&w, "t1");
    assert!(is_error && text.contains(UNATTENDED_REFUSAL), "{text}");
    assert!(stored(&w).is_empty(), "nothing written");
}
