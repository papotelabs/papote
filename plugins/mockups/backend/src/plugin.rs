//! The Mockups plugin's part of the protocol, on `papote-plugin-sdk`: the agent's tools; the tab's
//! handlers (`list`, `get`, `create`, `move`, `delete`); the `shell.link` handler `resolveLink` for
//! `mockup:` links; the Ctrl K provider `search.palette`; and the command `newMockup`. A handler's
//! refusal is a JSON-RPC error whose message the tab shows. After a write, the views are told
//! `changed` and the shell `linksChanged` for `mockup:`.

use papote_plugin_sdk::{Outbox, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};

use crate::names::{Kind, encoded, link_of, percent_decoded};
use crate::store::{Mockup, Store, StoreError, starter};
use crate::tools::{self, summary};

/// What every call says when the workspace has no folder.
pub const NO_FOLDER: &str = "the workspace has no folder, so it has no mockups";

/// The tab's id, the first segment of every route the plugin answers.
const TAB: &str = "mockups";
const ICON: &str = "palette";
const SCHEME: &str = "mockup";

pub struct Mockups {
    pub store: Store,
}

impl Mockups {
    pub fn new(root: &str) -> Self {
        Self { store: Store::new(root) }
    }

    fn changed(out: &mut Outbox) {
        out.event("changed", json!({}));
        out.links_changed(&[SCHEME]);
    }
}

fn failure(error: StoreError) -> RpcError {
    let reason = match &error {
        StoreError::Invalid(_) | StoreError::Taken(_) => "invalid",
        StoreError::NotFound(_) => "not-found",
        StoreError::Storage(message) => {
            eprintln!("mockups: {message}");
            "storage"
        }
    };
    RpcError::failed(error.to_string()).with_data(json!({ "reason": reason }))
}

fn param<'a>(params: &'a Value, field: &str) -> Result<&'a str, RpcError> {
    params[field]
        .as_str()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| RpcError::failed(format!("{field} is required")).with_data(json!({ "reason": "invalid" })))
}

impl papote_plugin_sdk::Plugin for Mockups {
    const NAME: &'static str = "mockups";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn tools(&self) -> Value {
        tools::tools()
    }

    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        if !self.store.has_folder() {
            return Err(NO_FOLDER.to_owned());
        }
        let result = tools::call(&self.store, call.name, call.arguments)?;
        if tools::writes(call.name) {
            Self::changed(out);
        }
        Ok(result)
    }

    fn handle(&mut self, method: &str, params: &Value, out: &mut Outbox) -> Result<Value, RpcError> {
        if !matches!(method, "list" | "get" | "create" | "move" | "delete" | "resolveLink" | "search.palette" | "newMockup") {
            return Err(RpcError::no_method(method));
        }
        if method == "newMockup" {
            let workspace = params["workspace"].as_str().unwrap_or_default();
            return Ok(json!({ "route": format!("/w/{workspace}/{TAB}?new=1") }));
        }
        if !self.store.has_folder() {
            return match method {
                "list" => Ok(json!({ "state": "no-folder" })),
                "resolveLink" => Ok(json!({ "results": links_of(params).iter().map(|_| json!({ "error": "unavailable" })).collect::<Vec<_>>() })),
                "search.palette" => Ok(json!({ "seq": params["seq"], "results": [] })),
                _ => Err(RpcError::failed(NO_FOLDER).with_data(json!({ "reason": "unavailable" }))),
            };
        }
        let store = &self.store;
        let answer = match method {
            "list" => {
                let all = store.list().map_err(failure)?;
                json!({ "state": "ok", "folder": crate::store::FOLDER, "mockups": all.iter().map(summary).collect::<Vec<_>>() })
            }
            "get" => {
                let mockup = store.find(param(params, "id")?).map_err(failure)?;
                let source = store.read(&mockup).map_err(failure)?;
                let mut value = summary(&mockup);
                value["source"] = json!(source);
                value
            }
            "create" => {
                let kind = params["kind"]
                    .as_str()
                    .and_then(Kind::parse)
                    .ok_or_else(|| RpcError::failed("kind is ui, wireframe or html").with_data(json!({ "reason": "invalid" })))?;
                let name = param(params, "name")?;
                let dir = params["dir"].as_str().unwrap_or_default();
                let written = store.write(name, dir, kind, &starter(kind, name.trim()), false).map_err(failure)?;
                summary(&written.mockup)
            }
            "move" => {
                let moved = store.rename(param(params, "id")?, params["name"].as_str(), params["dir"].as_str()).map_err(failure)?;
                summary(&moved)
            }
            "delete" => {
                let deleted = store.delete(param(params, "id")?).map_err(failure)?;
                json!({ "deleted": deleted.id() })
            }
            "resolveLink" => resolve(store, params).map_err(failure)?,
            _ => palette(store, params).map_err(failure)?,
        };
        if matches!(method, "create" | "move" | "delete") {
            Self::changed(out);
        }
        Ok(answer)
    }
}

