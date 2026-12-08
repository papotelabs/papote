//! The agent's four tools, `list`, `create`, `update` and `delete` (`wiki.list` outside), listed by
//! `tools/list` and run by `tools/call` (wiki: Wiki plugin › The agent's tools). The schemas are the contract agent files are written against, so a test holds them
//! equal to `fixtures/tools.json`. A field the agent sends that a tool does not know is left out,
//! not refused, and a `null` counts as absent (models add fields). A refusal is the tool's result
//! with `isError`, its text the message, so the model can correct the call and retry.
//!
//! Two departures, decided (4): `list` gives each doc's `sources`, and `page` relative to the
//! workspace folder, for `files.read`, not an absolute path.

use serde_json::{Map, Value, json};

use crate::doc::DocId;
use crate::input::{DocEdit, DocInput, parse};
use crate::layout::Layout;
use crate::store::{DocError, Orphan, Store, StoredDoc};

/// The tools' names, descriptions and argument schemas.
pub fn tools() -> Value {
    let id = json!({ "type": "string", "description": "The page's id, as list gives it." });
    let name = json!({ "type": "string", "description": "A short name, a few words; other pages link to it as [[name]]." });
    let description = json!({ "type": "string", "description": "What the page covers, in one to three sentences." });
    let dir = json!({ "type": "string", "description": "The folder the page is filed in, `/`-separated; \"\" for the top level." });
    let sources = json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "kind": { "type": "string", "enum": ["file", "url", "text"] },
                "path": { "type": "string", "description": "For a file: its path relative to the workspace folder, `/`-separated." },
                "url": { "type": "string", "description": "For a url: an http or https address." },
                "title": { "type": "string", "description": "For a url: what to call it; optional." },
                "text": { "type": "string", "description": "For a text: a note, a quote or a requirement, at most 4000 characters." },
            },
            "required": ["kind"],
        },
        "description": "What the page is written from, in order: files of the workspace ({\"kind\":\"file\",\"path\":\"src/main.rs\"}), \
                        web pages ({\"kind\":\"url\",\"url\":\"https://…\",\"title\":\"…\"}) and pasted text ({\"kind\":\"text\",\"text\":\"…\"}). \
                        Given on update, it replaces the whole list: keep the ones the person added.",
    });
    let markdown =
        json!({ "type": "string", "description": "The page, in Markdown. [[Page name]] links to another page, [[Page name#Heading]] to a heading of it." });
    json!([
        {
            "name": "list",
            "description": "Lists the pages of this workspace's wiki: each one's id, name, description, folder, sources and page \
                            (its Markdown file, relative to the workspace folder, to read with files.read). Also lists `orphans`: \
                            Markdown files in the wiki's folder that no entry lists, which the Wiki tab shows apart.",
            "inputSchema": { "type": "object", "properties": {} },
        },
        {
            "name": "create",
            "description": "Adds a page to this workspace's wiki, with its Markdown file. Returns its id and its file's path, relative to the workspace folder.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": name, "description": description, "dir": dir, "sources": sources, "markdown": markdown },
                "required": ["name", "description", "markdown"],
            },
        },
        {
            "name": "update",
            "description": "Changes a page: what is given changes, the rest is kept. A new name or folder moves its file, and a new name \
                            changes the [[links]] to it in every page.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": id, "name": name, "description": description, "dir": dir, "sources": sources, "markdown": markdown },
                "required": ["id"],
            },
        },
        {
            "name": "delete",
            "description": "Removes a page from this workspace's wiki, and deletes its file.",
            "inputSchema": { "type": "object", "properties": { "id": id }, "required": ["id"] },
        },
    ])
}

/// Whether the tool changes the wiki.
pub fn writes(name: &str) -> bool {
    matches!(name, "create" | "update" | "delete")
}

