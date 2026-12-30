//! The housekeeping tools on the conversation itself, with no card: `papote.tag` and
//! `papote.rename` (which may also name a conversation the caller started; any other is
//! `papote.edit_conversation`'s, [`crate::edit_conversation`]), `papote.close` (the calling
//! conversation alone: another one's state is `papote.set_conversation_state`'s,
//! [`crate::set_conversation_state`], and its deletion `papote.delete_conversation`'s,
//! [`crate::delete_conversation`]); and `papote.guide`, a plugin's full guide. Schemas, checks and result texts; the engine applies
//! them.

use crate::ids::ConversationId;
use crate::plugin::conversation_tags::TagOp;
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
pub const TAG_DESCRIPTION: &str = "Add or remove tags of a conversation, to label it by its \
topic, state or the area it touches. Without `conversation`, this conversation; with one, a \
conversation this one started (papote.call_agent in mode new). Other conversations of this \
workspace are tagged with papote.edit_conversation, when your tools have it (papote.request_tool \
adds it). Tags are lower case; spaces become '-'; at most 12. The result is the tags now.";
/// Description of `papote.rename`.
pub const RENAME_DESCRIPTION: &str = "Give this conversation a new title, when the person asks: \
a few words, at most 60 characters, no quotes, no final full stop. `conversation` may name one \
this conversation started (papote.call_agent in mode new); any other conversation is renamed \
with papote.edit_conversation, when your tools have it (papote.request_tool adds it).";
/// What `conversation` means for `papote.tag` and `papote.rename`.
const CHILD_CONVERSATION: &str = "A conversation this one started (papote.call_agent in mode \
new), by its id (c_...); left out: this conversation. Another one is changed with \
papote.edit_conversation.";
/// Description of `papote.close`.
pub const CLOSE_DESCRIPTION: &str = "Close this conversation when the task is done and nothing \
is left for the person (no question, choice or thing to check). It closes when this turn ends, \
so your last message still arrives.";
/// Description of `papote.guide`.
pub const GUIDE_DESCRIPTION: &str = "Read the full guide of a plugin added to this workspace: \
how its files and tools are used and what it must not do. Read it before using a plugin whose \
guide you do not have. With plugin `papote`: Papote's guide to writing plugins (the manifest, \
slots, views, the workspace's power plugin); read it before writing or changing a plugin. With plugin `workspaces`: the use cases that pair what \
people asked for with the workspace that served them; read it before setting up or reworking a \
workspace.";

/// The id `papote.guide` answers with [`PLUGIN_AUTHORING`] rather than a plugin's guide. It is
/// reserved ([`crate::plugin::names::RESERVED_IDS`]), so no plugin can take it.
pub const PAPOTE_GUIDE_ID: &str = "papote";

/// Papote's own guide to writing a plugin (the workspace's power plugin first), shipped with
/// the core: `papote.guide { plugin: "papote" }` answers it without asking the plugin host.
pub const PLUGIN_AUTHORING: &str = include_str!("plugin_authoring.md");

/// The id `papote.guide` answers with [`WORKSPACE_RECIPES`]. Reserved like [`PAPOTE_GUIDE_ID`]
/// ([`crate::plugin::names::RESERVED_IDS`]), so no plugin can take it.
pub const WORKSPACES_GUIDE_ID: &str = "workspaces";

/// A catalogue of use cases, each pairing what people asked for with the workspace that served
/// it: `papote.guide { plugin: "workspaces" }` answers it without asking the plugin host.
///
/// `workspace_recipes.md` (the introduction, which says how to read both shapes, and the short
/// cases), then the pages people read in the repository, whole and unchanged, so that each of
/// those cases has one text. All of it is compiled in: nothing is read at run time.
///
/// `docs/use-cases/` is thereby a source of this crate, outside its folder. What decides from
/// paths that Rust is rebuilt, tested or shipped names it: CI's areas (`ci.yml`),
/// `tools/ci/affected-crates.mjs`, `scripts/prepush/plan.mjs`, `RUST_INPUTS`
/// (`tools/dev/worktree-preview-lib.mjs`), the `Dockerfile` with `.dockerignore`, and
/// `.gitattributes` for its line ends. A page embedded from another folder is added to each.
pub const WORKSPACE_RECIPES: &str = concat!(
    include_str!("workspace_recipes.md"),
    "\n",
    include_str!("../../../docs/use-cases/software-project.md"),
    "\n",
    include_str!("../../../docs/use-cases/personal-budget.md"),
    "\n",
    include_str!("../../../docs/use-cases/trip-planning.md"),
);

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
        "properties": {
            "add": tags,
            "remove": tags,
            "conversation": { "type": "string", "description": CHILD_CONVERSATION }
        }
    })
}

