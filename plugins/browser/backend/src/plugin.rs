//! The plugin: each tool checks its arguments' names, sends one request of the core's `browser.*`
//! family (version 1, `"v": 1`) and turns the answer into an MCP tool result. The page is never
//! named here: Papote acts on the page of the conversation whose call the plugin serves
//! (decision 14), so the arguments carry no `owner`. Bounds, the origin rules and the untrusted
//! markers are the core's; a refusal of the core comes back as the tool's error, for the model
//! to read.
//!
//! The results are the SDK's `ToolResult`s: `screenshot` answers a text line and an image whose
//! path is the saved file (wiki: Browser plugin, Piece 6 as built).

use crate::marked::{self, UNTRUSTED_CLOSE, UNTRUSTED_OPEN};
use crate::tools::{self, Tool};
use papote_plugin_sdk::{RpcError, ToolResult};
use serde_json::{Map, Value, json};

/// The version of the core's family the plugin speaks.
pub const BROWSER_API: u64 = 1;
/// The hosts an agent's page opens without asking, whatever the settings say (piece 4).
pub const LOCAL_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

/// The most the core waits for a page the person opens (`timeoutMs` of `browser.open`), in
/// milliseconds. On the person's own tab the core answers within about 1 s and the page goes on
/// loading, its end or failure told by the tab list (`loading`, `loadError`); a tab shared with an
/// agent still waits for its load. The plugin host gives up on a view call after 15 s and the
/// plugin handles calls in turn, so this stays under that deadline: the plugin is then free for the
/// tab's next calls.
pub const PERSON_OPEN_TIMEOUT_MS: u64 = 10_000;

/// What the plugin asks of Papote: the runner's `papote:plugin/browser` import, or a test's
/// stand-in.
pub trait Core {
    /// Sends `method` with `params` (a JSON object as text): the core's answer as JSON text, or
    /// why not.
    fn request(&mut self, method: &str, params: &str) -> Result<String, String>;
    /// The plugin's settings (`papote:plugin/settings`.`get`), for a component started again
    /// after a trap, which lost those `initialize` carried: a JSON object as text, or why not.
    fn settings(&mut self) -> Result<String, String>;
    /// Sends the `conversation.*` request `method` (`papote:plugin/conversation`, which needs
    /// `capability:conversations.read`): the core's answer as JSON text, or why not.
    fn conversations(&mut self, method: &str, _params: &str) -> Result<String, String> {
        Err(format!("{method}: no core answers here"))
    }
}

pub struct Browser {
    core: Box<dyn Core>,
    /// The setting `allowedHosts`, as last sent.
    pub allowed_hosts: Vec<String>,
    /// Whether the settings came (in `initialize` or a change).
    pub settings_known: bool,
    /// The URL check panel's last pictures, by URL asked, in memory only (check.rs).
    pub thumbnails: crate::check::Thumbnails,
}

/// `allowedHosts` from the settings object: a list of strings or one comma-separated string,
/// as the core reads it (piece 4); the manifest declares the list. Only the entries the core
/// takes are kept ([`is_host_entry`]), so `status` never tells an agent a host opens without
/// asking when the core would hold it.
pub fn allowed_hosts(settings: &Value) -> Vec<String> {
    let entries: Vec<&str> = match &settings["allowedHosts"] {
        Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
        Value::String(text) => text.split(',').collect(),
        _ => Vec::new(),
    };
    entries.into_iter().map(without_card_mark).filter(|e| is_host_entry(e)).map(str::to_owned).collect()
}

/// What **Always allow** writes after a host it adds to `allowedHosts` (the core's
/// `origin::CARD_MARK`): the core opens such a host without asking too, still judging where it
/// leads, so `status` lists it without the mark. `file:` is never a card's.
const CARD_MARK: &str = "(from a card)";

/// `entry` trimmed, and without [`CARD_MARK`] when it ends with it (any case) after a host.
fn without_card_mark(entry: &str) -> &str {
    let entry = entry.trim();
    let cut = entry.len().saturating_sub(CARD_MARK.len());
    if entry.len() < CARD_MARK.len() || !entry.is_char_boundary(cut) || !entry[cut..].eq_ignore_ascii_case(CARD_MARK) {
        return entry;
    }
    match entry[..cut].trim() {
        host if host.to_ascii_lowercase().starts_with("file:") => "",
        host => host,
    }
}

