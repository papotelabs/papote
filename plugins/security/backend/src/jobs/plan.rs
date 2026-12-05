//! The steps a scanner's start plans (wiki: Security plugin › Slices, S3): which programs run, in
//! which folder, from what the repository tracks. Split from `jobs.rs`, one function per scanner.

use std::collections::VecDeque;
use std::path::Path;

use super::{
    Kind, Network, OSV_IMAGE, SEMGREP_IMAGE, Spawn, Step, TRIVY_IMAGE, TRIVY_VOLUME, TRUFFLEHOG_IMAGE, file_url, gitleaks_step, is_compose_file, scanner_step,
    strings,
};
use crate::git::{Git, Repo};
use crate::parsers::{self, Manager};
use crate::scanner::Scanner;

/// What every scanner's plan reads besides the repository's files.
pub struct Plan<'a> {
    pub repo: &'a Repo,
    pub root: &'a Path,
    pub workspace: &'a str,
    pub timeout_ms: u32,
    pub docker_allowed: bool,
    pub started_at: u64,
}

/// The steps of a plan, and the notes saying what it could not plan.
#[derive(Default)]
pub struct Steps {
    pub steps: VecDeque<Step>,
    pub notes: Vec<String>,
}

/// The tracked files, as git lists them from the top (`-z`, whole paths).
fn tracked(git: &mut Git) -> Result<Vec<String>, String> {
    let listed = git.ok(&["ls-files", "-z", "--full-name"])?;
    Ok(listed.split('\0').filter(|path| !path.is_empty()).map(str::to_owned).collect())
}

/// The steps `scanner` runs on the repository.
pub fn steps_for(git: &mut Git, scanner: Scanner, plan: &Plan) -> Result<Steps, String> {
    Ok(match scanner {
        Scanner::Gitleaks => gitleaks(plan),
        Scanner::Dependencies => dependencies(&tracked(git)?, plan),
        Scanner::Osv => osv(&tracked(git)?, plan),
        Scanner::Trufflehog => trufflehog(plan),
        Scanner::TrivyConfig => trivy_config(plan),
        Scanner::Semgrep => semgrep(plan),
        Scanner::TrivyImage => trivy_image(&tracked(git)?),
    })
}

fn gitleaks(plan: &Plan) -> Steps {
    let mut out = Steps::default();
    if plan.repo.unborn {
        out.notes.push("Gitleaks did not read the history: there is no commit yet.".to_owned());
    } else {
        out.steps.push_back(gitleaks_step(Kind::GitleaksGit, plan.timeout_ms, plan.docker_allowed, plan.started_at));
    }
    out.steps.push_back(gitleaks_step(Kind::GitleaksDir, plan.timeout_ms, plan.docker_allowed, plan.started_at));
    out
}

fn dependencies(files: &[String], plan: &Plan) -> Steps {
    let mut out = Steps::default();
    for lockfile in files {
        let Some(manager) = Manager::of(lockfile) else { continue };
        let folder = lockfile.rsplit_once('/').map_or("", |(folder, _)| folder);
        let cwd = if folder.is_empty() { crate::git::WORKSPACE.to_owned() } else { format!("{}/{folder}", crate::git::WORKSPACE) };
        let (program, args) = manager.command();
        out.steps.push_back(Step {
            kind: Kind::Audit(manager, lockfile.clone()),
            spawn: Spawn { program: program.to_owned(), args, cwd, timeout_ms: plan.timeout_ms },
            docker: None,
        });
    }
    if out.steps.is_empty() {
        out.notes.push("No Cargo.lock, pnpm-lock.yaml or package-lock.json is tracked: there is nothing for the audits to read.".to_owned());
    }
    out
}

fn osv(files: &[String], plan: &Plan) -> Steps {
    let mut out = Steps::default();
    let lockfiles: Vec<&String> = files.iter().filter(|path| parsers::is_osv_lockfile(path)).collect();
    if lockfiles.is_empty() {
        out.notes.push(
            "No lockfile OSV-Scanner reads is tracked (Python, Go, Java, .NET, Ruby, PHP, yarn, bun, Dart, Elixir, Swift): there is nothing for it to read."
                .to_owned(),
        );
        return out;
    }
    let tool = |repository: &str| {
        let mut args = strings(&["scan", "source", "--format", "json"]);
        for lockfile in &lockfiles {
            args.push("-L".to_owned());
            args.push(format!("{repository}/{lockfile}"));
        }
        args
    };
    // It asks osv.dev and deps.dev.
    out.steps.push_back(scanner_step(Kind::Osv, "osv-scanner", OSV_IMAGE, Network::Needed, &[], tool, plan.timeout_ms, plan.docker_allowed, plan.started_at));
    out
}

fn trufflehog(plan: &Plan) -> Steps {
    let mut out = Steps::default();
    if plan.repo.unborn {
        out.notes.push("TruffleHog did not read the history: there is no commit yet.".to_owned());
        return out;
    }
    let url = file_url(plan.workspace);
    let tool = |repository: &str| {
        let url = if repository == "/src" { "file:///src".to_owned() } else { url.clone() };
        strings(&["git", &url, "--json", "--results=verified", "--no-update"])
    };
    // `--results=verified`: each secret is sent to its service, which the person accepted.
    let step =
        scanner_step(Kind::Trufflehog, "trufflehog", TRUFFLEHOG_IMAGE, Network::Needed, &[], tool, plan.timeout_ms, plan.docker_allowed, plan.started_at);
    out.steps.push_back(step);
    out
}

fn trivy_config(plan: &Plan) -> Steps {
    let volume = format!("{TRIVY_VOLUME}:/root/.cache/trivy");
    let tool = |repository: &str| strings(&["config", "--format", "sarif", "--quiet", "--skip-version-check", repository]);
    // It downloads its checks.
    let step =
        scanner_step(Kind::TrivyConfig, "trivy", TRIVY_IMAGE, Network::Needed, &["-v", &volume], tool, plan.timeout_ms, plan.docker_allowed, plan.started_at);
    Steps { steps: VecDeque::from([step]), notes: Vec::new() }
}

fn semgrep(plan: &Plan) -> Steps {
    // The project's own rules replace the registry's default set.
    let config = if plan.root.join(".semgrep.yml").is_file() {
        ".semgrep.yml"
    } else if plan.root.join(".semgrep").is_dir() {
        ".semgrep"
    } else {
        "p/default"
    };
    let tool = |_: &str| strings(&["scan", "--config", config, "--sarif", "--metrics=off", "--quiet", "--disable-version-check", "--timeout", "30", "."]);
    // Only the registry's rules are fetched; the project's own, metrics and the version check off, need none.
    let network = if config == "p/default" { Network::Needed } else { Network::None };
    let step = scanner_step(Kind::Semgrep, "semgrep", SEMGREP_IMAGE, network, &["-w", "/src"], tool, plan.timeout_ms, plan.docker_allowed, plan.started_at);
    Steps { steps: VecDeque::from([step]), notes: Vec::new() }
}

fn trivy_image(files: &[String]) -> Steps {
    let mut out = Steps::default();
    for file in files.iter().filter(|path| is_compose_file(path)) {
        let spawn = Spawn {
            program: "docker".to_owned(),
            args: strings(&["compose", "-f", file, "config", "--images"]),
            cwd: crate::git::WORKSPACE.to_owned(),
            timeout_ms: 20_000,
        };
        out.steps.push_back(Step { kind: Kind::ComposeImages(file.clone()), spawn, docker: None });
    }
    if out.steps.is_empty() {
        out.notes.push("No compose file is tracked: there is no built image to scan.".to_owned());
    }
    out
}