/// The `inputSchema` of `papote.rename`.
pub fn rename_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["title"],
        "properties": {
            "title": { "type": "string", "minLength": 1, "maxLength": TITLE_MAX },
            "conversation": { "type": "string", "description": CHILD_CONVERSATION }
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
    the guide to writing plugins (manifest, slots, views, the workspace's power plugin), or `workspaces` for the use cases of \
    workspaces." }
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
    /// Read by [`tag_target`]; [`apply_tags`] only lets it through.
    #[serde(default)]
    conversation: Option<String>,
}

fn tag_input(input: &Value) -> Result<TagInput, String> {
    serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))
}

/// The conversation a `papote.tag` call names (`conversation`), checked as an id; `None` when
/// it names none, which is the calling conversation. Whether that conversation may be tagged
/// (its workspace, whether it exists) is the engine's to check.
pub fn tag_target(input: &Value) -> Result<Option<ConversationId>, String> {
    match tag_input(input)?.conversation {
        None => Ok(None),
        Some(id) => ConversationId::parse(id.trim()).map(Some).map_err(|_| {
            format!("invalid params: conversation must be a conversation id (c_...): {id:?}")
        }),
    }
}

/// A `papote.tag` call as changes of the stored tags: the removals, then the adds, each
/// normalized ([`normalize_tag`]). Applied with [`crate::plugin::conversation_tags::apply_ops`]
/// they give [`apply_tags`]'s tags: what the loop of another conversation that runs a turn is
/// handed, as a plugin's tags are.
pub fn tag_ops(input: &Value) -> Result<Vec<TagOp>, String> {
    let TagInput { add, remove, .. } = tag_input(input)?;
    let removes = normalized_tags(&remove)?.into_iter().map(TagOp::Remove);
    let adds = normalized_tags(&add)?.into_iter().map(TagOp::Add);
    Ok(removes.chain(adds).collect())
}

/// A tag as kept: trimmed, lower case, each run of white space one `-`.
pub fn normalize_tag(tag: &str) -> String {
    tag.split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase()
}

/// Each of `list` as kept ([`normalize_tag`]), in order; an error for one that is empty or
/// longer than [`TAG_MAX`] once normalized.
fn normalized_tags(list: &[String]) -> Result<Vec<String>, String> {
    list.iter()
        .map(|t| {
            let n = normalize_tag(t);
            if n.is_empty() || n.chars().count() > TAG_MAX {
                Err(format!(
                    "invalid params: a tag must be 1 to {TAG_MAX} characters: {t:?}"
                ))
            } else {
                Ok(n)
            }
        })
        .collect()
}

