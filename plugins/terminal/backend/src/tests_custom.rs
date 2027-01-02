//! The person's custom profiles (step 19b): the store in the data folder, the handlers that list,
//! save and remove them, the + menu's merged list, and the `custom` param `create` and `restart` send.

use crate::custom::{FILE, MAX_PROFILES, Store};
use crate::tests::{Rig, data_folder};
use serde_json::{Value, json};

fn build_box() -> Value {
    json!({ "name": "build-box", "program": "ssh", "args": ["marc@build-box.lan"], "cwd": "C:\\work\\papote", "env": { "TERM": "xterm-256color" }, "icon": "server" })
}

/// A rig with the build-box profile saved: its id.
fn with_build_box(rig: &mut Rig) -> String {
    let saved = rig.call("save_profile", json!({ "profile": build_box() })).unwrap();
    saved["profile"]["id"].as_str().unwrap().to_owned()
}

#[test]
fn a_saved_profile_gets_an_id_from_its_name_and_is_kept_in_the_data_folder() {
    let mut rig = Rig::new();
    let saved = rig.call("save_profile", json!({ "profile": build_box() })).unwrap();
    assert_eq!(saved["profile"]["id"], "custom:build-box");
    assert_eq!(saved["profiles"].as_array().unwrap().len(), 1);
    // A second of the same name gets the next free id.
    let again = rig.call("save_profile", json!({ "profile": build_box() })).unwrap();
    assert_eq!(again["profile"]["id"], "custom:build-box-2");
    // A name with nothing to make an id of.
    let odd = rig.call("save_profile", json!({ "profile": { "name": "Ω ✓", "program": "cmd" } })).unwrap();
    assert_eq!(odd["profile"]["id"], "custom:profile");
    assert_eq!(odd["profile"]["icon"], "terminal");

    let file: Value = serde_json::from_str(&std::fs::read_to_string(rig.data.join(FILE)).unwrap()).unwrap();
    assert_eq!(file["version"], 1);
    assert_eq!(
        file["profiles"][0],
        json!({ "id": "custom:build-box", "name": "build-box", "program": "ssh", "args": ["marc@build-box.lan"], "cwd": "C:\\work\\papote", "env": { "TERM": "xterm-256color" }, "icon": "server" })
    );

    // A new plugin over the same folder (a Reload, a server restart) reads them back, in order.
    let mut after = Rig::in_folder(rig.data.clone());
    let listed = after.call("custom_profiles", json!({})).unwrap();
    let ids: Vec<&str> = listed["profiles"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["custom:build-box", "custom:build-box-2", "custom:profile"]);
}

#[test]
fn saving_with_an_id_edits_in_place_and_remove_drops_it() {
    let mut rig = Rig::new();
    let id = with_build_box(&mut rig);
    let mut edited = build_box();
    edited["id"] = json!(id);
    edited["name"] = json!("  build box  ");
    edited["args"] = json!([]);
    let saved = rig.call("save_profile", json!({ "profile": edited })).unwrap();
    assert_eq!(saved["profile"]["name"], "build box", "trimmed");
    assert_eq!(saved["profile"]["id"], json!(id), "the id stays when the name changes");
    assert_eq!(saved["profiles"].as_array().unwrap().len(), 1);

    let removed = rig.call("remove_profile", json!({ "id": id })).unwrap();
    assert_eq!(removed, json!({ "removed": true, "profiles": [] }));
    assert_eq!(rig.call("remove_profile", json!({ "id": id })).unwrap()["removed"], false);
    assert!(Store::open(&rig.data).profiles().is_empty());

    // Saving a profile removed meanwhile (another window) is refused, not added back.
    let mut gone = build_box();
    gone["id"] = json!(id);
    let refused = rig.call("save_profile", json!({ "profile": gone })).unwrap_err();
    assert!(refused["message"].as_str().unwrap().contains("removed"), "{refused}");
}

