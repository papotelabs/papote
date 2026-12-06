//! Reading what a finished step printed into its job (wiki: Security plugin › Slices, S3), one
//! function per kind of step. Each answers `Ok(true)` when the step gave a result, `Ok(false)`
//! when it only left a note or queued more steps, and `Err` when the job must fail.

use super::{Ended, Kind, Running, Spawn, Step, add, docker_failure, first_line, strings};
use crate::parsers::{self, Manager};

/// The arguments of `trivy image` before the image it scans.
const TRIVY_IMAGE_ARGS: [&str; 9] = ["image", "--image-src", "docker", "--format", "sarif", "--quiet", "--skip-version-check", "--scanners", "vuln,secret"];

pub(super) fn gitleaks(job: &mut Running, step: &Step, ended: &Ended, stdout: &str, stderr: &str) -> Result<bool, String> {
    if ended.exit_code != Some(0) {
        // Not the output: it may hold a secret. Gitleaks's own first error line.
        return Err(format!("Gitleaks failed reading {}: {}", step.kind.label(), first_line(stderr)));
    }
    let parsed = parsers::gitleaks(stdout, step.kind == Kind::GitleaksGit)?;
    job.findings.extend(parsed.findings);
    for note in parsed.notes {
        if !job.notes.contains(&note) {
            job.notes.push(note);
        }
    }
    Ok(true)
}

pub(super) fn audit(job: &mut Running, manager: Manager, lockfile: &str, stdout: &str, stderr: &str) -> Result<bool, String> {
    match parsers::audit(manager, lockfile, stdout, stderr) {
        Ok(found) => {
            job.findings.extend(found);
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
        args.push(image.to_owned());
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
        job.notes.push(format!("{image} was not scanned: {}", first_line(stderr)));
        return Ok(false);
    }
    let parsed = parsers::trivy_image(stdout, image).map_err(|message| format!("{message}: {}", first_line(stderr)))?;
    add(job, parsed);
    Ok(true)
}

pub(super) fn trufflehog(job: &mut Running, ended: &Ended, stdout: &str, stderr: &str) -> Result<bool, String> {
    let parsed = parsers::trufflehog(stdout);
    if ended.exit_code != Some(0) && parsed.findings.is_empty() {
        return Err(format!("TruffleHog failed: {}", first_line(stderr)));
    }
    add(job, parsed);
    Ok(true)
}

/// OSV-Scanner, Trivy's config scan and Semgrep: whether stdout parses says they ran (OSV-Scanner
/// exits 1 when it found something).
pub(super) fn parsed_report(job: &mut Running, step: &Step, stdout: &str, stderr: &str) -> Result<bool, String> {
    let parsed = match step.kind {
        Kind::Osv => parsers::osv(stdout),
        Kind::TrivyConfig => parsers::trivy_config(stdout),
        _ => parsers::semgrep(stdout),
    };
    let parsed = parsed.map_err(|message| format!("{message}; {} said: {}", step.kind.tool(), first_line(stderr)))?;
    add(job, parsed);
    Ok(true)
}
