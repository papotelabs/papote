//! What a mockup's text is checked for when it is written, so an agent hears at once what the
//! render frame would refuse, and is told what it would quietly leave out. The frame's own reading
//! (shared/format.ts `parseUi`) is the reference: the components and the rules on where they stand
//! are the same list, kept equal by hand (a test in each language names them).

use serde_json::Value;

use crate::names::Kind;

/// The largest mockup, in bytes: the shell sends a frame at most 256 KiB.
pub const MAX_SOURCE: usize = 200_000;
const MAX_NODES: usize = 5000;
const MAX_DEPTH: usize = 40;

/// The components a `ui` mockup may use (shared/format.ts `UI_PROPS`).
pub const UI_TAGS: [&str; 34] = [
    "ui-stack",
    "ui-row",
    "ui-divider",
    "ui-text",
    "ui-heading",
    "ui-code",
    "ui-badge",
    "ui-chip",
    "ui-button",
    "ui-icon-button",
    "ui-link",
    "ui-text-field",
    "ui-text-area",
    "ui-spinner",
    "ui-segmented",
    "ui-select",
    "ui-checkbox",
    "ui-radio-group",
    "ui-switch",
    "ui-tabs",
    "ui-tab",
    "ui-rail",
    "ui-rail-item",
    "ui-splitter",
    "ui-markdown",
    "ui-grid",
    "ui-grid-cell",
    "ui-panel",
    "ui-scroll",
    "ui-table",
    "ui-table-row",
    "ui-progress",
    "ui-empty",
    "ui-avatar",
];

const LEAVES: [&str; 15] = [
    "ui-divider",
    "ui-icon-button",
    "ui-text-field",
    "ui-text-area",
    "ui-spinner",
    "ui-segmented",
    "ui-select",
    "ui-checkbox",
    "ui-radio-group",
    "ui-switch",
    "ui-tab",
    "ui-rail-item",
    "ui-markdown",
    "ui-progress",
    "ui-avatar",
];

fn only(tag: &str) -> Option<&'static [&'static str]> {
    match tag {
        "ui-tabs" => Some(&["ui-tab"]),
        "ui-rail" => Some(&["ui-rail-item", "ui-divider"]),
        "ui-table" => Some(&["ui-table-row"]),
        _ => None,
    }
}

fn within(tag: &str) -> Option<&'static str> {
    match tag {
        "ui-tab" => Some("ui-tabs"),
        "ui-rail-item" => Some("ui-rail"),
        "ui-table-row" => Some("ui-table"),
        "ui-grid-cell" => Some("ui-grid"),
        _ => None,
    }
}

/// Checks `source` as a mockup of `kind`: an error the agent must fix, or notes on what the
/// picture will leave out.
pub fn check(kind: Kind, source: &str) -> Result<Vec<String>, String> {
    if source.trim().is_empty() {
        return Err("the mockup is empty".to_owned());
    }
    if source.len() > MAX_SOURCE {
        return Err(format!("the mockup is {} bytes, more than the {MAX_SOURCE} a mockup may hold", source.len()));
    }
    match kind {
        Kind::Ui => check_ui(source).map(|()| Vec::new()),
        Kind::Html => Ok(html_notes(source)),
        Kind::Wireframe => Ok(wireframe_notes(source)),
    }
}

fn check_ui(source: &str) -> Result<(), String> {
    let json: Value = serde_json::from_str(source).map_err(|e| format!("a ui mockup is JSON, and this is not: {e}"))?;
    let root = match json.get("root") {
        Some(root) if json.is_object() => {
            if let Some(width) = json.get("width").filter(|w| !w.is_null())
                && !width.is_number()
            {
                return Err("width is a number of pixels".to_owned());
            }
            root
        }
        _ => &json,
    };
    if !root.is_object() {
        return Err("the root is a component: { \"tag\": \"ui-stack\", \"props\": { … }, \"children\": [ … ] }".to_owned());
    }
    let mut count = 0;
    node(root, None, 0, "root", &mut count)
}

