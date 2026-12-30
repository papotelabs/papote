//! Reading what a finished step printed into its job (wiki: Security plugin › Slices, S3), one
//! function per kind of step. Each answers `Ok(true)` when the step gave a result, `Ok(false)`
//! when it only left a note or queued more steps, and `Err` when the job must fail.

use super::kept::{add, add_findings};
use super::run::{docker_failure, first_line};
use super::steps::{Kind, Step, TRIVY_CONFIG_ARG, strings, trivy_timeout};
use super::{Ended, Running, Spawn};
use crate::parsers::{self, Manager};

/// The arguments of `trivy image` before the image it scans; it runs here only, so `--config`
/// names Security's empty configuration, never the repository's `trivy.yaml`.
const TRIVY_IMAGE_ARGS: [&str; 11] =
    ["image", "--config", TRIVY_CONFIG_ARG, "--image-src", "docker", "--format", "sarif", "--quiet", "--skip-version-check", "--scanners", "vuln,secret"];

pub(super) fn gitleaks(job: &mut Running, step: &Step, ended: &Ended, stdout: &str, stderr: &str) -> Result<bool, String> {
    gitleaks_ran(&step.kind, ended, stderr)?;
    add(job, parsers::gitleaks(stdout, step.kind == Kind::GitleaksGit)?);
    Ok(true)
}

/// Whether Gitleaks read what it was given, from its exit code and its log, never its output (it
/// may hold a secret).
fn gitleaks_ran(kind: &Kind, ended: &Ended, stderr: &str) -> Result<(), String> {
    if ended.exit_code != Some(0) {
        return Err(format!("Gitleaks failed reading {}: {}", kind.label(), first_line(stderr)));
    }
    // Git refused the repository or died: Gitleaks logs it, scans 0 commits and still exits 0.
    match git_fatal(stderr) {
        Some(fatal) => Err(format!("Gitleaks failed reading {}: git said {fatal}", kind.label())),
        None => Ok(()),
    }
}

/// Git's own `fatal:` line, as Gitleaks logs it (`ERR [git] fatal: …`), credentials taken out, cut.
fn git_fatal(stderr: &str) -> Option<String> {
    let line = stderr.lines().find_map(|line| line.split_once("[git] fatal:").map(|(_, rest)| rest.trim()))?;
    Some(crate::paths::redact(&format!("fatal: {line}")).chars().take(ERROR_CHARS).collect())
}

pub(super) fn audit(job: &mut Running, manager: Manager, lockfile: &str, stdout: &str, stderr: &str) -> Result<bool, String> {
    match parsers::audit(manager, lockfile, stdout, stderr) {
        Ok(found) => {
            add_findings(job, found);
            Ok(true)
        }
        Err(note) => {
            job.notes.push(note);
            Ok(false)
        }
    }
}

/// The compose file's images, each a trivy step queued before the file's next step. An image
/// that starts with `-` would be read by trivy as an option: it is a note, never a step.
pub(super) fn compose(job: &mut Running, file: &str, ended: &Ended, stdout: &str, stderr: &str) -> bool {
    if ended.exit_code != Some(0) {
        let no_compose = stderr.contains("unknown shorthand flag") || stderr.contains("is not a docker command");
        let why = if no_compose {
            "this Docker has no Compose plugin (`docker compose`): install Docker Compose v2".to_owned()
        } else {
            docker_failure(ended, stderr).unwrap_or_else(|| first_line(stderr))
        };
        job.notes.push(format!("{file}: docker compose could not read it: {why}"));
        return false;
    }
    let mut queued = Vec::new();
    for image in stdout.lines().map(str::trim).filter(|image| !image.is_empty()) {
        if job.images.iter().any(|seen| seen == image) {
            continue;
        }
        if image.starts_with('-') {
            job.notes.push(format!("{file}: an image name that starts with - was not scanned"));
            continue;
        }
        job.images.push(image.to_owned());
        let mut args = strings(&TRIVY_IMAGE_ARGS);
        args.extend(["--timeout".to_owned(), trivy_timeout(job.timeout_ms), image.to_owned()]);
        queued.push(Step {
            kind: Kind::TrivyImage(image.to_owned()),
            spawn: Spawn { program: "trivy".to_owned(), args, cwd: crate::git::WORKSPACE.to_owned(), timeout_ms: job.timeout_ms },
            // It reads Docker's images through the socket, which no container gets.
            docker: None,
        });
    }
    job.count += queued.len();
    let none = queued.is_empty();
    for step in queued.into_iter().rev() {
        job.steps.push_front(step);
    }
    // A file read that names no new image is a result; one that does waits for its scans.
    none
}

pub(super) fn trivy_image(job: &mut Running, image: &str, ended: &Ended, stdout: &str, stderr: &str) -> Result<bool, String> {
    // `--image-src docker`: an image not built here is not pulled, and is a note.
    if ended.exit_code != Some(0) && !stdout.trim_start().starts_with('{') {
        job.notes.push(format!("{image} was not scanned: {}", trivy_error(stderr)));
        return Ok(false);
    }
    let parsed = parsers::trivy_image(stdout, image).map_err(|message| format!("{message}: {}", trivy_error(stderr)))?;
    add(job, parsed);
    Ok(true)
}

