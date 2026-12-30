//! The steps a scanner's start plans (wiki: Security plugin › Slices, S3): which programs run, in
//! which folder, from what the repository tracks. Split from `jobs.rs`, one function per scanner.

use std::collections::VecDeque;
use std::path::Path;

use super::Spawn;
use super::ignored;
use super::steps::{
    CARGO_CACHE, InDocker, Kind, Network, Step, TRIVY_CACHE, TRIVY_CONFIG_ARG, TRIVY_SKIP_DIRS, file_url, gitleaks_step, is_compose_file, scanner_step,
    strings, trivy_timeout,
};
use crate::container::Container;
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
        Scanner::Gitleaks => walking(git, |hidden| gitleaks(plan, hidden)),
        Scanner::Dependencies => dependencies(&tracked(git)?, plan),
        Scanner::Osv => osv(&tracked(git)?, plan),
        Scanner::Trufflehog => trufflehog(plan),
        Scanner::TrivyConfig => walking(git, |hidden| trivy_config(plan, hidden)),
        Scanner::Semgrep => walking(git, |hidden| semgrep(plan, hidden)),
        Scanner::TrivyImage => trivy_image(&tracked(git)?),
    })
}

/// The steps of a scanner that walks the workspace folder, planned with the folders git ignores
/// (`ignored.rs`), which it does not read.
fn walking(git: &mut Git, planned: impl FnOnce(&[String]) -> Steps) -> Steps {
    let ignored = ignored::ignored(git);
    let mut out = planned(&ignored.folders);
    out.notes.extend(ignored.note);
    out
}

/// `step`, whose container does not see the `hidden` folders.
fn hiding(mut step: Step, hidden: &[String]) -> Step {
    if let Some(container) = step.docker.as_mut() {
        container.hide = hidden.to_vec();
    }
    step
}

/// The history, then the files. Gitleaks has no option to skip a folder: here it reads the ignored
/// ones too; in a container they are hidden.
fn gitleaks(plan: &Plan, hidden: &[String]) -> Steps {
    let mut out = Steps::default();
    if plan.repo.unborn {
        out.notes.push("Gitleaks did not read the history: there is no commit yet.".to_owned());
    } else {
        out.steps.push_back(gitleaks_step(Kind::GitleaksGit, plan.timeout_ms, plan.docker_allowed));
    }
    out.steps.push_back(hiding(gitleaks_step(Kind::GitleaksDir, plan.timeout_ms, plan.docker_allowed), hidden));
    out
}

/// An audit's container: the program run on the lockfile's folder under `/src` (a container only
/// starts in `/src`, so the folder is an argument), over the network. cargo-audit keeps its
/// advisory database in a volume.
fn audit_container(manager: Manager, folder: &str, timeout_ms: u32) -> Container {
    let dir = if folder.is_empty() { "/src".to_owned() } else { format!("/src/{folder}") };
    let argv = match manager {
        Manager::Cargo => strings(&["cargo-audit", "audit", "--json", "--file", &format!("{dir}/Cargo.lock")]),
        Manager::Pnpm => strings(&["pnpm", "--dir", &dir, "audit", "--json", parsers::PNPM_NO_SWITCH]),
        Manager::Npm => strings(&["npm", "--prefix", &dir, "audit", "--json"]),
    };
    Container { argv, network: true, workdir: false, cache: (manager == Manager::Cargo).then_some(CARGO_CACHE), timeout_ms, hide: Vec::new() }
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
            docker: plan.docker_allowed.then(|| audit_container(manager, folder, plan.timeout_ms)),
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
    out.steps.push_back(scanner_step(Kind::Osv, "osv-scanner", InDocker::new(Network::Needed), tool, plan.timeout_ms, plan.docker_allowed));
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
    out.steps.push_back(scanner_step(Kind::Trufflehog, "trufflehog", InDocker::new(Network::Needed), tool, plan.timeout_ms, plan.docker_allowed));
    out
}

