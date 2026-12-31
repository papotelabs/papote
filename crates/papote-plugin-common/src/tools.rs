//! The agent's tools: `status`, `definition`, `references`, `hover`, `symbols` and
//! `diagnostics`, served from a [`Session`]. The plugin writes the schemas and descriptions
//! (with [`object`] and [`place_schema`]); [`call`] runs them. A refusal is the tool's `Err`. A
//! server still busy is not an error: the answer says `busy: true`, and the agent calls again.

mod diagnostics;
mod symbols;

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use crate::host::Host;
use crate::paths;
use crate::server::Server;
use crate::session::{Failure, Readiness, Session};

/// The least time a question is given after waiting for the project.
const LEAST_LEFT: Duration = Duration::from_secs(1);

pub use diagnostics::severity_name;
pub use symbols::kind_name;

/// The names of the six tools this module serves.
pub const NAMES: [&str; 6] = [
    "status",
    "definition",
    "references",
    "hover",
    "symbols",
    "diagnostics",
];

/// The most places `definition`, `references` and `symbols` list.
pub const MAX_PLACES: usize = 300;

/// An input schema: an object with `properties` and no other, `required` among them.
pub fn object(properties: Value, required: &[&str]) -> Value {
    let mut schema =
        json!({ "type": "object", "properties": properties, "additionalProperties": false });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    schema
}

/// The arguments of a place in a file.
fn place_properties() -> serde_json::Map<String, Value> {
    let mut properties = serde_json::Map::new();
    properties.insert("path".into(), json!({ "type": "string", "description": "The file, relative to the workspace folder, `/`-separated." }));
    properties.insert(
        "line".into(),
        json!({ "type": "integer", "minimum": 1, "description": "The line, from 1." }),
    );
    properties.insert("symbol".into(), json!({ "type": "string", "description": "The name on that line the question is about (its first occurrence). Give this or col." }));
    properties.insert("col".into(), json!({ "type": "integer", "minimum": 0, "description": "Instead of symbol: the column, from 0, in UTF-16 units." }));
    properties
}

/// The input schema of a tool about a place (`path`, `line`, and `symbol` or `col`), with the
/// properties of `extra` (an object) added.
pub fn place_schema(extra: Value) -> Value {
    let mut properties = place_properties();
    if let Value::Object(more) = extra {
        properties.extend(more);
    }
    object(Value::Object(properties), &["path", "line"])
}

/// Runs tool `name` on a started server.
pub fn call<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    name: &str,
    arguments: &Value,
    timeout: Duration,
) -> Result<Value, String> {
    let args = Args::new(arguments);
    let known: &[&str] = match name {
        "status" => &[],
        "definition" => &["path", "line", "symbol", "col", "kind"],
        "references" => &["path", "line", "symbol", "col", "includeDeclaration"],
        "hover" => &["path", "line", "symbol", "col"],
        "symbols" => &["path", "query"],
        "diagnostics" => &["path"],
        _ => return Err(format!("Unknown tool {name}.")),
    };
    args.only_for(known, "this tool")?;
    session
        .refresh(host)
        .map_err(|failure| failure.message::<S>())?;
    tended(session, host)?;
    // A question about the project waits for it: asked before, it would be answered nothing.
    let about_places = !matches!(name, "status" | "diagnostics");
    let timeout = if about_places {
        match loaded(session, host, timeout)? {
            Some(left) => left,
            None => return Ok(busy(session)),
        }
    } else {
        timeout
    };
    let answer = match name {
        "status" => Ok(status(session)),
        "definition" => definition(session, host, &args, timeout),
        "references" => references(session, host, &args, timeout),
        "hover" => hover(session, host, &args, timeout),
        "symbols" => symbols::symbols(session, host, &args, timeout),
        _ => diagnostics::diagnostics(session, host, &args),
    };
    match answer {
        Ok(value) => Ok(value),
        Err(Failure::Busy) => Ok(busy(session)),
        Err(failure) => Err(failure.message::<S>()),
    }
}

/// [`Server::tend`] on what the server has written so far, read first: a status still unread
/// would leave the plugin judging from an older one. When it refuses, the server is stopped and
/// the refusal is the answer.
fn tended<S: Server>(session: &mut Session<S>, host: &dyn Host) -> Result<(), String> {
    session.pump(0);
    S::tend(session, host).inspect_err(|why| session.stop_because(why))
}

