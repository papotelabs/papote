use super::*;
use crate::testing::temp_dir;
use papote_plugin_sdk::Server;
use papote_plugin_sdk::outbox::TimerChange;

/// The demo served, its random numbers counting up from 0, on a test folder.
fn demo(root: &std::path::Path) -> Server<Demo> {
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let mut next = 0;
    let random = Box::new(move || {
        next += 1;
        next - 1
    });
    // No dice-faces in these tests: the slot answers nobody (faces.rs tests the rest).
    let no_faces: SlotCall = Box::new(|_| Ok(json!({ "results": [], "errors": [] })));
    Server::new(Demo::new(
        Folders {
            workspace: root.to_owned(),
            data,
        },
        random,
        no_faces,
    ))
}

fn plugin(name: &str) -> (Server<Demo>, std::path::PathBuf) {
    let root = temp_dir(name);
    (demo(&root), root)
}

/// The notifications the demo sent since the last look.
fn sent(p: &mut Server<Demo>) -> Vec<Value> {
    p.outbox().take().iter().map(|m| serde_json::from_str(m).unwrap()).collect()
}

fn ask(p: &mut Server<Demo>, method: &str, params: Value) -> Value {
    let msg = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params }).to_string();
    let answer: Value = serde_json::from_str(&p.handle(&msg).unwrap()).unwrap();
    assert_eq!(answer["id"], 7);
    assert!(answer.get("result").is_some() != answer.get("error").is_some(), "{answer}");
    answer
}

