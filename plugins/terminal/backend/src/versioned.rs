//! A small JSON file of the plugin's data folder, `{ "version": n, … }`: the tab layout
//! ([`crate::layout`]) and the custom profiles ([`crate::custom`]). Written through a temporary
//! file and a rename; a file too large, unreadable, not JSON or of another version reads as none,
//! with a log line saying which: the folder is the plugin's, but a broken file must not stop the tab.

use serde_json::Value;
use std::fs;
use std::path::Path;

/// The file `name` in `folder`, when it is there, at most `max_bytes`, JSON and of `version`.
/// `what` names it in the log (`the tab layout`).
pub fn read(folder: &Path, name: &str, version: u64, max_bytes: u64, what: &str) -> Option<Value> {
    let path = folder.join(name);
    match fs::metadata(&path) {
        Ok(meta) if meta.len() > max_bytes => {
            eprintln!("terminal: {} is over {max_bytes} bytes; {what} is not read", path.display());
            return None;
        }
        Ok(_) => {}
        Err(_) => return None,
    }
    let parsed = fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
    match parsed {
        Ok(value) if value["version"].as_u64() == Some(version) => Some(value),
        Ok(_) => {
            eprintln!("terminal: {what} in {} is of another version; it is not read", path.display());
            None
        }
        Err(why) => {
            eprintln!("terminal: could not read {what} in {}: {why}", path.display());
            None
        }
    }
}

/// Writes `value` (which holds its `version`) as the file `name` in `folder`, through a temporary
/// file and a rename. A failure is logged and answered.
pub fn write(folder: &Path, name: &str, value: &Value, what: &str) -> Result<(), String> {
    let path = folder.join(name);
    let temporary = folder.join(format!(".{name}.tmp"));
    fs::write(&temporary, value.to_string()).and_then(|()| fs::rename(&temporary, &path)).map_err(|e| {
        eprintln!("terminal: could not save {what} in {}: {e}", path.display());
        e.to_string()
    })
}
