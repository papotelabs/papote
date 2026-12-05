//! What the scanners print, read into findings.
//!
//! **Gitleaks** runs without `--redact`, so its SARIF carries each secret alone in
//! `snippet.text`: the plugin hashes it into the id its own token findings have (`token_id`), which
//! makes the two one finding, and drops it. It is never kept, logged or quoted, even in an error.
//!
//! **The audits** (`cargo audit`, `pnpm audit`, `npm audit`) exit non-zero when they find
//! something, so the exit code says nothing: stdout being the JSON expected is what tells.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

use crate::report::{Issue, IssueKind, Package, fingerprint, severity_of, token_id};

/// What the project's Gitleaks config leaves in a snippet that redacts.
const REDACTED: &str = "REDACTED";

/// Findings, and notes on what could not be told.
#[derive(Debug, Default)]
pub struct Parsed {
    pub findings: Vec<Issue>,
    pub notes: Vec<String>,
}

/// A path as the scanner wrote it, relative to the repository's top: `./a`, `/src/a` (the
/// container's mount) and `a` are all `a`.
pub fn relative(path: &str) -> String {
    let path = path.replace('\\', "/");
    let path = path.strip_prefix("file://").unwrap_or(&path);
    let path = path.strip_prefix("/src/").unwrap_or(path);
    path.trim_start_matches("./").to_owned()
}

