//! What a job's step is (wiki: Security plugin › The scanners): its kind, the program it runs here
//! and the same as a container of the scanners image, and the command lines they share. Split from
//! `jobs.rs`.

use crate::container::Container;
use crate::host::Spawn;
use crate::parsers::Manager;

/// The Docker volume Trivy keeps its database and checks in, between runs, and where it is mounted.
pub const TRIVY_VOLUME: &str = "papote-security-trivy-cache";
pub const TRIVY_CACHE: (&str, &str) = (TRIVY_VOLUME, "/home/scanner/.cache/trivy");
/// The Docker volume cargo-audit keeps its advisory database in, and where it is mounted.
pub const CARGO_CACHE: (&str, &str) = ("papote-security-cargo", "/home/scanner/.cargo");

/// The empty Trivy configuration Security writes in its own folder and names with `--config` on a
/// run here, so the repository's own `trivy.yaml` (its `output`, cache, checks) is never read.
pub const TRIVY_CONFIG_FILE: &str = "trivy-empty.yaml";
/// The same file as a program's argument: the runner replaces `${data}`.
pub const TRIVY_CONFIG_ARG: &str = "${data}/trivy-empty.yaml";
/// What the file holds: YAML with no key.
pub const TRIVY_CONFIG_TEXT: &str = "# Papote's Security: no settings, so a repository's trivy.yaml is not read.\n";

/// The folders Trivy's configuration scan skips (comma-separated globs): never the project's own infrastructure.
pub const TRIVY_SKIP_DIRS: &str = "**/node_modules,**/target,**/dist,**/.git";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    GitleaksGit,
    GitleaksDir,
    Audit(Manager, String),
    Osv,
    Trufflehog,
    TrivyConfig,
    Semgrep,
    /// The images a compose file names.
    ComposeImages(String),
    TrivyImage(String),
}

impl Kind {
    pub fn label(&self) -> String {
        match self {
            Kind::GitleaksGit | Kind::Trufflehog => "the history".to_owned(),
            Kind::GitleaksDir => "the files".to_owned(),
            Kind::Audit(manager, lockfile) => format!("{} of {lockfile}", manager.name()),
            Kind::Osv => "the lockfiles".to_owned(),
            Kind::TrivyConfig => "the infrastructure files".to_owned(),
            Kind::Semgrep => "the source".to_owned(),
            Kind::ComposeImages(file) => format!("the images {file} names"),
            Kind::TrivyImage(image) => format!("the image {image}"),
        }
    }

    /// The tool's name, in a failure's sentence.
    pub fn tool(&self) -> &'static str {
        match self {
            Kind::GitleaksGit | Kind::GitleaksDir => "Gitleaks",
            Kind::Audit(..) => "the audit",
            Kind::Osv => "OSV-Scanner",
            Kind::Trufflehog => "TruffleHog",
            Kind::TrivyConfig | Kind::TrivyImage(_) => "Trivy",
            Kind::Semgrep => "Semgrep",
            Kind::ComposeImages(_) => "docker compose",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Step {
    pub kind: Kind,
    pub spawn: Spawn,
    /// The same step as a container, when the program is missing.
    pub docker: Option<Container>,
}

/// Trivy's `--timeout` for a step limited to `timeout_ms`: 90% of it, in whole seconds (a Go
/// duration), so Security's limit is the one that ends a slow scan, not Trivy's default 5 minutes.
pub fn trivy_timeout(timeout_ms: u32) -> String {
    format!("{}s", (u64::from(timeout_ms) * 9 / 10 / 1000).max(1))
}

pub fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| (*arg).to_owned()).collect()
}

/// Whether a scanner's container reaches the network: only one that needs it does (TruffleHog
/// verifies, OSV-Scanner asks osv.dev, Trivy fetches its checks, Semgrep the registry's rules);
/// the others, Gitleaks first, run with `--network=none`, for they read every secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Network {
    None,
    Needed,
}

/// How a scanner's container differs from the others: the network, a cache volume, whether it
/// starts in `/src`.
#[derive(Debug, Clone, Copy)]
pub struct InDocker {
    pub network: Network,
    pub cache: Option<(&'static str, &'static str)>,
    pub workdir: bool,
}

impl InDocker {
    pub const fn new(network: Network) -> Self {
        Self { network, cache: None, workdir: false }
    }
}