/// Waits, at most `timeout`, for the project to be loaded ([`Readiness`]), reading what the
/// server writes meanwhile: the time left for the question then, `None` when it is still
/// loading, `Err` when it will not load.
fn loaded<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    timeout: Duration,
) -> Result<Option<Duration>, String> {
    let deadline = Instant::now() + timeout;
    loop {
        match session.readiness() {
            Readiness::Ready => {
                let left = deadline.saturating_duration_since(Instant::now());
                return Ok(Some(left.max(LEAST_LEFT)));
            }
            Readiness::Failed(why) => return Err(why.clone()),
            Readiness::Loading(_) => {}
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(None);
        }
        if let Some(why) = session.ended() {
            return Err(Failure::Ended(why.to_owned()).message::<S>());
        }
        session.pump(u32::try_from(left.as_millis().min(200)).unwrap_or(200));
        tended(session, host)?;
    }
}

/// What a tool answers while the server is busy, or the project still loading.
fn busy<S: Server>(session: &Session<S>) -> Value {
    let note = match session.readiness() {
        Readiness::Loading(what) => {
            format!("{} is {what}: call again in a few seconds", S::NAME)
        }
        _ => Failure::Busy.message::<S>(),
    };
    json!({ "busy": true, "working": working(session), "note": note })
}

fn working<S: Server>(session: &Session<S>) -> Vec<Value> {
    session
        .progress()
        .map(|progress| {
            let mut item = json!({ "title": progress.title });
            if let Some(message) = &progress.message {
                item["message"] = json!(message);
            }
            if let Some(percentage) = progress.percentage {
                item["percentage"] = json!(percentage);
            }
            item
        })
        .collect()
}

/// The answer of `status`: whether the server runs, its version, the root, what it is working
/// on and the files it was told about.
pub fn status<S: Server>(session: &Session<S>) -> Value {
    let mut answer = json!({
        "running": session.ended().is_none(),
        "version": session.server_version(),
        "root": session.root(),
        "busy": session.busy(),
        "working": working(session),
        "openFiles": session.opened().collect::<Vec<_>>(),
    });
    if let Some(health) = session.health() {
        answer["health"] = json!(health);
    }
    match session.readiness() {
        Readiness::Ready => {}
        Readiness::Loading(what) => answer["loading"] = json!(what),
        Readiness::Failed(why) => answer["failed"] = json!(why),
    }
    answer
}

/// A place in a file, as the agent gives it, read against the file on disk.
pub struct Spot {
    /// The file, relative to the workspace, `/`-separated.
    pub path: String,
    /// From 1.
    pub line: u32,
    /// From 0, in UTF-16 units.
    pub col: u32,
}

/// The place the arguments name (`path`, `line`, and `symbol` or `col`).
pub fn spot<S: Server>(host: &dyn Host, args: &Args<'_>) -> Result<Spot, Failure> {
    let path =
        S::tool_path(args.string("path").map_err(Failure::Error)?).map_err(Failure::Error)?;
    let line = args.int_u32("line", 1..=u32::MAX).map_err(Failure::Error)?;
    let text = host.read(&path).map_err(Failure::Error)?;
    let count = text.lines().count();
    let Some(line_text) = text.lines().nth(line as usize - 1) else {
        return Err(Failure::Error(format!(
            "{path} has {count} lines, not {line}"
        )));
    };
    let col = match (
        args.opt_string("symbol").map_err(Failure::Error)?,
        args.opt_int_u32("col", 0..=u32::MAX)
            .map_err(Failure::Error)?,
    ) {
        (Some(symbol), _) => {
            paths::find_symbol(line_text, symbol, S::is_ident).ok_or_else(|| {
                Failure::Error(format!(
                    "`{symbol}` is not on line {line} of {path}: {}",
                    line_text.trim()
                ))
            })?
        }
        (None, Some(col)) => col,
        (None, None) => {
            return Err(Failure::Error(
                "give symbol (the name on that line) or col".to_owned(),
            ));
        }
    };
    Ok(Spot { path, line, col })
}

/// The `textDocument/*Position` params of a spot, after telling the server the file's text.
pub fn position_params<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    spot: &Spot,
) -> Result<Value, Failure> {
    let uri = session.sync(host, &spot.path)?;
    Ok(
        json!({ "textDocument": { "uri": uri }, "position": { "line": spot.line - 1, "character": spot.col } }),
    )
}

/// Reads lines of workspace files once per answer.
#[derive(Default)]
pub struct Lines {
    files: HashMap<String, Option<Vec<String>>>,
}

impl Lines {
    fn get(&mut self, host: &dyn Host, path: &str, line: u32) -> Option<String> {
        let lines = self.files.entry(path.to_owned()).or_insert_with(|| {
            host.read(path)
                .ok()
                .map(|text| text.lines().map(str::to_owned).collect())
        });
        lines
            .as_ref()?
            .get(line.checked_sub(1)? as usize)
            .map(|text| text.trim().to_owned())
    }
}

