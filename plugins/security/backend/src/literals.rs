//! Secrets written into the files that build and run the project : a Dockerfile's `ENV` or `ARG`, a compose file's `environment:`, a CI
//! workflow's `env:`, given a literal value rather than read from the environment. Read line by
//! line, not parsed; only a name that says it is a secret counts, and only a value that is
//! neither a reference nor a placeholder.

use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::report::{Issue, IssueKind, fingerprint, marked_on};
use crate::shapes::is_placeholder;

/// Files past this are not build or CI files anyone writes by hand.
const MAX_FILE_BYTES: u64 = 512 * 1024;

/// Whether the file at `path`, relative to the repository's top, builds or runs the project.
pub fn is_build_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let lower = name.to_ascii_lowercase();
    let yaml = lower.ends_with(".yml") || lower.ends_with(".yaml");
    lower == "dockerfile"
        || lower.starts_with("dockerfile.")
        || lower.ends_with(".dockerfile")
        || lower == "containerfile"
        || (yaml
            && (lower.starts_with("compose")
                || lower.starts_with("docker-compose")
                || lower == ".gitlab-ci.yml"
                || lower.starts_with("azure-pipelines")
                || lower == "bitbucket-pipelines.yml"))
        || (yaml && (path.starts_with(".github/workflows/") || path.contains("/.github/workflows/")))
        || path == ".circleci/config.yml"
}

fn docker_line() -> &'static Regex {
    static LINE: OnceLock<Regex> = OnceLock::new();
    LINE.get_or_init(|| Regex::new(r"^\s*(?i:ENV|ARG)\s+([A-Za-z_][A-Za-z0-9_.-]*)(?:=|\s+)(.*)$").expect("a valid pattern"))
}

fn yaml_line() -> &'static Regex {
    static LINE: OnceLock<Regex> = OnceLock::new();
    LINE.get_or_init(|| Regex::new(r#"^\s*(?:-\s*)?["']?([A-Za-z_][A-Za-z0-9_.-]*)["']?\s*[:=]\s*(.*)$"#).expect("a valid pattern"))
}

fn secret_name() -> &'static Regex {
    static NAME: OnceLock<Regex> = OnceLock::new();
    NAME.get_or_init(|| Regex::new(r"(?i)(passw(or)?d|pwd|secret|token|api[_-]?key|access[_-]?key|private[_-]?key|credential)").expect("a valid pattern"))
}

/// The literal secrets in the build and CI files among `paths`, read under `root`. A file that
/// cannot be read is skipped: it is gone, or it is not text.
pub fn find<'a>(root: &Path, paths: impl Iterator<Item = &'a str>) -> Vec<Issue> {
    let mut issues = Vec::new();
    for path in paths.filter(|path| is_build_file(path)) {
        let file = path.split('/').fold(root.to_path_buf(), |p, s| p.join(s));
        if !std::fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE_BYTES) {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&file) {
            issues.extend(in_file(path, &text));
        }
    }
    issues
}

/// The literal secrets in one build or CI file's `text`.
pub fn in_file(path: &str, text: &str) -> Vec<Issue> {
    let lower = path.to_ascii_lowercase();
    let docker = !lower.ends_with(".yml") && !lower.ends_with(".yaml");
    let pattern = if docker { docker_line() } else { yaml_line() };
    let mut issues = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let Some(captures) = pattern.captures(line) else {
            continue;
        };
        let name = &captures[1];
        let value = literal_value(&captures[2]);
        // `POSTGRES_PASSWORD_FILE` names where the secret is, not the secret.
        let is_secret_name =
            secret_name().is_match(name) && !["_FILE", "_PATH", "_URL", "_ENDPOINT"].iter().any(|suffix| name.to_ascii_uppercase().ends_with(suffix));
        if !is_secret_name || value.is_empty() || is_placeholder(value) || is_not_a_secret(value) {
            continue;
        }
        let mut issue = Issue::new(fingerprint(&["literal", path, name, value]), IssueKind::Literal, path.to_owned(), format!("{name} set to a literal value"));
        issue.line = u32::try_from(index + 1).ok();
        issue.accepted = marked_on(line);
        issues.push(issue);
    }
    issues
}

/// The value as written, without its quotes or a trailing comment.
fn literal_value(raw: &str) -> &str {
    let raw = raw.trim();
    let raw = raw.split(" #").next().unwrap_or(raw).trim();
    raw.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).or_else(|| raw.strip_prefix('\'').and_then(|rest| rest.strip_suffix('\''))).unwrap_or(raw)
}

/// A value no secret takes: a YAML block or flag, a mapping still to come, a number.
fn is_not_a_secret(value: &str) -> bool {
    matches!(value.to_ascii_lowercase().as_str(), "|" | ">" | "|-" | ">-" | "true" | "false" | "yes" | "no" | "null" | "~" | "[]" | "{}")
        || value.parse::<f64>().is_ok()
}
