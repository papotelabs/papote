//! The ended tabs after a server restart (step 18 part 3a): `restart` starts a new session from a
//! tab the layout keeps and puts it in that tab's place; `forget` drops tabs without asking the core.

use crate::layout::Layout;
use crate::tests::{Rig, sessions_of};
use serde_json::json;

/// A layout of three tabs, the second named, then a new plugin over an empty core (the server
/// restarted: its sessions died with it, and the core's ids go on from `t_10`).
fn after_a_restart() -> Rig {
    let mut before = Rig::new();
    before.call("create", json!({ "profile": "pwsh" })).unwrap();
    before.call("create", json!({ "profile": "cmd", "name": "dev server" })).unwrap();
    before.call("create", json!({ "profile": "pwsh" })).unwrap();
    let rig = Rig::in_folder(before.data.clone());
    rig.core.0.borrow_mut().next = 9;
    rig
}

#[test]
fn the_layout_outlives_the_sessions_and_the_core_lists_none_of_them() {
    let mut rig = after_a_restart();
    assert_eq!(rig.call("list_sessions", json!({})).unwrap()["sessions"], json!([]));
    // Listing does not drop the tabs of sessions the core no longer has: the view shows them ended.
    assert_eq!(sessions_of(&Layout::open(&rig.data)), ["t_1", "t_2", "t_3"]);
}

#[test]
fn restart_starts_the_same_profile_folder_and_name_in_the_tabs_place() {
    let mut rig = after_a_restart();
    let made = rig.call("restart", json!({ "session": "t_2" })).unwrap();
    assert_eq!(made["session"], "t_10");
    let (method, params) = rig.asked().pop().unwrap();
    assert_eq!(method, "terminal.create");
    assert_eq!(params, json!({ "v": 1, "profile": "cmd", "cwd": "C:\\work", "name": "dev server" }));
    let layout = Layout::open(&rig.data);
    assert_eq!(sessions_of(&layout), ["t_1", "t_10", "t_3"]);
    assert_eq!(layout.tabs()[1].name.as_deref(), Some("dev server"));

    // A tab without a name of its own starts without one.
    rig.call("restart", json!({ "session": "t_1" })).unwrap();
    assert_eq!(rig.asked().pop().unwrap().1, json!({ "v": 1, "profile": "pwsh", "cwd": "C:\\work" }));
    assert_eq!(sessions_of(rig.server.plugin.layout()), ["t_11", "t_10", "t_3"]);
}

#[test]
fn restart_of_an_unkept_session_or_a_refused_create_changes_nothing() {
    let mut rig = after_a_restart();
    assert_eq!(rig.call("restart", json!({ "session": "t_9" })).unwrap_err()["code"], -32602);
    assert_eq!(rig.call("restart", json!({})).unwrap_err()["code"], -32602);
    assert_eq!(rig.call("restart", json!({ "session": "t_1", "profile": "cmd" })).unwrap_err()["code"], -32602);
    rig.core.0.borrow_mut().refuse = Some("terminal.create: the folder C:\\work is gone".into());
    let e = rig.call("restart", json!({ "session": "t_1" })).unwrap_err();
    assert!(e["message"].as_str().unwrap().contains("is gone"), "{e}");
    assert_eq!(sessions_of(rig.server.plugin.layout()), ["t_1", "t_2", "t_3"]);
}

#[test]
fn forget_drops_tabs_without_asking_the_core_and_they_stay_gone() {
    let mut rig = after_a_restart();
    let answer = rig.call("forget", json!({ "sessions": ["t_1", "t_3", "t_9"] })).unwrap();
    assert_eq!(answer["tabs"].as_array().unwrap().len(), 1);
    assert!(rig.asked().is_empty(), "the core is not asked");
    rig.call("list_sessions", json!({})).unwrap();
    assert_eq!(sessions_of(&Layout::open(&rig.data)), ["t_2"]);
    for params in [json!({}), json!({ "sessions": "t_2" }), json!({ "sessions": [""] })] {
        assert_eq!(rig.call("forget", params.clone()).unwrap_err()["code"], -32602, "{params}");
    }
}
