//! `conversations.list` end to end through the server: the params passed on with their own keys
//! only, the core's answer passed back, its refusal answered as an error, and the four
//! conversation panels taken as the Dashboard's own by the view's save and the tools.

use super::Conversations;
use crate::plugin::Dashboard;
use crate::store::Store;
use crate::tests::{P, call, folder, tool};
use papote_plugin_sdk::Server;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

/// The core's `conversation.*`, faked: every request kept; refused while `refused` is set, as for
/// a plugin without the grant.
#[derive(Clone, Default)]
struct Core {
    calls: Rc<RefCell<Vec<(String, Value)>>>,
    refused: Rc<Cell<bool>>,
}

impl Conversations for Core {
    fn request(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        self.calls.borrow_mut().push((method.to_owned(), params.clone()));
        if self.refused.get() {
            return Err(format!("{method}: plugin dashboard is not granted the workspace's conversations"));
        }
        Ok(
            json!({ "conversations": [{ "id": "c_1", "title": "Hi", "state": "working" }], "total": 1, "caps": { "maxStepsPerTurn": 40, "maxCostPerTurn": 2.5 } }),
        )
    }
}

fn plugin(dir: &PathBuf, core: &Core) -> P {
    let d = Dashboard::new(Store::new(dir), Box::new(crate::plugin::NoCore)).with_conversations(Box::new(core.clone()));
    Server::new(d).with_settings(|| Ok("{}".into()))
}

#[test]
fn the_list_is_the_cores_asked_with_the_requests_own_keys() {
    let dir = folder();
    let core = Core::default();
    let mut p = plugin(&dir, &core);
    let params = json!({ "states": ["needs-you", "your-turn"], "limit": 50, "tag": null, "_meta": { "papote/actsForPerson": true } });
    let answer = call(&mut p, "conversations.list", params);
    assert_eq!(answer["result"]["total"], 1);
    assert_eq!(answer["result"]["caps"]["maxCostPerTurn"], 2.5);
    // `_meta` and a null key are not passed on: the core refuses keys it does not know.
    assert_eq!(
        *core.calls.borrow(),
        vec![("conversation.list".to_owned(), json!({ "states": ["needs-you", "your-turn"], "limit": 50 }))]
    );

    // No params at all is every conversation, the core's defaults.
    call(&mut p, "conversations.list", Value::Null);
    assert_eq!(core.calls.borrow().last().unwrap().1, json!({}));
}

#[test]
fn a_key_the_request_does_not_take_and_the_cores_refusal_are_errors() {
    let dir = folder();
    let core = Core::default();
    let mut p = plugin(&dir, &core);
    let bad = call(&mut p, "conversations.list", json!({ "workspace": "other" }));
    assert!(bad["error"]["message"].as_str().unwrap().contains("unknown argument \"workspace\""), "{bad}");
    assert!(core.calls.borrow().is_empty());

    core.refused.set(true);
    let refused = call(&mut p, "conversations.list", json!({}));
    assert!(refused["error"]["message"].as_str().unwrap().contains("not granted"), "{refused}");
}

#[test]
fn without_a_core_the_list_is_refused() {
    let dir = folder();
    let mut p = Server::new(Dashboard::new(Store::new(&*dir), Box::new(crate::plugin::NoCore))).with_settings(|| Ok("{}".into()));
    let answer = call(&mut p, "conversations.list", json!({}));
    assert!(answer["error"]["message"].as_str().unwrap().contains("no core answers here"), "{answer}");
}

#[test]
fn the_conversation_panels_are_the_dashboards_own() {
    let dir = folder();
    let mut p = plugin(&dir, &Core::default());
    for (panel, title, width) in [
        ("needs-you", "Needs you", 2),
        ("working", "Working now", 2),
        ("spend", "Spend", 2),
        ("by-tag", "By tag", 1),
    ] {
        let (added, err) = tool(&mut p, "add_panel", json!({ "dashboard": "d_first", "plugin": "dashboard", "panel": panel }));
        assert!(!err, "{added}");
        assert_eq!(added["width"], width, "{panel}");
        assert_eq!(added["height"], "fit", "{panel}");
        let (d, _) = tool(&mut p, "get_dashboard", json!({ "dashboard": "d_first" }));
        let saved = d["panels"].as_array().unwrap().iter().find(|x| x["id"] == added["id"]).unwrap().clone();
        assert_eq!(saved["title"], title);
        assert_eq!(saved["config"], json!({}));
    }
    let (refused, err) = tool(&mut p, "add_panel", json!({ "dashboard": "d_first", "plugin": "dashboard", "panel": "chat" }));
    assert!(err && refused.as_str().unwrap().contains("needs-you"), "{refused}");

    // The view's save takes them, with their settings, and refuses a kind that is none.
    let read = call(&mut p, "dashboards.read", json!({}))["result"].clone();
    let mut d = read["dashboards"][0].clone();
    d["panels"][3]["config"] = json!({ "tag": "pr-ready" });
    let saved = call(&mut p, "dashboard.save", json!({ "version": read["version"], "dashboard": d.clone() }));
    assert!(saved["result"]["version"].is_string(), "{saved}");
    d["panels"][0]["panel"] = json!("chat");
    let refused = call(&mut p, "dashboard.save", json!({ "version": saved["result"]["version"], "dashboard": d }));
    assert!(refused["error"]["message"].as_str().unwrap().contains("has no panel \"chat\""), "{refused}");
}