/// Runs tool `name`; the error is the text the model reads.
pub fn call(store: &mut Store, name: &str, arguments: &Value) -> Result<Value, String> {
    let refused = |error: DocError| error.to_string();
    match name {
        "list" => {
            let mut answer = list_value(store, false).map_err(refused)?;
            if answer["problems"].as_array().is_some_and(Vec::is_empty)
                && let Some(fields) = answer.as_object_mut()
            {
                fields.remove("problems");
            }
            Ok(answer)
        }
        "create" => {
            let input: DocInput = parse(doc_fields(arguments))?;
            let created = store.create(input.into()).map_err(refused)?;
            Ok(json!({ "id": created.doc.id().as_str(), "page": store.layout.in_workspace(&created.page) }))
        }
        "update" => {
            let id = required_id(arguments)?;
            let edit: DocEdit = parse(doc_fields(arguments))?;
            let updated = store.update(&DocId::new(id), edit.into()).map_err(refused)?;
            Ok(json!({ "id": updated.doc.id().as_str(), "name": updated.doc.name(), "page": store.layout.in_workspace(&updated.page) }))
        }
        "delete" => {
            let id = required_id(arguments)?;
            store.delete(&DocId::new(id)).map_err(refused)?;
            Ok(json!({ "deleted": id }))
        }
        other => Err(format!("there is no tool named {other:?}")),
    }
}

/// The fields of `arguments` a page takes, `markdown` as the page the store calls
/// `documentation`; what is absent or null stays absent, so an update keeps it. Anything else the
/// agent sent is left out rather than refused.
fn doc_fields(arguments: &Value) -> Value {
    let mut body = Map::new();
    for field in ["name", "description", "dir", "sources", "files"] {
        if let Some(value) = arguments.get(field).filter(|value| !value.is_null()) {
            body.insert(field.to_owned(), value.clone());
        }
    }
    if let Some(markdown) = arguments.get("markdown").filter(|value| !value.is_null()) {
        body.insert("documentation".to_owned(), markdown.clone());
    }
    Value::Object(body)
}

/// The `id` of a call's arguments, or the message that says it is required.
pub(crate) fn required_id(arguments: &Value) -> Result<&str, String> {
    arguments["id"]
        .as_str()
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| "id is required: the page's id, as list gives it".to_owned())
}

/// A doc as `list` gives it, to the agent and to the tab: `page` relative to the workspace folder.
pub(crate) fn doc_value(layout: &Layout, stored: &StoredDoc) -> Value {
    let doc = &stored.doc;
    json!({
        "id": doc.id().as_str(), "name": doc.name(), "description": doc.description(), "dir": doc.dir(),
        "page": layout.in_workspace(&stored.page), "sources": doc.sources(),
    })
}

/// A doc as the tab's listing gives it: whether its page says anything rather than the page itself.
pub(crate) fn summary(layout: &Layout, stored: &StoredDoc) -> Value {
    let mut value = doc_value(layout, stored);
    value["written"] = json!(stored.written);
    value
}

/// The unlisted pages as `list` gives them.
fn orphans_value(layout: &Layout, orphans: &[Orphan]) -> Vec<Value> {
    orphans
        .iter()
        .map(|orphan| json!({ "page": layout.in_workspace(&orphan.page), "path": orphan.page, "title": orphan.title }))
        .collect()
}

/// What `list` answers, the tool and the tab's handler alike, from one read of the index: `docs`
/// (each with `written` for the tab), `orphans` and `problems`.
pub(crate) fn list_value(store: &mut Store, for_tab: bool) -> Result<Value, DocError> {
    let overview = store.overview()?;
    let layout = &store.layout;
    let docs: Vec<Value> = overview
        .docs
        .iter()
        .map(|stored| if for_tab { summary(layout, stored) } else { doc_value(layout, stored) })
        .collect();
    Ok(json!({ "docs": docs, "orphans": orphans_value(layout, &overview.orphans), "problems": overview.problems }))
}
