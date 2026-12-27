//! A Statuspage `summary.json` (status.claude.com, status.openai.com) as the views read it: the
//! overall indicator, each service's state and the incidents still open. The page is read over
//! `wasi:http` by [`crate::StatusCache`]; this module only turns its answer into what the views draw.

use serde_json::{Value, json};

/// The most of the summary read: it is a few tens of KB.
pub const MAX_BODY: usize = 1024 * 1024;
/// The most characters of an incident's latest update kept.
const MAX_UPDATE: usize = 600;

/// The summary's answer as the views read it:
/// `{ indicator, description, url, updatedAt, components: [{ name, status }], incidents: [...] }`.
/// The services are the ones the status page shows (no group heading, no service it hides while
/// it works), in its order. `page_url` is the page a person opens, when the summary does not say
/// its own `https` one.
pub fn parse(body: &[u8], page_url: &str) -> Result<Value, String> {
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
        .unwrap_or_else(|| page_url.to_owned());
    Ok(json!({
        "indicator": indicator,
        "description": text(status, "description").unwrap_or_default(),
        "url": url,
        "updatedAt": text(page, "updated_at"),
        "components": components(&summary),
        "incidents": incidents(&summary),
    }))
}

/// The services the page shows, by its `position`.
fn components(summary: &Value) -> Vec<Value> {
    let mut shown: Vec<(i64, Value)> = items(summary, "components")
        .filter_map(|c| {
            let name = text(c, "name")?;
            let state = text(c, "status")?;
            let group = c["group"].as_bool().unwrap_or(false);
            let hidden =
                c["only_show_if_degraded"].as_bool().unwrap_or(false) && state == "operational";
            (!group && !hidden).then(|| {
                (
                    c["position"].as_i64().unwrap_or(i64::MAX),
                    json!({ "name": name, "status": state }),
                )
            })
        })
        .collect();
    shown.sort_by_key(|(position, _)| *position);
    shown.into_iter().map(|(_, component)| component).collect()
}

fn incidents(summary: &Value) -> Vec<Value> {
    items(summary, "incidents")
        .filter_map(|i| {
            let name = text(i, "name")?;
            // Statuspage lists an incident's updates newest first.
            let latest = i["incident_updates"]
                .get(0)
                .and_then(|u| text(u, "body"))
                .map(|b| cut(&b, MAX_UPDATE));
            Some(json!({
                "name": name,
                "status": text(i, "status").unwrap_or_default(),
                "impact": text(i, "impact").unwrap_or_default(),
                "url": text(i, "shortlink").filter(|u| u.starts_with("https://")),
                "updatedAt": text(i, "updated_at"),
                "latestUpdate": latest,
            }))
        })
        .collect()
}

fn items<'a>(summary: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    summary[key]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// At most `max` characters, an ellipsis after when cut.
fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &s[..at]),
        None => s.to_owned(),
    }
}

#[cfg(test)]
mod tests;