#[test]
fn a_profile_past_the_cores_limits_is_refused_naming_the_field() {
    let mut rig = Rig::new();
    let long = "x".repeat(4097);
    let cases = [
        (json!({ "name": " ", "program": "ssh" }), "name"),
        (json!({ "name": "n".repeat(61), "program": "ssh" }), "name"),
        (json!({ "name": "a", "program": "" }), "program"),
        (json!({ "name": "a", "program": "ss\0h" }), "program"),
        (json!({ "name": "a", "program": "ssh", "args": vec!["a"; 65] }), "args"),
        (json!({ "name": "a", "program": "ssh", "args": [long] }), "args[0]: at most 4 KB"),
        (json!({ "name": "a", "program": "ssh", "env": { "1BAD": "x" } }), "env"),
        (json!({ "name": "a", "program": "ssh", "env": { "papote_token": "x" } }), "PAPOTE_"),
        (json!({ "name": "a", "program": "ssh", "env": { "A": "v".repeat(32 * 1024 + 1) } }), "env.A: at most 32 KB"),
        (json!({ "name": "a", "program": "ssh", "icon": "Server" }), "icon"),
        (json!({ "name": "a", "program": "ssh", "id": "pwsh" }), "id"),
        (json!({ "name": "a", "program": "ssh", "argv": [] }), "unknown field"),
    ];
    for (profile, field) in cases {
        let refused = rig.call("save_profile", json!({ "profile": profile })).unwrap_err();
        assert_eq!(refused["code"], -32602, "{profile}");
        assert!(refused["message"].as_str().unwrap().contains(field), "{field}: {refused}");
    }
    let env: serde_json::Map<String, Value> = (0..65).map(|i| (format!("V{i}"), json!("x"))).collect();
    assert!(rig.call("save_profile", json!({ "profile": { "name": "a", "program": "ssh", "env": env } })).is_err());
    assert!(rig.call("save_profile", json!({ "other": 1 })).is_err());
    assert!(rig.call("remove_profile", json!({})).is_err());
    assert!(!rig.data.join(FILE).exists(), "nothing refused was written");
}

#[test]
fn at_most_so_many_profiles_are_kept() {
    let mut rig = Rig::new();
    for _ in 0..MAX_PROFILES {
        rig.call("save_profile", json!({ "profile": { "name": "p", "program": "cmd" } })).unwrap();
    }
    let refused = rig.call("save_profile", json!({ "profile": { "name": "p", "program": "cmd" } })).unwrap_err();
    assert!(refused["message"].as_str().unwrap().contains("at most"), "{refused}");
}

#[test]
fn a_hand_edited_file_never_reaches_the_core_with_a_bad_entry() {
    let data = data_folder();
    let file = json!({ "version": 1, "profiles": [
        { "id": "custom:ok", "name": "ok", "program": "cmd", "args": [], "cwd": null, "env": {}, "icon": "terminal" },
        { "id": "custom:bad", "name": "bad", "program": "cmd", "env": { "PAPOTE_X": "1" } },
        { "id": "custom:ok", "name": "twice", "program": "cmd" },
        { "name": "no id", "program": "cmd" },
    ] });
    std::fs::write(data.join(FILE), file.to_string()).unwrap();
    let ids: Vec<String> = Store::open(&data).profiles().iter().map(|p| p.id.clone()).collect();
    assert_eq!(ids, ["custom:ok"]);
    std::fs::write(data.join(FILE), "not json").unwrap();
    assert!(Store::open(&data).profiles().is_empty());
}

#[test]
fn the_menus_list_is_the_cores_then_the_persons_without_their_program() {
    let mut rig = Rig::new();
    with_build_box(&mut rig);
    let listed = rig.call("list_profiles", json!({})).unwrap();
    let profiles = listed["profiles"].as_array().unwrap();
    assert_eq!(profiles.len(), 2);
    assert_eq!(profiles[0]["source"], "detected");
    assert_eq!(profiles[1], json!({ "id": "custom:build-box", "name": "build-box", "icon": "server", "source": "custom", "default": false }));
    // The core is asked for its own only.
    assert_eq!(rig.asked().last().unwrap(), &("terminal.list_profiles".to_owned(), json!({ "v": 1 })));
}

