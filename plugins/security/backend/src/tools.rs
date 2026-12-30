//! The agent's eight tools (`security.scan` for people, `security__scan` on the wire; wiki:
//! Security plugin › The agent's tools). Schemas are objects with `additionalProperties: false`.
//! A tool call has 120 s, so `scan` runs the built-in checks and reads the history itself; the
//! tab's handlers leave both to the timer (`tab.rs`, `checks.rs`).

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::allowlist;
use crate::checks::{Checks, history_wanted};
use crate::git::{Git, Repo, open_repo};
use crate::history;
use crate::inspection::Inspection;
use crate::jobs::{self, Jobs, KeptState, Scope};
use crate::report::{By, Issue, IssueKind, Report};
use crate::scanner::Scanner;
use crate::setup;

/// What a tool or a handler works on: git in the workspace, its folders, the settings, and the
/// plugin's state between calls.
pub struct Cx<'a, 'h> {
    pub git: Git<'h>,
    /// The real folder `/workspace` names.
    pub root: &'a Path,
    /// The workspace folder's host path.
    pub workspace: &'a str,
    pub settings: &'a Value,
    pub checks: &'a mut Checks,
    pub jobs: &'a mut Jobs,
}

pub const NAMES: [&str; 8] = ["scan", "run_all", "stop", "allow", "revoke", "allowlist", "setup", "prepare"];

