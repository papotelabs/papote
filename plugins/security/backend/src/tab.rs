//! The Security tab's handlers (wiki: Security plugin › The tab). A handler has 15 s and the
//! component is restarted past it, which kills every running scanner, so none of them runs the
//! built-in checks, reads the history or probes a program. `findings` answers what is kept (the
//! last checks, the history read so far, the scanners' results) and asks the jobs timer for the
//! rest: the checks (`refresh`, or the first time), and the scanners in `start` (`all`: every one
//! that is on). `scans` answers only the states, for the tab's poll while something runs.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::checks::history_wanted;
use crate::git::{Repo, open_repo};
use crate::jobs;
use crate::scanner::Scanner;
use crate::tools::{self, Cx, NONE_ON, ScanArguments, off_note, scanner_named, startable};

/// `findings`'s arguments.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FindingsArguments {
    /// Run the built-in checks and read the history again (Scan again).
    #[serde(default)]
    refresh: bool,
    /// Scanners to start, by id.
    #[serde(default)]
    start: Vec<String>,
    /// Start every scanner that is on (Run all).
    #[serde(default)]
    all: bool,
}

/// The repository, after its config was checked, and its store.
fn open(cx: &mut Cx) -> Result<(Repo, std::path::PathBuf), String> {
    let repo = open_repo(&mut cx.git, cx.workspace)?;
    cx.git.check_config()?;
    let store = jobs::store_dir(cx.root, &repo);
    cx.jobs.sweep(&store);
    Ok((repo, store))
}

/// Everything the tab draws; queues what it asked to run.
pub fn findings(cx: &mut Cx, params: &Value) -> Result<Value, String> {
    let params = if params.is_null() { json!({}) } else { params.clone() };
    let arguments: FindingsArguments = serde_json::from_value(params).map_err(|error| format!("invalid arguments: {error}"))?;
    let wanted: Vec<Scanner> = arguments.start.iter().map(|id| scanner_named(id)).collect::<Result<_, _>>()?;
    let (repo, store) = open(cx)?;

    let first = !cx.checks.has_run() && !cx.checks.is_busy() && !cx.checks.interrupted(&store);
    if arguments.refresh || first {
        cx.checks.request(history_wanted(cx.settings));
    }
    let mut notes = Vec::new();
    let mut queue = wanted;
    if arguments.all {
        queue.extend(startable(cx.settings, cx.jobs));
        if !Scanner::ALL.iter().any(|s| s.is_on(cx.settings)) {
            notes.push(NONE_ON.to_owned());
        }
    }
    for scanner in queue {
        if scanner.is_on(cx.settings) {
            cx.jobs.queue(scanner);
        } else {
            notes.push(off_note(scanner));
        }
    }

    let report = cx.checks.report(cx.root, &repo, cx.settings);
    let checks = cx.checks.status(cx.root, &repo, &store);
    let mut answer = tools::answer(cx, &repo, &store, report, notes, &ScanArguments::every())?;
    answer["checks"] = checks;
    Ok(answer)
}

/// The scanners' and the checks' states only: what the tab polls while something runs.
pub fn scans(cx: &mut Cx) -> Result<Value, String> {
    let repo = open_repo(&mut cx.git, cx.workspace)?;
    let store = jobs::store_dir(cx.root, &repo);
    cx.jobs.sweep(&store);
    let head = tools::head(&mut cx.git, &repo)?;
    let scans: Vec<Value> = Scanner::ALL.into_iter().map(|scanner| cx.jobs.state(&store, cx.settings, scanner, &head).0).collect();
    let mut answer = json!({ "scans": scans, "checks": cx.checks.status(cx.root, &repo, &store) });
    if let Some(image) = cx.jobs.image_status() {
        answer["image"] = image;
    }
    Ok(answer)
}
