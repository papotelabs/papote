//! The SARIF reports: Gitleaks's, Trivy's and Semgrep's. A report is read into typed structs that
//! keep only what the parsers use (each result's rule, message, place and snippet; each run's
//! rules), so a large one costs little more than its text: every other field (code flows,
//! fingerprints, properties) is skipped, never held. A scalar stays a JSON value, so a field of an
//! odd type is ignored rather than failing the whole report. Split from `parsers.rs`.
//!
//! **Gitleaks** runs without `--redact`, so its SARIF carries each secret alone in
//! `snippet.text`: the plugin hashes it into the id its own token findings have (`token_id`), which
//! makes the two one finding, and drops it. It is never kept, logged or quoted, even in an error.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde_json::Value;

use super::{Parsed, https, not_understood, relative};
use crate::report::{Issue, IssueKind, Package, fingerprint, severity_of, token_id};

/// What the project's Gitleaks config leaves in a snippet that redacts.
const REDACTED: &str = "REDACTED";

#[derive(Deserialize)]
struct Sarif {
    runs: Option<Vec<Run>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Run {
    tool: Tool,
    results: Vec<SarifResult>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Tool {
    driver: Driver,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Driver {
    /// The rules, as they are: a few per rule id, read for their words and severity.
    rules: Vec<Value>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct SarifResult {
    rule_id: Value,
    rule_index: Value,
    message: Text,
    locations: Vec<Location>,
    partial_fingerprints: Fingerprints,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Text {
    text: Value,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Fingerprints {
    commit_sha: Value,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Location {
    physical_location: Physical,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Physical {
    artifact_location: Artifact,
    region: Region,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Artifact {
    uri: Value,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Region {
    start_line: Value,
    snippet: Text,
}

impl SarifResult {
    fn rule_id(&self) -> &str {
        self.rule_id.as_str().unwrap_or_default()
    }

    fn place(&self) -> Option<&Physical> {
        self.locations.first().map(|location| &location.physical_location)
    }

    fn uri(&self) -> &str {
        self.place().and_then(|place| place.artifact_location.uri.as_str()).unwrap_or_default()
    }

    fn line(&self) -> Option<u32> {
        self.place()?.region.start_line.as_u64().and_then(|line| u32::try_from(line).ok())
    }

    fn snippet(&self) -> Option<&str> {
        self.place()?.region.snippet.text.as_str()
    }

    /// The value after `Label: ` on a line of the message, as Trivy writes its results.
    fn field(&self, label: &str) -> Option<&str> {
        let prefix = format!("{label}: ");
        self.message.text.as_str()?.lines().find_map(|line| line.strip_prefix(prefix.as_str())).map(str::trim).filter(|value| !value.is_empty())
    }

    /// The URL of a Trivy message's `Link: [text](url)` line.
    fn message_link(&self) -> Option<String> {
        let line = self.field("Link")?;
        https(line.split_once("](")?.1.strip_suffix(')')?)
    }
}

/// The runs of a SARIF document.
fn sarif_runs(tool: &str, json: &str) -> Result<Vec<Run>, String> {
    let sarif: Sarif = serde_json::from_str(json).map_err(|_| not_understood(tool))?;
    sarif.runs.ok_or_else(|| not_understood(tool))
}

/// The rule a result names, by `ruleIndex` else by id, in the run's driver.
fn rule_of<'a>(run: &'a Run, result: &SarifResult) -> Option<&'a Value> {
    let rules = &run.tool.driver.rules;
    if let Some(index) = result.rule_index.as_u64().and_then(|index| usize::try_from(index).ok())
        && let Some(rule) = rules.get(index)
        && rule["id"] == result.rule_id
    {
        return Some(rule);
    }
    rules.iter().find(|rule| rule["id"] == result.rule_id)
}

fn text(value: &Value) -> Option<&str> {
    value["text"].as_str().map(str::trim).filter(|text| !text.is_empty())
}

/// The severity a rule tags itself with (`HIGH`), else its `security-severity` score.
fn rule_severity(rule: Option<&Value>) -> &'static str {
    let Some(rule) = rule else { return "unknown" };
    let tags = rule["properties"]["tags"].as_array().cloned().unwrap_or_default();
    if let Some(tag) = tags.iter().filter_map(Value::as_str).find(|tag| matches!(*tag, "CRITICAL" | "HIGH" | "MEDIUM" | "LOW" | "UNKNOWN")) {
        return severity_of(tag);
    }
    match &rule["properties"]["security-severity"] {
        Value::String(score) => crate::report::severity_from_score(score),
        Value::Number(score) => crate::report::severity_from_score(&score.to_string()),
        _ => "unknown",
    }
}

/// Gitleaks's SARIF, from `gitleaks git` (`commits: true`) or `gitleaks dir`.
pub fn gitleaks(json: &str, commits: bool) -> Result<Parsed, String> {
    // The error never quotes the output: it may hold a secret.
    let sarif: Sarif = serde_json::from_str(json).map_err(|_| "Gitleaks's output was not understood (not SARIF JSON)".to_owned())?;
    let Some(runs) = sarif.runs else {
        return Err("Gitleaks's output was not understood (no runs)".to_owned());
    };
    let mut parsed = Parsed::default();
    let mut redacted = false;
    for result in runs.iter().flat_map(|run| &run.results) {
        let rule = result.rule_id.as_str().unwrap_or("secret");
        let path = relative(result.uri());
        let line = result.line();
        let id = match result.snippet() {
            Some(value) if value.trim() != REDACTED && !value.is_empty() => token_id(&path, value),
            _ => {
                redacted = true;
                fingerprint(&["secret", rule, &path, &line.map_or_else(String::new, |line| line.to_string())])
            }
        };
        let mut issue = Issue::found("gitleaks", id, IssueKind::Secret, path, what(rule));
        issue.line = line;
        issue.rule = Some(rule.to_owned());
        if commits {
            issue.commit = result.partial_fingerprints.commit_sha.as_str().map(|sha| sha.chars().take(7).collect());
        }
        parsed.findings.push(issue);
    }
    if redacted {
        parsed.notes.push("Gitleaks redacted its findings, so they are not matched with the plugin's own.".to_owned());
    }
    Ok(parsed)
}

/// A Gitleaks rule's id in words.
fn what(rule: &str) -> String {
    let named = match rule {
        "github-pat" => "GitHub personal access token",
        "github-fine-grained-pat" => "GitHub fine-grained token",
        "github-oauth" => "GitHub OAuth token",
        "github-app-token" => "GitHub app token",
        "gitlab-pat" => "GitLab personal access token",
        "aws-access-token" => "AWS access key",
        "gcp-api-key" => "Google Cloud API key",
        "slack-bot-token" => "Slack bot token",
        "slack-webhook-url" => "Slack webhook URL",
        "stripe-access-token" => "Stripe API key",
        "npm-access-token" => "npm access token",
        "openai-api-key" => "OpenAI API key",
        "private-key" => "private key",
        "jwt" => "JSON Web Token",
        _ => return rule.replace('-', " "),
    };
    named.to_owned()
}

/// `trivy config`: one misconfiguration per result, numbered per rule and file by line.
pub fn trivy_config(json: &str) -> Result<Parsed, String> {
    let mut findings = Vec::new();
    for run in sarif_runs("Trivy", json)? {
        for result in &run.results {
            let rule_id = result.rule_id();
            let rule = rule_of(&run, result);
            let what = rule.and_then(|rule| text(&rule["shortDescription"]).or(rule["name"].as_str())).unwrap_or(rule_id);
            let mut issue = Issue::found("trivy", String::new(), IssueKind::Misconfiguration, relative(result.uri()), what.to_owned());
            issue.line = result.line();
            issue.rule = Some(rule_id.to_owned());
            issue.severity = Some(rule_severity(rule).to_owned());
            issue.fix = result.field("Message").map(str::to_owned);
            issue.link = result.message_link();
            findings.push(issue);
        }
    }
    // The id: the rule, the file and its place among that rule's findings in the file.
    let mut order: Vec<usize> = (0..findings.len()).collect();
    order.sort_by_key(|&index| (findings[index].rule.clone(), findings[index].path.clone(), findings[index].line, index));
    let mut seen: HashMap<(String, String), usize> = HashMap::new();
    for index in order {
        let key = (findings[index].rule.clone().unwrap_or_default(), findings[index].path.clone());
        let nth = seen.entry(key.clone()).or_insert(0);
        findings[index].id = fingerprint(&["misconfig", &key.0, &key.1, &nth.to_string()]);
        *nth += 1;
    }
    Ok(Parsed { findings, notes: Vec::new() })
}

/// `trivy image` of `image`: a vulnerable package per result, or a secret baked into it (Trivy's
/// SARIF carries no value for it).
pub fn trivy_image(json: &str, image: &str) -> Result<Parsed, String> {
    let mut findings: Vec<Issue> = Vec::new();
    let mut ids = HashSet::new();
    for run in sarif_runs("Trivy", json)? {
        for result in &run.results {
            let rule_id = result.rule_id();
            let rule = rule_of(&run, result);
            let mut issue = if rule.and_then(|rule| rule["name"].as_str()) == Some("Secret") {
                let path = result.uri().to_owned();
                let what = rule.and_then(|rule| text(&rule["shortDescription"])).unwrap_or("secret baked into the image");
                let mut issue = Issue::found("trivy", fingerprint(&["image-secret", image, &path, rule_id]), IssueKind::Secret, path, what.to_owned());
                issue.line = result.line();
                issue
            } else {
                let name = result.field("Package").unwrap_or_default();
                let version = result.field("Installed Version").unwrap_or_default();
                let mut issue = Issue::found(
                    "trivy",
                    fingerprint(&["image", image, rule_id, &format!("{name}@{version}")]),
                    IssueKind::ImageVulnerability,
                    image.to_owned(),
                    format!("{name} {version}: {rule_id}"),
                );
                issue.severity = Some(rule_severity(rule).to_owned());
                issue.link = result.message_link();
                issue.package = Some(Package {
                    name: name.to_owned(),
                    version: version.to_owned(),
                    ecosystem: None,
                    fixed_version: result.field("Fixed Version").map(str::to_owned),
                    direct: None,
                });
                issue
            };
            issue.rule = Some(rule_id.to_owned());
            issue.image = Some(image.to_owned());
            if ids.insert(issue.id.clone()) {
                findings.push(issue);
            }
        }
    }
    Ok(Parsed { findings, notes: Vec::new() })
}

/// The longest `what` of a code finding.
const WHAT_LIMIT: usize = 160;

/// The sentences of a text, each with its full stop.
fn sentences(message: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut rest = message.trim();
    while !rest.is_empty() {
        let end = rest.match_indices('.').map(|(index, _)| index).find(|&index| rest[index + 1..].starts_with(char::is_whitespace) || index + 1 == rest.len());
        match end {
            Some(index) => {
                sentences.push(rest[..=index].trim().to_owned());
                rest = rest[index + 1..].trim_start();
            }
            None => {
                sentences.push(rest.trim().to_owned());
                break;
            }
        }
    }
    sentences
}

fn first_sentence(message: &str) -> String {
    let first = sentences(message).into_iter().next().unwrap_or_default();
    if first.chars().count() > WHAT_LIMIT { format!("{}…", first.chars().take(WHAT_LIMIT - 1).collect::<String>()) } else { first }
}

/// The last sentence starting `Use `, `Ensure ` or `Do not `: how Semgrep's rules say to fix it.
fn advice(message: &str) -> Option<String> {
    sentences(message).into_iter().rev().find(|sentence| ["Use ", "Ensure ", "Do not "].iter().any(|start| sentence.starts_with(start)))
}

/// Semgrep's SARIF: code flaws. The finding's words come from the rule's own description, never
/// from the result's message, which has the matched code (and any literal in it) substituted in.
/// Its `dockerfile.` rules are left to Trivy, which reports the same.
pub fn semgrep(json: &str) -> Result<Parsed, String> {
    let mut parsed = Parsed::default();
    let mut seen: HashMap<(String, String, String), usize> = HashMap::new();
    let mut without_snippet = false;
    for run in sarif_runs("Semgrep", json)? {
        for result in &run.results {
            let rule_id = result.rule_id();
            if rule_id.starts_with("dockerfile.") {
                continue;
            }
            let path = relative(result.uri());
            let rule = rule_of(&run, result);
            let id = match result.snippet().map(str::trim).filter(|code| !code.is_empty()) {
                Some(code) => {
                    let collapsed = code.split_whitespace().collect::<Vec<_>>().join(" ");
                    let count = seen.entry((rule_id.to_owned(), path.clone(), collapsed.clone())).or_insert(0);
                    let nth = *count;
                    *count += 1;
                    fingerprint(&["code", rule_id, &path, &collapsed, &nth.to_string()])
                }
                None => {
                    without_snippet = true;
                    fingerprint(&["code", rule_id, &path, &result.line().unwrap_or(0).to_string()])
                }
            };
            let what = rule.and_then(|rule| text(&rule["shortDescription"]).or(text(&rule["fullDescription"])).or(rule["name"].as_str())).unwrap_or(rule_id);
            let mut issue = Issue::found("semgrep", id, IssueKind::Code, path, first_sentence(what));
            issue.line = result.line();
            issue.rule = Some(rule_id.to_owned());
            issue.severity = Some(
                match rule.and_then(|rule| rule["defaultConfiguration"]["level"].as_str()) {
                    Some("error") => "high",
                    Some("warning") => "medium",
                    Some("note") => "low",
                    _ => "unknown",
                }
                .to_owned(),
            );
            issue.link = rule.and_then(|rule| rule["helpUri"].as_str()).and_then(https);
            issue.fix = rule.and_then(|rule| text(&rule["fullDescription"]).or(text(&rule["shortDescription"]))).and_then(advice);
            parsed.findings.push(issue);
        }
    }
    if without_snippet {
        parsed.notes.push("Semgrep gave some findings without the code they matched, so they will move with their line.".to_owned());
    }
    Ok(parsed)
}