/// Whether the core reads an `allowedHosts` entry as a host (wiki: Browser plugin › For an
/// agent's page; the core's `origin::host_entry`): `file:`, or a host name or address with an
/// optional port from 0 to 65535. An entry with a scheme, a path, a user, a query, a `*`, a space
/// or a port out of range is ignored there, so it is left out here.
pub fn is_host_entry(entry: &str) -> bool {
    if entry.eq_ignore_ascii_case("file:") || entry.eq_ignore_ascii_case("file://") {
        return true;
    }
    if entry.is_empty() || entry.chars().any(|c| matches!(c, '/' | '*' | '@' | '?' | '#' | '\\') || c.is_whitespace() || c.is_control()) {
        return false;
    }
    // A bare IPv6 address has several colons and no brackets.
    if entry.matches(':').count() > 1 && !entry.starts_with('[') {
        return entry.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.');
    }
    // The core reads the entry as a URL's authority, which takes a port of 16 bits only.
    let port = match entry.strip_prefix('[') {
        Some(inner) => inner.split_once(']').and_then(|(_, rest)| rest.strip_prefix(':')),
        None => entry.rsplit_once(':').map(|(_, port)| port),
    };
    crate::links::is_host(entry) && port.is_none_or(|p| p.parse::<u16>().is_ok())
}

/// The arguments of `tool` as the core's params: an object holding only the tool's arguments
/// and its required ones, plus `"v"`.
pub fn params_of(tool: &Tool, arguments: &Value) -> Result<Value, String> {
    let mut params = match arguments {
        Value::Null => Map::new(),
        Value::Object(map) => map.clone(),
        _ => return Err(format!("{}: the arguments must be an object", tool.name)),
    };
    let known = tool.arguments();
    if let Some(stray) = params.keys().find(|k| !known.contains(k)) {
        let takes = if known.is_empty() { "no argument".to_owned() } else { known.join(", ") };
        return Err(format!("{}: unknown argument {stray}; it takes {takes}", tool.name));
    }
    if let Some(missing) = tool.required().iter().find(|k| !params.contains_key(**k)) {
        return Err(format!("{}: {missing} is required", tool.name));
    }
    params.insert("v".into(), json!(BROWSER_API));
    Ok(Value::Object(params))
}

impl Browser {
    /// The plugin over the runner's `papote:plugin/browser` import.
    #[cfg(target_arch = "wasm32")]
    pub fn new() -> Self {
        Self::with_core(Box::new(Runner))
    }

    /// The plugin over `core`: a test's stand-in.
    pub fn with_core(core: Box<dyn Core>) -> Self {
        Browser { core, allowed_hosts: Vec::new(), settings_known: false, thumbnails: crate::check::Thumbnails::default() }
    }

    /// Runs tool `name` with `arguments`: an error result when the tool, its arguments or the
    /// core failed.
    pub fn run(&mut self, name: &str, arguments: &Value) -> ToolResult {
        let Some(tool) = tools::find(name) else {
            return ToolResult::error(format!("Unknown tool {name}."));
        };
        let params = match params_of(tool, arguments) {
            Ok(params) => params,
            Err(why) => return ToolResult::error(why),
        };
        match self.ask(tool.method, &params) {
            Ok(answer) => self.shape(tool, &answer),
            // The core's words quote the page (`… is covered by div "…"`) between the markers it
            // put; no other marker in them.
            Err(why) => ToolResult::error(marked::defused_error(&why)),
        }
    }

    /// Sends one `browser.*` request: the core's answer, or its refusal's words.
    pub(crate) fn ask(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        let text = self.core.request(method, &params.to_string())?;
        serde_json::from_str(&text).map_err(|e| format!("{method}: the core's answer is not JSON: {e}"))
    }

    /// The tool result of the core's `answer` to `tool`, the page's words in it marked untrusted
    /// (marked.rs): what goes to an agent, never to the Browser tab.
    fn shape(&mut self, tool: &Tool, answer: &Value) -> ToolResult {
        match tool.name {
            "status" => ToolResult::json(&marked::marked_answer(&self.status(answer))),
            "read" => ToolResult::text(read_text(answer)),
            "list_tabs" => crate::tabs::list_tabs(answer),
            "request_access" => crate::tabs::access_granted(answer),
            "release" => crate::tabs::released(answer),
            "screenshot" => screenshot(answer),
            "record_start" => ToolResult::text(format!(
                "Recording started: the video will be saved at {} (in the workspace) when you call record_stop; it stops and saves itself after 5 minutes.",
                answer["path"].as_str().unwrap_or_default()
            )),
            _ => ToolResult::json(&marked::marked_answer(answer)),
        }
    }

