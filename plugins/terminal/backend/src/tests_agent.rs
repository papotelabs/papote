//! An agent's session in the tab's layout (step 20b, decision 23): it gets a tab only once the
//! person moves it (`order` names it), keeps its conversation there so a restart keeps its mark,
//! and `restart` of an agent's session the layout does not keep starts one of the person's from
//! what the core lists.

use crate::layout::Layout;
use crate::tests::{Rig, sessions_of};
use serde_json::json;

/// Two sessions of the person's (`t_1`, `t_2`, in the layout) and one an agent opened (`t_3`, not).
fn with_an_agents_session() -> Rig {
    let mut rig = Rig::new();
    rig.call("create", json!({ "profile": "pwsh" })).unwrap();
    rig.call("create", json!({ "profile": "pwsh" })).unwrap();
    let mut core = rig.core.0.borrow_mut();
    core.next = 3;
    core.sessions.push(json!({
        "session": "t_3", "name": "dev", "profile": "cmd", "cwd": "C:\\work\\web", "state": "ended", "exitCode": 0,
        "owner": { "kind": "agent", "conversation": "c_9" },
    }));
    drop(core);
    rig
}

#[test]
fn listing_does_not_give_an_agents_session_a_tab() {
    let mut rig = with_an_agents_session();
    rig.call("list_sessions", json!({})).unwrap();
    assert_eq!(sessions_of(rig.server.plugin.layout()), ["t_1", "t_2"]);
}

#[test]
fn order_gives_a_moved_agents_session_a_tab_with_its_conversation_kept_across_a_restart() {
    let mut rig = with_an_agents_session();
    let before = rig.asked().len();
    rig.call("order", json!({ "sessions": ["t_1", "t_3", "t_2"] })).unwrap();
    assert_eq!(rig.asked()[before].0, "terminal.list_sessions", "the core is asked for the untabbed id");
    let layout = Layout::open(&rig.data);
    assert_eq!(sessions_of(&layout), ["t_1", "t_3", "t_2"]);
    let tab = &layout.tabs()[1];
    assert_eq!((tab.profile.as_str(), tab.name.as_deref(), tab.cwd.as_str()), ("cmd", Some("dev"), "C:\\work\\web"));
    assert_eq!(tab.conversation.as_deref(), Some("c_9"));
    assert_eq!(layout.to_json()["tabs"][1]["conversation"], "c_9");
    assert!(layout.to_json()["tabs"][0].get("conversation").is_none(), "the person's tab names none");
}

#[test]
fn order_asks_the_core_nothing_when_every_id_has_a_tab_and_skips_an_id_it_does_not_list() {
    let mut rig = with_an_agents_session();
    let before = rig.asked().len();
    rig.call("order", json!({ "sessions": ["t_2", "t_1"] })).unwrap();
    assert_eq!(rig.asked().len(), before);
    rig.call("order", json!({ "sessions": ["t_9", "t_1", "t_2"] })).unwrap();
    assert_eq!(sessions_of(rig.server.plugin.layout()), ["t_1", "t_2"]);
}

#[test]
fn order_fails_and_keeps_the_layout_when_the_core_cannot_list() {
    let mut rig = with_an_agents_session();
    rig.core.0.borrow_mut().refuse = Some("terminal.list_sessions: the core is busy".into());
    let e = rig.call("order", json!({ "sessions": ["t_3", "t_1", "t_2"] })).unwrap_err();
    assert!(e["message"].as_str().unwrap().contains("order: terminal.list_sessions: the core is busy"), "{e}");
    assert_eq!(sessions_of(rig.server.plugin.layout()), ["t_1", "t_2"]);
}

#[test]
fn restart_of_an_agents_untabbed_session_starts_the_persons_from_the_cores_row_at_the_end() {
    let mut rig = with_an_agents_session();
    let made = rig.call("restart", json!({ "session": "t_3" })).unwrap();
    assert_eq!(made["session"], "t_4");
    let (method, params) = rig.asked().pop().unwrap();
    assert_eq!(method, "terminal.create");
    // The handler's create: the core makes it the person's (the tab acts for the person).
    assert_eq!(params, json!({ "v": 1, "profile": "cmd", "cwd": "C:\\work\\web", "name": "dev" }));
    let layout = Layout::open(&rig.data);
    assert_eq!(sessions_of(&layout), ["t_1", "t_2", "t_4"]);
    assert_eq!(layout.tabs()[2].conversation, None);
}

#[test]
fn restart_of_a_placed_agents_tab_takes_its_place_as_the_persons() {
    let mut rig = with_an_agents_session();
    rig.call("order", json!({ "sessions": ["t_3", "t_1", "t_2"] })).unwrap();
    rig.call("restart", json!({ "session": "t_3" })).unwrap();
    let layout = Layout::open(&rig.data);
    assert_eq!(sessions_of(&layout), ["t_4", "t_1", "t_2"]);
    assert_eq!(layout.tabs()[0].conversation, None);
}
