//! The tab family (wiki: Browser plugin redesign): the Browser tab's calls that manage the
//! person's tabs and their sharing, and the shape of the agent tools `list_tabs`,
//! `request_access` and `release`. The core does the work and the checks (`browser.tabs` and its
//! siblings); this module only names the calls and words the results.

use crate::marked::{self, UNTRUSTED_CLOSE, UNTRUSTED_OPEN};
use crate::plugin::BROWSER_API;
use papote_plugin_sdk::{Relay, RpcError, ToolResult};
use serde_json::{Value, json};

/// One call of the Browser tab that manages tabs: the core's method, and the params it takes
/// (the listed keys, the first `required` ones among them).
struct ViewCall {
    method: &'static str,
    core: &'static str,
    keys: &'static [&'static str],
    required: &'static [&'static str],
}

const VIEW_CALLS: [ViewCall; 7] = [
    ViewCall { method: "page.tabs", core: "browser.tabs", keys: &[], required: &[] },
    ViewCall { method: "page.tab_new", core: "browser.tab_new", keys: &["url"], required: &[] },
    ViewCall { method: "page.tab_close", core: "browser.tab_close", keys: &["tab"], required: &["tab"] },
    ViewCall { method: "page.tab_activate", core: "browser.tab_activate", keys: &["tab"], required: &["tab"] },
    ViewCall { method: "page.tab_duplicate", core: "browser.tab_duplicate", keys: &["tab"], required: &["tab"] },
    ViewCall { method: "page.share", core: "browser.share", keys: &["tab", "conversation", "level", "duration"], required: &["tab", "conversation", "level"] },
    ViewCall { method: "page.unshare", core: "browser.unshare", keys: &["tab", "conversation"], required: &["tab"] },
];

/// The Browser tab's calls that are one `browser.*` request with the call's own params, which the
/// runner answers beside the component ([`papote_plugin_sdk::relay`]): so the tab list, the tab
/// menu, **Stop sharing** and back, forward, reload and the bar's address never wait behind an
/// agent's long call (a `wait_for`, an `open`, a `request_access` on its card). Papote checks
/// them as when the component sends them. Not `page.tab_new` nor `page.open`, which turn a typed
/// address into a URL first. [`view_request`] and [`crate::plugin::Browser::view_call`] still
/// answer them all, for a runner that knows no relays.
pub fn relays() -> Vec<Relay> {
    let v = json!(BROWSER_API);
    let mut relays: Vec<Relay> = VIEW_CALLS
        .iter()
        .filter(|call| call.method != "page.tab_new")
        .map(|call| Relay::new(call.method, call.core).keys(call.keys).required(call.required).with("v", v.clone()))
        .collect();
    relays.extend(
        [
            Relay::new("page.navigate", "browser.navigate").keys(&["action", "tab"]).required(&["action"]),
            Relay::new("page.history", "browser.history").keys(&["tab"]),
            Relay::new("page.status", "browser.status").keys(&["tab"]),
            Relay::new("page.agents", "browser.pages"),
        ]
        .map(|relay| relay.with("v", v.clone())),
    );
    relays
}

/// The core request of the tab-managing call `method` of the Browser tab, with its params; `None`
/// when `method` is not one of them. Only the keys the call takes go to the core; the core
/// checks their values.
pub fn view_request(method: &str, params: &Value) -> Option<Result<(&'static str, Value), RpcError>> {
    let call = VIEW_CALLS.iter().find(|c| c.method == method)?;
    Some(build(call, params))
}

fn build(call: &ViewCall, params: &Value) -> Result<(&'static str, Value), RpcError> {
    // `_meta` is what the host adds to every call (the plugin's settings); it is not a parameter.
    if let Some(stray) = params.as_object().and_then(|p| p.keys().find(|k| *k != "_meta" && !call.keys.contains(&k.as_str()))) {
        return Err(RpcError::invalid_params(format!("{}: unknown parameter {stray}", call.method)));
    }
    let mut core = json!({ "v": BROWSER_API });
    for key in call.keys {
        match params.get(key) {
            None | Some(Value::Null) => {
                if call.required.contains(key) {
                    return Err(RpcError::invalid_params(format!("{}: {key} is required", call.method)));
                }
            }
            Some(value) => core[*key] = value.clone(),
        }
    }
    if call.method == "page.tab_new"
        && let Some(url) = params["url"].as_str().map(str::trim).filter(|u| !u.is_empty())
    {
        let address = crate::plugin::address_of(url);
        if !crate::plugin::has_web_scheme(&address) {
            return Err(RpcError::invalid_params("page.tab_new: only http, https and about:blank addresses open"));
        }
        core["url"] = json!(address);
    }
    Ok((call.core, core))
}

/// `list_tabs`' answer as text: the tabs the conversation may use, one a line. Titles and
/// addresses are the page's own words, so the lines sit inside the untrusted markers, any marker
/// spelt in them defused (marked.rs).
pub fn list_tabs(answer: &Value) -> ToolResult {
    let tabs = answer["tabs"].as_array().map(Vec::as_slice).unwrap_or_default();
    if tabs.is_empty() {
        return ToolResult::text(
            "You have no tab: your own page opens with open, and the person shares theirs on request. Ask the person which tab, then call request_access with its id.",
        );
    }
    let lines: Vec<String> = tabs.iter().map(tab_line).collect();
    ToolResult::text(format!("Tabs you may use (pass the id as `tab`):\n{UNTRUSTED_OPEN}\n{}\n{UNTRUSTED_CLOSE}", lines.join("\n")))
}

fn tab_line(tab: &Value) -> String {
    let id = marked::defuse(tab["id"].as_str().unwrap_or_default());
    let title = match tab["title"].as_str() {
        Some(t) if !t.is_empty() => marked::quoted(t),
        _ => "Untitled".to_owned(),
    };
    let url = match tab["url"].as_str() {
        Some(u) if !u.is_empty() => marked::defuse(u),
        _ => "(no address)".to_owned(),
    };
    let access = tab["access"].as_str().unwrap_or("no access");
    let loading = if tab["loading"].as_bool() == Some(true) { ", loading" } else { "" };
    let own = if tab["owner"].is_object() { " (your own page)" } else { "" };
    format!("{id} {title} {url} — {access}{loading}{own}")
}

/// `request_access`' answer in words.
pub fn access_granted(answer: &Value) -> ToolResult {
    // The site is the tab's host, which its page chose by going there: no marker in it.
    let (tab, level, site) =
        (answer["tab"].as_str().unwrap_or_default(), answer["level"].as_str().unwrap_or_default(), marked::defuse(answer["site"].as_str().unwrap_or_default()));
    let lasts = match answer["scope"].as_str() {
        Some("once") => "until the end of this turn".to_owned(),
        Some("site") => format!("on {site} until Papote restarts"),
        Some("remembered") => format!("on {site}, which the person allowed until Papote restarts"),
        _ => "already".to_owned(),
    };
    ToolResult::text(format!(
        "You have {level} access to {tab} ({site}), {lasts}. Pass tab: \"{tab}\" to the other tools. It ends if the tab goes to another site, when you call release, or if the person stops sharing."
    ))
}

/// `release`' answer in words.
pub fn released(answer: &Value) -> ToolResult {
    let tabs: Vec<&str> = answer["released"].as_array().map(|l| l.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    match tabs.is_empty() {
        true => ToolResult::text("You held no access to release."),
        false => ToolResult::text(format!("Released {}.", tabs.join(", "))),
    }
}

#[cfg(test)]
#[path = "tabs_tests.rs"]
mod tests;
