use super::*;
use crate::outbox::TimerChange;
use crate::rpc::{INVALID_PARAMS, METHOD_NOT_FOUND, PARSE_ERROR};
use std::cell::Cell;
use std::rc::Rc;

/// Echoes, counts and remembers what it was given.
#[derive(Default)]
struct Echo {
    settings: Vec<Value>,
    heard: Vec<String>,
    ticks: Vec<String>,
}

impl Plugin for Echo {
    const NAME: &'static str = "echo";
    const VERSION: &'static str = "1.2.3";
    const SETTINGS: bool = true;

    fn tools(&self) -> Value {
        json!([{ "name": "say", "description": "Says it.", "inputSchema": { "type": "object" } }])
    }

    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        match call.name {
            "say" => {
                let text = call.arguments["text"].as_str().ok_or("text is required")?;
                out.event("said", json!(text));
                Ok(ToolResult::text(text))
            }
            other => Err(format!("Unknown tool {other}.")),
        }
    }

    fn handle(
        &mut self,
        method: &str,
        params: &Value,
        out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        match method {
            "echo" => Ok(params.clone()),
            "start" => {
                out.every("tick", 100);
                Ok(json!("started"))
            }
            "bad" => Err(RpcError::invalid_params("x must be a number")),
            "fail" => Err("it broke".into()),
            _ => Err(RpcError::no_method(method)),
        }
    }

    fn notification(&mut self, method: &str, _params: &Value, _out: &mut Outbox) {
        self.heard.push(method.to_owned());
    }

    fn timer(&mut self, id: &str, out: &mut Outbox) {
        self.ticks.push(id.to_owned());
        out.event("ticked", json!(self.ticks.len()));
        if self.ticks.len() == 2 {
            out.stop_timer(id);
        }
    }

    fn settings(&mut self, values: &Value, out: &mut Outbox) {
        self.settings.push(values.clone());
        out.event("settings", values.clone());
    }
}

fn request(server: &mut Server<Echo>, method: &str, params: Value) -> Value {
    let message =
        json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
    let answer: Value = serde_json::from_str(&server.handle(&message).unwrap()).unwrap();
    assert_eq!(answer["id"], 1);
    answer
}

fn notify(server: &mut Server<Echo>, method: &str, params: Value) {
    let message = json!({ "jsonrpc": "2.0", "method": method, "params": params }).to_string();
    assert_eq!(server.handle(&message), None);
}

#[test]
fn answers_the_mcp_handshake_and_lists_the_tools() {
    let mut s = Server::new(Echo::default());
    let init = request(
        &mut s,
        "initialize",
        json!({ "protocolVersion": "2025-03-26" }),
    );
    assert_eq!(
        init["result"],
        json!({ "protocolVersion": "2025-06-18", "capabilities": { "tools": {} }, "serverInfo": { "name": "echo", "version": "1.2.3" } })
    );
    notify(&mut s, "notifications/initialized", json!({}));
    assert_eq!(request(&mut s, "ping", json!({}))["result"], json!({}));
    assert_eq!(
        request(&mut s, "tools/list", Value::Null)["result"]["tools"][0]["name"],
        "say"
    );
    assert_eq!(s.plugin.heard, ["notifications/initialized"]);
}

/// Relays only `echo`.
struct Relaying;

impl Plugin for Relaying {
    const NAME: &'static str = "relaying";
    const VERSION: &'static str = "1.0.0";

    fn relays(&self) -> Vec<crate::Relay> {
        vec![crate::Relay::new("echo", "browser.status").with("v", json!(1))]
    }
}

#[test]
fn the_handshake_lists_the_relays_the_plugin_has() {
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} });
    let answer = Server::new(Relaying).handle(&message.to_string()).unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(
        answer["result"]["_meta"][crate::relay::RELAYS_META],
        json!([{ "method": "echo", "request": "browser.status", "keys": [], "required": [],
            "with": { "v": 1 } }])
    );
    assert_eq!(answer["result"]["serverInfo"]["name"], "relaying");
}

#[test]
fn a_tool_answers_a_result_and_its_failure_is_an_error_result() {
    let mut s = Server::new(Echo::default());
    let said = request(
        &mut s,
        "tools/call",
        json!({ "name": "say", "arguments": { "text": "hi" } }),
    );
    assert_eq!(
        said["result"],
        json!({ "content": [{ "type": "text", "text": "hi" }] })
    );
    assert_eq!(s.outbox().take().len(), 1, "the tool's event");
    for params in [
        json!({ "name": "say" }),
        json!({ "name": "nope", "arguments": {} }),
    ] {
        let failed = request(&mut s, "tools/call", params);
        assert_eq!(failed["result"]["isError"], true, "{failed}");
    }
    assert_eq!(
        request(&mut s, "tools/call", json!({ "name": "nope" }))["result"]["content"][0]["text"],
        "Unknown tool nope."
    );
}