/// The tags the person sets on a conversation (`conversation.setTags`), replacing its own:
/// each normalized as `papote.tag` does, a repeat dropped, in order. Unlike the tool, which
/// leaves the adds past [`TAGS_MAX`] out and says so, more than [`TAGS_MAX`] distinct tags is
/// an error: the person's list is kept whole or not at all.
pub fn person_tags(list: &[String]) -> Result<Vec<String>, String> {
    let mut tags: Vec<String> = Vec::with_capacity(list.len());
    for tag in normalized_tags(list)? {
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    if tags.len() > TAGS_MAX {
        return Err(format!(
            "invalid params: at most {TAGS_MAX} tags, {} given",
            tags.len()
        ));
    }
    Ok(tags)
}

/// The tags after a `papote.tag` call on `tags`, and the result text. Removes first, then adds
/// in order, skipping those already there; adds past [`TAGS_MAX`] are left out and named in
/// the result (the tool has no errors of its own). Bad params are an error for the model.
pub fn apply_tags(tags: &[String], input: &Value) -> Result<(Vec<String>, String), String> {
    let TagInput { add, remove, .. } = tag_input(input)?;
    let (add, remove) = (normalized_tags(&add)?, normalized_tags(&remove)?);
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
    /// Read by [`rename_target`]; [`parse_title`] only lets it through.
    #[serde(default)]
    conversation: Option<String>,
}

/// The conversation a `papote.rename` call names (`conversation`), checked as an id; `None`
/// when it names none, which is the calling conversation. Whether that conversation may be
/// renamed is the engine's to check.
pub fn rename_target(input: &Value) -> Result<Option<ConversationId>, String> {
    let RenameInput { conversation, .. } =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    match conversation {
        None => Ok(None),
        Some(id) => ConversationId::parse(id.trim()).map(Some).map_err(|_| {
            format!("invalid params: conversation must be a conversation id (c_...): {id:?}")
        }),
    }
}

/// The new title of a `papote.rename` call: trimmed, 1 to [`TITLE_MAX`] characters, one line,
/// not quoted and not ending with a full stop.
pub fn parse_title(input: &Value) -> Result<String, String> {
    let RenameInput { title, .. } =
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
/// for [`PAPOTE_GUIDE_ID`], [`WORKSPACE_RECIPES`] for [`WORKSPACES_GUIDE_ID`]; `None` for any other id, whose guide is its manifest's.
pub fn builtin_guide(plugin: &str) -> Option<&'static str> {
    match plugin {
        PAPOTE_GUIDE_ID => Some(PLUGIN_AUTHORING),
        WORKSPACES_GUIDE_ID => Some(WORKSPACE_RECIPES),
        _ => None,
    }
}

#[cfg(test)]
#[path = "housekeeping_workspaces_tests.rs"]
mod workspaces_tests;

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
    fn a_call_may_name_another_conversation() {
        let id = "c_01JD3X9A2K0000000000000000";
        let input =
            json!({ "conversation": format!(" {id} "), "add": ["PR Ready"], "remove": ["x"] });
        assert_eq!(
            tag_target(&input).map(|t| t.map(|i| i.to_string())),
            Ok(Some(id.to_owned()))
        );
        assert_eq!(tag_target(&json!({ "add": ["a"] })), Ok(None));
        assert!(tag_target(&json!({ "conversation": "m_01JD3X9A2K0000000000000000" })).is_err());
        assert_eq!(
            tag_ops(&input),
            Ok(vec![
                TagOp::Remove("x".into()),
                TagOp::Add("pr-ready".into())
            ])
        );
        // The id is no tag: the tags are the same with or without it.
        let (now, _) = apply_tags(&[], &input).unwrap();
        assert_eq!(now, tags(&["pr-ready"]));
        let mut applied = Vec::new();
        crate::plugin::conversation_tags::apply_ops(&mut applied, &tag_ops(&input).unwrap());
        assert_eq!(applied, now);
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

    #[test]
    fn the_persons_tags_are_normalized_and_kept_whole() {
        let given = tags(&["Needs  Review", "BUG", "bug", " ui "]);
        assert_eq!(
            person_tags(&given),
            Ok(tags(&["needs-review", "bug", "ui"]))
        );
        assert_eq!(person_tags(&[]), Ok(Vec::new()));
        assert!(person_tags(&tags(&["  "])).is_err());
        assert!(person_tags(&["x".repeat(33)]).is_err());
        let twelve: Vec<String> = (0..12).map(|i| format!("T{i}")).collect();
        assert_eq!(person_tags(&twelve).map(|t| t.len()), Ok(12));
        let thirteen: Vec<String> = (0..13).map(|i| format!("t{i}")).collect();
        let refused = person_tags(&thirteen).unwrap_err();
        assert!(refused.contains("at most 12"), "{refused}");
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
        assert!(GUIDE_DESCRIPTION.contains("`workspaces`"));
        let said = guide_schema()["properties"]["plugin"]["description"].to_string();
        assert!(said.contains("`workspaces`"), "{said}");
        assert!(GUIDE_DESCRIPTION.contains("`papote`"));
        let said = guide_schema()["properties"]["plugin"]["description"].to_string();
        assert!(said.contains("`papote`"), "{said}");
    }

    /// A native backend's `serving`, in `conversation.meta.*`, is the id of an end action's
    /// `<handler>.end` too: without it the host finds no conversation to attach to.
    #[test]
    fn the_guide_says_serving_names_an_end_handler_request_too() {
        let items = PLUGIN_AUTHORING
            .lines()
            .find(|l| l.starts_with("**Items on a conversation**"))
            .unwrap_or_default();
        assert!(
            items.contains(
                "\"serving\": <id of the request you answer: the tools/call, or the <handler>.end>"
            ),
            "{items}"
        );
    }
}