fn target_schema(reason: bool) -> Value {
    let mut properties = json!({
        "id": { "type": "string", "description": "The finding's id, 16 hex digits, as `scan` gives it." },
        "path": { "type": "string", "description": "Without `id`: the file, or the folder ending in `/`, whose findings are all safe, relative to the repository's top. With `id`: the finding's file, kept beside it for whoever reads the allowlist." },
    });
    let mut required: Vec<&str> = vec![];
    if reason {
        properties["what"] =
            json!({ "type": "string", "description": "What the finding is, as `scan` words it, kept beside the id for whoever reads the allowlist." });
        properties["reason"] = json!({ "type": "string", "description": "Why it is safe, in a sentence: what you checked and found. Shown in the Security tab beside the finding." });
        required.push("reason");
    }
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

/// The tools' names, descriptions and argument schemas.
pub fn tools() -> Value {
    let ids: Vec<&str> = Scanner::ALL.iter().map(|s| s.id()).collect();
    let with_plugin: Vec<&str> = ids.iter().copied().chain(["plugin"]).collect();
    json!([
        {
            "name": "scan",
            "description": "What in the workspace's repository could leak a secret or be attacked, as the Security tab shows it. Each finding has an `id`, a `kind` (committed, unignored, token, staged, uncommitted, history, remote, credentialStore, literal, secret, dependency, code, misconfiguration, imageVulnerability), its `path` from the repository's top, its `line` or `commit`, what it is, `foundBy`, a `severity` where there is one, and `accepted` with the reason when it was marked safe. A secret's value is never given: read the line yourself, and never repeat the value. `notes` say what could not be checked. `image`, when present, says the scanners image is being built (the scans wait on it) or that its last build failed. `scans` says, per scanner, whether it is on, how it would run, its job and its last result (fresh or out of date; `findings`, a count, only for a run that is done): a scanner that is off, not run, running, interrupted, failed, stopped or out of date has not looked at the current repository, and when one that is on, or the built-in leak checks, has not, the first note names each with its state: no finding from it does not mean all clear. A done run's count is of its commit: out of date, it proves nothing about the current one. `checks` is the state of the built-in checks (`outOfDate` once HEAD moved since they ended). This only reads what the last scans found; pass a scanner's id in `start` to run it, then call `scan` again later. The answer can be long: pass `open: true` first, to leave out the findings already marked safe, and page with `offset` while `truncated` is true (`total` is the count after the filters, `limit` defaults to 100). Findings come in a stable order: section, path, line, id. `checksTruncated` says a check's own limit left findings out.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "open": { "type": "boolean", "default": false, "description": "Leave out the findings marked safe (those with `accepted`). Pass true first." },
                    "section": { "type": "string", "enum": ["secrets", "dependencies", "code", "infrastructure"], "description": "Only the findings of this section of the tab." },
                    "scanner": { "type": "string", "enum": with_plugin, "description": "Only the findings this scanner found (`plugin`: the built-in checks)." },
                    "limit": { "type": "integer", "minimum": 0, "default": 100, "description": "At most this many findings in the answer." },
                    "offset": { "type": "integer", "minimum": 0, "default": 0, "description": "Skip this many findings (after the filters), to read the next page while `truncated` is true." },
                    "history": { "type": "boolean", "default": true, "description": "Also read the history for tokens a past commit added and the files no longer hold (kind history, with the `commit` that added it). A long history is read in parts of about a minute per call: `notes` say how many commits are read so far, and calling scan again reads on. Later calls only read the commits added since." },
                    "start": { "type": "array", "items": { "type": "string", "enum": ids }, "default": [], "description": "Scanners to run now, by id. Each must be on in the plugin's settings (never turn one on yourself: ask the person). Runs in the background for minutes and may build the scanners Docker image (the first time only) or use the network; the call returns at once, and a later scan reads what it found." },
                },
                "additionalProperties": false,
            },
        },
        {
            "name": "run_all",
            "description": "Starts every scanner that is on in the plugin's settings and not already running, in the background, then answers as `scan` does (with the built-in checks and the history). Scanners that are off are not started: ask the person to turn them on. They run for minutes, may build the scanners Docker image (the first time only) and use the network; call `scan` later to read what they found.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "history": { "type": "boolean", "default": true, "description": "Also read the history, as in `scan`." },
                },
                "additionalProperties": false,
            },
        },
        {
            "name": "stop",
            "description": "Stops scanners running in the background: their programs are killed and each run is kept as `stopped`, with no findings. Answers which were stopped and which were not running.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "scanners": { "type": "array", "items": { "type": "string", "enum": ids }, "description": "The scanners to stop, by id; none: every one running." },
                },
                "additionalProperties": false,
            },
        },
        {
            "name": "allow",
            "description": "Marks a finding safe in the project's allowlist, .papote/security-allow.json, with the reason: by its `id`, or, without one, every finding under a `path`. Only after you have checked it is not a real secret, or is one that cannot leak. Marking it again replaces the reason. Answers with the allowlist.",
            "inputSchema": target_schema(true),
        },
        {
            "name": "revoke",
            "description": "Takes back a finding marked safe, by the `id` it was marked by, or the `path` of an entry with no id. Answers with the allowlist.",
            "inputSchema": target_schema(false),
        },
        {
            "name": "allowlist",
            "description": "The project's allowlist: each finding or path marked safe, with the reason, who marked it (person or agent) and when.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
        },
        {
            "name": "setup",
            "description": "What each scanner needs to run on this machine, without changing anything: per scanner, whether it is on in the plugin's settings, whether its program is found here (`programs`), and where it would run now (`runsAs`: `local`, `docker` or `cannot`, with `why`); whether the Docker plugin and the engine can be reached (`docker`, with the engine's version); the scanners image (`image`: its tag and whether it is built); and `next`, short sentences on what the person must do (turn a scanner on, add the Docker plugin, start Docker, install trivy for image scans). Call it when a scanner is `unavailable` or a scan fails, before telling the person what to install. In Docker every scanner runs from one image, built through the Docker plugin the first time it is needed.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
        },
        {
            "name": "prepare",
            "description": "Starts building the scanners image now, in the background, when it is not built yet (about 1.5 GB, several minutes), so the first scan does not wait for it. Answers at once; `scan` shows the build under `image` until it is done. Refuses, saying why, when Docker cannot be reached or scanners may not run in Docker. Does nothing when the image is already built or being built.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
        },
    ])
}

/// `scan`'s arguments.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScanArguments {
    #[serde(default = "yes")]
    history: bool,
    #[serde(default)]
    start: Vec<String>,
    /// Leave out the findings marked safe.
    #[serde(default)]
    open: bool,
    #[serde(default)]
    section: Option<Section>,
    /// One scanner's id, or `plugin` for the built-in checks.
    #[serde(default)]
    scanner: Option<String>,
    /// At most this many findings; none: [`DEFAULT_LIMIT`].
    #[serde(default)]
    pub limit: Option<usize>,
    #[serde(default)]
    offset: usize,
}

impl ScanArguments {
    /// Every finding, unpaged, as the tab draws them.
    pub fn every() -> Self {
        Self { limit: Some(usize::MAX), ..Self::new(false, Vec::new()) }
    }