/// Gitleaks's SARIF, from `gitleaks git` (`commits: true`) or `gitleaks dir`.
pub fn gitleaks(json: &str, commits: bool) -> Result<Parsed, String> {
    // The error never quotes the output: it may hold a secret.
    let sarif: Value = serde_json::from_str(json).map_err(|_| "Gitleaks's output was not understood (not SARIF JSON)".to_owned())?;
    let Some(runs) = sarif["runs"].as_array() else {
        return Err("Gitleaks's output was not understood (no runs)".to_owned());
    };
    let mut parsed = Parsed::default();
    let mut redacted = false;
    for result in runs.iter().filter_map(|run| run["results"].as_array()).flatten() {
        let rule = result["ruleId"].as_str().unwrap_or("secret");
        let location = &result["locations"][0]["physicalLocation"];
        let path = relative(location["artifactLocation"]["uri"].as_str().unwrap_or_default());
        let line = location["region"]["startLine"].as_u64().and_then(|line| u32::try_from(line).ok());
        let id = match location["region"]["snippet"]["text"].as_str() {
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
            issue.commit = result["partialFingerprints"]["commitSha"].as_str().map(|sha| sha.chars().take(7).collect());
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

/// Who audits a lockfile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manager {
    Cargo,
    Pnpm,
    Npm,
}

impl Manager {
    /// The manager of a tracked lockfile, by its name.
    pub fn of(path: &str) -> Option<Self> {
        match path.rsplit('/').next()? {
            "Cargo.lock" => Some(Self::Cargo),
            "pnpm-lock.yaml" => Some(Self::Pnpm),
            "package-lock.json" => Some(Self::Npm),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Cargo => "cargo audit",
            Self::Pnpm => "pnpm audit",
            Self::Npm => "npm audit",
        }
    }

    /// The granted program and its arguments, run in the lockfile's folder. cargo-audit runs as
    /// its own binary, which takes `audit` as cargo would hand it: through `cargo`, an `[alias]` in
    /// the repository's `.cargo/config.toml` could make `audit` mean `run`.
    pub fn command(self) -> (&'static str, Vec<String>) {
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect();
        match self {
            Self::Cargo => ("cargo-audit", args(&["audit", "--json", "--file", "Cargo.lock"])),
            Self::Pnpm => ("pnpm", args(&["audit", "--json"])),
            Self::Npm => ("npm", args(&["audit", "--json"])),
        }
    }

    fn source(self) -> &'static str {
        match self {
            Self::Cargo => "cargo-audit",
            Self::Pnpm => "pnpm-audit",
            Self::Npm => "npm-audit",
        }
    }
}

/// An audit's findings, or the sentence for a note when it did not answer with them.
pub fn audit(manager: Manager, lockfile: &str, stdout: &str, stderr: &str) -> Result<Vec<Issue>, String> {
    if stdout.trim_start().starts_with('{') {
        return match manager {
            Manager::Cargo => parse_cargo(lockfile, stdout),
            Manager::Pnpm => parse_pnpm(lockfile, stdout),
            Manager::Npm => parse_npm(lockfile, stdout),
        };
    }
    let first = stderr.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("no output");
    Err(format!("{lockfile}: {} failed: {}", manager.name(), crate::paths::redact(first)))
}

/// The id of an audit's finding.
fn audit_id(lockfile: &str, advisory: &str, key: &str) -> String {
    fingerprint(&["dependency", lockfile, advisory, key])
}

fn dependency(manager: Manager, lockfile: &str, id: String, package: Package, what: String, link: Option<String>, severity: &str) -> Issue {
    let mut issue = Issue::found(manager.source(), id, IssueKind::Dependency, lockfile.to_owned(), what);
    issue.link = link;
    issue.severity = Some(severity.to_owned());
    issue.package = Some(package);
    issue
}

#[derive(Deserialize)]
struct CargoAudit {
    vulnerabilities: CargoVulnerabilities,
}

#[derive(Deserialize)]
struct CargoVulnerabilities {
    list: Vec<CargoVulnerability>,
}

#[derive(Deserialize)]
struct CargoVulnerability {
    advisory: CargoAdvisory,
    package: CargoPackage,
    #[serde(default)]
    versions: CargoVersions,
}

#[derive(Deserialize, Default)]
struct CargoVersions {
    #[serde(default)]
    patched: Vec<String>,
}

#[derive(Deserialize)]
struct CargoAdvisory {
    id: String,
    title: String,
}

#[derive(Deserialize)]
struct CargoPackage {
    name: String,
    version: String,
}

/// `cargo audit --json`: RustSec advisories, which seldom carry a score: severity unknown.
pub fn parse_cargo(lockfile: &str, json: &str) -> Result<Vec<Issue>, String> {
    let audit: CargoAudit = serde_json::from_str(json).map_err(|error| format!("{lockfile}: cargo audit's answer was not understood: {error}"))?;
    Ok(audit
        .vulnerabilities
        .list
        .into_iter()
        .map(|found| {
            let CargoVulnerability { advisory, package, versions } = found;
            let what = format!("{} {}: {} ({})", package.name, package.version, advisory.title, advisory.id);
            let fixed = (!versions.patched.is_empty()).then(|| versions.patched.join(", "));
            dependency(
                Manager::Cargo,
                lockfile,
                audit_id(lockfile, &advisory.id, &format!("{}@{}", package.name, package.version)),
                Package { name: package.name, version: package.version, ecosystem: Some("crates.io".to_owned()), fixed_version: fixed, direct: None },
                what,
                Some(format!("https://rustsec.org/advisories/{}", advisory.id)),
                "unknown",
            )
        })
        .collect())
}

#[derive(Deserialize)]
struct PnpmAudit {
    #[serde(default)]
    advisories: HashMap<String, PnpmAdvisory>,
}

#[derive(Deserialize)]
struct PnpmAdvisory {
    module_name: String,
    title: String,
    severity: String,
    url: Option<String>,
    github_advisory_id: Option<String>,
    #[serde(default)]
    patched_versions: Option<String>,
    #[serde(default)]
    findings: Vec<PnpmFinding>,
}

#[derive(Deserialize)]
struct PnpmFinding {
    version: String,
    #[serde(default)]
    paths: Vec<String>,
}

/// `pnpm audit --json`: advisories by id, each with the versions the lockfile holds.
pub fn parse_pnpm(lockfile: &str, json: &str) -> Result<Vec<Issue>, String> {
    if let Some(problem) = audit_error(json) {
        return Err(format!("{lockfile}: pnpm audit failed: {problem}"));
    }
    let audit: PnpmAudit = serde_json::from_str(json).map_err(|error| format!("{lockfile}: pnpm audit's answer was not understood: {error}"))?;
    let mut advisories: Vec<(String, PnpmAdvisory)> = audit.advisories.into_iter().collect();
    advisories.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(advisories
        .into_iter()
        .map(|(id, advisory)| {
            let mut versions: Vec<&str> = advisory.findings.iter().map(|finding| finding.version.as_str()).collect();
            versions.sort_unstable();
            versions.dedup();
            let named = advisory.github_advisory_id.as_deref().unwrap_or(&id);
            // A path `.>pkg` has two segments: the project itself depends on the package.
            let paths: Vec<&String> = advisory.findings.iter().flat_map(|finding| &finding.paths).collect();
            let direct = (!paths.is_empty()).then(|| paths.iter().any(|path| path.split('>').count() == 2));
            let what = format!("{} {}: {} ({}, {named})", advisory.module_name, versions.join(", "), advisory.title, advisory.severity);
            dependency(
                Manager::Pnpm,
                lockfile,
                audit_id(lockfile, named, &advisory.module_name),
                Package {
                    name: advisory.module_name.clone(),
                    version: versions.join(", "),
                    ecosystem: Some("npm".to_owned()),
                    fixed_version: advisory.patched_versions.clone().filter(|patched| !patched.trim().is_empty() && patched != "<0.0.0"),
                    direct,
                },
                what,
                advisory.url.as_deref().and_then(https),
                severity_of(&advisory.severity),
            )
        })
        .collect())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NpmAudit {
    #[serde(default)]
    vulnerabilities: HashMap<String, NpmVulnerability>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NpmVulnerability {
    name: String,
    range: Option<String>,
    severity: Option<String>,
    is_direct: Option<bool>,
    #[serde(default)]
    via: Vec<Value>,
}

#[derive(Deserialize)]
struct NpmVia {
    title: String,
    severity: String,
    url: Option<String>,
    range: Option<String>,
}

/// `<1.20.3` is `1.20.3`: the version that fixes it. Any other shape of range is not one.
pub fn upper_bound(range: &str) -> Option<String> {
    let bound = range.trim().strip_prefix('<')?;
    let plain = !bound.is_empty() && !bound.starts_with('=') && !bound.contains(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '=' | '|'));
    plain.then(|| bound.to_owned())
}

/// `npm audit --json` (format 2): each vulnerable package with its advisories in `via`; a `via`
/// that names another package is a path to that one, reported for itself.
pub fn parse_npm(lockfile: &str, json: &str) -> Result<Vec<Issue>, String> {
    if let Some(problem) = audit_error(json) {
        return Err(format!("{lockfile}: npm audit failed: {problem}"));
    }
    let audit: NpmAudit = serde_json::from_str(json).map_err(|error| format!("{lockfile}: npm audit's answer was not understood: {error}"))?;
    let mut packages: Vec<NpmVulnerability> = audit.vulnerabilities.into_values().collect();
    packages.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(packages
        .into_iter()
        .flat_map(|package| {
            let range = package.range.clone().unwrap_or_default();
            let severity = severity_of(package.severity.as_deref().unwrap_or_default());
            package
                .via
                .into_iter()
                .filter_map(|via| serde_json::from_value::<NpmVia>(via).ok())
                .map(|via| {
                    let advisory = via.url.clone().unwrap_or_else(|| via.title.clone());
                    let what = format!("{} {range}: {} ({})", package.name, via.title, via.severity);
                    dependency(
                        Manager::Npm,
                        lockfile,
                        audit_id(lockfile, &advisory, &package.name),
                        Package {
                            name: package.name.clone(),
                            version: range.clone(),
                            ecosystem: Some("npm".to_owned()),
                            fixed_version: via.range.as_deref().and_then(upper_bound),
                            direct: package.is_direct,
                        },
                        what,
                        via.url.as_deref().and_then(https),
                        severity,
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect())
}

// ---- SARIF (Trivy, Semgrep), ----

/// Why a scanner's output was not understood, carrying none of it.
fn not_understood(tool: &str) -> String {
    format!("{tool}'s output was not understood (not the JSON expected)")
}

/// The runs of a SARIF document.
fn sarif_runs(tool: &str, json: &str) -> Result<Vec<Value>, String> {
    let sarif: Value = serde_json::from_str(json).map_err(|_| not_understood(tool))?;
    sarif["runs"].as_array().cloned().ok_or_else(|| not_understood(tool))
}

fn results(run: &Value) -> Vec<Value> {
    run["results"].as_array().cloned().unwrap_or_default()
}

/// The rule a result names, by `ruleIndex` else by id, in the run's driver.
fn rule_of<'a>(run: &'a Value, result: &Value) -> Option<&'a Value> {
    let rules = run["tool"]["driver"]["rules"].as_array()?;
    if let Some(index) = result["ruleIndex"].as_u64().and_then(|index| usize::try_from(index).ok())
        && let Some(rule) = rules.get(index)
        && rule["id"] == result["ruleId"]
    {
        return Some(rule);
    }
    rules.iter().find(|rule| rule["id"] == result["ruleId"])
}

fn text(value: &Value) -> Option<&str> {
    value["text"].as_str().map(str::trim).filter(|text| !text.is_empty())
}

fn uri(result: &Value) -> &str {
    result["locations"][0]["physicalLocation"]["artifactLocation"]["uri"].as_str().unwrap_or_default()
}

fn line(result: &Value) -> Option<u32> {
    result["locations"][0]["physicalLocation"]["region"]["startLine"].as_u64().and_then(|line| u32::try_from(line).ok())
}

fn snippet(result: &Value) -> Option<&str> {
    text(&result["locations"][0]["physicalLocation"]["region"]["snippet"])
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

/// The value after `Label: ` on a line of the message, as Trivy writes its results.
fn field<'a>(result: &'a Value, label: &str) -> Option<&'a str> {
    let prefix = format!("{label}: ");
    result["message"]["text"].as_str()?.lines().find_map(|line| line.strip_prefix(prefix.as_str())).map(str::trim).filter(|value| !value.is_empty())
}

/// An `https` URL, or nothing: a link goes to the person's browser.
fn https(url: &str) -> Option<String> {
    let url = url.trim();
    (url.starts_with("https://") && url.len() > "https://".len()).then(|| url.to_owned())
}

/// The URL of a Trivy message's `Link: [text](url)` line.
fn message_link(result: &Value) -> Option<String> {
    let line = field(result, "Link")?;
    https(line.split_once("](")?.1.strip_suffix(')')?)
}

/// `trivy config`: one misconfiguration per result, numbered per rule and file by line.
pub fn trivy_config(json: &str) -> Result<Parsed, String> {
    let mut findings = Vec::new();
    for run in sarif_runs("Trivy", json)? {
        for result in results(&run) {
            let rule_id = result["ruleId"].as_str().unwrap_or_default();
            let rule = rule_of(&run, &result);
            let what = rule.and_then(|rule| text(&rule["shortDescription"]).or(rule["name"].as_str())).unwrap_or(rule_id);
            let mut issue = Issue::found("trivy", String::new(), IssueKind::Misconfiguration, relative(uri(&result)), what.to_owned());
            issue.line = line(&result);
            issue.rule = Some(rule_id.to_owned());
            issue.severity = Some(rule_severity(rule).to_owned());
            issue.fix = field(&result, "Message").map(str::to_owned);
            issue.link = message_link(&result);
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
    for run in sarif_runs("Trivy", json)? {
        for result in results(&run) {
            let rule_id = result["ruleId"].as_str().unwrap_or_default();
            let rule = rule_of(&run, &result);
            let mut issue = if rule.and_then(|rule| rule["name"].as_str()) == Some("Secret") {
                let path = uri(&result).to_owned();
                let what = rule.and_then(|rule| text(&rule["shortDescription"])).unwrap_or("secret baked into the image");
                let mut issue = Issue::found("trivy", fingerprint(&["image-secret", image, &path, rule_id]), IssueKind::Secret, path, what.to_owned());
                issue.line = line(&result);
                issue
            } else {
                let name = field(&result, "Package").unwrap_or_default();
                let version = field(&result, "Installed Version").unwrap_or_default();
                let mut issue = Issue::found(
                    "trivy",
                    fingerprint(&["image", image, rule_id, &format!("{name}@{version}")]),
                    IssueKind::ImageVulnerability,
                    image.to_owned(),
                    format!("{name} {version}: {rule_id}"),
                );
                issue.severity = Some(rule_severity(rule).to_owned());
                issue.link = message_link(&result);
                issue.package = Some(Package {
                    name: name.to_owned(),
                    version: version.to_owned(),
                    ecosystem: None,
                    fixed_version: field(&result, "Fixed Version").map(str::to_owned),
                    direct: None,
                });
                issue
            };
            issue.rule = Some(rule_id.to_owned());
            issue.image = Some(image.to_owned());
            if !findings.iter().any(|found| found.id == issue.id) {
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
        for result in results(&run) {
            let rule_id = result["ruleId"].as_str().unwrap_or_default();
            if rule_id.starts_with("dockerfile.") {
                continue;
            }
            let path = relative(uri(&result));
            let rule = rule_of(&run, &result);
            let id = match snippet(&result) {
                Some(code) => {
                    let collapsed = code.split_whitespace().collect::<Vec<_>>().join(" ");
                    let count = seen.entry((rule_id.to_owned(), path.clone(), collapsed.clone())).or_insert(0);
                    let nth = *count;
                    *count += 1;
                    fingerprint(&["code", rule_id, &path, &collapsed, &nth.to_string()])
                }
                None => {
                    without_snippet = true;
                    fingerprint(&["code", rule_id, &path, &line(&result).unwrap_or(0).to_string()])
                }
            };
            let what = rule.and_then(|rule| text(&rule["shortDescription"]).or(text(&rule["fullDescription"])).or(rule["name"].as_str())).unwrap_or(rule_id);
            let mut issue = Issue::found("semgrep", id, IssueKind::Code, path, first_sentence(what));
            issue.line = line(&result);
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

/// OSV-Scanner's lockfiles by exact name (the audits' are Cargo's, pnpm's and npm's);
/// `requirements*.txt` by pattern.
const OSV_NAMES: [&str; 16] = [
    "poetry.lock",
    "Pipfile.lock",
    "uv.lock",
    "pdm.lock",
    "go.mod",
    "pom.xml",
    "gradle.lockfile",
    "buildscript-gradle.lockfile",
    "packages.lock.json",
    "Gemfile.lock",
    "composer.lock",
    "yarn.lock",
    "bun.lock",
    "pubspec.lock",
    "mix.lock",
    "Package.resolved",
];

/// Whether OSV-Scanner reads this tracked file.
pub fn is_osv_lockfile(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    OSV_NAMES.contains(&name) || (name.starts_with("requirements") && name.ends_with(".txt"))
}

/// `1.2.3` as `[1, 2, 3]`; none for anything that is not dots between numbers.
fn dotted(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|part| part.parse::<u64>().ok()).collect()
}

/// A JSON array's items, none for anything else.
fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// A JSON array's strings, the other items left out.
fn string_list(value: &Value) -> Vec<String> {
    items(value).iter().filter_map(Value::as_str).map(str::to_owned).collect()
}

/// `osv-scanner scan source --format json`: one finding per group of aliases of one package.
pub fn osv(json: &str) -> Result<Parsed, String> {
    let output: Value = serde_json::from_str(json).map_err(|_| not_understood("OSV-Scanner"))?;
    let mut parsed = Parsed::default();
    for result in items(&output["results"]) {
        let path = relative(result["source"]["path"].as_str().unwrap_or_default());
        for entry in items(&result["packages"]) {
            for group in items(&entry["groups"]) {
                parsed.findings.extend(osv_group(&path, entry, group));
            }
        }
    }
    Ok(parsed)
}

/// The finding of one group of aliases of the package `entry`, none when the group has no id.
fn osv_group(path: &str, entry: &Value, group: &Value) -> Option<Issue> {
    let name = entry["package"]["name"].as_str().unwrap_or_default();
    let version = entry["package"]["version"].as_str().unwrap_or_default();
    let ids = string_list(&group["ids"]);
    let aliases = string_list(&group["aliases"]);
    // A group is known by its GHSA id when it has one, else by its smallest id, so an alias added
    // later does not move it.
    let advisory = ids.iter().chain(&aliases).filter(|id| id.starts_with("GHSA-")).min().or_else(|| ids.iter().min()).cloned()?;
    let named: Vec<&str> = ids.iter().chain(aliases.iter().filter(|alias| !ids.contains(alias))).map(String::as_str).collect();
    let mut issue = Issue::found(
        "osv",
        fingerprint(&["dependency", path, &advisory, &format!("{name}@{version}")]),
        IssueKind::Dependency,
        path.to_owned(),
        format!("{name} {version}: {}", named.join(", ")),
    );
    issue.link = Some(format!("https://osv.dev/{advisory}"));
    issue.severity = Some(group["max_severity"].as_str().map_or("unknown", crate::report::severity_from_score).to_owned());
    issue.package = Some(Package {
        name: name.to_owned(),
        version: version.to_owned(),
        ecosystem: entry["package"]["ecosystem"].as_str().map(str::to_owned),
        fixed_version: newest(&osv_fixed(entry, &ids, name)),
        direct: None,
    });
    Some(issue)
}

/// The versions that fix the advisories `ids` for the package `name`, each once.
fn osv_fixed(entry: &Value, ids: &[String], name: &str) -> Vec<String> {
    let mut fixed: Vec<String> = Vec::new();
    for vulnerability in items(&entry["vulnerabilities"]).iter().filter(|v| ids.iter().any(|id| v["id"] == id.as_str())) {
        for affected in items(&vulnerability["affected"]).iter().filter(|a| a["package"]["name"] == name) {
            for range in items(&affected["ranges"]) {
                for event in items(&range["events"]) {
                    if let Some(version) = event["fixed"].as_str()
                        && !fixed.iter().any(|kept| kept == version)
                    {
                        fixed.push(version.to_owned());
                    }
                }
            }
        }
    }
    fixed
}

/// The largest of `fixed` when all are dotted numbers, else the first.
fn newest(fixed: &[String]) -> Option<String> {
    let numbered: Option<Vec<(Vec<u64>, &String)>> = fixed.iter().map(|version| dotted(version).map(|parts| (parts, version))).collect();
    match numbered {
        Some(numbered) => numbered.into_iter().max_by(|a, b| a.0.cmp(&b.0)).map(|(_, version)| version.clone()),
        None => fixed.first().cloned(),
    }
}

/// TruffleHog's JSON lines: only the secrets a provider confirmed work now. `Raw` is hashed into
/// the id the plugin's own token has, and dropped; `SecretParts` is not read.
pub fn trufflehog(output: &str) -> Parsed {
    let mut parsed = Parsed::default();
    let mut skipped = 0_usize;
    for text_line in output.lines().filter(|line| !line.trim().is_empty()) {
        let Ok(found) = serde_json::from_str::<Value>(text_line) else {
            skipped += 1;
            continue;
        };
        if found["Verified"] != true {
            continue;
        }
        let git = &found["SourceMetadata"]["Data"]["Git"];
        let path = git["file"].as_str().unwrap_or_default().to_owned();
        let detector = found["DetectorName"].as_str().unwrap_or("secret");
        let raw = found["Raw"].as_str().unwrap_or_default();
        let raw_v2 = found["RawV2"].as_str().unwrap_or_default();
        let id = if raw_v2.is_empty() {
            token_id(&path, raw)
        } else {
            // A pair (an AWS key id and its secret) is not a token of the plugin's own shape.
            fingerprint(&["secret", "trufflehog", detector, &path, raw, raw_v2])
        };
        let what = match found["ExtraData"]["token_type"].as_str() {
            Some(kind) => format!("{detector} credential: {kind}"),
            None => format!("{detector} credential"),
        };
        let mut issue = Issue::found("trufflehog", id, IssueKind::Secret, path, what);
        issue.line = git["line"].as_u64().and_then(|line| u32::try_from(line).ok());
        issue.commit = git["commit"].as_str().map(|sha| sha.chars().take(7).collect());
        issue.rule = Some(detector.to_owned());
        issue.verified = Some(true);
        issue.link = found["ExtraData"]["rotation_guide"].as_str().and_then(https);
        parsed.findings.push(issue);
    }
    if skipped > 0 {
        parsed.notes.push(format!("TruffleHog printed {skipped} line{} not understood, skipped.", if skipped == 1 { "" } else { "s" }));
    }
    parsed
}

/// The message of an audit that answered `{"error": …}`.
fn audit_error(json: &str) -> Option<String> {
    let value: Value = serde_json::from_str(json).ok()?;
    let error = value.get("error")?;
    Some(error.get("message").or_else(|| error.get("summary")).and_then(Value::as_str).map_or_else(|| error.to_string(), str::to_owned))
}