/// The container of a step: `program` and the arguments `tool` gives for the repository at `/src`,
/// run in the scanners image, which holds the repository read-only, no capabilities, no new
/// privileges, never the Docker socket; the network only when `how` says it is needed.
fn container(program: &str, how: InDocker, tool: &[String], timeout_ms: u32) -> Container {
    let mut argv = vec![program.to_owned()];
    argv.extend(tool.iter().cloned());
    Container { argv, network: how.network == Network::Needed, workdir: how.workdir, cache: how.cache, timeout_ms, hide: Vec::new() }
}

/// A step that runs `program` in the workspace, or, when it is missing and Docker is allowed, in
/// the scanners image with the repository at `/src`. `tool` gets the repository's path: `.` or `/src`.
pub fn scanner_step(kind: Kind, program: &str, how: InDocker, tool: impl Fn(&str) -> Vec<String>, timeout_ms: u32, docker_allowed: bool) -> Step {
    Step {
        spawn: Spawn { program: program.to_owned(), args: tool("."), cwd: crate::git::WORKSPACE.to_owned(), timeout_ms },
        docker: docker_allowed.then(|| container(program, how, &tool("/src"), timeout_ms)),
        kind,
    }
}

/// `file://C:/x` or `file:///home/x`: TruffleHog reads a repository by URL. On Windows it keeps
/// the URL's path as is and git gets `/C:/x`, which it reads as `C:/C:/x`: a drive path takes
/// two slashes, not three (checked with TruffleHog 3.100.1).
pub fn file_url(host_path: &str) -> String {
    let path = host_path.replace('\\', "/");
    format!("file://{path}")
}

/// Whether a tracked file is a compose file: `compose*.y(a)ml` or `docker-compose*.y(a)ml`.
pub fn is_compose_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    (name.starts_with("compose") || name.starts_with("docker-compose")) && (name.ends_with(".yml") || name.ends_with(".yaml"))
}

pub fn gitleaks_step(kind: Kind, timeout_ms: u32, docker_allowed: bool) -> Step {
    let run = |repository: &str| {
        let mut args = strings(&[if kind == Kind::GitleaksGit { "git" } else { "dir" }, repository]);
        if kind == Kind::GitleaksGit {
            args.push("--log-opts=--all".to_owned());
        }
        args.extend(strings(&["-f", "sarif", "-r", "-", "--no-banner", "--exit-code", "0", "-l", "error"]));
        args
    };
    let spawn = Spawn { program: "gitleaks".to_owned(), args: run("."), cwd: crate::git::WORKSPACE.to_owned(), timeout_ms };
    let docker = docker_allowed.then(|| container("gitleaks", InDocker::new(Network::None), &run("/src"), timeout_ms));
    Step { kind, spawn, docker }
}

#[cfg(test)]
mod tests {
    use super::{Kind, file_url, gitleaks_step};
    use crate::container::DOCKERFILE;

    /// The repository at `/src` belongs to another user than `scanner`: git reads it only when it
    /// is a safe.directory, in the system config (a local clone's upload-pack drops `GIT_CONFIG_*`).
    #[test]
    fn the_image_trusts_the_mounted_repository_for_gitleaks_and_trufflehog() {
        let trusted: Vec<&str> = DOCKERFILE
            .lines()
            .filter_map(|line| line.trim().strip_prefix("git config --system --add safe.directory "))
            .map(|rest| rest.trim_end_matches(['\\', ';', ' ']))
            .collect();
        assert_eq!(trusted, ["/src", "/src/.git"], "never a wildcard");
        assert!(!DOCKERFILE.contains("GIT_CONFIG_NOSYSTEM"), "the system config must stay read");
        let setup = DOCKERFILE.find("safe.directory /src/.git").unwrap();
        assert!(setup < DOCKERFILE.find("USER scanner").unwrap(), "written as root, before the user switches");
        // The two scanners that run git read the repository at those paths.
        assert_eq!(gitleaks_step(Kind::GitleaksGit, 1_000, true).docker.unwrap().argv[..3], ["gitleaks", "git", "/src"]);
    }

    #[test]
    fn a_drive_path_takes_two_slashes_and_a_unix_path_three() {
        assert_eq!(file_url(r"C:\projects\papote"), "file://C:/projects/papote");
        assert_eq!(file_url("C:/projects/papote"), "file://C:/projects/papote");
        assert_eq!(file_url("/home/me/repo"), "file:///home/me/repo");
    }
}