    fn new(history: bool, start: Vec<String>) -> Self {
        Self { history, start, open: false, section: None, scanner: None, limit: None, offset: 0 }
    }
}

/// How many findings one `scan` answers with when `limit` is not given.
pub const DEFAULT_LIMIT: usize = 100;

/// The tab's sections of findings.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Section {
    Secrets,
    Dependencies,
    Code,
    Infrastructure,
}

impl Section {
    /// Every section, in the tab's order.
    pub const ALL: [Section; 4] = [Self::Secrets, Self::Dependencies, Self::Code, Self::Infrastructure];

    /// Its name in answers, as `scan`'s `section` takes it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Secrets => "secrets",
            Self::Dependencies => "dependencies",
            Self::Code => "code",
            Self::Infrastructure => "infrastructure",
        }
    }

    pub fn of(kind: IssueKind) -> Self {
        match kind {
            IssueKind::Dependency => Self::Dependencies,
            IssueKind::Code => Self::Code,
            IssueKind::Misconfiguration | IssueKind::ImageVulnerability => Self::Infrastructure,
            _ => Self::Secrets,
        }
    }
}

/// Keeps the findings the filters name, in a stable order (section, path, line, id), and returns
/// how many there were before paging; then keeps the page `offset`, `limit`.
fn page(findings: &mut Vec<Issue>, arguments: &ScanArguments) -> usize {
    findings.retain(|f| {
        (!arguments.open || f.accepted.is_none())
            && arguments.section.is_none_or(|s| Section::of(f.kind) == s)
            && arguments.scanner.as_ref().is_none_or(|id| f.found_by.contains(id))
    });
    findings.sort_by(|a, b| (Section::of(a.kind), &a.path, a.line, &a.id).cmp(&(Section::of(b.kind), &b.path, b.line, &b.id)));
    let total = findings.len();
    let limit = arguments.limit.unwrap_or(DEFAULT_LIMIT);
    findings.drain(..arguments.offset.min(total));
    findings.truncate(limit);
    total
}

fn yes() -> bool {
    true
}

fn parse<T: DeserializeOwned>(arguments: &Value) -> Result<T, String> {
    let arguments = if arguments.is_null() { json!({}) } else { arguments.clone() };
    serde_json::from_value(arguments).map_err(|error| format!("invalid arguments: {error}"))
}

