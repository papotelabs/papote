//! The housekeeping tools on the conversation itself, with no card: `papote.tag`,
//! `papote.rename`, `papote.close`; and `papote.guide`, a plugin's full guide. Schemas, checks
//! and result texts; the engine applies them.

use serde::Deserialize;
use serde_json::{Value, json};

/// Dotted name of the tag tool.
pub const TAG: &str = "papote.tag";
/// Dotted name of the rename tool.
pub const RENAME: &str = "papote.rename";
/// Dotted name of the close tool.
pub const CLOSE: &str = "papote.close";
/// Dotted name of the guide tool.
pub const GUIDE: &str = "papote.guide";

/// Description of `papote.tag`.
pub const TAG_DESCRIPTION: &str = "Add or remove tags of this conversation, to label it by its \
topic, state or the area it touches. Tags are lower case; spaces become '-'; at most 12. The \
result is the tags now.";
/// Description of `papote.rename`.
pub const RENAME_DESCRIPTION: &str = "Give this conversation a new title, when the person asks: \
a few words, at most 60 characters, no quotes, no final full stop.";
/// Description of `papote.close`.
pub const CLOSE_DESCRIPTION: &str = "Close this conversation when the task is done and nothing \
is left for the person (no question, choice or thing to check). It closes when this turn ends, \
so your last message still arrives.";
/// Description of `papote.guide`.
pub const GUIDE_DESCRIPTION: &str = "Read the full guide of a plugin added to this workspace: \
how its files and tools are used and what it must not do. Read it before using a plugin whose \
guide you do not have. With plugin `papote`: Papote's guide to writing plugins (the manifest, \
slots, views, the workspace's power plugin); read it before writing or changing a plugin.";

/// The id `papote.guide` answers with [`PLUGIN_AUTHORING`] rather than a plugin's guide. It is
/// reserved ([`crate::plugin::names::RESERVED_IDS`]), so no plugin can take it.
pub const PAPOTE_GUIDE_ID: &str = "papote";

/// Papote's own guide to writing a plugin (the workspace's power plugin first), shipped with
/// the core: `papote.guide { plugin: "papote" }` answers it without asking the plugin host.
pub const PLUGIN_AUTHORING: &str = include_str!("plugin_authoring.md");

/// Most characters of a tag.
pub const TAG_MAX: usize = 32;
/// Most tags on a conversation.
pub const TAGS_MAX: usize = 12;
/// Most characters of a title.
pub const TITLE_MAX: usize = 60;

/// The result of `papote.close`.
pub const CLOSE_RESULT: &str = "The conversation will close when this turn ends.";
/// The error of `papote.guide` for a plugin not added to the workspace.
pub const UNKNOWN_PLUGIN: &str = "unknown plugin";
/// The error of `papote.guide` for a plugin whose manifest names no guide.
pub const NO_GUIDE: &str = "plugin has no guide";

/// The `inputSchema` of `papote.tag`.
pub fn tag_schema() -> Value {
    let tags = json!({ "type": "array",
        "items": { "type": "string", "minLength": 1, "maxLength": TAG_MAX } });
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": { "add": tags, "remove": tags }
    })
}

/// The `inputSchema` of `papote.rename`.
pub fn rename_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["title"],
        "properties": {
            "title": { "type": "string", "minLength": 1, "maxLength": TITLE_MAX }
        }
    })
}

/// The `inputSchema` of `papote.close`: no parameters.
pub fn close_schema() -> Value {
    json!({ "type": "object", "additionalProperties": false, "properties": {} })
}

