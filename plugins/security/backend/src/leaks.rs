//! The built-in checks (wiki: Security plugin › What it does): credential
//! files committed or lying unignored, text shaped like a known token committed, staged or only
//! on disk, literal secrets in build and CI files, remotes whose URL holds a password, and git
//! told to keep passwords in clear. Everything but the build files is asked of git.
//!
//! Git runs in a clean environment with its own home, so a `credential.helper store` in the
//! person's own `~/.gitconfig` is not seen; the repository's config is.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::git::{Git, Repo};
use crate::literals;
use crate::report::{Acceptance, Issue, IssueKind, Report, fingerprint, marked_on, token_id, value_digest};
use crate::shapes;

/// Token lines reported at most; a data file of look-alikes should not flood the answer.
pub const MAX_TOKENS: usize = 100;

/// Where a `git grep` looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Head,
    Index,
    WorkTree,
}

/// Reads the repository for what could leak a secret now.
pub fn inspect(git: &mut Git, root: &Path, repo: &Repo) -> Result<Report, String> {
    let tracked = git.ok(&["ls-files", "-z", "--full-name"])?;
    let unignored = git.ok(&["ls-files", "-z", "--full-name", "--others", "--exclude-standard"])?;

    let mut issues: Vec<Issue> = credential_files(&tracked)
        .map(|(path, what)| file_issue(IssueKind::Committed, path, what))
        .chain(credential_files(&unignored).map(|(path, what)| file_issue(IssueKind::Unignored, path, what)))
        .collect();

    let mut sightings = Vec::new();
    for source in [Source::Head, Source::Index, Source::WorkTree] {
        if source == Source::Head && repo.unborn {
            continue;
        }
        sightings.extend(grep(git, source)?.into_iter().map(|sighting| (source, sighting)));
    }
    let current: HashSet<String> = sightings.iter().map(|(_, sighting)| value_digest(&sighting.value)).collect();
    let mut tokens = classify(sightings);
    let truncated = tokens.len() > MAX_TOKENS;
    tokens.truncate(MAX_TOKENS);
    issues.extend(tokens);

    let listed = tracked.split('\0').chain(unignored.split('\0')).filter(|path| !path.is_empty());
    issues.extend(literals::find(root, listed));
    issues.extend(remote_issues(&git.found(&["config", "--get-regexp", r"^remote\..*\.(push)?url$"])?));
    issues.extend(credential_store_issues(&git.found(&["config", "--show-origin", "--get-all", "credential.helper"])?));

    // With no commit yet there is no HEAD to ask about, and nothing has been pushed.
    if !repo.unborn && issues.iter().any(|issue| in_head(issue.kind)) {
        let pushed = head_is_pushed(git)?;
        for issue in issues.iter_mut().filter(|issue| in_head(issue.kind)) {
            issue.pushed = Some(pushed);
        }
    }
    Ok(Report { findings: issues, truncated, notes: Vec::new(), current })
}

/// The kinds HEAD holds, which leave the machine with a push.
fn in_head(kind: IssueKind) -> bool {
    matches!(kind, IssueKind::Committed | IssueKind::Token)
}

/// Whether a remote branch, as last fetched, holds HEAD: then anyone with the repository has it.
fn head_is_pushed(git: &mut Git) -> Result<bool, String> {
    Ok(!git.found(&["branch", "-r", "--contains", "HEAD"])?.trim().is_empty())
}

/// A token `git grep` found.
#[derive(Debug)]
struct Sighting {
    path: String,
    line: u32,
    what: &'static str,
    value: String,
    accepted: Option<Acceptance>,
}

/// `git grep` over the text files of `source`, one `-e` per shape, NUL-separated (`-z`).
fn grep(git: &mut Git, source: Source) -> Result<Vec<Sighting>, String> {
    let mut arguments = vec!["grep", "-I", "-n", "-z", "-E", "--no-color", "--full-name"];
    match source {
        Source::Head => {}
        Source::Index => arguments.push("--cached"),
        // Tracked files as they are on disk, and the untracked ones that are not ignored.
        Source::WorkTree => arguments.push("--untracked"),
    }
    for pattern in shapes::patterns() {
        arguments.push("-e");
        arguments.push(pattern);
    }
    if source == Source::Head {
        arguments.push("HEAD");
    }
    let output = git.found(&arguments)?;
    Ok(parse_grep(&output, source == Source::Head))
}

/// `path NUL line NUL text LF` per matching line, the path led by `HEAD:` when HEAD was searched.
fn parse_grep(output: &str, in_head: bool) -> Vec<Sighting> {
    output
        .split('\n')
        .filter_map(|record| {
            let (path, rest) = record.split_once('\0')?;
            let path = if in_head { path.strip_prefix("HEAD:")? } else { path };
            let (line, text) = rest.split_once('\0')?;
            let line = line.parse().ok()?;
            Some(
                shapes::find(text)
                    .into_iter()
                    .map(|found| Sighting { path: path.to_owned(), line, what: found.what, value: found.value.to_owned(), accepted: marked_on(text) })
                    .collect::<Vec<_>>(),
            )
        })
        .flatten()
        .collect()
}