/// `{ path, line, col, text? , external? }` of an LSP location or location link.
pub fn location<S: Server>(
    session: &Session<S>,
    host: &dyn Host,
    lines: &mut Lines,
    location: &Value,
) -> Option<Value> {
    let uri = location
        .get("uri")
        .or_else(|| location.get("targetUri"))?
        .as_str()?;
    let range = location
        .get("range")
        .or_else(|| location.get("targetSelectionRange"))?;
    let (path, external) = paths::place(session.root(), uri);
    let line = u32::try_from(range.pointer("/start/line")?.as_u64()?.checked_add(1)?).ok()?;
    let col = range.pointer("/start/character")?.as_u64()?;
    let mut answer = json!({ "path": path, "line": line, "col": col });
    if external {
        answer["external"] = json!(true);
    } else if let Some(text) = lines.get(host, &path, line) {
        answer["text"] = json!(text);
    }
    Some(answer)
}

/// The locations of an answer that may be one, a list or null.
pub fn locations(answer: &Value) -> Vec<Value> {
    match answer {
        Value::Array(items) => items.clone(),
        Value::Null => Vec::new(),
        one => vec![one.clone()],
    }
}

fn definition<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    args: &Args<'_>,
    timeout: Duration,
) -> Result<Value, Failure> {
    let method = match args.opt_string("kind").map_err(Failure::Error)? {
        None | Some("definition") => "textDocument/definition",
        Some("type") => "textDocument/typeDefinition",
        Some("implementation") => "textDocument/implementation",
        Some(other) => {
            return Err(Failure::Error(format!(
                "kind must be definition, type or implementation, not {other}"
            )));
        }
    };
    let spot = spot::<S>(host, args)?;
    let params = position_params(session, host, &spot)?;
    let answer = session.request(method, params, timeout)?;
    let mut lines = Lines::default();
    let places: Vec<Value> = locations(&answer)
        .iter()
        .take(MAX_PLACES)
        .filter_map(|item| location(session, host, &mut lines, item))
        .collect();
    Ok(json!({ "count": places.len(), "places": places }))
}

fn references<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    args: &Args<'_>,
    timeout: Duration,
) -> Result<Value, Failure> {
    let declaration = args.flag("includeDeclaration").map_err(Failure::Error)?;
    let spot = spot::<S>(host, args)?;
    let mut params = position_params(session, host, &spot)?;
    params["context"] = json!({ "includeDeclaration": declaration });
    let answer = session.request("textDocument/references", params, timeout)?;
    let all = locations(&answer);
    let mut lines = Lines::default();
    let mut files: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for item in all.iter().take(MAX_PLACES) {
        if let Some(mut place) = location(session, host, &mut lines, item) {
            let path = place["path"].as_str().unwrap_or_default().to_owned();
            if let Some(object) = place.as_object_mut() {
                object.remove("path");
            }
            files.entry(path).or_default().push(place);
        }
    }
    let files: Vec<Value> = files
        .into_iter()
        .map(|(path, places)| json!({ "path": path, "count": places.len(), "places": places }))
        .collect();
    let mut result = json!({ "count": all.len(), "files": files });
    if all.len() > MAX_PLACES {
        result["truncated"] = json!(format!(
            "the first {MAX_PLACES} of {} are listed",
            all.len()
        ));
    }
    Ok(result)
}

/// The Markdown of a hover's `contents`: markup, a string, a `{ language, value }`, or a list.
pub fn hover_markdown(contents: &Value) -> String {
    match contents {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(hover_markdown)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n"),
        Value::Object(object) => {
            let value = object
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or_default();
            match object.get("language").and_then(Value::as_str) {
                Some(language) => format!("```{language}\n{value}\n```"),
                None => value.to_owned(),
            }
        }
        _ => String::new(),
    }
}

fn hover<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    args: &Args<'_>,
    timeout: Duration,
) -> Result<Value, Failure> {
    let spot = spot::<S>(host, args)?;
    let params = position_params(session, host, &spot)?;
    let answer = session.request("textDocument/hover", params, timeout)?;
    let markdown = answer
        .get("contents")
        .map(hover_markdown)
        .unwrap_or_default();
    if markdown.is_empty() {
        return Ok(
            json!({ "found": false, "note": format!("{} knows nothing about that place: check the line and the symbol", S::NAME) }),
        );
    }
    Ok(json!({ "found": true, "markdown": markdown }))
}