fn links_of(params: &Value) -> Vec<Value> {
    params["links"].as_array().cloned().unwrap_or_default()
}

fn route_of(workspace: &str, mockup: &Mockup) -> String {
    let segments: Vec<String> = mockup.id().split('/').map(encoded).collect();
    format!("/w/{workspace}/{TAB}/{}", segments.join("/"))
}

/// `resolveLink { workspace, links }`: `mockup:<id>` opens the mockup in the tab. Each link reads
/// only the folders on its id's path, not the whole tree.
pub fn resolve(store: &Store, params: &Value) -> Result<Value, StoreError> {
    let workspace = params["workspace"].as_str().unwrap_or_default();
    let mut results = Vec::new();
    for link in links_of(params) {
        let Some(rest) = link.as_str().and_then(|l| l.strip_prefix("mockup:")) else {
            results.push(json!({ "error": "invalid", "message": "Not a mockup: link." }));
            continue;
        };
        let id = percent_decoded(rest.trim());
        let wanted = id.trim().trim_matches('/');
        if wanted.is_empty() {
            results.push(json!({ "error": "invalid", "message": "A mockup: link names a mockup." }));
            continue;
        }
        results.push(match store.find(wanted) {
            Ok(m) => json!({ "title": m.name, "icon": ICON, "route": route_of(workspace, &m) }),
            Err(StoreError::Storage(message)) => return Err(StoreError::Storage(message)),
            Err(_) => json!({ "error": "not-found", "message": format!("No mockup called {id}.") }),
        });
    }
    Ok(json!({ "results": results }))
}

/// `search.palette { query, seq, limit }`: the mockups whose id holds every word of the query. At
/// most `limit` of them (1 to 100, 8 when not given), those whose name starts with the first word
/// first; `more` counts the matching mockups left out, so `results` and `more` add up to every
/// mockup that matches. A result's `detail` is the mockup's folder, then its kind, joined by ` · `.
pub fn palette(store: &Store, params: &Value) -> Result<Value, StoreError> {
    let seq = params["seq"].clone();
    let query = params["query"].as_str().unwrap_or_default().to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Ok(json!({ "seq": seq, "results": [] }));
    }
    let limit = params["limit"].as_u64().map_or(8, |n| usize::try_from(n).unwrap_or(8)).clamp(1, 100);
    // The score ranks the Mockups' own results; it is not a measure other providers share.
    let mut found: Vec<(f64, Mockup)> = store
        .list()?
        .into_iter()
        .filter(|m| words.iter().all(|w| m.id().to_lowercase().contains(w)))
        .map(|m| (if m.name.to_lowercase().starts_with(words[0]) { 0.9 } else { 0.7 }, m))
        .collect();
    // Stable: mockups of one score stay in the listing's order. The best are the ones kept.
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let results: Vec<Value> = found
        .iter()
        .take(limit)
        .map(|(score, m)| {
            let kind = kind_label(m.kind);
            let detail = if m.dir.is_empty() { kind.to_owned() } else { format!("{} · {kind}", m.dir) };
            json!({ "id": m.id(), "group": "Mockups", "title": m.name, "detail": detail, "icon": ICON, "target": link_of(&m.id()), "score": score })
        })
        .collect();
    Ok(json!({ "seq": seq, "results": results, "more": found.len().saturating_sub(results.len()) }))
}

/// A kind as the tab names it (`kind.*` in `views/strings.ts`): keep the two in step.
fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Ui => "Papote UI",
        Kind::Wireframe => "Wireframe",
        Kind::Html => "HTML",
    }
}
