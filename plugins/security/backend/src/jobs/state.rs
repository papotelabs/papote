//! What `scan` and the tab say of each scanner: queued, running, unavailable, or its last result
//! with whether it is of the current commit. Split from `jobs.rs`.

use std::path::Path;

use serde_json::{Value, json};

use super::{Jobs, Kept, KeptState};
use crate::scanner::Scanner;

impl Jobs {
    /// What `scan` says of `scanner`: its state and, when it ran, its kept result.
    pub fn state(&self, store: &Path, settings: &Value, scanner: Scanner, head: &str) -> (Value, Option<Kept>) {
        let on = scanner.is_on(settings);
        let mut state = json!({ "id": scanner.id(), "label": scanner.label(), "on": on });
        if let Some((_, why)) = self.unavailable.iter().find(|(s, _)| *s == scanner) {
            state["state"] = json!("unavailable");
            state["message"] = json!(why);
            state["says"] = json!(format!("Not available here, so not run: {why}."));
            return (state, None);
        }
        if self.queued.contains(&scanner) {
            state["state"] = json!("queued");
            state["says"] = json!("Starting: it has not looked at the repository yet.");
            return (state, None);
        }
        if let Some(job) = self.running(scanner) {
            state["state"] = json!("running");
            state["startedAt"] = json!(job.started_at);
            let done = job.count - job.steps.len() - usize::from(job.current.is_some());
            state["step"] = json!(job.current.as_ref().map(|(_, step)| step.kind.label()).or_else(|| job.waiting.clone()));
            state["says"] = json!(format!("Running ({} of {} steps done): it has not finished looking at the repository.", done, job.count));
            return (state, None);
        }
        let kept = self.kept(store, scanner);
        match &kept {
            None => {
                state["state"] = json!("notRun");
                state["says"] = json!(if on {
                    "Not run yet: it has not looked at the repository. Pass its id in start to run it."
                } else {
                    "Off in the plugin's settings, and never run."
                });
            }
            Some(kept) => {
                let fresh = kept.commit == head;
                state["state"] = json!(kept.state);
                state["commit"] = json!(kept.commit.chars().take(7).collect::<String>());
                state["finishedAt"] = json!(kept.finished_at);
                state["fresh"] = json!(fresh);
                state["findings"] = json!(kept.findings.len());
                if let Some(via) = &kept.via {
                    state["via"] = json!(via);
                }
                if let Some(message) = &kept.message {
                    state["message"] = json!(message);
                }
                state["says"] = json!(match (kept.state, fresh) {
                    (KeptState::Done, true) => "Done at the current commit.".to_owned(),
                    (KeptState::Done, false) => "Done at an older commit: out of date, what changed since is not read.".to_owned(),
                    (other, _) => format!("The last run {}: it says nothing about the repository.", other.word()),
                });
            }
        }
        (state, kept)
    }
}
