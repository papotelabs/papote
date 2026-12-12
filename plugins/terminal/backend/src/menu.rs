//! The strip tab's menu (wiki: Terminal plugin, The Terminal tab; build step 18): the owner-named
//! place `terminal.tab`, offered in the manifest with the context
//! `{ session, named, first, last, ended, restartable }` (the last two show Restart and Close all ended).
//! The shell draws it on a right-click or the Menu key on a tab and calls `menu.run` with the item
//! picked; the inline rename, the close question, the strip's order and Duplicate's placing are
//! the view's, so the item is relayed to the Terminal tab's view as the `view.event`
//! `action { action, session }`.

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

/// The handler every item of the place names.
pub const HANDLER: &str = "menu.run";
/// The `view.event` that carries an item to the view.
pub const EVENT: &str = "action";
/// The items of `terminal.tab`, by their manifest id.
pub const ITEMS: [&str; 8] = ["restart", "rename", "reset", "duplicate", "move-left", "move-right", "close", "close-ended"];

/// `menu.run { workspace, place, context: { session }, item }`: the action for the view.
pub fn action(params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["workspace", "place", "context", "item", "args"], HANDLER)?;
    let item = args.string("item")?;
    if !ITEMS.contains(&item) {
        return Err(format!("{HANDLER}: no menu item {item}"));
    }
    let session =
        params["context"]["session"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| format!("{HANDLER}: the menu came without the tab's session"))?;
    Ok(json!({ "action": item, "session": session }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_becomes_the_views_action_on_its_session() {
        let params = json!({ "workspace": "dev", "place": "terminal.tab", "context": { "session": "t_3" }, "item": "rename" });
        assert_eq!(action(&params).unwrap(), json!({ "action": "rename", "session": "t_3" }));
        let close = json!({ "workspace": "dev", "place": "terminal.tab", "context": { "session": "t_3" }, "item": "close" });
        assert_eq!(action(&close).unwrap()["action"], "close");
        for item in ["duplicate", "move-left", "move-right", "restart", "close-ended"] {
            let params = json!({ "place": "terminal.tab", "context": { "session": "t_3", "first": true, "last": false }, "item": item });
            assert_eq!(action(&params).unwrap(), json!({ "action": item, "session": "t_3" }));
        }
    }

    #[test]
    fn an_unknown_item_a_missing_session_or_an_odd_param_is_refused() {
        assert!(action(&json!({ "context": { "session": "t_3" }, "item": "share" })).is_err());
        assert!(action(&json!({ "context": {}, "item": "rename" })).is_err());
        assert!(action(&json!({ "context": { "session": "" }, "item": "rename" })).is_err());
        assert!(action(&json!({ "context": { "session": "t_3" }, "item": "rename", "owner": "x" })).is_err());
    }
}
