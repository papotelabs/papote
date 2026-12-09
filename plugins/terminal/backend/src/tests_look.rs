//! The `look` view (the settings as the widget's props) and the tab menu item relayed to the view.

use crate::tests::Rig;
use serde_json::{Value, json};

/// The settings as Papote sends them after `initialize`.
fn settings_changed(settings: Value) -> String {
    json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": [], "settings": settings } }).to_string()
}

/// The `look` view events sent since the last look.
fn look_events(rig: &mut Rig) -> Vec<Value> {
    rig.server
        .outbox()
        .take()
        .iter()
        .map(|m| serde_json::from_str::<Value>(m).unwrap())
        .filter(|m| m["method"] == "view.event" && m["params"]["name"] == "look")
        .map(|m| m["params"]["data"].clone())
        .collect()
}

#[test]
fn the_look_is_the_widgets_props_from_the_settings() {
    let mut rig = Rig::new();
    assert_eq!(rig.call("look", json!({})).unwrap(), json!({}));
    let settings = json!({
        "fontSize": 15, "fontFamily": "", "cursorStyle": "bar", "cursorBlink": false, "scrollbackLines": 2000,
        "bell": "off", "copyOnSelect": true, "warnMultilinePaste": false, "screenReader": true, "maxSessions": 16,
        "closeOnExit": "clean",
    });
    assert!(rig.server.handle(&settings_changed(settings.clone())).is_none());
    let look = json!({
        "fontSize": 15, "cursorStyle": "bar", "cursorBlink": false, "scrollback": 2000,
        "bell": "off", "copyOnSelect": true, "warnMultilinePaste": false, "closeOnExit": "clean",
    });
    assert_eq!(look_events(&mut rig), vec![look.clone()]);
    assert_eq!(rig.call("look", json!({})).unwrap(), look);

    // The same settings again tell nobody; a value of the wrong type is left out.
    assert!(rig.server.handle(&settings_changed(settings)).is_none());
    assert!(look_events(&mut rig).is_empty());
    rig.server.handle(&settings_changed(json!({ "fontSize": "big", "fontFamily": "Cascadia Code" })));
    assert_eq!(look_events(&mut rig), vec![json!({ "fontFamily": "Cascadia Code" })]);
    assert!(rig.call("look", json!({ "x": 1 })).is_err());
}

#[test]
fn a_tab_menu_item_is_relayed_to_the_view() {
    let mut rig = Rig::new();
    let params = json!({ "workspace": "dev", "place": "terminal.tab", "context": { "session": "t_2" }, "item": "rename" });
    assert_eq!(rig.call("menu.run", params).unwrap(), json!({}));
    let events: Vec<Value> =
        rig.server.outbox().take().iter().map(|m| serde_json::from_str::<Value>(m).unwrap()).filter(|m| m["method"] == "view.event").collect();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["params"]["name"], "action");
    assert_eq!(events[0]["params"]["data"], json!({ "action": "rename", "session": "t_2" }));
    // The core is not asked: the view renames.
    assert!(rig.asked().is_empty());
    let refused = rig.call("menu.run", json!({ "context": { "session": "t_2" }, "item": "share" })).unwrap_err();
    assert_eq!(refused["code"], -32602);
}
