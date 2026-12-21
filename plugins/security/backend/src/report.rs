//! What the plugin answers with: the findings, each with the id the
//! allowlist knows it by, and what could not be checked. A finding names where it is and what it
//! is, never the value: the answer travels into conversations.

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub findings: Vec<Issue>,
    /// Whether findings past a check's limit were left out.
    pub truncated: bool,
    /// What could not be checked, and why, one sentence each.
    pub notes: Vec<String>,
    /// The [`value_digest`] of every token the files hold now (HEAD, the index, the work tree):
    /// the history leaves those out, since the report already names them. Never sent.
    #[serde(skip)]
    pub current: std::collections::HashSet<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    /// A digest of what the finding is about: stays when lines move, and a token keeps it from
    /// staged to committed to history.
    pub id: String,
    pub kind: IssueKind,
    /// Relative to the repository's top, with `/`; for git's config, `.git/config`.
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// What it is, in words. Never the value.
    pub what: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accepted: Option<Acceptance>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<String>,
    pub found_by: Vec<String>,
    /// For what HEAD holds: whether HEAD is on a remote branch, so anyone with the repository
    /// has it (decision 2, d). None for what HEAD does not hold, or when it is not known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pushed: Option<bool>,
    /// The scanner's rule id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// Where to read more: an advisory, a rule's page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// A dependency finding's package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<Package>,
    /// One sentence on how to fix it, when the scanner's rule says. Never code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    /// `true` when TruffleHog's provider confirmed the credential works now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
    /// The image, for an image's vulnerability or a secret baked into one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
}

impl Issue {
    /// An open finding of the plugin's own checks.
    pub fn new(id: String, kind: IssueKind, path: String, what: String) -> Self {
        Self::found("plugin", id, kind, path, what)
    }

    /// An open finding of `source` (`plugin`, `gitleaks`, `cargo-audit`…).
    pub fn found(source: &str, id: String, kind: IssueKind, path: String, what: String) -> Self {
        Self {
            id,
            kind,
            path,
            line: None,
            commit: None,
            what,
            accepted: None,
            severity: None,
            found_by: vec![source.to_owned()],
            pushed: None,
            rule: None,
            link: None,
            package: None,
            fix: None,
            verified: None,
            image: None,
        }
    }
}

/// The package a dependency finding is about.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ecosystem: Option<String>,
    /// The version to move to, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_version: Option<String>,
    /// Whether the project depends on it itself; none when the tool does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct: Option<bool>,
}

/// A severity from a tool's word (`HIGH`, `moderate`, `info`): critical, high, medium, low or
/// unknown.
pub fn severity_of(word: &str) -> &'static str {
    match word.trim().to_ascii_lowercase().as_str() {
        "critical" => "critical",
        "high" => "high",
        "medium" | "moderate" => "medium",
        "low" | "info" => "low",
        _ => "unknown",
    }
}

/// A severity from a CVSS score: 9.0 and up critical, 7.0 high, 4.0 medium, above 0 low; none,
/// unreadable or zero unknown.
pub fn severity_from_score(score: &str) -> &'static str {
    match score.trim().parse::<f64>() {
        Ok(score) if score >= 9.0 => "critical",
        Ok(score) if score >= 7.0 => "high",
        Ok(score) if score >= 4.0 => "medium",
        Ok(score) if score > 0.0 => "low",
        _ => "unknown",
    }
}

/// Most severe first, for sorting and keeping the worst.
pub fn severity_rank(severity: Option<&str>) -> u8 {
    match severity {
        Some("critical") => 0,
        Some("high") => 1,
        Some("medium") => 2,
        Some("low") => 3,
        _ => 4,
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum IssueKind {
    /// A credential file git tracks.
    Committed,
    /// A credential file neither tracked nor ignored: `git add .` commits it.
    Unignored,
    /// A committed line that looks like a token.
    Token,
    /// A staged line that looks like a token.
    Staged,
    /// A line only on disk that looks like a token.
    Uncommitted,
    /// A token a past commit added and the files no longer hold.
    History,
    /// A remote whose URL holds a password or a token.
    Remote,
    /// git told to keep passwords in clear on disk.
    CredentialStore,
    /// A secret-looking setting given a literal value in a build or CI file.
    Literal,
    Dependency,
    Secret,
    Code,
    Misconfiguration,
    ImageVulnerability,
}

impl IssueKind {
    /// What the tab lists under Secrets.
    pub fn is_leak(self) -> bool {
        !matches!(self, Self::Dependency | Self::Code | Self::Misconfiguration | Self::ImageVulnerability)
    }
}

/// Why a finding was marked safe.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Acceptance {
    pub rule: Rule,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<By>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// The file or folder the entry names, for [`Rule::Path`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Rule {
    /// An allowlist entry naming the finding's id.
    Issue,
    /// An allowlist entry naming its file, or a folder it is in.
    Path,
    /// A marker on its line.
    Line,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum By {
    Person,
    Agent,
    /// What a finding read from the committed allowlist shows: the file's own claim about who
    /// marked it, which anyone who can edit the file can write, so it is not shown as verified.
    File,
}

/// What a line says to be left alone.
pub const LINE_MARKERS: [&str; 1] = ["papote:allow-secret"];

/// The acceptance of a finding on `line`, if the line carries a marker.
pub fn marked_on(line: &str) -> Option<Acceptance> {
    LINE_MARKERS.iter().find(|marker| line.contains(*marker)).map(|marker| Acceptance {
        rule: Rule::Line,
        reason: format!("marked {marker} on its line"),
        by: None,
        at: None,
        path: None,
    })
}

/// A finding's id: the first 16 hex digits of the HMAC-SHA-256, under the repository's salt
/// (`salt.rs`), of `parts`, NUL-separated.
pub fn fingerprint(parts: &[&str]) -> String {
    let mut message = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            message.push(0);
        }
        message.extend_from_slice(part.as_bytes());
    }
    crate::salt::mac(&message).iter().take(8).map(|byte| format!("{byte:02x}")).collect()
}

/// Whether `id` could be one [`fingerprint`] made.
pub fn is_fingerprint(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// A token's whole SHA-256, in hex: what the history keeps on disk in its place, to tell a token
/// the files still hold from one they no longer do. The token itself is never written.
pub fn value_digest(value: &str) -> String {
    Sha256::digest(value.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The id of a token in `path`, the same staged, committed or in the history.
pub fn token_id(path: &str, value: &str) -> String {
    fingerprint(&["token", path, value])
}
