//! The wiki's part of the protocol (wiki: Plugin runtime › Protocol), on `papote-plugin-sdk`: the
//! four tools; the tab's handlers (wiki: Wiki plugin › Backend); the
//! `shell.link` handler `resolveLink`, the Ctrl K provider `search.palette` and the command
//! `newPage`; the `shell.menu` handler `menu.run`; and the settings. A tool's refusal is a result with `isError`; a handler's is a
//! JSON-RPC error whose message the tab shows, with `data.reason` one of four statuses.
//!
//! After a write, the plugin's views are told `changed` and the shell `linksChanged` for `wiki:`,
//! through the SDK's `Outbox`.

use std::path::PathBuf;

use papote_plugin_sdk::{Outbox, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};

use crate::doc::{DocId, Limits};
use crate::input::{DocEdit, DocInput, parse};
use crate::layout::{DEFAULT_FOLDER, Layout};
use crate::links;
use crate::lock::Clock;
use crate::search::{MAX_HITS, search};
use crate::store::{DocError, Mint, Store, StoredDoc};
use crate::tools;

/// What every call says when the workspace has no folder (wiki: Wiki plugin › Permissions).
pub const NO_FOLDER: &str = "the workspace has no folder, so it has no wiki";

pub struct Wiki {
    pub store: Store,
    /// The workspace folder as this code reaches it: `/workspace` in the component.
    root: PathBuf,
    /// The granted root, `<root>/.papote`: absent when the workspace has no folder.
    grant: PathBuf,
    /// `searchMaxResults`.
    pub search_max: usize,
}

/// The ids of the `shell.menu` items the manifest declares on the place `wiki.page`.
pub const MENU_ITEMS: [&str; 5] = ["edit-page", "page-settings", "delete-page", "open-folder", "new-page-here"];

/// The handlers, each with whether its success changes the wiki (and so is told to the views).
const HANDLERS: [(&str, bool); 12] = [
    ("list", false),
    ("get", false),
    ("create", true),
    ("update", true),
    ("delete", true),
    ("search", false),
    ("adopt", true),
    ("deleteOrphan", true),
    ("resolveLink", false),
    ("search.palette", false),
    ("newPage", false),
    ("menu.run", false),
];