fn to_value(value: impl serde::Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

/// The first note of `run_all` when no scanner is on.
pub const NONE_ON: &str = "No scanner is on in the plugin's settings, so none was started: ask the person to turn some on.";

/// The scanners that are on and neither running nor queued: those `run_all` starts.
pub fn startable(settings: &Value, jobs: &Jobs) -> Vec<Scanner> {
    let running = jobs.running_scanners();
    Scanner::ALL.into_iter().filter(|s| s.is_on(settings) && !running.contains(s)).collect()
}

/// Runs a tool on the workspace's repository. `allow`, `revoke` and `allowlist` mark findings safe
/// by agents: `By::Agent`.
pub fn call(cx: &mut Cx, name: &str, arguments: &Value) -> Result<Value, String> {
    match name {
        "scan" => scan(cx, &parse(arguments)?),
        "run_all" => {
            let RunAll { history: read_history, limit } = parse(arguments)?;
            let start = startable(cx.settings, cx.jobs).iter().map(|s| s.id().to_owned()).collect();
            let none_on = !Scanner::ALL.iter().any(|s| s.is_on(cx.settings));
            let mut answer = scan(cx, &ScanArguments { limit, ..ScanArguments::new(read_history, start) })?;
            if none_on && let Some(notes) = answer["notes"].as_array_mut() {
                notes.insert(0, json!(NONE_ON));
            }
            Ok(answer)
        }
        "stop" => {
            let StopArguments { scanners } = parse(arguments)?;
            let wanted: Vec<Scanner> = match scanners {
                Some(ids) => ids.iter().map(|id| scanner_named(id)).collect::<Result<_, _>>()?,
                None => cx.jobs.running_scanners(),
            };
            let (mut stopped, mut idle) = (Vec::new(), Vec::new());
            for scanner in wanted {
                if cx.jobs.stop(cx.git.host_mut(), scanner) { stopped.push(scanner.id()) } else { idle.push(scanner.id()) }
            }
            Ok(json!({ "stopped": stopped, "notRunning": idle }))
        }
        "allow" => to_value(allowlist::allow(cx.root, parse(arguments)?, By::Agent)?),
        "revoke" => to_value(allowlist::revoke(cx.root, parse(arguments)?)?),
        "allowlist" => {
            let Empty {} = parse(arguments)?;
            to_value(allowlist::listing(cx.root)?)
        }
        "setup" => {
            let Empty {} = parse(arguments)?;
            Ok(setup::setup(cx.git.host_mut(), cx.jobs, cx.settings))
        }
        "prepare" => {
            let Empty {} = parse(arguments)?;
            setup::prepare(cx.git.host_mut(), cx.jobs, cx.settings)
        }
        _ => Err(format!("Unknown tool {name}.")),
    }
}

/// The scanner named `id`, or the refusal of the arguments.
pub fn scanner_named(id: &str) -> Result<Scanner, String> {
    Scanner::from_id(id).ok_or_else(|| format!("invalid arguments: no scanner named {id}"))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RunAll {
    #[serde(default = "yes")]
    history: bool,
    /// Not in the schema: the tab asks for every finding.
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StopArguments {
    #[serde(default)]
    scanners: Option<Vec<String>>,
}

/// Reads on in the history when the call and the setting ask for it; the notes to tell.
fn read_history(cx: &mut Cx, repo: &Repo, report: &mut Report, deadline: Instant, wanted: bool) -> Vec<String> {
    if !wanted {
        return vec!["The history was not read (it was left out of this scan, or the setting Read the history is off): a token added by a past commit and removed since is not listed.".to_owned()];
    }
    let path = history::state_path(cx.root, repo);
    let state = cx.checks.history.state(&path);
    let read = history::read(&mut cx.git, repo, &path, state, &report.current, deadline, history::BATCH);
    // A scan reads on only while it runs: whatever is left waits for the next one, shown then.
    crate::activity::history(None);
    match read {
        Ok(outcome) => {
            report.findings.extend(outcome.findings);
            report.truncated |= outcome.truncated;
            outcome.notes
        }
        Err(error) => vec![format!("The history could not be read: {error}.")],
    }
}

/// What each scanner found when it last ran, merged into `report` (one found by the plugin too is
/// one finding); each scanner's state, and the notes of its last run.
pub fn merge_scanner_results(jobs: &Jobs, store: &Path, settings: &Value, head: &str, report: &mut Report) -> (Vec<Value>, Vec<String>) {
    let mut scans = Vec::new();
    let mut notes = Vec::new();
    let mut index: HashMap<String, usize> = report.findings.iter().enumerate().map(|(at, issue)| (issue.id.clone(), at)).collect();
    for scanner in Scanner::ALL {
        let (state, kept) = jobs.state(store, settings, scanner, head);
        scans.push(state);
        let Some(kept) = kept else { continue };
        let own_notes = kept.notes.iter().map(|note| format!("{}: {note}", scanner.label()));
        if kept.state != KeptState::Done {
            // A failed run's notes say why each step gave nothing: shown, its findings not (it has none).
            notes.extend(own_notes);
            continue;
        }
        if kept.commit != head {
            notes.push(format!("{}'s findings are of an older commit: run it again to read the repository as it is now.", scanner.label()));
        }
        notes.extend(own_notes);
        report.truncated |= kept.truncated;
        for issue in kept.findings {
            merge_issue(report, &mut index, issue);
        }
    }
    (scans, notes)
}

/// Adds `issue` to the report, or the scanners that found it to the finding it repeats; `index`
/// maps an id to its finding.
fn merge_issue(report: &mut Report, index: &mut HashMap<String, usize>, issue: Issue) {
    let Some(&at) = index.get(&issue.id) else {
        index.insert(issue.id.clone(), report.findings.len());
        report.findings.push(issue);
        return;
    };
    let found = &mut report.findings[at];
    for source in issue.found_by {
        if !found.found_by.contains(&source) {
            found.found_by.push(source);
        }
    }
}

/// The note every answer ends its own notes with.
pub const GLOBAL_CONFIG_NOTE: &str = "Git runs without your global configuration, so a credential.helper store set there is not seen.";

/// The commit HEAD is at, read now (as the checks read it); empty with none yet.
pub fn head(git: &mut Git, _repo: &Repo) -> Result<String, String> {
    crate::git::head_commit(git)
}

/// Merges the scanners' results into `report`, applies the allowlists, and answers what `scan`
/// answers, paged by `arguments`; `notes` go first.
pub fn answer(cx: &mut Cx, repo: &Repo, store: &Path, mut report: Report, mut notes: Vec<String>, arguments: &ScanArguments) -> Result<Value, String> {
    // What each scanner found when it last ran; one found by the plugin too is one finding.
    let head = head(&mut cx.git, repo)?;
    let (scans, scanner_notes) = merge_scanner_results(cx.jobs, store, cx.settings, &head, &mut report);
    allowlist::apply(cx.root, &mut report);
    notes.extend(scanner_notes);
    notes.push(GLOBAL_CONFIG_NOTE.to_owned());
    notes.extend(std::mem::take(&mut report.notes));
    let total = page(&mut report.findings, arguments);
    let cut = arguments.offset.saturating_add(report.findings.len()) < total;
    let mut answer = json!({
        "findings": report.findings,
        "total": total,
        "truncated": cut,
        "checksTruncated": report.truncated,
        "notes": notes,
        "scans": scans,
        "checks": cx.checks.status(cx.root, repo, store, &head),
    });
    // The scanners image while it is built (or when the last build failed): the scans wait on it.
    if let Some(image) = cx.jobs.image_status() {
        answer["image"] = image;
    }
    Ok(answer)
}

/// Starts `wanted` (those that are on) now, each failure a note: the others still start.
fn start_now(cx: &mut Cx, repo: &Repo, store: &Path, wanted: Vec<Scanner>) -> Vec<String> {
    let mut notes = Vec::new();
    for scanner in wanted {
        if !scanner.is_on(cx.settings) {
            notes.push(off_note(scanner));
            continue;
        }
        let scope = Scope { repo, root: cx.root, workspace: cx.workspace, store, settings: cx.settings };
        match cx.jobs.start(&mut cx.git, &scope, scanner) {
            Ok(note) => notes.push(note),
            Err(why) => {
                notes.push(format!("{} could not start: {why}.", scanner.label()));
                cx.jobs.fail_start(store, scanner, &why);
            }
        }
    }
    cx.jobs.advance(cx.git.host_mut());
    notes
}

/// What a start says of a scanner that is off.
pub fn off_note(scanner: Scanner) -> String {
    format!("{} is off in the plugin's settings; ask the person to turn it on.", scanner.label())
}

/// The built-in checks, what the history has been read for, and what the scanners found when they
/// last ran, with the allowlists applied, and each scanner's state; first starts the scanners in
/// `start` that are on.
fn scan(cx: &mut Cx, arguments: &ScanArguments) -> Result<Value, String> {
    let started = Instant::now();
    let wanted: Vec<Scanner> = arguments.start.iter().map(|id| scanner_named(id)).collect::<Result<_, _>>()?;
    if let Some(id) = arguments.scanner.as_deref()
        && id != "plugin"
    {
        scanner_named(id)?;
    }
    let repo = open_repo(&mut cx.git, cx.workspace)?;
    // Before anything reads the repository or a scanner starts: they could run what its config names.
    cx.git.check_config()?;
    let (mut report, read_at) = Inspection::to_end(&mut cx.git, cx.root, &repo)?;
    cx.checks.store(&report, &read_at);

    let read_wanted = arguments.history && history_wanted(cx.settings);
    let deadline = started + cx.checks.history.budget;
    let mut notes = Vec::new();
    let history_notes = read_history(cx, &repo, &mut report, deadline, read_wanted);
    let store = jobs::store_dir(cx.root, &repo);
    cx.jobs.sweep(&store);
    notes.extend(start_now(cx, &repo, &store, wanted));
    notes.extend(history_notes);
    let mut answer = answer(cx, &repo, &store, report, notes, arguments)?;
    // First, what the agent must not miss: the leak checks, or a scanner that is on, that found
    // nothing may not have looked.
    let unread = answer["scans"].as_array().and_then(|scans| jobs::unread_note(scans, &answer["checks"]));
    if let (Some(note), Some(notes)) = (unread, answer["notes"].as_array_mut()) {
        notes.insert(0, json!(note));
    }
    Ok(answer)
}
