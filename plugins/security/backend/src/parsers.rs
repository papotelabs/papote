//! What the scanners print, read into findings. The SARIF reports (Gitleaks, Trivy, Semgrep) are
//! in `parsers/sarif.rs`.
//!
//! **The audits** (`cargo audit`, `pnpm audit`, `npm audit`) exit non-zero when they find
//! something, so the exit code says nothing: stdout being the JSON expected is what tells.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

use crate::report::{Issue, IssueKind, Package, fingerprint, severity_of, token_id};

mod sarif;

/// Why a scanner's output was not understood, carrying none of it.
fn not_understood(tool: &str) -> String {
    format!("{tool}'s output was not understood (not the JSON expected)")
}

pub use sarif::{gitleaks, semgrep, trivy_config, trivy_image};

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

/// pnpm's switch that keeps it from fetching and running the pnpm version a `packageManager` field
/// (or the repository's `.npmrc`) asks for: the audit runs the pnpm the person installed.
pub const PNPM_NO_SWITCH: &str = "--config.manage-package-manager-versions=false";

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
            Self::Pnpm => ("pnpm", args(&["audit", "--json", PNPM_NO_SWITCH])),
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

/// An `https` URL, or nothing: a link goes to the person's browser.
pub(crate) fn https(url: &str) -> Option<String> {
    let url = url.trim();
    (url.starts_with("https://") && url.len() > "https://".len()).then(|| url.to_owned())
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