/// One finding per token and file, by how far it has gone: committed if HEAD holds it, else staged,
/// else only on disk. Its line is the one on disk when it is there.
fn classify(sightings: Vec<(Source, Sighting)>) -> Vec<Issue> {
    let mut issues: Vec<Issue> = Vec::new();
    let mut found: HashMap<(String, String), usize> = HashMap::new();
    for (source, sighting) in sightings {
        let key = (sighting.path.clone(), sighting.value.clone());
        if let Some(&index) = found.get(&key) {
            let issue = &mut issues[index];
            if source == Source::WorkTree {
                issue.line = Some(sighting.line);
                issue.accepted = sighting.accepted.or(issue.accepted.take());
            }
            continue;
        }
        let kind = match source {
            Source::Head => IssueKind::Token,
            Source::Index => IssueKind::Staged,
            Source::WorkTree => IssueKind::Uncommitted,
        };
        let mut issue = Issue::new(token_id(&sighting.path, &sighting.value), kind, sighting.path, sighting.what.to_owned());
        issue.line = Some(sighting.line);
        issue.accepted = sighting.accepted;
        found.insert(key, issues.len());
        issues.push(issue);
    }
    issues
}

fn file_issue(kind: IssueKind, path: String, what: &str) -> Issue {
    Issue::new(fingerprint(&["file", &path]), kind, path, what.to_owned())
}

fn credential_files(listed: &str) -> impl Iterator<Item = (String, &'static str)> + '_ {
    listed.split('\0').filter(|path| !path.is_empty()).filter_map(|path| credential_file(path).map(|what| (path.to_owned(), what)))
}

/// What a file is, if its path says it holds credentials, or data that may.
pub fn credential_file(path: &str) -> Option<&'static str> {
    let name = path.rsplit('/').next().unwrap_or(path);
    if name == ".env" || name.starts_with(".env.") {
        let template = [".example", ".sample", ".template", ".dist"].iter().any(|suffix| name.ends_with(suffix));
        return (!template).then_some("environment file");
    }
    match name {
        ".npmrc" | ".netrc" | ".pypirc" | ".htpasswd" | ".git-credentials" | "credentials.json" | "service-account.json" | "kubeconfig" => {
            return Some("credentials file");
        }
        "id_rsa" | "id_dsa" | "id_ecdsa" | "id_ed25519" => return Some("SSH private key"),
        "Thumbs.db" => return None,
        _ => {}
    }
    if path.ends_with(".aws/credentials") || path.ends_with(".docker/config.json") {
        return Some("credentials file");
    }
    if path.ends_with(".kube/config") {
        return Some("Kubernetes config");
    }
    if name.ends_with(".tfstate") || name.ends_with(".tfstate.backup") {
        return Some("Terraform state");
    }
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".sql.gz") || (lower.ends_with(".sql") && (lower.contains("dump") || lower.contains("backup"))) {
        return Some("database dump");
    }
    match lower.rsplit('.').next() {
        Some("pem" | "key" | "p12" | "pfx" | "jks" | "keystore" | "ppk") => Some("private key or certificate store"),
        Some("dump") => Some("database dump"),
        Some("sqlite" | "sqlite3" | "db") => Some("SQLite database"),
        Some("bak") => Some("backup file"),
        Some("har") => Some("HTTP archive, which holds cookies and tokens"),
        _ => None,
    }
}

/// The remotes whose URL holds a password, or a token as its user name.
fn remote_issues(listed: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut seen = HashSet::new();
    for line in listed.lines() {
        let Some((key, url)) = line.split_once(' ') else { continue };
        let name = key.strip_prefix("remote.").and_then(|rest| rest.rsplit_once('.')).map_or(key, |(name, _)| name);
        if has_credentials(url) && seen.insert(name.to_owned()) {
            issues.push(Issue::new(
                fingerprint(&["remote", name, url]),
                IssueKind::Remote,
                ".git/config".to_owned(),
                format!("credentials in the URL of remote {name}"),
            ));
        }
    }
    issues
}

/// Whether a remote's URL carries a secret before its host.
pub fn has_credentials(url: &str) -> bool {
    let Some((_, rest)) = url.split_once("://") else { return false };
    let authority = rest.split('/').next().unwrap_or(rest);
    let Some((user_info, _)) = authority.rsplit_once('@') else { return false };
    match user_info.split_once(':') {
        Some((_, password)) => !password.is_empty(),
        None => !shapes::find(user_info).is_empty(),
    }
}

/// `credential.helper store`, from `git config --show-origin --get-all`: `file:<path> TAB <helper>`.
fn credential_store_issues(listed: &str) -> Vec<Issue> {
    listed
        .lines()
        .filter_map(|line| {
            let (origin, helper) = line.split_once('\t')?;
            (helper.split_whitespace().next() == Some("store")).then(|| {
                let origin = origin.strip_prefix("file:").unwrap_or(origin);
                Issue::new(
                    fingerprint(&["credential-store", origin]),
                    IssueKind::CredentialStore,
                    origin.to_owned(),
                    "git keeps passwords in clear text on disk (credential.helper store)".to_owned(),
                )
            })
        })
        .collect()
}