pub(super) fn trufflehog(job: &mut Running, ended: &Ended, stdout: &str, stderr: &str) -> Result<bool, String> {
    let parsed = parsers::trufflehog(stdout);
    if ended.exit_code != Some(0) && parsed.findings.is_empty() {
        return Err(format!("TruffleHog failed: {}", trufflehog_error(stderr).unwrap_or_else(|| first_line(stderr))));
    }
    add(job, parsed);
    Ok(true)
}

/// The most a scanner's own error message is cut to.
const ERROR_CHARS: usize = 600;

/// `<msg>: <error>` of the last JSON log record TruffleHog wrote at level `error` or `fatal`.
fn trufflehog_error(stderr: &str) -> Option<String> {
    let record = stderr.lines().rev().find_map(|line| {
        let record: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
        matches!(record["level"].as_str(), Some("error" | "fatal")).then_some(record)
    })?;
    let text = |key: &str| record[key].as_str().map(str::trim).filter(|text| !text.is_empty());
    let message = match (text("msg"), text("error")) {
        (Some(msg), Some(error)) => format!("{msg}: {error}"),
        (Some(only), None) | (None, Some(only)) => only.to_owned(),
        (None, None) => return None,
    };
    Some(crate::paths::redact(&message).chars().take(ERROR_CHARS).collect())
}

/// The message of the last `FATAL` or `ERROR` line of Trivy's log (`<time>\t<LEVEL>\t<text>…`),
/// without the time and the level; its first line when it has none.
fn trivy_error(stderr: &str) -> String {
    let message = stderr.lines().rev().find_map(|line| {
        let mut parts = line.trim().split('\t');
        let (_time, level) = (parts.next()?, parts.next()?);
        matches!(level, "FATAL" | "ERROR").then(|| parts.map(str::trim).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(": "))
    });
    match message.filter(|message| !message.is_empty()) {
        Some(message) => crate::paths::redact(&message).chars().take(ERROR_CHARS).collect(),
        None => first_line(stderr),
    }
}

/// OSV-Scanner, Trivy's config scan and Semgrep: whether stdout parses says they ran (OSV-Scanner
/// exits 1 when it found something).
pub(super) fn parsed_report(job: &mut Running, step: &Step, stdout: &str, stderr: &str) -> Result<bool, String> {
    let parsed = match step.kind {
        Kind::Osv => parsers::osv(stdout),
        Kind::TrivyConfig => parsers::trivy_config(stdout),
        _ => parsers::semgrep(stdout),
    };
    let said = if step.kind == Kind::TrivyConfig { trivy_error(stderr) } else { first_line(stderr) };
    let parsed = parsed.map_err(|message| format!("{message}; {} said: {said}", step.kind.tool()))?;
    add(job, parsed);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trufflehog_says_the_last_error_records_message_and_error_whole() {
        let error = format!("failed to scan Git: {}", "x".repeat(400));
        let info = r#"{"level":"info","ts":"2026-12-07T10:00:00Z","logger":"trufflehog","msg":"running source"}"#;
        let first = r#"{"level":"error","ts":"2026-12-07T10:00:01Z","logger":"trufflehog","msg":"error running scan","error":"first"}"#;
        let last = format!(r#"{{"level":"error","ts":"2026-12-07T10:00:02Z","logger":"trufflehog","msg":"error running scan","error":"{error}"}}"#);
        let stderr = format!("{info}\n{first}\n{last}\n");
        assert_eq!(trufflehog_error(&stderr), Some(format!("error running scan: {error}")));
    }

    #[test]
    fn trufflehog_error_is_capped_and_absent_without_an_error_record() {
        let long = format!(r#"{{"level":"fatal","msg":"boom","error":"{}"}}"#, "y".repeat(900));
        assert_eq!(trufflehog_error(&long).map(|text| text.chars().count()), Some(ERROR_CHARS));
        assert_eq!(trufflehog_error("plain text\n{\"level\":\"info\",\"msg\":\"ok\"}\n"), None);
    }

    #[test]
    fn a_git_refusal_gitleaks_logs_is_a_failure_not_an_empty_history() {
        // What gitleaks 8.30.1 printed in the scanners image before /src was a safe.directory.
        let stderr = "9:37AM ERR [git] fatal: detected dubious ownership in repository at '/src'\n9:37AM ERR [git] To add an exception for this directory, call:\n9:37AM ERR error=\"stderr is not empty\"\n9:37AM INF 0 commits scanned.\n";
        assert_eq!(git_fatal(stderr).as_deref(), Some("fatal: detected dubious ownership in repository at '/src'"));
        let ended = Ended { exit_code: Some(0), ..Ended::default() };
        let error = gitleaks_ran(&Kind::GitleaksGit, &ended, stderr).unwrap_err();
        assert_eq!(error, "Gitleaks failed reading the history: git said fatal: detected dubious ownership in repository at '/src'");
        let clean = "9:37AM INF 12 commits scanned.\n9:37AM INF no leaks found\n";
        assert_eq!(git_fatal(clean), None);
        assert_eq!(gitleaks_ran(&Kind::GitleaksGit, &ended, clean), Ok(()));
    }

    #[test]
    fn trivy_error_drops_the_time_and_the_level() {
        let stderr = "2026-12-07T10:00:00Z\tINFO\tNumber of language-specific files\tnum=0\n2026-12-07T10:05:00Z\tFATAL\tFatal error\trun error: dockerfile scan error: scan config error: context deadline exceeded\n";
        assert_eq!(trivy_error(stderr), "Fatal error: run error: dockerfile scan error: scan config error: context deadline exceeded");
        assert_eq!(trivy_error("just words\nmore\n"), "just words");
    }
}
