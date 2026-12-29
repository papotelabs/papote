//! A running scanner in the tray at the end of Papote's status bar
//! (`papote_plugin_sdk::background`). A job holds its [`Shown`], so however the job ends (done,
//! failed, stopped, over its time limit) dropping it ends the activity. The estimate is how long
//! the scanner's last run that ended well took (its kept result); the step it is on, or what it
//! waits for, is the detail, and the steps done its progress.

use papote_plugin_sdk::background::{BackgroundActivity, BackgroundBegin};

use super::Running;
use super::kept::{Kept, KeptState};
use crate::scanner::Scanner;

pub struct Shown {
    activity: BackgroundActivity,
    /// The detail last told: the same one is not told at every tick.
    told: String,
}

fn label(scanner: Scanner) -> String {
    match scanner {
        Scanner::Dependencies => "Auditing the dependencies".to_owned(),
        other => format!("Scanning with {}", other.label()),
    }
}

/// How long the run kept as `last` took, when it ended well.
fn took(last: Option<&Kept>) -> Option<u64> {
    last.filter(|kept| kept.state == KeptState::Done).map(|kept| kept.finished_at.saturating_sub(kept.started_at)).filter(|ms| *ms > 0)
}

/// Shows `scanner` as running; `last` is its last result.
pub fn begin(scanner: Scanner, last: Option<&Kept>) -> Shown {
    let mut begin = BackgroundBegin::new(label(scanner)).key(scanner.id());
    if let Some(ms) = took(last) {
        begin = begin.expected_ms(ms);
    }
    Shown { activity: begin.start(), told: String::new() }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// Says which step `job` is on, or what it waits for, and how many of its steps are done.
pub fn step(job: &mut Running) {
    let running = usize::from(job.current.is_some());
    let done = job.ran.saturating_sub(running);
    let total = done + running + job.steps.len();
    let detail = match (&job.waiting, &job.current) {
        (Some(waiting), _) => capitalized(waiting),
        (None, Some((_, step))) if total > 1 => format!("{} ({} of {total})", capitalized(&step.kind.label()), done + 1),
        (None, Some((_, step))) => capitalized(&step.kind.label()),
        (None, None) => return,
    };
    if detail == job.shown.told {
        return;
    }
    job.shown.activity.set_detail(Some(&detail));
    if total > 1 {
        job.shown.activity.set_progress(done as f64 / total as f64);
    }
    job.shown.told = detail;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(state: KeptState, started_at: u64, finished_at: u64) -> Kept {
        Kept { state, commit: String::new(), started_at, finished_at, findings: Vec::new(), truncated: false, notes: Vec::new(), message: None, via: None }
    }

    #[test]
    fn only_a_run_that_ended_well_says_how_long_the_next_takes() {
        assert_eq!(took(Some(&kept(KeptState::Done, 1_000, 91_000))), Some(90_000));
        assert_eq!(took(Some(&kept(KeptState::Failed, 1_000, 91_000))), None);
        assert_eq!(took(Some(&kept(KeptState::Stopped, 1_000, 2_000))), None);
        assert_eq!(took(Some(&kept(KeptState::Done, 5, 5))), None);
        assert_eq!(took(None), None);
    }

    #[test]
    fn labels_are_a_few_plain_words() {
        assert_eq!(label(Scanner::Gitleaks), "Scanning with Gitleaks");
        assert_eq!(label(Scanner::TrivyImage), "Scanning with Trivy (images)");
        assert_eq!(label(Scanner::Dependencies), "Auditing the dependencies");
        assert_eq!(capitalized("the history"), "The history");
        assert_eq!(capitalized(""), "");
    }
}