    /// A call of the Browser tab: `page.open` `{ url }`, `page.navigate` `{ action }` (`back`,
    /// `forward`, `reload`, `stop`) and `page.history`, `page.status` and `page.agents` (the agents' pages of the workspace), each one `browser.*` request on the
    /// person's page. An address without a scheme gets `https://` (`http://` for a local host).
    pub fn view_call(&mut self, method: &str, params: &Value) -> Result<Value, RpcError> {
        if let Some(managing) = crate::tabs::view_request(method, params) {
            let (core_method, core_params) = managing?;
            return self.ask(core_method, &core_params).map_err(|why| RpcError::new(-32002, why));
        }
        if method == "page.conversations" {
            return self.open_conversations(params);
        }
        let (core_method, mut core_params) = match method {
            "page.open" => {
                let url = params["url"].as_str().map(str::trim).unwrap_or_default();
                if url.is_empty() {
                    return Err(RpcError::invalid_params("page.open: url is required"));
                }
                let address = address_of(url);
                if !has_web_scheme(&address) {
                    return Err(RpcError::invalid_params("page.open: only http, https and about:blank addresses open"));
                }
                ("browser.open", json!({ "v": BROWSER_API, "url": address, "timeoutMs": PERSON_OPEN_TIMEOUT_MS }))
            }
            "page.navigate" => {
                let action = params["action"].as_str().unwrap_or_default();
                if !["back", "forward", "reload", "stop"].contains(&action) {
                    return Err(RpcError::invalid_params("page.navigate: action is back, forward, reload or stop"));
                }
                ("browser.navigate", json!({ "v": BROWSER_API, "action": action }))
            }
            "page.history" => ("browser.history", json!({ "v": BROWSER_API })),
            "page.status" => ("browser.status", json!({ "v": BROWSER_API })),
            "page.agents" => ("browser.pages", json!({ "v": BROWSER_API })),
            _ => return Err(RpcError::no_method(method)),
        };
        // `page.agents` lists the agents' pages; the others may name the tab they act on.
        if method != "page.agents" {
            match &params["tab"] {
                Value::Null => {}
                Value::String(tab) => core_params["tab"] = json!(tab),
                _ => return Err(RpcError::invalid_params(format!("{method}: tab must be a string such as \"t3\""))),
            }
        }
        self.ask(core_method, &core_params).map_err(|why| RpcError::new(-32002, why))
    }

    /// `page.conversations`: the workspace's open conversations (all but ended), newest activity
    /// first, as `{ conversations: [{ id, title }] }`, for the share dialog.
    fn open_conversations(&mut self, params: &Value) -> Result<Value, RpcError> {
        // `_meta` is what the host adds to every call; it is not a parameter.
        if let Some(stray) = params.as_object().and_then(|p| p.keys().find(|k| *k != "_meta")) {
            return Err(RpcError::invalid_params(format!("page.conversations: unknown parameter {stray}")));
        }
        let text =
            self.core.conversations(crate::conversations::LIST, &crate::conversations::list_params().to_string()).map_err(|why| RpcError::new(-32002, why))?;
        let answer: Value =
            serde_json::from_str(&text).map_err(|e| RpcError::new(-32002, format!("{}: the core's answer is not JSON: {e}", crate::conversations::LIST)))?;
        Ok(crate::conversations::shape(&answer))
    }

    /// Takes the resolved settings, an object by setting key.
    pub fn take_settings(&mut self, values: &Value) {
        self.allowed_hosts = allowed_hosts(values);
        self.settings_known = true;
    }

    /// The core's status, with the hosts an agent's page opens without asking.
    fn status(&mut self, answer: &Value) -> Value {
        if !self.settings_known {
            match self.core.settings().map(|t| serde_json::from_str::<Value>(&t)) {
                Ok(Ok(values)) => self.take_settings(&values),
                Ok(Err(e)) => eprintln!("browser: settings not JSON: {e}"),
                Err(why) => eprintln!("browser: no settings from Papote: {why}"),
            }
        }
        let mut status = answer.clone();
        let mut hosts: Vec<String> = LOCAL_HOSTS.iter().map(|h| (*h).to_owned()).collect();
        hosts.extend(self.allowed_hosts.iter().cloned());
        status["opensWithoutAsking"] = json!(hosts);
        status
    }
}

/// Whether an address is one the tab opens: `http:`, `https:` or `about:blank`. The core refuses the
/// others too (`file:`, `javascript:`, `data:`…); the tab does not send them on.
pub(crate) fn has_web_scheme(address: &str) -> bool {
    let lower = address.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower == "about:blank"
}

/// Whether `text` opens with a scheme and `//` (`http://`, `ftp://`): a `://` later in the text,
/// as in `localhost:3000/login?next=http://x`, is part of the address, not its scheme.
fn has_scheme(text: &str) -> bool {
    let Some((scheme, _)) = text.split_once("://") else { return false };
    let mut chars = scheme.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}

