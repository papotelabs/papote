//! `conversation.workingFolder` after a restart (`resolve`, a folder found gone), once the
//! filler is removed, as the base of links, and the stored setting. The helpers are
//! [`super::working_folder`]'s.

use super::working_folder::{
    add_plugins, answer, card, dice_tool, grant, made, methods, new_conversation, plain_outcome,
    root, set_folder, with_filler,
};
use super::world;
use crate::card::{CardAnswer, CardBody, WorkingFolderChoice};
use crate::conversation::{SettingsPatch, TurnStatus, WorkspaceSettings};
use crate::fakes::block_on;
use crate::plugin::added::Found;
use crate::plugin::manifest::parse;
use crate::store::Store;
use serde_json::json;

#[test]
fn after_a_restart_resolve_is_asked_before_each_turn() {
    let w = with_filler();
    w.plugins.push_handler(Ok(made(".papote/work/a")));
    w.provider.push_text("one");
    w.send("Go.");

    // A restarted server: its sessions are empty.
    let engine = w.restarted();
    w.plugins
        .push_handler(Ok(json!({ "path": ".papote/work/b", "label": "moved" })));
    w.provider.push_text("two");
    let run = block_on(engine.send(&w.conv, "Next.")).unwrap();
    block_on(engine.drive(&run)).unwrap();
    assert_eq!(methods(&w), ["worktree.create", "worktree.resolve"]);
    let resolve = &w.plugins.handler_calls()[1];
    // The saved path goes with it: the filler needs no record to find the folder.
    assert_eq!(
        resolve.2,
        json!({ "conversation": w.conv, "path": ".papote/work/a" })
    );
    let folder = w.conversation().working_folder.unwrap();
    assert_eq!(
        (folder.path.as_str(), folder.label.as_str()),
        (".papote/work/b", "moved")
    );
    assert_eq!(folder.details.as_deref(), Some("Based on **main**"));

    // The third turn asks again, with the path saved last.
    w.plugins
        .push_handler(Ok(json!({ "path": ".papote/work/b", "label": "moved" })));
    w.provider.push_text("three");
    let run = block_on(engine.send(&w.conv, "Again.")).unwrap();
    block_on(engine.drive(&run)).unwrap();
    assert_eq!(w.plugins.handler_calls().len(), 3);
    assert_eq!(w.plugins.handler_calls()[2].2["path"], ".papote/work/b");
}