#[test]
fn other_requests_go_to_the_plugin_with_their_errors() {
    let mut s = Server::new(Echo::default());
    assert_eq!(
        request(&mut s, "echo", json!({ "a": 1 }))["result"],
        json!({ "a": 1 })
    );
    assert_eq!(
        request(&mut s, "bad", json!({}))["error"]["code"],
        INVALID_PARAMS
    );
    assert_eq!(
        request(&mut s, "fail", json!({}))["error"],
        json!({ "code": -32000, "message": "it broke" })
    );
    assert_eq!(
        request(&mut s, "nope", json!({}))["error"],
        json!({ "code": METHOD_NOT_FOUND, "message": "no method nope" })
    );
    let parse: Value = serde_json::from_str(&s.handle("{").unwrap()).unwrap();
    assert_eq!(parse["error"]["code"], PARSE_ERROR);
}

#[test]
fn settings_come_with_initialize_and_with_each_change() {
    let asked = Rc::new(Cell::new(0));
    let counter = asked.clone();
    let mut s = Server::new(Echo::default()).with_settings(move || {
        counter.set(counter.get() + 1);
        Ok("{}".into())
    });
    request(
        &mut s,
        "initialize",
        json!({ "_meta": { "papote/settings": { "n": 1 } } }),
    );
    request(&mut s, "echo", json!({}));
    notify(
        &mut s,
        SETTINGS_CHANGED,
        json!({ "changed": { "n": 2 }, "settings": { "n": 2 } }),
    );
    assert_eq!(s.plugin.settings, [json!({ "n": 1 }), json!({ "n": 2 })]);
    assert_eq!(asked.get(), 0, "never asked: they came");
    assert!(
        s.plugin.heard.is_empty(),
        "the settings' notification is not passed on"
    );
    assert_eq!(s.outbox().messages().len(), 2);
}

#[test]
fn settings_lost_in_a_restart_are_asked_once_before_the_first_request() {
    let asked = Rc::new(Cell::new(0));
    let counter = asked.clone();
    let mut s = Server::new(Echo::default()).with_settings(move || {
        counter.set(counter.get() + 1);
        Ok(r#"{"n":3}"#.into())
    });
    notify(&mut s, "slot.changed", json!({}));
    assert_eq!(asked.get(), 0, "a notification asks nothing");
    request(&mut s, "echo", json!({}));
    request(&mut s, "echo", json!({}));
    assert_eq!(
        (asked.get(), s.plugin.settings.as_slice()),
        (1, [json!({ "n": 3 })].as_slice())
    );
}

#[test]
fn settings_papote_cannot_give_leave_the_defaults_and_are_asked_once() {
    let asked = Rc::new(Cell::new(0));
    let counter = asked.clone();
    let mut s = Server::new(Echo::default()).with_settings(move || {
        counter.set(counter.get() + 1);
        Err("stopping".into())
    });
    assert_eq!(request(&mut s, "echo", json!(1))["result"], 1);
    request(&mut s, "echo", json!({}));
    request(&mut s, "echo", json!({}));
    assert_eq!((asked.get(), s.plugin.settings.len()), (1, 0));
    notify(&mut s, SETTINGS_CHANGED, json!({ "settings": { "n": 4 } }));
    assert_eq!(s.plugin.settings, [json!({ "n": 4 })]);
}

/// A plugin with no settings never asks for them.
struct Quiet;

impl Plugin for Quiet {
    const NAME: &'static str = "quiet";
    const VERSION: &'static str = "0";
}

#[test]
fn a_plugin_without_settings_never_asks_and_offers_nothing_by_default() {
    let mut s = Server::new(Quiet).with_settings(|| panic!("asked"));
    let message = |m: &str| {
        json!({ "jsonrpc": "2.0", "id": 2, "method": m, "params": { "name": "x" } }).to_string()
    };
    let list: Value = serde_json::from_str(&s.handle(&message("tools/list")).unwrap()).unwrap();
    assert_eq!(list["result"]["tools"], json!([]));
    let call: Value = serde_json::from_str(&s.handle(&message("tools/call")).unwrap()).unwrap();
    assert_eq!(call["result"]["isError"], true);
    let other: Value = serde_json::from_str(&s.handle(&message("status")).unwrap()).unwrap();
    assert_eq!(other["error"]["code"], METHOD_NOT_FOUND);
}

#[test]
fn a_timer_set_by_a_call_ticks_into_the_plugin_with_its_own_outbox() {
    let mut s = Server::new(Echo::default());
    assert_eq!(request(&mut s, "start", json!({}))["result"], "started");
    assert_eq!(
        s.outbox().take_timers(),
        [TimerChange::Every {
            id: "tick".into(),
            every_ms: 100
        }]
    );
    // The runner's ticks: notifications, never answered, not heard as other notifications.
    notify(&mut s, TIMER, json!({ "id": "tick" }));
    assert_eq!(s.outbox().take().len(), 1, "the tick's event goes out");
    assert!(s.outbox().take_timers().is_empty());
    notify(&mut s, TIMER, json!({ "id": "tick" }));
    assert_eq!(
        s.outbox().take_timers(),
        [TimerChange::Stop { id: "tick".into() }]
    );
    // A tick without an id reaches nothing.
    notify(&mut s, TIMER, json!({}));
    assert_eq!(s.plugin.ticks, ["tick", "tick"]);
    assert!(s.plugin.heard.is_empty());
}