/// What the person typed in the address bar as a URL: kept when it has a scheme, else
/// `http://` before a local host and `https://` before any other.
pub fn address_of(typed: &str) -> String {
    if has_scheme(typed) || typed.starts_with("about:") {
        return typed.to_owned();
    }
    let host = typed.split(['/', '?', '#']).next().unwrap_or_default();
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    let local = LOCAL_HOSTS.contains(&name) || host.starts_with("[::1]");
    format!("{}://{typed}", if local { "http" } else { "https" })
}

/// `read`'s answer as text: a line naming the page and the form, then what was read (the
/// page's text and tree as they came, marked untrusted by the core; the scroll containers one
/// a line, as JSON).
pub fn read_text(answer: &Value) -> String {
    let form = answer["as"].as_str().unwrap_or("text");
    let mut head = format!("{} — {} (as {form}", quoted_title(answer), marked::defuse(answer["url"].as_str().unwrap_or_default()));
    if answer["truncated"].as_bool() == Some(true) {
        head.push_str(", cut at 100000 characters");
    }
    head.push(')');
    let body = match (form, &answer["containers"]) {
        ("scroll", Value::Array(list)) if !list.is_empty() => list.iter().map(Value::to_string).collect::<Vec<_>>().join("\n"),
        ("scroll", _) => "No scroll container.".to_owned(),
        _ => answer["text"].as_str().unwrap_or_default().to_owned(),
    };
    // The title is the page's own words: it goes inside the untrusted markers, with the body (one
    // span the core marked, else marked here).
    match marked::marked_once(&body).strip_prefix(UNTRUSTED_OPEN) {
        Some(marked) => format!("{UNTRUSTED_OPEN}\n{head}\n{marked}"),
        None => format!("{UNTRUSTED_OPEN}\n{head}\n{UNTRUSTED_CLOSE}"),
    }
}

/// The page's title quoted on one line, any marker spelt in it defused (marked.rs).
fn quoted_title(answer: &Value) -> String {
    match answer["title"].as_str() {
        Some(t) if !t.is_empty() => marked::quoted(t),
        _ => "Untitled page".to_owned(),
    }
}

/// `screenshot`'s answer as the core reads a tool's image (wiki: Browser plugin, Piece 6 as
/// built): a line of text naming the saved file, then an MCP `image` item with the bytes as the
/// core gave them (base64, never re-encoded) and the path in `_meta["papote/path"]`.
pub fn screenshot(answer: &Value) -> ToolResult {
    let (Some(data), Some(mime), Some(path)) = (answer["data"].as_str(), answer["mimeType"].as_str(), answer["path"].as_str()) else {
        return ToolResult::error("browser.screenshot: the core's answer holds no image");
    };
    // The element's description quotes the page: it comes after the line, between the markers.
    let (mut what, element) = match (answer["of"].as_str(), answer["element"].as_str()) {
        (Some("element"), Some(element)) => ("element".to_owned(), marked::mark(element)),
        (Some("element"), None) => ("element".to_owned(), String::new()),
        (Some("fullPage"), _) => ("whole page".to_owned(), String::new()),
        _ => ("window".to_owned(), String::new()),
    };
    if answer["cut"].as_bool() == Some(true) {
        what.push_str(", cut at 8000 CSS px");
    }
    let url = marked::defuse(answer["url"].as_str().unwrap_or_default());
    let mut line = format!("Screenshot of {url} ({what}, {}×{} {mime}), saved at {path}", answer["width"], answer["height"]);
    if let Some(saved_to) = answer["savedTo"].as_str() {
        line.push_str(&format!(" and in the workspace at {saved_to}"));
    }
    if let Some(entries) = answer["highlighted"].as_array().filter(|e| !e.is_empty()) {
        let each: Vec<String> = entries.iter().map(|e| format!("{} ({} matched)", e["selector"].as_str().unwrap_or_default(), e["matched"])).collect();
        line.push_str(&format!(". Highlighted: {}", each.join(", ")));
    }
    if !element.is_empty() {
        line.push_str(&format!("\nThe element, described from the page:\n{element}"));
    }
    ToolResult::text(line).with_image(mime, data, Some(path.to_owned()))
}

/// The runner's `papote:plugin/browser` and `papote:plugin/settings` imports.
#[cfg(target_arch = "wasm32")]
struct Runner;

#[cfg(target_arch = "wasm32")]
impl Core for Runner {
    fn request(&mut self, method: &str, params: &str) -> Result<String, String> {
        papote_plugin_sdk::component::browser::request(method, params)
    }

    fn settings(&mut self) -> Result<String, String> {
        papote_plugin_sdk::component::settings::get()
    }

    fn conversations(&mut self, method: &str, params: &str) -> Result<String, String> {
        papote_plugin_sdk::component::conversation::request(method, params)
    }
}

#[cfg(target_arch = "wasm32")]
impl Default for Browser {
    fn default() -> Self {
        Self::new()
    }
}