/// A handler's failure: the message, and the reason the tab can act on.
struct Failure(String, &'static str);

impl From<Failure> for RpcError {
    fn from(Failure(message, reason): Failure) -> Self {
        Self::failed(message).with_data(json!({ "reason": reason }))
    }
}

impl From<DocError> for Failure {
    fn from(error: DocError) -> Self {
        let reason = match &error {
            DocError::Invalid(_) | DocError::Taken(_) | DocError::NotAnOrphan(_) => "invalid",
            DocError::NotFound(_) => "not-found",
            DocError::Busy => "busy",
            DocError::Storage(_) => "storage",
        };
        Self(error.to_string(), reason)
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self(message, "invalid")
    }
}

impl Wiki {
    pub fn new(root: impl Into<PathBuf>, clock: Box<dyn Clock>, mint: Mint) -> Self {
        let root = root.into();
        let layout = Layout::new(root.clone(), DEFAULT_FOLDER).expect("the default folder is one");
        Self {
            store: Store {
                layout,
                limits: Limits::default(),
                rewrite_links: true,
                clock,
                mint,
            },
            grant: root.join(".papote"),
            root,
            search_max: MAX_HITS,
        }
    }

    /// Tells the views to read again, and the shell that `wiki:` links may resolve otherwise.
    fn changed(out: &mut Outbox) {
        out.event("changed", json!({}));
        out.links_changed(&["wiki"]);
    }

    fn has_folder(&self) -> bool {
        self.grant.is_dir()
    }

    /// Runs a handler; `None` for a name that is none.
    fn call_handler(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Option<Result<Value, Failure>> {
        let &(_, writes) = HANDLERS.iter().find(|(name, _)| *name == method)?;
        if !self.has_folder() {
            return Some(match method {
                "list" => Ok(json!({ "state": "no-folder" })),
                "resolveLink" => Ok(links::unavailable(params)),
                "search.palette" => Ok(json!({ "seq": params["seq"], "results": [] })),
                _ => Err(Failure(NO_FOLDER.to_owned(), "unavailable")),
            });
        }
        if method == "menu.run" {
            return Some(self.menu_item(params, out));
        }
        let answer = self.run_handler(method, params);
        if answer.is_ok() && writes {
            Self::changed(out);
        }
        Some(answer)
    }
}

impl papote_plugin_sdk::Plugin for Wiki {
    const NAME: &'static str = "wiki";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const SETTINGS: bool = true;

    fn tools(&self) -> Value {
        tools::tools()
    }

    /// A tool's failure is a result with `isError`.
    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        if !self.has_folder() {
            return Err(NO_FOLDER.to_owned());
        }
        let value = tools::call(&mut self.store, call.name, call.arguments)?;
        if tools::writes(call.name) {
            Self::changed(out);
        }
        Ok(ToolResult::json(&value))
    }

    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        match self.call_handler(method, params, out) {
            Some(answer) => answer.map_err(|failure| {
                if failure.1 == "storage" {
                    eprintln!("wiki: failed to read or write the wiki: {}", failure.0);
                }
                RpcError::from(failure)
            }),
            None => Err(RpcError::no_method(method)),
        }
    }

    /// Takes the plugin's settings; a value that is not one keeps the default (Papote checked it).
    fn settings(&mut self, settings: &Value, out: &mut Outbox) {
        let folder = settings["folder"].as_str().unwrap_or(DEFAULT_FOLDER);
        let layout = Layout::new(self.root.clone(), folder).unwrap_or_else(|why| {
            eprintln!("wiki: {why}; using {DEFAULT_FOLDER}");
            Layout::new(self.root.clone(), DEFAULT_FOLDER).expect("the default folder is one")
        });
        let count = |key: &str, default: usize| {
            settings[key]
                .as_u64()
                .filter(|n| *n >= 1)
                .map_or(default, |n| usize::try_from(n).unwrap_or(usize::MAX))
        };
        let limits = Limits {
            page_chars: count("maxPageChars", Limits::default().page_chars),
            sources: count("maxSources", Limits::default().sources),
        };
        let moved = layout != self.store.layout;
        self.store.layout = layout;
        self.store.limits = limits;
        self.store.rewrite_links = settings["rewriteLinks"].as_bool().unwrap_or(true);
        self.search_max = count("searchMaxResults", MAX_HITS);
        if moved {
            Self::changed(out);
        }
    }
}

impl Wiki {
    /// The `shell.menu` handler `menu.run`. `open-folder` and `new-page-here` come from a folder row of the Pages tree (context `{ folder }`, no id): they answer the route of the Wiki tab's listing of that folder (`/w/<workspace>/wiki/~folder/<segments>`), `new-page-here` with `?new=1` so the tab opens its New page form there; they read nothing from the store and refuse a missing or empty folder. `edit-page` answers the route of the page's Markdown file in the Files plugin; `page-settings` and `delete-page` tell the views to open the page's settings or its deletion. Refuses an unknown item, and a page that is gone.
    fn menu_item(&mut self, params: &Value, out: &mut Outbox) -> Result<Value, Failure> {
        let item = params["item"].as_str().unwrap_or_default();
        if !MENU_ITEMS.contains(&item) {
            return Err(Failure(format!("no menu item {item}"), "invalid"));
        }
        if matches!(item, "open-folder" | "new-page-here") {
            let folder = params["context"]["folder"]
                .as_str()
                .filter(|folder| !folder.is_empty())
                .ok_or_else(|| Failure("the menu came without the folder".to_owned(), "invalid"))?;
            let workspace = params["workspace"].as_str().unwrap_or_default();
            let path: Vec<String> = folder.split('/').filter(|segment| !segment.is_empty()).map(links::encoded).collect();
            let hint = if item == "new-page-here" { "?new=1" } else { "" };
            return Ok(json!({ "route": format!("/w/{workspace}/wiki/~folder/{}{hint}", path.join("/")) }));
        }
        let id = doc_id(&params["context"])?;
        let stored = self.store.get(&id)?;
        match item {
            "edit-page" => {
                let workspace = params["workspace"].as_str().unwrap_or_default();
                let page = self.store.layout.in_workspace(&stored.page);
                let path: Vec<String> = page.split('/').filter(|segment| !segment.is_empty()).map(links::encoded).collect();
                Ok(json!({ "route": format!("/w/{workspace}/files/{}", path.join("/")) }))
            }
            _ => {
                let action = if item == "delete-page" { "delete" } else { "settings" };
                out.event("action", json!({ "action": action, "id": id.as_str() }));
                Ok(json!({}))
            }
        }
    }