fn trivy_config(plan: &Plan, hidden: &[String]) -> Steps {
    // Trivy's own `--timeout` is 5 minutes: Security's limit rules, and the folders that are never
    // the project's infrastructure (build output, dependencies, git's objects, what git ignores)
    // are not walked.
    let timeout = trivy_timeout(plan.timeout_ms);
    let skip = ignored::skip_dirs(TRIVY_SKIP_DIRS, hidden);
    // Here, Trivy would read the repository's `trivy.yaml` from its working folder (an `output`
    // that writes anywhere, cache and check locations): `--config` names Security's empty one. In
    // the container it starts outside `/src` and reads none.
    let tool = |repository: &str| {
        let mut args = strings(&["config"]);
        if repository == "." {
            args.extend(strings(&["--config", TRIVY_CONFIG_ARG]));
        }
        args.extend(strings(&["--format", "sarif", "--quiet", "--skip-version-check", "--timeout", &timeout, "--skip-dirs", &skip, repository]));
        args
    };
    // It downloads its checks, kept in a volume.
    let how = InDocker { network: Network::Needed, cache: Some(TRIVY_CACHE), workdir: false };
    let step = scanner_step(Kind::TrivyConfig, "trivy", how, tool, plan.timeout_ms, plan.docker_allowed);
    Steps { steps: VecDeque::from([hiding(step, hidden)]), notes: Vec::new() }
}

/// The image's Semgrep on a copy of the repository in the container's own disk (what git lists,
/// else every file `/src` shows), made by the image's `papote-semgrep`: Semgrep reads each file
/// many times, and through Docker Desktop's share of a Windows folder, Papote's own repository took
/// 38 to 50 minutes in place against under 3 with the copy.
const SEMGREP_ON_A_COPY: &str = "papote-semgrep";

fn semgrep(plan: &Plan, hidden: &[String]) -> Steps {
    // The project's own rules replace the registry's default set.
    let config = if plan.root.join(".semgrep.yml").is_file() {
        ".semgrep.yml"
    } else if plan.root.join(".semgrep").is_dir() {
        ".semgrep"
    } else {
        "p/default"
    };
    // It scans the folder it starts in: `.`, which is `/src` in the container.
    let tool =
        |_repository: &str| strings(&["scan", "--config", config, "--sarif", "--metrics=off", "--quiet", "--disable-version-check", "--timeout", "30", "."]);
    // Only the registry's rules are fetched; the project's own, metrics and the version check off, need none.
    let network = if config == "p/default" { Network::Needed } else { Network::None };
    let how = InDocker { network, cache: None, workdir: true };
    let mut step = scanner_step(Kind::Semgrep, "semgrep", how, tool, plan.timeout_ms, plan.docker_allowed);
    if let Some(container) = step.docker.as_mut() {
        SEMGREP_ON_A_COPY.clone_into(&mut container.argv[0]);
    }
    // The project's rules are copied even when git ignores them (the image's `papote-semgrep`):
    // a folder of them, or one under it, stays visible.
    let hidden: Vec<String> = hidden.iter().filter(|folder| config != ".semgrep" || !ignored::within(folder, config)).cloned().collect();
    Steps { steps: VecDeque::from([hiding(step, &hidden)]), notes: Vec::new() }
}

fn trivy_image(files: &[String]) -> Steps {
    let mut out = Steps::default();
    for file in files.iter().filter(|path| is_compose_file(path)) {
        // Docker's own `compose config --images`, asked through the Docker plugin: no program is
        // started here, so the spawn is never used.
        let spawn = Spawn { program: "docker".to_owned(), args: Vec::new(), cwd: crate::git::WORKSPACE.to_owned(), timeout_ms: 20_000 };
        out.steps.push_back(Step { kind: Kind::ComposeImages(file.clone()), spawn, docker: None });
    }
    if out.steps.is_empty() {
        out.notes.push("No compose file is tracked: there is no built image to scan.".to_owned());
    }
    out
}
