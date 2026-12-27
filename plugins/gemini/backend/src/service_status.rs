//! The status of Google's Gemini services, from the Google Cloud Service Health feed
//! (`status.cloud.google.com/incidents.json`, its schema at `incidents.schema.json`): the
//! incidents still open on the two products the Gemini CLI uses, by their stable ids. Gemini
//! Code Assist serves a Google-account sign-in; the Vertex Gemini API serves Vertex AI. The
//! Gemini API reached with an AI Studio key has no public machine-readable status page
//! (`aistudio.google.com/status` is a page drawn by a script), so it is not watched. The feed
//! is read over `wasi:http` by `papote-cli-provider-plugin`; this module names it and turns it
//! into what the views draw.

use papote_cli_provider_plugin::StatusPage;
use serde_json::{Value, json};

/// The feed of incidents, the past year's and the open ones.
pub const FEED_URL: &str = "https://status.cloud.google.com/incidents.json";
/// The page a person opens.
pub const PAGE_URL: &str = "https://status.cloud.google.com";
/// The most of the feed read: it was 300 KB in December 2026.
pub const MAX_BODY: usize = 8 * 1024 * 1024;
/// The feed, as the views read it.
pub const PAGE: StatusPage = StatusPage::new(FEED_URL, "status.cloud.google.com", MAX_BODY, parse);
/// The products watched: their stable id in the feed, and their name.
pub const WATCHED: [(&str, &str); 2] = [
    ("deUeOEPYanfJ9w8cpyBJ", "Gemini Code Assist"),
    ("Z0FZJAMvEB4j3NbCJs6B", "Vertex Gemini API"),
];
/// The most characters of an incident's summary and of its latest update kept.
const MAX_NAME: usize = 300;
const MAX_UPDATE: usize = 600;

/// How bad an incident is for a service, worst last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Operational,
    Information,
    Disruption,
    Outage,
}

impl Level {
    fn word(self) -> &'static str {
        match self {
            Level::Operational => "operational",
            Level::Information => "information",
            Level::Disruption => "disruption",
            Level::Outage => "outage",
        }
    }

    /// The feed's `SERVICE_OUTAGE`, `SERVICE_DISRUPTION`, `SERVICE_INFORMATION` or `AVAILABLE`
    /// (an open incident whose service works again); anything else is a disruption.
    fn of(status: &str) -> Level {
        match status {
            "SERVICE_OUTAGE" => Level::Outage,
            "SERVICE_INFORMATION" | "AVAILABLE" => Level::Information,
            _ => Level::Disruption,
        }
    }
}

/// The feed's answer as the views read it:
/// `{ indicator, url, components: [{ name, status }], incidents: [{ name, status, impact, url,
/// updatedAt, latestUpdate, services }] }`. `indicator` is `none`, `notice`, `minor` or `major`;
/// a service's `status` is `operational`, `information`, `disruption` or `outage`.
pub fn parse(body: &[u8]) -> Result<Value, String> {
    let feed: Value = serde_json::from_slice(body)
        .map_err(|e| format!("the status feed answered no JSON ({e})"))?;
    let all = feed
        .as_array()
        .ok_or("the status feed's answer is not a list of incidents")?;
    let mut worst = [Level::Operational; WATCHED.len()];
    let mut incidents = Vec::new();
    for incident in all.iter().filter(|i| is_open(i)) {
        let hit: Vec<usize> = (0..WATCHED.len())
            .filter(|&w| affects(incident, WATCHED[w].0))
            .collect();
        if hit.is_empty() {
            continue;
        }
        let latest = &incident["most_recent_update"];
        let level = Level::of(
            text(latest, "status")
                .or_else(|| text(incident, "status_impact"))
                .unwrap_or_default()
                .as_str(),
        );
        for &w in &hit {
            worst[w] = worst[w].max(level);
        }
        incidents.push(json!({
            "name": text(incident, "external_desc").map(|d| cut(&d, MAX_NAME)).unwrap_or_default(),
            "status": level.word(),
            "impact": text(incident, "severity").unwrap_or_default(),
            "url": text(incident, "uri").and_then(|u| incident_url(&u)),
            "updatedAt": text(incident, "modified"),
            "latestUpdate": text(latest, "text").map(|t| cut(&t, MAX_UPDATE)),
            "services": hit.iter().map(|&w| WATCHED[w].1).collect::<Vec<_>>(),
        }));
    }
    let overall = worst.iter().copied().max().unwrap_or(Level::Operational);
    let indicator = match overall {
        Level::Operational => "none",
        Level::Information => "notice",
        Level::Disruption => "minor",
        Level::Outage => "major",
    };
    let components: Vec<Value> = WATCHED
        .iter()
        .zip(worst)
        .map(|((_, name), level)| json!({ "name": name, "status": level.word() }))
        .collect();
    Ok(json!({
        "indicator": indicator,
        "url": PAGE_URL,
        "components": components,
        "incidents": incidents,
    }))
}

/// Open: no `end` yet.
fn is_open(incident: &Value) -> bool {
    match &incident["end"] {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        _ => false,
    }
}

fn affects(incident: &Value, id: &str) -> bool {
    incident["affected_products"]
        .as_array()
        .is_some_and(|ps| ps.iter().any(|p| p["id"].as_str() == Some(id)))
}

/// The incident's page: the feed's `uri` (`incidents/<id>`) on the status page, when it is a
/// plain relative path.
fn incident_url(uri: &str) -> Option<String> {
    let plain = !uri.is_empty()
        && !uri.starts_with('/')
        && !uri.contains("..")
        && uri
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_'));
    plain.then(|| format!("{PAGE_URL}/{uri}"))
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// At most `max` characters, an ellipsis after when cut.
fn cut(s: &str, max: usize) -> String {
    let s = s.trim();
    match s.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &s[..at]),
        None => s.to_owned(),
    }
}