#[test]
fn a_folder_found_gone_raises_the_card_and_retry_makes_a_new_one() {
    let w = with_filler();
    w.plugins.push_handler(Ok(made(".papote/work/a")));
    w.provider.push_text("one");
    w.send("Go.");

    let engine = w.restarted();
    w.plugins.push_handler(Ok(json!({ "gone": true })));
    let run = block_on(engine.send(&w.conv, "Next.")).unwrap();
    block_on(engine.drive(&run)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let c = card(&w);
    let CardBody::WorkingFolderFailed(data) = &c.body else {
        panic!("{c:?}");
    };
    assert_eq!(data.message, "The folder no longer exists");
    assert!(data.gone);
    assert_eq!(
        serde_json::to_value(&c).unwrap()["data"],
        json!({ "plugin": "wt", "message": "The folder no longer exists", "gone": true })
    );

    w.plugins.push_handler(Ok(made(".papote/work/new")));
    w.provider.push_text("two");
    let again = block_on(engine.answer_card(
        &c.id,
        &CardAnswer::WorkingFolderFailed {
            choice: WorkingFolderChoice::Retry,
        },
    ))
    .unwrap()
    .unwrap();
    block_on(engine.drive(&again)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        methods(&w),
        ["worktree.create", "worktree.resolve", "worktree.create"]
    );
    assert_eq!(
        w.conversation().working_folder.map(|f| f.path),
        Some(".papote/work/new".into())
    );
}

#[test]
fn a_folder_found_gone_can_be_given_up_for_the_workspace_folder() {
    let w = with_filler();
    w.plugins.push_handler(Ok(made(".papote/work/a")));
    w.provider.push_text("one");
    w.send("Go.");
    let engine = w.restarted();
    w.plugins.push_handler(Ok(json!({ "gone": true })));
    let run = block_on(engine.send(&w.conv, "Next.")).unwrap();
    block_on(engine.drive(&run)).unwrap();
    w.provider.push_text("two");
    let again = answer(&w, WorkingFolderChoice::WorkspaceFolder);
    block_on(engine.drive(&again)).unwrap();
    let conv = w.conversation();
    assert_eq!(
        (conv.own_working_folder, conv.working_folder),
        (false, None)
    );
    assert_eq!(methods(&w).len(), 2, "no new folder");
}

#[test]
fn the_folder_stays_the_root_when_the_filler_is_removed_later() {
    let w = with_filler();
    w.plugins.set_tools(vec![dice_tool()]);
    w.plugins.push_handler(Ok(made(".papote/work/a")));
    w.provider.push_text("one");
    w.send("Go.");

    add_plugins(&w, &[]);
    let engine = w.restarted();
    w.plugins.push(Ok(plain_outcome()));
    w.provider
        .push_tool_call("toolu_1", "demo__roll_dice", json!({}));
    w.provider.push_text("two");
    let run = block_on(engine.send(&w.conv, "Roll.")).unwrap();
    block_on(engine.drive(&run)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(methods(&w), ["worktree.create"], "nobody to ask");
    let own = root().join(".papote").join("work").join("a");
    assert_eq!(w.plugins.tool_folders(), [Some(own)]);
    assert_eq!(w.conversation().working_folder.unwrap().plugin, "wt");
}

#[test]
fn links_a_conversation_wrote_resolve_under_its_folder_as_base() {
    let mut w = world();
    set_folder(&w);
    let m = json!({ "id": "wt", "name": "wt", "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "plugin.wasm" },
        "contribute": {
            "shell.tab": [{ "id": "wt", "title": "wt", "view": "views/tab.js" }],
            "shell.link": [{ "scheme": "wt", "handler": "resolveLinks" }],
            "conversation.workingFolder": [{ "handler": "worktree" }] } });
    w.plugins.set_found(Found {
        valid: vec![parse(&m.to_string()).unwrap()],
        refused: Default::default(),
    });
    block_on(w.store.set_added_plugins(&w.slug, vec![grant("wt")])).unwrap();
    w.conv = new_conversation(&w, Some(true));
    let plain = new_conversation(&w, Some(false));

    let answer = || Ok(json!({ "results": [{ "route": "/w/dev/wt/a", "title": "a" }] }));
    let gateway = w.engine.plugin_gateway();
    let links = || vec!["wt:a".to_owned()];
    // The folder is not made yet, and another conversation has none: no `base`.
    for conv in [Some(&w.conv), Some(&plain), None] {
        w.plugins.push_handler(answer());
        block_on(gateway.resolve_links_of(&w.slug, links(), conv)).unwrap();
    }
    w.plugins.push_handler(Ok(made(".papote/work/a")));
    w.provider.push_text("ok");
    w.send("Go.");
    w.plugins.push_handler(answer());
    block_on(gateway.resolve_links_of(&w.slug, links(), Some(&w.conv))).unwrap();

    let calls = w.plugins.handler_calls();
    for call in &calls[..3] {
        assert_eq!(call.2, json!({ "workspace": "dev", "links": ["wt:a"] }));
    }
    assert_eq!(
        calls[4].2,
        json!({ "workspace": "dev", "links": ["wt:a"], "base": ".papote/work/a" })
    );
}

#[test]
fn the_setting_is_stored_and_old_rows_load_the_default() {
    let old: WorkspaceSettings =
        serde_json::from_str(r#"{"maxStepsPerTurn":100,"maxCostPerTurn":5.0}"#).unwrap();
    assert!(!old.own_working_folder_by_default);
    let on: SettingsPatch = serde_json::from_str(r#"{"ownWorkingFolderByDefault":true}"#).unwrap();
    assert_eq!(on.own_working_folder_by_default, Some(true));
    let w = world();
    block_on(w.engine.set_settings(&w.slug, &on)).unwrap();
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert!(ws.settings.own_working_folder_by_default);
}

#[test]
fn a_saved_path_outside_the_workspace_raises_the_card_rather_than_working_in_the_root() {
    let w = with_filler();
    w.plugins.push_handler(Ok(made(".papote/work/a")));
    w.provider.push_text("one");
    w.send("Go.");
    // A record whose path leaves the workspace folder (a store edited by hand).
    let mut conv = w.conversation();
    let mut folder = conv.working_folder.take().unwrap();
    folder.path = "../elsewhere".into();
    conv.working_folder = Some(folder);
    let set = crate::store::ChangeSet {
        conversations: vec![conv],
        ..Default::default()
    };
    block_on(w.store.commit(set)).unwrap();

    let engine = w.restarted();
    let run = block_on(engine.send(&w.conv, "Next.")).unwrap();
    block_on(engine.drive(&run)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(
        methods(&w),
        ["worktree.create"],
        "nobody asked to resolve it"
    );
    let c = card(&w);
    let CardBody::WorkingFolderFailed(data) = &c.body else {
        panic!("{c:?}");
    };
    assert!(data.gone, "Retry makes a new folder");
    assert!(data.message.contains("../elsewhere"), "{}", data.message);
}