    fn run_handler(&mut self, method: &str, params: &Value) -> Result<Value, Failure> {
        let store = &mut self.store;
        match method {
            "list" => {
                let (listed, problems) = store.list_checked()?;
                let orphans = store.orphans(&listed)?;
                let layout = &store.layout;
                Ok(json!({
                    "state": "ok",
                    "folder": layout.folder_in_workspace(),
                    "file": layout.index_in_workspace(),
                    "docs": listed.iter().map(|stored| summary(store, stored)).collect::<Vec<_>>(),
                    "orphans": tools::orphans_value(layout, &orphans),
                    "problems": problems,
                    "rewriteLinks": store.rewrite_links,
                }))
            }
            "get" => {
                let stored = store.get(&doc_id(params)?)?;
                Ok(record(store, &stored))
            }
            "create" => {
                let input: DocInput = parse(params.clone())?;
                let created = store.create(input.into())?;
                Ok(record(store, &created))
            }
            "update" => {
                let id = doc_id(params)?;
                let mut fields = params.clone();
                if let Some(object) = fields.as_object_mut() {
                    object.remove("id");
                }
                let edit: DocEdit = parse(fields)?;
                let updated = store.update(&id, edit.into())?;
                Ok(record(store, &updated))
            }
            "delete" => {
                let id = doc_id(params)?;
                store.delete(&id)?;
                Ok(json!({ "deleted": id.as_str() }))
            }
            "search" => {
                let query = params["q"].as_str().unwrap_or_default();
                if query.trim().is_empty() {
                    return Err(Failure("the search needs a non-empty q".to_owned(), "invalid"));
                }
                let docs = store.list_texts()?;
                Ok(serde_json::to_value(search(&docs, query, self.search_max)).unwrap_or_default())
            }
            "adopt" => {
                let adopted = store.adopt(&page_param(params)?)?;
                Ok(record(store, &adopted))
            }
            "deleteOrphan" => {
                let page = page_param(params)?;
                store.delete_orphan(&page)?;
                Ok(json!({ "deleted": page }))
            }
            "resolveLink" => Ok(links::resolve(store, params)?),
            "search.palette" => {
                let max = self.search_max;
                Ok(links::palette(&mut self.store, params, max)?)
            }
            "newPage" => {
                let workspace = params["workspace"].as_str().unwrap_or_default();
                Ok(json!({ "route": format!("/w/{workspace}/wiki?new=1") }))
            }
            other => Err(Failure(format!("no handler {other}"), "invalid")),
        }
    }
}

fn doc_id(params: &Value) -> Result<DocId, Failure> {
    Ok(DocId::new(tools::required_id(params)?))
}

fn page_param(params: &Value) -> Result<String, Failure> {
    params["page"]
        .as_str()
        .filter(|page| !page.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| Failure("page is required: an unlisted page's path, as list gives it".to_owned(), "invalid"))
}

/// A doc as a listing sends it: whether its page says anything rather than the page itself.
fn summary(store: &Store, stored: &StoredDoc) -> Value {
    let mut value = tools::doc_value(&store.layout, stored);
    value["written"] = json!(stored.written);
    value
}

/// A doc as sent on its own: with its page's Markdown.
fn record(store: &Store, stored: &StoredDoc) -> Value {
    let mut value = summary(store, stored);
    value["documentation"] = json!(stored.doc.documentation());
    value
}
