//! The built-in checks (`leaks.rs`) as steps that can stop between any two and go on later: each
//! git command of the checks is a step, and so is reading the build files. The tab's timer runs a
//! few steps a tick (`checks.rs`), its git commands bounded by what is left of the tick, and goes
//! on at the next; `security.scan`, which has 120 s, runs them all in one call. One way to read the
//! repository, so the tab and the agent never differ.
//!
//! A command that runs out of time is not a step done with nothing found: the steps stop there and
//! the next tick tries it again first. Run out a second time, the checks end with a plain message:
//! the repository was not checked. In one `scan`, a command that runs out ends them at once.
//! Until the last step, nothing is answered: no part of the checks is ever shown as their result.

use std::collections::HashSet;
use std::path::Path;
use std::time::Instant;

use crate::git::{Git, Repo, TimedOut, seconds};
use crate::leaks::{self, Sighting, Source};
use crate::literals;
use crate::report::{Issue, IssueKind, Report, value_digest};

/// One step of the checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Tracked,
    Unignored,
    Grep(Source),
    BuildFiles,
    Remotes,
    CredentialStore,
    Pushed,
}

const STEPS: [Step; 9] = [
    Step::Tracked,
    Step::Unignored,
    Step::Grep(Source::Head),
    Step::Grep(Source::Index),
    Step::Grep(Source::WorkTree),
    Step::BuildFiles,
    Step::Remotes,
    Step::CredentialStore,
    Step::Pushed,
];

impl Step {
    /// The command it runs, and what for, as a message names it.
    fn what(self) -> &'static str {
        match self {
            Step::Tracked => "git ls-files (the tracked files)",
            Step::Unignored => "git ls-files --others (the files not ignored)",
            Step::Grep(Source::Head) => "git grep (the committed files)",
            Step::Grep(Source::Index) => "git grep --cached (the staged files)",
            Step::Grep(Source::WorkTree) => "git grep --untracked (the files on disk)",
            Step::BuildFiles => "reading the build and CI files",
            Step::Remotes => "git config (the remotes' addresses)",
            Step::CredentialStore => "git config (credential.helper)",
            Step::Pushed => "git branch -r --contains HEAD (whether HEAD is pushed)",
        }
    }
}

/// The checks under way: the steps done, what they read, and whether the next one ran out of time once.
#[derive(Debug, Default)]
pub struct Inspection {
    /// The index in [`STEPS`] of the next step.
    next: usize,
    tracked: String,
    unignored: String,
    sightings: Vec<(Source, Sighting)>,
    /// The literals, remotes and credential stores found, in that order.
    found: Vec<Issue>,
    pushed: Option<bool>,
    /// The next step ran out of time once: it is tried once more, first at the next tick.
    ran_out: Option<TimedOut>,
}

impl Inspection {
    /// Runs every step in one call (`security.scan`): the report, or why the checks could not end.
    pub fn to_end(git: &mut Git, root: &Path, repo: &Repo) -> Result<Report, String> {
        let mut inspection = Self::default();
        loop {
            if let Some(report) = inspection.run(git, root, repo, None)? {
                return Ok(report);
            }
        }
    }

    /// Runs the steps left until `until` passes, one at least; with no `until`, all of them. The
    /// report once the last step is done; None while steps are left for the next call; Err when a
    /// step failed, or ran out of time again (or at all, with no `until`): the checks are over.
    pub fn run(&mut self, git: &mut Git, root: &Path, repo: &Repo, until: Option<Instant>) -> Result<Option<Report>, String> {
        let mut first = true;
        while let Some(&step) = STEPS.get(self.next) {
            if !first && until.is_some_and(|until| Instant::now() >= until) {
                return Ok(None);
            }
            first = false;
            if let Err(why) = self.step(git, root, repo, step) {
                let Some(out) = git.take_timeout() else { return Err(why) };
                if until.is_none() || self.ran_out.is_some() {
                    return Err(gave_up(step, &out, until.is_some()));
                }
                self.ran_out = Some(out);
                return Ok(None);
            }
            self.next += 1;
            self.ran_out = None;
        }
        Ok(Some(self.report()))
    }

    fn step(&mut self, git: &mut Git, root: &Path, repo: &Repo, step: Step) -> Result<(), String> {
        match step {
            Step::Tracked => self.tracked = leaks::tracked(git)?,
            Step::Unignored => self.unignored = leaks::unignored(git)?,
            // With no commit yet, HEAD holds nothing.
            Step::Grep(Source::Head) if repo.unborn => {}
            Step::Grep(source) => self.sightings.extend(leaks::grep(git, source)?.into_iter().map(|sighting| (source, sighting))),
            Step::BuildFiles => {
                let listed = self.tracked.split('\0').chain(self.unignored.split('\0')).filter(|path| !path.is_empty());
                self.found.extend(literals::find(root, listed));
            }
            Step::Remotes => self.found.extend(leaks::remotes(git)?),
            Step::CredentialStore => self.found.extend(leaks::credential_stores(git)?),
            // Asked only of what HEAD holds: a credential file it tracks, or a token in it.
            Step::Pushed if repo.unborn || !self.holds_in_head() => {}
            Step::Pushed => self.pushed = Some(leaks::head_is_pushed(git)?),
        }
        Ok(())
    }

    /// Whether HEAD holds a finding: a tracked credential file, or a token grep found there.
    fn holds_in_head(&self) -> bool {
        !leaks::file_issues(&self.tracked, IssueKind::Committed).is_empty() || self.sightings.iter().any(|(source, _)| *source == Source::Head)
    }

    /// What the steps found, as `leaks.rs` orders it: the credential files, the tokens, the rest.
    fn report(&mut self) -> Report {
        let mut issues = leaks::file_issues(&self.tracked, IssueKind::Committed);
        issues.extend(leaks::file_issues(&self.unignored, IssueKind::Unignored));
        let sightings = std::mem::take(&mut self.sightings);
        let current: HashSet<String> = sightings.iter().map(|(_, sighting)| value_digest(&sighting.value)).collect();
        let mut tokens = leaks::classify(sightings);
        let truncated = tokens.len() > leaks::MAX_TOKENS;
        tokens.truncate(leaks::MAX_TOKENS);
        issues.extend(tokens);
        issues.append(&mut self.found);
        if let Some(pushed) = self.pushed {
            for issue in issues.iter_mut().filter(|issue| leaks::in_head(issue.kind)) {
                issue.pushed = Some(pushed);
            }
        }
        Report { findings: issues, truncated, notes: Vec::new(), current }
    }
}

/// Why the checks were given up: which command ran out of time, after how long, and that the
/// repository was not checked. `ticks`: the timer ran them, and the command ran out at two ticks
/// in a row (the second time as the first thing the tick ran).
fn gave_up(step: Step, out: &TimedOut, ticks: bool) -> String {
    let limit = seconds(out.limit_ms);
    if ticks {
        format!(
            "{} took longer than {limit} twice in a row and was stopped: the repository was not checked. Scan again to try once more, or ask an agent to run security.scan, which gives each git command {}.",
            step.what(),
            seconds(crate::git::TIMEOUT_MS)
        )
    } else {
        format!("{} took longer than {limit} and was stopped: the repository was not checked. Try again when the computer is less busy.", step.what())
    }
}
