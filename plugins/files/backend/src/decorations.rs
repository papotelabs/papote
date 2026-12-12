//! The Files tab's tree decorations, Files' side (slot `files.tree.decorations`): the handler
//! `tree.decorations {}` asks the contributors of the slot through the core's `slot.call` (one
//! call, which ends within 10 s, inside the handler's 15) and answers one merged list
//! `{ items: [{ path, letter, tone, title }], errors? }` for the Explorer's rows: a colour and a
//! status letter per path. Plugins give data only; Files checks every item, drops a bad one, and
//! never fails because a contributor did.

use crate::extend::Slots;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// The slot's full id.
pub const SLOT: &str = "files.tree.decorations";
/// The most items one answer carries.
pub const MAX_ITEMS: usize = 20_000;
/// The longest title, in characters.
pub const TITLE_MAX: usize = 200;
/// The longest path, in bytes.
const PATH_MAX: usize = 4096;
/// `Tone` of the SDK's contract.
const TONES: [&str; 5] = ["neutral", "primary", "success", "warning", "danger"];

/// One item as the view reads it, when it is valid: a workspace-relative `/` path with no `..`,
/// a letter of one or two characters not all blank, a known tone, a title of at most
/// [`TITLE_MAX`] characters (none: empty).
pub fn validate(item: &Value) -> Option<Value> {
    let path = item.get("path")?.as_str()?;
    let letter = item.get("letter")?.as_str()?;
    let tone = item.get("tone")?.as_str()?;
    let title = match item.get("title") {
        None | Some(Value::Null) => "",
        Some(Value::String(t)) => t,
        Some(_) => return None,
    };
    let bad_path = path.is_empty()
        || path.len() > PATH_MAX
        || path.starts_with('/')
        || path.ends_with('/')
        || path.contains(['\\', '\0'])
        || path.as_bytes().get(1) == Some(&b':')
        || path.split('/').any(|s| matches!(s, "" | "." | ".."));
    let letters = letter.chars().count();
    if bad_path || !(1..=2).contains(&letters) || letter.trim().is_empty() || !TONES.contains(&tone) || title.chars().count() > TITLE_MAX {
        return None;
    }
    Some(json!({ "path": path, "letter": letter, "tone": tone, "title": title }))
}

/// Merges the contributors' results (`slot.call`'s `results`, each `{ plugin, priority, result }`)
/// into one item per path, the higher priority winning (the first listed on a tie), at most
/// [`MAX_ITEMS`]; the items are in the order their paths were first seen. A result with no `items`
/// list is a contributor's failure, said in the second part.
pub fn merge(results: &[Value]) -> (Vec<Value>, Vec<Value>) {
    let mut items: Vec<(i64, Value)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut errors = Vec::new();
    for r in results {
        let plugin = r["plugin"].as_str().unwrap_or("?");
        let priority = r["priority"].as_i64().unwrap_or(0);
        let Some(list) = r["result"].get("items").and_then(Value::as_array) else {
            errors.push(json!({ "plugin": plugin, "message": "answered no list of items" }));
            continue;
        };
        for item in list {
            let Some(item) = validate(item) else { continue };
            let path = item["path"].as_str().unwrap_or_default().to_owned();
            match at.get(&path) {
                Some(&i) => {
                    if priority > items[i].0 {
                        items[i] = (priority, item);
                    }
                }
                None if items.len() < MAX_ITEMS => {
                    at.insert(path, items.len());
                    items.push((priority, item));
                }
                None => {}
            }
        }
    }
    (items.into_iter().map(|(_, v)| v).collect(), errors)
}

/// The handler `tree.decorations {}`: the merged decorations, and `errors` (`{ plugin, message }`)
/// when a contributor failed or the core refused the call; never an error itself.
pub fn decorations(slots: &mut dyn Slots) -> Value {
    let answer = match slots.call(&json!({ "slot": SLOT, "args": {} })) {
        Ok(answer) => answer,
        Err(why) => return json!({ "items": [], "errors": [{ "plugin": "core", "message": format!("{SLOT}: {why}") }] }),
    };
    let results = answer["results"].as_array().map_or(&[][..], Vec::as_slice);
    let (items, mut errors) = merge(results);
    for e in answer["errors"].as_array().into_iter().flatten() {
        errors.push(json!({ "plugin": e["plugin"].as_str().unwrap_or("?"), "message": e["message"].as_str().unwrap_or("failed") }));
    }
    for e in &errors {
        eprintln!(
            "files: {} failed on {SLOT}: {}",
            e["plugin"].as_str().unwrap_or("?"),
            e["message"].as_str().unwrap_or("")
        );
    }
    let mut out = Map::new();
    out.insert("items".into(), Value::Array(items));
    if !errors.is_empty() {
        out.insert("errors".into(), Value::Array(errors));
    }
    Value::Object(out)
}
