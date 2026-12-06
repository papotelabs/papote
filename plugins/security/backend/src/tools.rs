//! The agent's tools, `scan`, `allow`, `revoke` and `allowlist` (`security.scan` for people,
//! `security__scan` on the wire; wiki: Security plugin › The agent's tools). Schemas are objects
//! with `additionalProperties: false`.

use std::path::Path;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::allowlist;
use crate::git::{Git, Repo, open_repo};
use crate::history;
use crate::jobs::{self, Jobs};
use crate::leaks;
use crate::report::{By, Issue, Report};
use crate::scanner::Scanner;
use crate::setup;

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
    json!([
        {
            "name": "scan",
            "description": "What in the workspace's repository could leak a secret or be attacked, as the Security tab shows it. Each finding has an `id`, a `kind` (committed, unignored, token, staged, uncommitted, history, remote, credentialStore, literal, secret, dependency, code, misconfiguration, imageVulnerability), its `path` from the repository's top, its `line` or `commit`, what it is, `foundBy`, a `severity` where there is one, and `accepted` with the reason when it was marked safe. A secret's value is never given: read the line yourself, and never repeat the value. `notes` say what could not be checked. `image`, when present, says the scanners image is being built (the scans wait on it) or that its last build failed. `scans` says, per scanner, whether it is on, how it would run, its job and its last result (fresh or out of date): a scanner that is off, not run, running or out of date has not looked at the current repository. This only reads what the last scans found; pass a scanner's id in `start` to run it, then call `scan` again later.",
            "inputSchema": {
                "type": "object",
                "properties": {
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
struct ScanArguments {
    #[serde(default = "yes")]
    history: bool,
    #[serde(default)]
    start: Vec<String>,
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

/// Runs a tool on the workspace's repository; `root` is the real folder `/workspace` names.
/// `allow`, `revoke` and `allowlist` mark findings safe by agents: `By::Agent`.
#[allow(clippy::too_many_arguments)]
pub fn call(
    git: &mut Git,
    root: &Path,
    workspace: &str,
    settings: &Value,
    history: &mut History,
    jobs: &mut Jobs,
    name: &str,
    arguments: &Value,
) -> Result<Value, String> {
    match name {
        "scan" => scan(git, root, workspace, settings, history, jobs, &parse(arguments)?),
        "run_all" => {
            let RunAll { history: read_history } = parse(arguments)?;
            let running = jobs.running_scanners();
            let start: Vec<String> = Scanner::ALL.iter().filter(|s| enabled(settings, **s) && !running.contains(s)).map(|s| s.id().to_owned()).collect();
            let none_on = !Scanner::ALL.iter().any(|s| enabled(settings, *s));
            let mut answer = scan(git, root, workspace, settings, history, jobs, &ScanArguments { history: read_history, start })?;
            if none_on {
                if let Some(notes) = answer["notes"].as_array_mut() {
                    notes.insert(0, json!("No scanner is on in the plugin's settings, so none was started: ask the person to turn some on."));
                }
            }
            Ok(answer)
        }
        "stop" => {
            let StopArguments { scanners } = parse(arguments)?;
            let wanted: Vec<Scanner> = match scanners {
                Some(ids) => {
                    ids.iter().map(|id| Scanner::from_id(id).ok_or_else(|| format!("invalid arguments: no scanner named {id}"))).collect::<Result<_, _>>()?
                }
                None => jobs.running_scanners(),
            };
            let (mut stopped, mut idle) = (Vec::new(), Vec::new());
            for scanner in wanted {
                if jobs.stop(git.host_mut(), scanner) { stopped.push(scanner.id()) } else { idle.push(scanner.id()) }
            }
            Ok(json!({ "stopped": stopped, "notRunning": idle }))
        }
        "allow" => to_value(allowlist::allow(root, parse(arguments)?, By::Agent)?),
        "revoke" => to_value(allowlist::revoke(root, parse(arguments)?)?),
        "allowlist" => {
            let Empty {} = parse(arguments)?;
            to_value(allowlist::listing(root)?)
        }
        "setup" => {
            let Empty {} = parse(arguments)?;
            Ok(setup::setup(git.host_mut(), jobs, settings))
        }
        "prepare" => {
            let Empty {} = parse(arguments)?;
            setup::prepare(git.host_mut(), jobs, settings)
        }
        _ => Err(format!("Unknown tool {name}.")),
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RunAll {
    #[serde(default = "yes")]
    history: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StopArguments {
    #[serde(default)]
    scanners: Option<Vec<String>>,
}

/// Whether a scanner is on: its boolean setting, off when not set.
fn enabled(settings: &Value, scanner: Scanner) -> bool {
    settings[scanner.id()].as_bool().unwrap_or(false)
}

/// The history's state between calls, read from disk on the first `scan`, and how long one `scan`
/// reads it.
pub struct History {
    pub state: Option<history::State>,
    pub budget: Duration,
}

impl Default for History {
    fn default() -> Self {
        Self { state: None, budget: history::BUDGET }
    }
}

/// Reads on in the history when the call and the setting ask for it; the notes to tell.
fn read_history(git: &mut Git, root: &Path, history: &mut History, repo: &Repo, report: &mut Report, deadline: Instant, wanted: bool) -> Vec<String> {
    if !wanted {
        return vec!["The history was not read (it was left out of this scan, or the setting Read the history is off): a token added by a past commit and removed since is not listed.".to_owned()];
    }
    let path = history::state_path(root, repo);
    let state = history.state.get_or_insert_with(|| history::load(&path));
    match history::read(git, repo, &path, state, &report.current, deadline) {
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
fn merge_scanner_results(jobs: &mut Jobs, store: &Path, settings: &Value, head: &str, report: &mut Report) -> (Vec<Value>, Vec<String>) {
    let mut scans = Vec::new();
    let mut notes = Vec::new();
    for scanner in Scanner::ALL {
        let (state, kept) = jobs.state(store, settings, scanner, head);
        scans.push(state);
        let Some(kept) = kept else { continue };
        let own_notes = kept.notes.iter().map(|note| format!("{}: {note}", scanner.label()));
        if kept.state != "done" {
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
            merge_issue(report, issue);
        }
    }
    (scans, notes)
}

/// Adds `issue` to the report, or the scanners that found it to the finding it repeats.
fn merge_issue(report: &mut Report, issue: Issue) {
    let Some(found) = report.findings.iter_mut().find(|found| found.id == issue.id) else {
        report.findings.push(issue);
        return;
    };
    for source in issue.found_by {
        if !found.found_by.contains(&source) {
            found.found_by.push(source);
        }
    }
}

/// The built-in checks, what the history has been read for, and what the scanners found when they
/// last ran, with the allowlists applied, and each scanner's state; first starts the scanners in
/// `start` that are on.
fn scan(
    git: &mut Git,
    root: &Path,
    workspace: &str,
    settings: &Value,
    history: &mut History,
    jobs: &mut Jobs,
    arguments: &ScanArguments,
) -> Result<Value, String> {
    let started = Instant::now();
    let wanted: Vec<Scanner> =
        arguments.start.iter().map(|id| Scanner::from_id(id).ok_or_else(|| format!("invalid arguments: no scanner named {id}"))).collect::<Result<_, _>>()?;
    let repo = open_repo(git, workspace)?;
    // Before anything reads the repository or a scanner starts: they could run what its config names.
    git.check_config()?;
    let mut report = leaks::inspect(git, root, &repo)?;

    let read_wanted = arguments.history && settings["history"].as_bool().unwrap_or(true);
    let history_notes = read_history(git, root, history, &repo, &mut report, started + history.budget, read_wanted);
    let mut notes = Vec::new();
    let store = jobs::store_dir(root, &repo);
    jobs.sweep(&store);
    for scanner in wanted {
        notes.push(if enabled(settings, scanner) {
            jobs.start(git, &repo, root, workspace, &store, settings, scanner)?
        } else {
            format!("{} is off in the plugin's settings; ask the person to turn it on.", scanner.label())
        });
    }
    jobs.advance(git.host_mut());

    // What each scanner found when it last ran; one found by the plugin too is one finding.
    let head = if repo.unborn { String::new() } else { git.ok(&["rev-parse", "HEAD"])?.trim().to_owned() };
    let (scans, scanner_notes) = merge_scanner_results(jobs, &store, settings, &head, &mut report);
    allowlist::apply(root, &mut report);

    notes.extend(history_notes);
    notes.extend(scanner_notes);
    notes.push("Git runs without your global configuration, so a credential.helper store set there is not seen.".to_owned());
    notes.extend(std::mem::take(&mut report.notes));
    let mut answer = json!({
        "findings": report.findings,
        "truncated": report.truncated,
        "notes": notes,
        "scans": scans,
    });
    // The scanners image while it is built (or when the last build failed): the scans wait on it.
    if let Some(image) = jobs.image_status() {
        answer["image"] = image;
    }
    Ok(answer)
}