#[test]
fn create_with_a_custom_id_sends_the_profile_and_its_folder() {
    let mut rig = Rig::new();
    let id = with_build_box(&mut rig);
    let made = rig.call("create", json!({ "profile": id })).unwrap();
    assert_eq!(made["profile"], json!(id));
    let (method, params) = rig.asked().pop().unwrap();
    assert_eq!(method, "terminal.create");
    assert_eq!(
        params,
        json!({ "v": 1, "cwd": "C:\\work\\papote", "custom": { "id": id, "name": "build-box", "program": "ssh", "args": ["marc@build-box.lan"], "env": { "TERM": "xterm-256color" }, "icon": "server" } })
    );
    // A Duplicate gives the session's folder, which wins; no arguments or environment are left out.
    rig.call("save_profile", json!({ "profile": { "name": "plain", "program": "cmd" } })).unwrap();
    rig.call("create", json!({ "profile": "custom:plain", "cwd": "D:\\x" })).unwrap();
    let (_, params) = rig.asked().pop().unwrap();
    assert_eq!(params, json!({ "v": 1, "cwd": "D:\\x", "custom": { "id": "custom:plain", "name": "plain", "program": "cmd", "icon": "terminal" } }));
    // A detected profile goes as before.
    rig.call("create", json!({ "profile": "pwsh" })).unwrap();
    assert_eq!(rig.asked().pop().unwrap().1, json!({ "v": 1, "profile": "pwsh" }));
}

#[test]
fn a_removed_profile_is_refused_with_a_clear_message_and_the_core_is_not_asked() {
    let mut rig = Rig::new();
    let asked = rig.asked().len();
    let refused = rig.call("create", json!({ "profile": "custom:gone" })).unwrap_err();
    let message = refused["message"].as_str().unwrap();
    assert!(message.contains("custom:gone") && message.contains("was removed"), "{message}");
    assert_eq!(rig.asked().len(), asked);
    // The prefix in another case is a custom id too, as the agents' tools read it: never sent as a detected one.
    let refused = rig.call("create", json!({ "profile": "CUSTOM:gone" })).unwrap_err();
    assert!(refused["message"].as_str().unwrap().contains("was removed"), "{refused}");
    assert_eq!(rig.asked().len(), asked);
}

#[test]
fn restart_starts_the_profile_as_it_is_now_and_says_so_when_it_was_removed() {
    let mut rig = Rig::new();
    let id = with_build_box(&mut rig);
    rig.call("create", json!({ "profile": id, "name": "box" })).unwrap();
    let mut edited = build_box();
    edited["id"] = json!(id);
    edited["program"] = json!("C:\\tools\\ssh.exe");
    rig.call("save_profile", json!({ "profile": edited })).unwrap();

    // The server restarted: the layout keeps the tab, the core has no session.
    let mut after = Rig::in_folder(rig.data.clone());
    after.core.0.borrow_mut().next = 9;
    let made = after.call("restart", json!({ "session": "t_1" })).unwrap();
    assert_eq!(made["profile"], json!(id));
    let (_, params) = after.asked().pop().unwrap();
    assert_eq!(params["custom"]["program"], "C:\\tools\\ssh.exe");
    assert_eq!(params["cwd"], "C:\\work", "the session's folder, as the layout keeps it");
    assert_eq!(params["name"], "box");
    assert!(params.get("profile").is_none());

    after.call("remove_profile", json!({ "id": id })).unwrap();
    let refused = after.call("restart", json!({ "session": "t_10" })).unwrap_err();
    assert!(refused["message"].as_str().unwrap().contains("was removed"), "{refused}");
}
