//! The Dashboard panel's handler `summary` (`dashboard.panel` `findings`): the open findings (not
//! marked safe) counted by section with the worst severity in each, and every scanner's state, from
//! what is kept alone. Like `scans` it reads no file of the repository and no history and probes no
//! program: `git rev-parse` twice and the config check, then the last checks (in memory), the
//! history's kept state, the scanners' kept results and the allowlist. It never starts the checks
//! or a scanner, and answers no finding: no path, no rule, never a value.
//!
//! The view events the panel reads again on ([`EVENT`]) are sent by `plugin.rs`.

use serde_json::{Value, json};

use crate::allowlist;
use crate::git::open_repo;
use crate::jobs;
use crate::report::severity_rank;
use crate::tools::{self, Cx, Section};

/// The view event sent when what the panel shows may have changed: `data.why` is `scans` (a
/// scanner, the checks or the image changed state, or a scan ran) or `allowlist` (a mark made or
/// taken back).
pub const EVENT: &str = "findings.changed";

/// The severities, most severe first, as [`severity_rank`] ranks them.
const SEVERITIES: [&str; 4] = ["critical", "high", "medium", "low"];

/// What the panel draws.
pub fn summary(cx: &mut Cx) -> Result<Value, String> {
    let repo = open_repo(&mut cx.git, cx.workspace)?;
    cx.git.check_config()?;
    let store = jobs::store_dir(cx.root, &repo);
    cx.jobs.sweep(&store);
    let head = tools::head(&mut cx.git, &repo)?;

    let mut report = cx.checks.report(cx.root, &repo, cx.settings);
    let (scans, _) = tools::merge_scanner_results(cx.jobs, &store, cx.settings, &head, &mut report);
    allowlist::apply(cx.root, &mut report);

    // Per section: how many are open, and the best rank (most severe) among them.
    let mut counted = [(0usize, u8::MAX); 4];
    for issue in report.findings.iter().filter(|issue| issue.accepted.is_none()) {
        let at = Section::ALL.iter().position(|s| *s == Section::of(issue.kind)).unwrap_or(0);
        let (open, rank) = &mut counted[at];
        *open += 1;
        *rank = (*rank).min(severity_rank(issue.severity.as_deref()));
    }
    let sections: Vec<Value> = Section::ALL
        .iter()
        .zip(counted)
        .map(|(section, (open, rank))| {
            let severity = SEVERITIES.get(usize::from(rank)).copied();
            json!({ "section": section.key(), "open": open, "severity": severity })
        })
        .collect();

    // A scanner's state with only what the panel says: never its message or notes.
    let scans: Vec<Value> = scans
        .iter()
        .map(|s| json!({ "id": s["id"], "label": s["label"], "on": s["on"], "state": s["state"], "fresh": s.get("fresh").cloned().unwrap_or(Value::Null) }))
        .collect();
    let mut answer = json!({
        "sections": sections,
        "scans": scans,
        "checks": { "state": cx.checks.status(cx.root, &repo, &store, &head)["state"] },
        "truncated": report.truncated,
    });
    if let Some(image) = cx.jobs.image_status() {
        answer["image"] = json!({ "state": image["state"] });
    }
    Ok(answer)
}
