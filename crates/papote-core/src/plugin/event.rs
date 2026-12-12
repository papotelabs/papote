//! A backend tells its views something: the notification `view.event` `{ name, data }` a
//! plugin's backend sends, relayed to the shell as the server notification `plugin.event`
//! `{ workspace, plugin, name, data }` on the connections watching `workspace/<slug>/plugins`.
//!
//! It is an event, not state: nothing is stored, it has no `seq` and is never replayed. A view
//! that starts later asks the backend with a `call`.

use super::names::{PluginId, check_handler};
use crate::ids::WorkspaceSlug;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The notification a plugin backend sends to tell its views something.
pub const VIEW_EVENT: &str = "view.event";

/// The server notification that carries it to the shell.
pub const PLUGIN_EVENT: &str = "plugin.event";

/// Largest `data` relayed, serialized as JSON; a larger event is dropped.
pub const MAX_EVENT_DATA: usize = 64 * 1024;

/// `plugin.event` params: one `view.event` of a plugin's backend, for the plugin's own views
/// in that workspace (the shell delivers it to no other plugin's).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, rename = "PluginEventParams")]
pub struct PluginEvent {
    /// The workspace whose process sent it.
    pub workspace: WorkspaceSlug,
    /// The plugin that sent it.
    pub plugin: PluginId,
    /// What happened: letters, digits, `_` and `.`, starting with a letter.
    pub name: String,
    /// Any JSON, at most 64 KiB serialized ([`MAX_EVENT_DATA`]); `null` when absent.
    #[ts(type = "unknown")]
    pub data: Value,
}

impl PluginEvent {
    /// Reads the params of a `view.event` the backend of `plugin` in `workspace` sent. Refuses,
    /// with the reason to log, a missing or malformed `name` and `data` over the cap.
    pub fn from_plugin(
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        params: Value,
    ) -> Result<Self, String> {
        let Value::Object(mut params) = params else {
            return Err("params must be an object".into());
        };
        let name = match params.remove("name") {
            Some(Value::String(name)) => name,
            _ => return Err("no `name` string".into()),
        };
        check_handler(&name).map_err(|e| e.replacen("handler", "event name", 1))?;
        let data = params.remove("data").unwrap_or(Value::Null);
        let size = serde_json::to_vec(&data).map_or(usize::MAX, |b| b.len());
        if size > MAX_EVENT_DATA {
            return Err(format!(
                "{name}: data of {size} bytes is over {MAX_EVENT_DATA}"
            ));
        }
        Ok(Self {
            workspace: workspace.clone(),
            plugin: plugin.clone(),
            name,
            data,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(params: Value) -> Result<PluginEvent, String> {
        let ws = WorkspaceSlug::parse("dev").unwrap();
        let plugin = PluginId::parse("demo").unwrap();
        PluginEvent::from_plugin(&ws, &plugin, params)
    }

    #[test]
    fn a_named_event_is_relayed_as_the_shell_reads_it() {
        let event = read(json!({ "name": "rolled", "data": { "total": 8 } })).unwrap();
        assert_eq!(
            serde_json::to_value(&event).unwrap(),
            json!({ "workspace": "dev", "plugin": "demo", "name": "rolled", "data": { "total": 8 } })
        );
        assert_eq!(
            read(json!({ "name": "ping.me" })).unwrap().data,
            Value::Null
        );
    }

    #[test]
    fn bad_names_and_large_data_are_refused() {
        assert!(read(json!({ "data": 1 })).is_err());
        assert!(read(json!({ "name": "has space" })).is_err());
        assert!(read(json!({ "name": "tools/list" })).is_err());
        assert!(read(json!("rolled")).is_err());
        let big = "x".repeat(MAX_EVENT_DATA);
        let err = read(json!({ "name": "big", "data": big })).unwrap_err();
        assert!(err.contains("over"), "{err}");
        let fits = "x".repeat(MAX_EVENT_DATA - 2);
        assert!(read(json!({ "name": "fits", "data": fits })).is_ok());
    }
}