#[test]
fn mcp_methods_and_notifications() {
    let (mut p, root) = plugin("plugin-mcp");
    let init = ask(&mut p, "initialize", json!({ "protocolVersion": "2025-03-26" }));
    // MCP: the demo speaks one revision and answers it whatever was asked.
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["serverInfo"]["name"], "demo");
    let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string();
    assert_eq!(p.handle(&note), None);
    let list = ask(&mut p, "tools/list", json!({}));
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["roll_dice", "probe_sandbox"]);
    assert_eq!(ask(&mut p, "nope", json!({}))["error"]["code"], -32601);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_roll_is_a_card_recorded_in_the_data_folder_and_pushed() {
    let (mut p, root) = plugin("plugin-roll");
    let res = ask(&mut p, "tools/call", json!({ "name": "roll_dice", "arguments": { "count": 2 } }));
    let result = &res["result"];
    assert_eq!(result["content"][0]["text"], "Rolled 2d6: 1, 2 (total 3).");
    assert_eq!(result["_meta"]["papote/card"]["kind"], "dice");
    assert_eq!(result["_meta"]["papote/card"]["data"]["total"], 3);
    assert_eq!(result["_meta"]["papote/card"]["fallback"], "Dice 2d6: 1, 2 = 3");
    assert_eq!(result.get("isError"), None);

    let sent = sent(&mut p);
    assert_eq!(sent[0]["method"], "status.changed");
    assert_eq!(
        sent[0]["params"],
        json!({ "id": "rolls", "value": {
        "text": "1 roll", "icon": "dices",
        "tooltip": "Dice rolled in this workspace, kept in the demo plugin's data folder" } })
    );
    assert_eq!(sent[1]["method"], "view.event");
    assert_eq!(sent[1]["params"]["name"], "rolled");
    assert_eq!(sent[1]["params"]["data"]["count"], 1);

    let text = std::fs::read_to_string(root.join("data").join(journal::FILE)).unwrap();
    assert_eq!(text.lines().count(), 1);

    // A new instance (a restart) reads the count back.
    let mut again = demo(&root);
    assert_eq!(
        ask(&mut again, "status", json!({ "workspace": "w", "id": "rolls" }))["result"]["text"],
        "1 roll"
    );
    let rolled = ask(&mut again, "roll", json!({ "count": 3 }));
    assert_eq!(rolled["result"]["rolls"].as_array().unwrap().len(), 3);
    assert_eq!(ask(&mut again, "history", json!({}))["result"]["count"], 2);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn bad_arguments_are_a_tool_error_or_invalid_params() {
    let (mut p, root) = plugin("plugin-bad");
    let bad = ask(&mut p, "tools/call", json!({ "name": "roll_dice", "arguments": { "count": 99 } }));
    assert_eq!(bad["result"]["isError"], true);
    let unknown = ask(&mut p, "tools/call", json!({ "name": "nope" }));
    assert_eq!(unknown["result"]["isError"], true);
    assert_eq!(ask(&mut p, "roll", json!({ "sides": 1 }))["error"]["code"], -32602);
    assert_eq!(ask(&mut p, "probe", json!({ "what": "x" }))["error"]["code"], -32602);
    assert_eq!(ask(&mut p, "roll", json!({ "count": 2, "extra": 1 }))["error"]["code"], -32602);
    let extra = ask(&mut p, "tools/call", json!({ "name": "roll_dice", "arguments": { "count": 2, "extra": 1 } }));
    assert_eq!(extra["result"]["isError"], true);
    assert!(sent(&mut p).is_empty(), "nothing rolled, nothing pushed");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn probes_answer_their_outcome() {
    let (mut p, root) = plugin("plugin-probe");
    let read = ask(&mut p, "probe", json!({ "what": "read-workspace" }));
    assert_eq!(read["result"]["what"], "read-workspace");
    assert_eq!(read["result"]["allowed"], true);
    let tool = ask(
        &mut p,
        "tools/call",
        json!({ "name": "probe_sandbox", "arguments": { "what": "read-workspace" } }),
    );
    assert!(tool["result"]["content"][0]["text"].as_str().unwrap().starts_with("Allowed: read"));
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_message_that_is_not_json_is_a_parse_error() {
    let (mut p, root) = plugin("plugin-parse");
    let answer: Value = serde_json::from_str(&p.handle("{").unwrap()).unwrap();
    assert_eq!(answer["error"]["code"], -32700);
    std::fs::remove_dir_all(&root).unwrap();
}

/// A tick of timer `id`, as the runner hands it: a notification, never answered.
fn tick(p: &mut Server<Demo>, id: &str) {
    let note = json!({ "jsonrpc": "2.0", "method": papote_plugin_sdk::server::TIMER, "params": { "id": id } }).to_string();
    assert_eq!(p.handle(&note), None);
}

#[test]
fn the_ticker_is_a_timer_whose_ticks_feed_the_log() {
    let (mut p, root) = plugin("plugin-ticker");
    assert_eq!(ask(&mut p, "log.ticker.state", json!({}))["result"], json!({ "on": false, "line": 0 }));
    assert_eq!(
        ask(&mut p, "log.ticker.start", json!({ "log": "demo-build" }))["result"],
        json!({ "on": true, "line": 0 })
    );
    assert_eq!(
        p.outbox().timer_changes(),
        [TimerChange::Every {
            id: "log.ticker".into(),
            every_ms: 100
        }]
    );
    p.outbox().take_timers();
    // The views hear the change; no line goes out before a tick.
    let notes = sent(&mut p);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["params"], json!({ "name": "log.ticker", "data": { "on": true, "line": 0 } }));

    for n in 1..=2 {
        tick(&mut p, "log.ticker");
        let notes = sent(&mut p);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0]["params"]["name"], "log.feed");
        assert_eq!(notes[0]["params"]["data"]["log"], "demo-build");
        assert!(notes[0]["params"]["data"]["lines"][0]["text"].as_str().unwrap().starts_with(&format!("#{n} ")));
    }
    // Another timer's tick is not the ticker's.
    tick(&mut p, "other");
    assert!(sent(&mut p).is_empty());
    assert_eq!(ask(&mut p, "log.ticker.state", json!({}))["result"], json!({ "on": true, "line": 2 }));

    assert_eq!(ask(&mut p, "log.ticker.stop", json!({}))["result"], json!({ "on": false, "line": 2 }));
    assert_eq!(p.outbox().take_timers(), [TimerChange::Stop { id: "log.ticker".into() }]);
    sent(&mut p);
    // A tick already due when it stopped sends nothing and stops the timer again.
    tick(&mut p, "log.ticker");
    assert!(sent(&mut p).is_empty());
    assert_eq!(p.outbox().take_timers(), [TimerChange::Stop { id: "log.ticker".into() }]);
    assert_eq!(ask(&mut p, "log.ticker.start", json!({}))["error"]["code"], -32602);
    assert!(p.outbox().timer_changes().is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_restarted_instance_has_no_ticker() {
    let (mut p, root) = plugin("plugin-ticker-restart");
    ask(&mut p, "log.ticker.start", json!({ "log": "demo-build" }));
    // The runner clears the timers with the instance, and the state goes with it.
    let mut again = demo(&root);
    assert_eq!(ask(&mut again, "log.ticker.state", json!({}))["result"]["on"], false);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_flood_sends_its_lines_as_the_feed_notice() {
    let (mut p, root) = plugin("plugin-log");
    let flood = ask(&mut p, "log.flood", json!({ "log": "demo-build", "count": 100_000 }))["result"].clone();
    assert_eq!(flood["lines"], 100_000);
    let notes = sent(&mut p);
    assert_eq!(json!(notes.len()), flood["notices"]);
    assert!(notes.iter().all(|n| n["params"]["name"] == "log.feed"));
    // A bad argument is the handler's error, and sends nothing.
    assert_eq!(ask(&mut p, "log.flood", json!({ "log": "demo-build", "count": 0 }))["error"]["code"], -32602);
    assert!(sent(&mut p).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}