/// A tag as the format reads it: `stack` is `ui-stack`.
fn full_tag(raw: &str) -> String {
    if raw.starts_with("ui-") { raw.to_owned() } else { format!("ui-{raw}") }
}

/// The checks a component passes before its children are read: its tag, its place and its props.
fn check_element(value: &Value, parent: Option<&str>, at: &str) -> Result<String, String> {
    let tag = full_tag(value["tag"].as_str().unwrap_or_default());
    if !UI_TAGS.contains(&tag.as_str()) {
        return Err(format!("{at}: {:?} is not a component a mockup may use; use one of {}", value["tag"], UI_TAGS.join(", ")));
    }
    if let Some(home) = within(&tag)
        && parent != Some(home)
    {
        return Err(format!("{at}: {tag} stands only in {home}"));
    }
    if !value["props"].is_null() && !value["props"].is_object() {
        return Err(format!("{at}: props is an object"));
    }
    Ok(tag)
}

/// The children of a component: none, a list, or one child alone.
fn children_of(value: &Value) -> Vec<&Value> {
    match &value["children"] {
        Value::Null => Vec::new(),
        Value::Array(items) => items.iter().collect(),
        one => vec![one],
    }
}

/// Whether a child may stand in a component that holds only some tags.
fn check_allowed(child: &Value, tag: &str, allowed: &[&str], here: &str) -> Result<(), String> {
    let child_tag = child["tag"].as_str().map(full_tag);
    if child_tag.is_some_and(|t| allowed.contains(&t.as_str())) {
        return Ok(());
    }
    Err(format!("{here}: {tag} holds only {}", allowed.join(" and ")))
}

fn node(value: &Value, parent: Option<&str>, depth: usize, at: &str, count: &mut usize) -> Result<(), String> {
    match value {
        Value::String(_) | Value::Number(_) => return Ok(()),
        Value::Object(_) => {}
        _ => return Err(format!("{at}: a node is text or an object with a \"tag\"")),
    }
    if depth > MAX_DEPTH {
        return Err(format!("{at}: nested deeper than {MAX_DEPTH} components"));
    }
    *count += 1;
    if *count > MAX_NODES {
        return Err(format!("more than {MAX_NODES} components"));
    }
    let tag = check_element(value, parent, at)?;
    let children = children_of(value);
    if !children.is_empty() && LEAVES.contains(&tag.as_str()) {
        return Err(format!("{at}: {tag} holds no children; give it props instead"));
    }
    for (index, child) in children.into_iter().enumerate() {
        let here = format!("{at} › {tag}[{index}]");
        if let Some(allowed) = only(&tag) {
            check_allowed(child, &tag, allowed, &here)?;
        }
        node(child, Some(&tag), depth + 1, &here, count)?;
    }
    Ok(())
}

fn html_notes(source: &str) -> Vec<String> {
    let lower = source.to_ascii_lowercase();
    let mut notes = Vec::new();
    if lower.contains("<script") {
        notes.push("its <script> never runs: a mockup is drawn, not run".to_owned());
    }
    if lower.contains("<link") || lower.contains("@import") {
        notes.push("style sheets it links to are not loaded: put the CSS in a <style> of the page".to_owned());
    }
    if lower.contains("<img") || lower.contains("url(") {
        notes.push("images are drawn as boxes of their size, named by their alt text; background images are left out".to_owned());
    }
    if lower.contains("<iframe") || lower.contains("<video") || lower.contains("<canvas") {
        notes.push("frames, videos and canvases are drawn as named boxes of their size".to_owned());
    }
    notes
}

fn wireframe_notes(source: &str) -> Vec<String> {
    let text = source.trim_start();
    let mut notes = Vec::new();
    if text.starts_with('<') {
        notes.push("this looks like HTML: write it as kind html".to_owned());
    } else if serde_json::from_str::<Value>(source).is_ok() {
        notes.push("this is JSON: write it as kind ui".to_owned());
    } else if !text.starts_with('{') && !text.starts_with("@startsalt") {
        notes.push("a Salt wireframe opens with { (or @startsalt)".to_owned());
    }
    notes
}
