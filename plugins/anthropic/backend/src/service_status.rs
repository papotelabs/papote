//! The API's part of Anthropic's status page (a Statuspage `summary.json`): the overall
//! indicator, the services whose name says they are the API, and the open incidents that touch
//! them. The Claude plugin shows every service; this one keeps to the API, so the two do not
//! repeat each other.

use crate::api::cut;
use serde_json::{Value, json};

/// Where the status page publishes its summary.
pub const SUMMARY_URL: &str = "https://status.claude.com/api/v2/summary.json";
/// The page a person opens, when the summary does not say its own.
pub const PAGE_URL: &str = "https://status.claude.com";
/// The most of the summary read: it is a few tens of KB.
pub const MAX_BODY: usize = 1024 * 1024;
/// The most characters of an incident's latest update kept.
const MAX_UPDATE: usize = 600;

/// Whether a service of the page is the API: a word `api` in its name, or its host
/// (`Claude API (api.anthropic.com)`); `claude.ai` and `platform.claude.com` are not.
pub fn is_api(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("api.anthropic.com")
        || lower
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w == "api")
}

/// `{ indicator, description, url, updatedAt, api: [{ name, status }], incidents: [...] }`.
pub fn parse(body: &[u8]) -> Result<Value, String> {
    let summary: Value = serde_json::from_slice(body)
        .map_err(|e| format!("the status page answered no JSON ({e})"))?;
    let status = summary
        .get("status")
        .filter(|s| s.is_object())
        .ok_or("the status page's answer has no status")?;
    let indicator = text(status, "indicator").ok_or("the status page's answer has no indicator")?;
    let page = &summary["page"];
    let url = text(page, "url")
        .filter(|u| u.starts_with("https://"))
        .unwrap_or_else(|| PAGE_URL.to_owned());

    let mut api: Vec<(i64, String, Value)> = list(&summary["components"])
        .iter()
        .filter_map(|c| {
            let name = text(c, "name")?;
            let state = text(c, "status")?;
            let group = c["group"].as_bool().unwrap_or(false);
            (!group && is_api(&name)).then(|| {
                let id = text(c, "id").unwrap_or_default();
                let position = c["position"].as_i64().unwrap_or(i64::MAX);
                (position, id, json!({ "name": name, "status": state }))
            })
        })
        .collect();
    api.sort_by_key(|(position, _, _)| *position);
    let ids: Vec<&str> = api
        .iter()
        .map(|(_, id, _)| id.as_str())
        .filter(|i| !i.is_empty())
        .collect();

    let incidents: Vec<Value> = list(&summary["incidents"])
        .iter()
        .filter(|i| touches_api(i, &ids))
        .filter_map(|i| {
            let latest = i["incident_updates"]
                .get(0)
                .and_then(|u| text(u, "body"))
                .map(|b| cut(&b, MAX_UPDATE));
            Some(json!({
                "name": text(i, "name")?,
                "status": text(i, "status").unwrap_or_default(),
                "impact": text(i, "impact").unwrap_or_default(),
                "url": text(i, "shortlink").filter(|u| u.starts_with("https://")),
                "updatedAt": text(i, "updated_at"),
                "latestUpdate": latest,
            }))
        })
        .collect();

    Ok(json!({
        "indicator": indicator,
        "description": text(status, "description").unwrap_or_default(),
        "url": url,
        "updatedAt": text(page, "updated_at"),
        "api": api.into_iter().map(|(_, _, c)| c).collect::<Vec<_>>(),
        "incidents": incidents,
    }))
}

/// An incident touches the API when one of its services is an API service (by id, or by name
/// when the page gives no id); one that names no service is kept, since it may.
fn touches_api(incident: &Value, ids: &[&str]) -> bool {
    let touched = list(&incident["components"]);
    touched.is_empty()
        || touched.iter().any(|c| {
            text(c, "id").is_some_and(|id| ids.contains(&id.as_str()))
                || text(c, "name").is_some_and(|n| is_api(&n))
        })
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}
