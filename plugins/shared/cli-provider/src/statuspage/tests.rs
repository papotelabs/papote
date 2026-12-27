//! The summary's parsing, against the shapes status.claude.com and status.openai.com answer.

use super::parse;
use serde_json::{Value, json};

const PAGE_URL: &str = "https://status.example.com";

const TROUBLED: &str = r#"{
  "page": { "id": "x", "name": "Example", "url": "https://status.example.com", "updated_at": "2026-11-21T14:28:00.000Z" },
  "status": { "indicator": "minor", "description": "Partially Degraded Service" },
  "components": [
    { "name": "Code", "status": "degraded_performance", "position": 3, "group": false, "only_show_if_degraded": false },
    { "name": "Chat", "status": "operational", "position": 1, "group": false },
    { "name": "Hidden while fine", "status": "operational", "position": 2, "only_show_if_degraded": true },
    { "name": "A group", "status": "operational", "position": 0, "group": true },
    { "name": "API", "status": "partial_outage", "position": 2 }
  ],
  "incidents": [
    { "name": "Elevated errors", "status": "identified", "impact": "minor", "shortlink": "https://stspg.io/abc",
      "updated_at": "2026-11-21T14:31:00.000Z",
      "incident_updates": [ { "body": "Newest" }, { "body": "Oldest" } ] }
  ]
}"#;

/// The shape status.openai.com answered on 2026-12-17 (cut): no `group`, no `incidents` key
/// while nothing is open, the page's address with a slash after it.
const QUIET: &str = r#"{
  "page": { "id": "x", "name": "OpenAI", "url": "https://status.openai.com/", "updated_at": "2026-12-10T17:49:04Z" },
  "status": { "description": "All Systems Operational", "indicator": "none" },
  "components": [
    { "id": "a", "name": "Responses", "status": "operational", "position": 1 },
    { "id": "b", "name": "Chat Completions", "status": "operational", "position": 0 }
  ]
}"#;

fn names(summary: &Value) -> Vec<&str> {
    summary["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect()
}

#[test]
fn parses_the_services_as_the_page_shows_them() {
    let s = parse(TROUBLED.as_bytes(), PAGE_URL).unwrap();
    assert_eq!(s["indicator"], "minor");
    assert_eq!(s["description"], "Partially Degraded Service");
    assert_eq!(s["url"], "https://status.example.com");
    assert_eq!(s["updatedAt"], "2026-11-21T14:28:00.000Z");
    assert_eq!(
        names(&s),
        ["Chat", "API", "Code"],
        "no group, none hidden while fine, by position"
    );
    assert_eq!(s["components"][1]["status"], "partial_outage");
    let incident = &s["incidents"][0];
    assert_eq!(incident["name"], "Elevated errors");
    assert_eq!(incident["url"], "https://stspg.io/abc");
    assert_eq!(incident["latestUpdate"], "Newest");
    assert_eq!(incident["updatedAt"], "2026-11-21T14:31:00.000Z");
}

#[test]
fn reads_a_page_with_no_incident_key() {
    let s = parse(QUIET.as_bytes(), PAGE_URL).unwrap();
    assert_eq!(s["indicator"], "none");
    assert_eq!(s["url"], "https://status.openai.com/");
    assert_eq!(s["incidents"], json!([]));
    assert_eq!(s["updatedAt"], "2026-12-10T17:49:04Z");
    assert_eq!(names(&s), ["Chat Completions", "Responses"]);
}

#[test]
fn a_summary_with_little_in_it_still_reads() {
    let s = parse(
        br#"{ "status": { "indicator": "none", "description": "All Systems Operational" } }"#,
        PAGE_URL,
    )
    .unwrap();
    assert_eq!(s["url"], PAGE_URL);
    assert_eq!(s["components"], json!([]));
    assert_eq!(s["incidents"], json!([]));
    assert_eq!(s["updatedAt"], Value::Null);
}

#[test]
fn refuses_what_is_not_a_summary_and_drops_addresses_that_are_not_https() {
    assert!(parse(b"<html>", PAGE_URL).unwrap_err().contains("no JSON"));
    assert!(parse(b"{}", PAGE_URL).unwrap_err().contains("no status"));
    assert!(
        parse(br#"{ "status": {} }"#, PAGE_URL)
            .unwrap_err()
            .contains("no indicator")
    );
    let s = parse(
        br#"{ "page": { "url": "javascript:x" }, "status": { "indicator": "none" },
        "incidents": [ { "name": "i", "shortlink": "http://x" } ] }"#,
        PAGE_URL,
    )
    .unwrap();
    assert_eq!(s["url"], PAGE_URL);
    assert_eq!(s["incidents"][0]["url"], Value::Null);
}

#[test]
fn cuts_a_long_incident_update() {
    let long = "é".repeat(700);
    let body = json!({ "status": { "indicator": "major" }, "incidents": [ { "name": "i", "incident_updates": [ { "body": long } ] } ] });
    let s = parse(body.to_string().as_bytes(), PAGE_URL).unwrap();
    assert_eq!(
        s["incidents"][0]["latestUpdate"]
            .as_str()
            .unwrap()
            .chars()
            .count(),
        601
    );
}