/// The `inputSchema` of `papote.guide`.
pub fn guide_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["plugin"],
        "properties": {
            "plugin": { "type": "string", "minLength": 1,
                "description": "The id of a plugin added to this workspace, or `papote` for \
    the guide to writing plugins (manifest, slots, views, the workspace's power plugin)." }
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TagInput {
    #[serde(default)]
    add: Vec<String>,
    #[serde(default)]
    remove: Vec<String>,
}

/// A tag as kept: trimmed, lower case, each run of white space one `-`.
pub fn normalize_tag(tag: &str) -> String {
    tag.split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase()
}

/// `tag` normalised ([`normalize_tag`]), or why it is refused: empty after normalising, or
/// longer than [`TAG_MAX`] characters. The one check of a tag, whoever sets it (`papote.tag`,
/// the person's `conversation.setTags`, a plugin's bare tag).
pub fn checked_tag(tag: &str) -> Result<String, String> {
    let n = normalize_tag(tag);
    if n.is_empty() || n.chars().count() > TAG_MAX {
        Err(format!("a tag must be 1 to {TAG_MAX} characters: {tag:?}"))
    } else {
        Ok(n)
    }
}

/// A whole tag list as the person sets it: each tag [`checked_tag`], duplicates after
/// normalising dropped (the first kept, order kept), then at most [`TAGS_MAX`]. Unlike
/// `papote.tag`, which leaves extra adds out, too many is refused whole: the person sees the
/// list they typed or an error, never a list cut short.
pub fn normalize_tags(tags: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::with_capacity(tags.len());
    for tag in tags {
        let n = checked_tag(tag)?;
        if !out.contains(&n) {
            out.push(n);
        }
    }
    if out.len() > TAGS_MAX {
        return Err(format!(
            "a conversation can have at most {TAGS_MAX} tags, not {}",
            out.len()
        ));
    }
    Ok(out)
}

/// The tags after a `papote.tag` call on `tags`, and the result text. Removes first, then adds
/// in order, skipping those already there; adds past [`TAGS_MAX`] are left out and named in
/// the result (the tool has no errors of its own). Bad params are an error for the model.
pub fn apply_tags(tags: &[String], input: &Value) -> Result<(Vec<String>, String), String> {
    let TagInput { add, remove } =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let normalized = |list: Vec<String>| -> Result<Vec<String>, String> {
        list.iter()
            .map(|t| checked_tag(t).map_err(|e| format!("invalid params: {e}")))
            .collect()
    };
    let (add, remove) = (normalized(add)?, normalized(remove)?);
    let mut now: Vec<String> = tags
        .iter()
        .filter(|t| !remove.contains(t))
        .cloned()
        .collect();
    let mut left_out = Vec::new();
    for tag in add {
        if now.contains(&tag) || left_out.contains(&tag) {
            continue;
        }
        if now.len() < TAGS_MAX {
            now.push(tag);
        } else {
            left_out.push(tag);
        }
    }
    let mut text = if now.is_empty() {
        "No tags.".to_owned()
    } else {
        now.join(", ")
    };
    if !left_out.is_empty() {
        text.push_str(&format!(
            "\nNot added (at most {TAGS_MAX} tags): {}",
            left_out.join(", ")
        ));
    }
    Ok((now, text))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenameInput {
    title: String,
}

/// The new title of a `papote.rename` call: trimmed, 1 to [`TITLE_MAX`] characters, one line,
/// not quoted and not ending with a full stop.
pub fn parse_title(input: &Value) -> Result<String, String> {
    let RenameInput { title } =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let title = title.trim();
    if title.is_empty()
        || title.chars().count() > TITLE_MAX
        || !crate::card_text::is_one_line(title)
    {
        return Err(format!(
            "invalid params: title must be one line of 1 to {TITLE_MAX} visible characters"
        ));
    }
    let quotes = ['"', '\'', '“', '”', '‘', '’', '«', '»', '`'];
    if title.starts_with(quotes) || title.ends_with(quotes) {
        return Err("invalid params: title must not be quoted".into());
    }
    if title.ends_with('.') {
        return Err("invalid params: title must not end with a full stop".into());
    }
    Ok(title.to_owned())
}

/// The result of `papote.rename`.
pub fn renamed(title: &str) -> String {
    format!("Title is now: {title}.")
}

/// Checks a `papote.close` call: it takes no parameters.
pub fn parse_close(input: &Value) -> Result<(), String> {
    no_params(input, CLOSE)
}

/// Checks a call of `tool`, which takes no parameters: `null` or `{}`.
pub(crate) fn no_params(input: &Value, tool: &str) -> Result<(), String> {
    match input {
        Value::Null => Ok(()),
        Value::Object(m) if m.is_empty() => Ok(()),
        _ => Err(format!("invalid params: {tool} takes no parameters")),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuideInput {
    plugin: String,
}

/// The plugin id of a `papote.guide` call, as written.
pub fn parse_guide(input: &Value) -> Result<String, String> {
    let GuideInput { plugin } =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    Ok(plugin.trim().to_owned())
}

/// The guide Papote itself answers for `plugin`, with no plugin behind it: [`PLUGIN_AUTHORING`]
/// for [`PAPOTE_GUIDE_ID`]; `None` for any other id, whose guide is its manifest's.
pub fn builtin_guide(plugin: &str) -> Option<&'static str> {
    (plugin == PAPOTE_GUIDE_ID).then_some(PLUGIN_AUTHORING)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn tags_are_normalized_removed_then_added() {
        let (now, text) = apply_tags(
            &tags(&["bug", "ui"]),
            &json!({ "add": ["Needs  Review", "BUG"], "remove": ["ui"] }),
        )
        .unwrap();
        assert_eq!(now, tags(&["bug", "needs-review"]));
        assert_eq!(text, "bug, needs-review");
        let (now, text) = apply_tags(&now, &json!({ "remove": ["bug", "needs review"] })).unwrap();
        assert!(now.is_empty());
        assert_eq!(text, "No tags.");
        assert!(apply_tags(&[], &json!({ "add": ["  "] })).is_err());
        assert!(apply_tags(&[], &json!({ "add": ["x".repeat(33)] })).is_err());
        assert!(apply_tags(&[], &json!({ "tags": [] })).is_err());
    }

    #[test]
    fn at_most_twelve_tags() {
        let full: Vec<String> = (0..12).map(|i| format!("t{i}")).collect();
        let (now, text) = apply_tags(&full, &json!({ "add": ["late", "t1"] })).unwrap();
        assert_eq!(now, full);
        assert!(
            text.ends_with("\nNot added (at most 12 tags): late"),
            "{text}"
        );
    }

    /// The person's whole list: normalised as `papote.tag` does, deduped after normalising,
    /// order kept; an empty, too long or thirteenth tag refuses the whole list.
    #[test]
    fn a_whole_list_is_normalised_or_refused() {
        assert_eq!(
            normalize_tags(&tags(&[
                " Needs  Review ",
                "BUG",
                "bug",
                "needs-review",
                "gh:x"
            ])),
            Ok(tags(&["needs-review", "bug", "gh:x"]))
        );
        assert_eq!(normalize_tags(&[]), Ok(Vec::new()));
        assert_eq!(
            normalize_tags(&tags(&[&"é".repeat(32)])).map(|t| t.len()),
            Ok(1)
        );
        let empty = normalize_tags(&tags(&["ok", " \t "])).unwrap_err();
        assert!(empty.contains("1 to 32 characters"), "{empty}");
        let long = normalize_tags(&tags(&[&"x".repeat(33)])).unwrap_err();
        assert!(long.contains("1 to 32 characters"), "{long}");
        let twelve: Vec<String> = (0..12).map(|i| format!("t{i}")).collect();
        assert_eq!(normalize_tags(&twelve).map(|t| t.len()), Ok(12));
        // A duplicate is not a thirteenth tag.
        let mut dup = twelve.clone();
        dup.push("T0".into());
        assert_eq!(normalize_tags(&dup), Ok(twelve.clone()));
        let mut thirteen = twelve;
        thirteen.push("t12".into());
        let many = normalize_tags(&thirteen).unwrap_err();
        assert!(many.contains("at most 12 tags, not 13"), "{many}");
    }

    #[test]
    fn titles_are_checked() {
        let t = |s: &str| parse_title(&json!({ "title": s }));
        assert_eq!(
            t("  Fix the runner's restart "),
            Ok("Fix the runner's restart".into())
        );
        assert_eq!(renamed("Runner"), "Title is now: Runner.");
        let hidden = ["a\rb", "\u{202E}gnp", "a\u{200B}b", "tab\there"];
        for bad in ["", "\"Quoted\"", "Ends.", &"x".repeat(61), "two\nlines"]
            .into_iter()
            .chain(hidden)
        {
            assert!(t(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn close_and_guide_params() {
        assert!(parse_close(&json!({})).is_ok());
        assert!(parse_close(&Value::Null).is_ok());
        assert!(parse_close(&json!({ "now": true })).is_err());
        assert_eq!(parse_guide(&json!({ "plugin": " git " })), Ok("git".into()));
        assert!(parse_guide(&json!({})).is_err());
    }

    /// `papote` is Papote's own guide to writing plugins, and no plugin can take that id.
    #[test]
    fn papote_names_the_plugin_authoring_guide() {
        assert!(crate::plugin::names::RESERVED_IDS.contains(&PAPOTE_GUIDE_ID));
        assert!(crate::plugin::names::PluginId::parse(PAPOTE_GUIDE_ID).is_err());
        assert_eq!(builtin_guide("papote"), Some(PLUGIN_AUTHORING));
        assert!(PLUGIN_AUTHORING.contains("plugin.json"));
        assert_eq!(builtin_guide("git"), None);
        assert!(GUIDE_DESCRIPTION.contains("`papote`"));
        let said = guide_schema()["properties"]["plugin"]["description"].to_string();
        assert!(said.contains("`papote`"), "{said}");
    }
}
