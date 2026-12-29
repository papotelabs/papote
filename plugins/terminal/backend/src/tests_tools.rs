//! The agents' tools (step 20a) through the SDK's `Server`, as Papote calls them: the params each
//! sends, the input refused before asking, and the person's custom profiles hidden and refused.

use crate::layout::Layout;
use crate::tests::Rig;
use crate::tools::{TOOLS, is_custom};
use serde_json::{Value, json};

impl Rig {
    /// Calls tool `name` with `arguments`: the result's text read as JSON when it is, and whether
    /// it is an error.
    fn tool(&mut self, name: &str, arguments: Value) -> (Value, bool) {
        let message = json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call",
            "params": { "name": name, "arguments": arguments, "_meta": { "papote/workingFolder": "C:\\work" } } });
        let answer: Value = serde_json::from_str(&self.server.handle(&message.to_string()).unwrap()).unwrap();
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str().unwrap().to_owned();
        let body = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (body, result["isError"] == true)
    }
}

#[test]
fn tools_list_names_the_four_with_closed_schemas() {
    let mut rig = Rig::new();
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    let answer: Value = serde_json::from_str(&rig.server.handle(&message.to_string()).unwrap()).unwrap();
    let tools = answer["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["list_profiles", "list_sessions", "create_session", "close", "write", "read"]);
    for tool in tools {
        assert_eq!(tool["inputSchema"]["additionalProperties"], false, "{}", tool["name"]);
        assert!(tool["description"].as_str().unwrap().len() > 80);
    }
    assert_eq!(tools[3]["inputSchema"]["required"], json!(["session"]));
    // The create tool says where a command that ends belongs.
    assert!(tools[2]["description"].as_str().unwrap().contains("papote.run_trimmed"));
    // ... and how to drive the session.
    assert!(tools[2]["description"].as_str().unwrap().contains("write") && tools[2]["description"].as_str().unwrap().contains("read"));
    assert_eq!(tools[4]["inputSchema"]["required"], json!(["session"]));
    assert_eq!(tools[5]["inputSchema"]["required"], json!(["session"]));
    // Typing is a large action, like a shell; reading is not.
    let manifest: Value = serde_json::from_str(include_str!("../../plugin.json")).unwrap();
    assert_eq!(manifest["tools"]["write"]["size"], "large");
    assert!(manifest["tools"]["read"].get("size").is_none());

    // The manifest lists the same names, so the add card shows them.
    let manifest: Value = serde_json::from_str(include_str!("../../plugin.json")).unwrap();
    let mut declared: Vec<&str> = manifest["tools"].as_object().unwrap().keys().map(String::as_str).collect();
    let mut names: Vec<&str> = TOOLS.iter().map(|t| t.name).collect();
    declared.sort_unstable();
    names.sort_unstable();
    assert_eq!(declared, names);
}

#[test]
fn each_tool_sends_its_core_method_with_v1_and_the_arguments_given() {
    let mut rig = Rig::new();
    rig.tool("list_profiles", json!({ "refresh": true }));
    rig.tool("list_sessions", json!({ "all": true }));
    let (created, error) = rig.tool("create_session", json!({ "profile": "pwsh", "cwd": "web", "name": "dev server", "cols": 100, "rows": 40 }));
    assert!(!error);
    assert_eq!(created["link"], "terminal:t_1");
    rig.tool("close", json!({ "session": "t_1", "force": true }));
    // Absent and null arguments are not sent.
    rig.tool("list_sessions", json!({ "all": null }));
    rig.tool("create_session", json!({}));
    assert_eq!(
        rig.asked(),
        vec![
            ("terminal.list_profiles".into(), json!({ "v": 1, "refresh": true })),
            ("terminal.list_sessions".into(), json!({ "v": 1, "all": true })),
            ("terminal.create".into(), json!({ "v": 1, "profile": "pwsh", "cwd": "web", "name": "dev server", "cols": 100, "rows": 40 })),
            ("terminal.close".into(), json!({ "v": 1, "session": "t_1", "force": true })),
            ("terminal.list_sessions".into(), json!({ "v": 1 })),
            ("terminal.create".into(), json!({ "v": 1 })),
        ]
    );
}

#[test]
fn write_and_read_send_their_core_method_with_v1_and_the_arguments_given() {
    let mut rig = Rig::new();
    let wait = json!({ "quietMs": 200, "until": "\\$ $", "timeoutS": 30 });
    let (_, error) = rig.tool("write", json!({ "session": "t_1", "text": "ls", "keys": ["Up", "C-c"], "enter": true, "wait": wait }));
    assert!(!error);
    rig.tool("write", json!({ "session": "t_1", "keys": ["Enter"], "text": null }));
    rig.tool("read", json!({ "session": "t_1", "cursor": 0 }));
    rig.tool("read", json!({ "session": "t_1", "lines": 50, "maxChars": 4000 }));
    rig.tool("read", json!({ "session": "t_1", "screen": true }));
    assert_eq!(
        rig.asked(),
        vec![
            ("terminal.write".into(), json!({ "v": 1, "session": "t_1", "text": "ls", "keys": ["Up", "C-c"], "enter": true, "wait": wait })),
            ("terminal.write".into(), json!({ "v": 1, "session": "t_1", "keys": ["Enter"] })),
            ("terminal.read".into(), json!({ "v": 1, "session": "t_1", "cursor": 0 })),
            ("terminal.read".into(), json!({ "v": 1, "session": "t_1", "lines": 50, "maxChars": 4000 })),
            ("terminal.read".into(), json!({ "v": 1, "session": "t_1", "screen": true })),
        ]
    );
}

#[test]
fn the_core_answer_is_passed_on_whole() {
    let mut rig = Rig::new();
    // `busy` as the core gives it: true, false, or null when it cannot tell; passed on as it is.
    let rows: Vec<_> = [json!(true), json!(false), json!(null)]
        .into_iter()
        .enumerate()
        .map(|(i, busy)| {
            json!({ "session": format!("t_{}", i + 3), "name": null, "profile": "cmd", "cwd": "C:\\work", "owner": { "kind": "person" },
                "cols": 120, "rows": 30, "share": "none", "held": false, "access": "none", "busy": busy, "lastOutputAgoS": 4, "state": "running" })
        })
        .collect();
    rig.core.0.borrow_mut().sessions.extend(rows.iter().cloned());
    let (listed, error) = rig.tool("list_sessions", json!({ "all": true }));
    assert!(!error);
    assert_eq!(listed, json!({ "sessions": rows }));
}

#[test]
fn bad_input_is_refused_before_asking_the_core() {
    let mut rig = Rig::new();
    let cases = [
        ("list_profiles", json!({ "refresh": "yes" }), "refresh must be true or false"),
        ("list_sessions", json!({ "owner": "person" }), "unknown argument \"owner\""),
        ("create_session", json!({ "owner": "person" }), "unknown argument \"owner\""),
        ("create_session", json!({ "custom": { "id": "custom:x" } }), "unknown argument \"custom\""),
        ("create_session", json!({ "cols": 19 }), "cols must be a whole number from 20 to 400"),
        ("create_session", json!({ "rows": 201 }), "rows must be a whole number from 5 to 200"),
        ("create_session", json!({ "name": "n".repeat(61) }), "name is at most 60 characters"),
        ("create_session", json!({ "profile": " " }), "profile must be a profile id"),
        ("create_session", json!({ "cwd": 3 }), "cwd must be a string"),
        ("close", json!({}), "session is required"),
        ("close", json!({ "session": "" }), "session must be a session id"),
        ("close", json!({ "session": "t_1", "force": 1 }), "force must be true or false"),
        ("write", json!({}), "session is required"),
        ("write", json!({ "session": "t_1" }), "give text, keys or enter"),
        ("write", json!({ "session": "t_1", "text": 3 }), "text must be a string"),
        ("write", json!({ "session": "t_1", "keys": "Enter" }), "keys must be a list"),
        ("write", json!({ "session": "t_1", "keys": [1] }), "keys must be a list"),
        ("write", json!({ "session": "t_1", "enter": "yes" }), "enter must be true or false"),
        ("write", json!({ "session": "t_1", "text": "x", "owner": "person" }), "unknown argument \"owner\""),
        ("write", json!({ "session": "t_1", "text": "x", "wait": 5 }), "wait must be an object"),
        ("write", json!({ "session": "t_1", "text": "x", "wait": { "quiet": 1 } }), "unknown argument \"quiet\""),
        ("write", json!({ "session": "t_1", "text": "x", "wait": { "quietMs": 10 } }), "quietMs must be a whole number from 50 to 10000"),
        ("write", json!({ "session": "t_1", "text": "x", "wait": { "timeoutS": 111 } }), "timeoutS must be a whole number from 1 to 110"),
        ("write", json!({ "session": "t_1", "text": "x", "wait": { "until": "a".repeat(1001) } }), "until is at most 1000 characters"),
        ("read", json!({}), "session is required"),
        ("read", json!({ "session": "" }), "session must be a session id"),
        ("read", json!({ "session": "t_1", "cursor": -1 }), "cursor must be a whole number"),
        ("read", json!({ "session": "t_1", "lines": 0 }), "lines must be a whole number of at least 1"),
        ("read", json!({ "session": "t_1", "maxChars": 0 }), "maxChars must be a whole number of at least 1"),
        ("read", json!({ "session": "t_1", "cursor": 3, "lines": 5 }), "give cursor or lines, not both"),
        ("read", json!({ "session": "t_1", "screen": true, "lines": 5 }), "screen takes no cursor and no lines"),
        ("read", json!({ "session": "t_1", "screen": 1 }), "screen must be true or false"),
        ("read", json!({ "session": "t_1", "stripped": true }), "unknown argument \"stripped\""),
    ];
    for (tool, arguments, said) in cases {
        let (text, error) = rig.tool(tool, arguments.clone());
        assert!(error, "{tool} {arguments}");
        assert!(text.as_str().unwrap().contains(said), "{tool} {arguments}: {text}");
    }
    assert!(rig.asked().is_empty());
    // Sixty characters, counted as characters, pass.
    assert!(!rig.tool("create_session", json!({ "name": "é".repeat(60) })).1);
}

#[test]
fn custom_profiles_are_never_listed_nor_started_for_an_agent() {
    let mut rig = Rig::new();
    rig.call("save_profile", json!({ "profile": { "name": "build-box", "program": "ssh" } })).unwrap();
    // The tab's handler merges it; the agent's tool does not.
    let tab = rig.call("list_profiles", json!({})).unwrap();
    assert_eq!(tab["profiles"].as_array().unwrap().len(), 2);
    let (agent, _) = rig.tool("list_profiles", json!({}));
    assert_eq!(agent["profiles"].as_array().unwrap().len(), 1);
    assert_eq!(agent["profiles"][0]["id"], "pwsh");
    assert_eq!(agent["chosenMissing"], false);

    for id in ["custom:build-box", "custom:gone", "CUSTOM:build-box"] {
        let (text, error) = rig.tool("create_session", json!({ "profile": id }));
        assert!(error);
        assert!(text.as_str().unwrap().contains("only the person starts those"), "{text}");
    }
    // Only the two list_profiles reached the core: no create, no `custom` sent.
    let asked = rig.asked();
    assert_eq!(asked.len(), 2);
    assert!(asked.iter().all(|(m, p)| m == "terminal.list_profiles" && p.get("custom").is_none()));
    assert!(is_custom("custom:x") && !is_custom("cmd") && !is_custom("cust"));
}

#[test]
fn the_core_refusal_reaches_the_agent_with_its_message() {
    let mut rig = Rig::new();
    rig.core.0.borrow_mut().refuse = Some("terminal.close: only the conversation that opened this session may close it".into());
    let (text, error) = rig.tool("close", json!({ "session": "t_2" }));
    assert!(error);
    assert_eq!(text, "terminal.close: only the conversation that opened this session may close it");
}

#[test]
fn the_core_refusal_of_write_and_read_reaches_the_agent() {
    let mut rig = Rig::new();
    let held = "terminal.write: the person has taken this session over";
    rig.core.0.borrow_mut().refuse = Some(held.into());
    let (text, error) = rig.tool("write", json!({ "session": "t_2", "text": "x" }));
    assert!(error);
    assert_eq!(text, held);
    let none = "terminal.read: this session is not shared with this conversation";
    rig.core.0.borrow_mut().refuse = Some(none.into());
    let (text, error) = rig.tool("read", json!({ "session": "t_2" }));
    assert!(error);
    assert_eq!(text, none);
}

#[test]
fn agent_tools_leave_the_tab_layout_alone() {
    let mut rig = Rig::new();
    rig.tool("create_session", json!({ "name": "agent's" }));
    rig.tool("list_sessions", json!({}));
    assert!(Layout::open(rig.data.clone()).tabs().is_empty());
    assert_eq!(rig.call("layout", json!({})).unwrap(), json!({ "tabs": [] }));
}
