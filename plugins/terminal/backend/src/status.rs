//! The status item `sessions` (wiki: Terminal plugin, Reaching it from other plugins): "3
//! terminals running", linking to the tab.
//!
//! English only, with an English plural: a status handler and `status.changed` carry no locale
//! to choose words or plural forms by (wiki: UI component guidelines › 1. Text: i18n).
//!
//! **The count is the core's push**, the notification `terminal.sessions_changed`: the core
//! answers `terminal.*` only for an agent's tool call or a view marked `actsForPerson`, so a
//! status handler could not list the sessions itself. The core sends the count right after each
//! start of the plugin; until it arrives the item says "Terminals" rather than show a number it
//! does not know.

use serde_json::{Value, json};

/// The item's id in the manifest.
pub const ITEM: &str = "sessions";
/// The tab's id, the route's first segment after the workspace.
pub const TAB: &str = "terminal";

/// The item's value: `running` sessions when known; a link to the tab when the workspace is known.
pub fn value(running: Option<usize>, workspace: Option<&str>) -> Value {
    let (text, tooltip) = match running {
        Some(0) => ("No terminal running".to_owned(), "No session runs in this workspace. Open the Terminal tab to start one."),
        Some(1) => ("1 terminal running".to_owned(), "Sessions running in this workspace, yours and the agents'."),
        Some(n) => (format!("{n} terminals running"), "Sessions running in this workspace, yours and the agents'."),
        None => ("Terminals".to_owned(), "Counting the sessions running in this workspace."),
    };
    let mut value = json!({ "text": text, "icon": "terminal", "tooltip": tooltip });
    if let Some(link) = workspace.and_then(route) {
        value["link"] = json!(link);
    }
    value
}

/// The tab's route in `workspace`, `/w/<ws>/terminal`; `None` for a slug that could break the
/// route (empty, or with a character outside letters, digits, `-` and `_`).
pub fn route(workspace: &str) -> Option<String> {
    let fine = !workspace.is_empty() && workspace.len() <= 64 && workspace.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    fine.then(|| format!("/w/{workspace}/{TAB}"))
}
