//! What the QA agent is told for a run: the plugin's settings, read as the manifest describes
//! them, and the task [`task`] makes of them, the run id and the scenario. The task is what the
//! tab starts the conversation of `qa.tester` with (`createRun`'s `task`).
//!
//! A task holds at most [`MAX_TASK`] characters, as the core refuses more. Nothing is ever cut to
//! fit: a scenario too long to be given whole is named, with the order to read it whole with
//! `qa.read_scenario` (which answers in parts when it must); what still would not fit is an error.

use crate::scenario::Scenario;
use serde_json::Value;

/// The most characters a task holds (the core's limit on a conversation's task).
pub const MAX_TASK: usize = 20_000;
/// The most characters of a name, a script or the tags a bounded text shows: a hand-edited file
/// may hold any length (see [`label`]).
pub(crate) const LABEL: usize = 200;

/// What a run does with a known open problem that still happens.
pub(crate) const KNOWN_RULE: &str = "A known open problem (new or fixing in qa.list_findings) that still happens IS reported: call qa.add_finding with the same kind and exactly the same title as qa.list_findings gives; it is not stored twice, but the run is then marked as failing with it (the answer says known: true).";

/// The settings the task depends on. A value that is missing or out of range keeps the
/// manifest's default.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// `off`, `failures` or `always`.
    pub video: &'static str,
    /// The most a run may cost, in US dollars; 0 sets no cap.
    pub cost_cap_usd: f64,
    /// The longest a run may take, at least 1.
    pub time_cap_minutes: u64,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            video: "failures",
            cost_cap_usd: 2.0,
            time_cap_minutes: 20,
        }
    }
}

impl Settings {
    /// The settings in `values`, an object by setting key.
    pub fn from_values(values: &Value) -> Settings {
        let mut s = Settings::default();
        match values.get("video").and_then(Value::as_str) {
            Some("off") => s.video = "off",
            Some("always") => s.video = "always",
            _ => {}
        }
        if let Some(usd) = values.get("costCapUsd").and_then(Value::as_f64)
            && usd.is_finite()
            && usd >= 0.0
        {
            s.cost_cap_usd = usd;
        }
        if let Some(minutes) = values.get("timeCapMinutes").and_then(Value::as_u64) {
            s.time_cap_minutes = minutes.max(1);
        }
        s
    }
}

pub(crate) fn video_line(video: &str, run_id: &str) -> String {
    match video {
        "off" => "Videos: never record one.".into(),
        "always" => format!(
            "Videos: record a video of the whole scenario, and save it under .papote/qa/runs/{run_id}/ (evidence kind video, path runs/{run_id}/<file>)."
        ),
        _ => format!(
            "Videos: record one only when something fails, save it under .papote/qa/runs/{run_id}/ and give it as evidence of the finding (kind video, path runs/{run_id}/<file>)."
        ),
    }
}

/// The limits line: `whole` names what the limits cover ("the run", "the batch").
pub(crate) fn caps_line_of(whole: &str, usd: f64, minutes: u64, then: &str) -> String {
    let cost = if usd > 0.0 {
        format!("has cost more than ${usd:.2} or ")
    } else {
        String::new()
    };
    let unit = if minutes == 1 { "minute" } else { "minutes" };
    format!(
        "Limits: as soon as {whole} {cost}lasted more than {minutes} {unit}, stop what you do and {then}."
    )
}

fn caps_line(usd: f64, minutes: u64) -> String {
    caps_line_of("the run", usd, minutes, "end the run with state stopped")
}

/// `text` whole when it has at most `max` characters; else its first `max` and a visible `…`.
/// Only for a label shown beside a way to read it whole, never for what the agent must play.
pub(crate) fn label(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

/// The tags as a task shows them: "none" when there are none.
pub(crate) fn tags_text(tags: &[String]) -> String {
    if tags.is_empty() {
        "none".to_owned()
    } else {
        tags.join(", ")
    }
}

/// `text` when it fits a task; an error naming its length otherwise, never a cut.
pub(crate) fn checked(text: String) -> Result<String, String> {
    let length = text.chars().count();
    if length <= MAX_TASK {
        Ok(text)
    } else {
        Err(format!(
            "The task would hold {length} characters, more than the {MAX_TASK} a conversation's task may hold."
        ))
    }
}

/// Every step, numbered from 1, one a line.
fn steps_text(steps: &[String]) -> String {
    steps
        .iter()
        .enumerate()
        .map(|(i, step)| format!("{}. {step}\n", i + 1))
        .collect()
}

/// The task for `qa.tester` to run `scenario` as run `run_id`, at most [`MAX_TASK`] characters.
/// When the scenario whole would not fit, its goal, steps and expected text are left to
/// `qa.read_scenario`, and its name, script and tags are shortened labels; nothing is cut.
pub fn task(settings: &Settings, run_id: &str, scenario: &Scenario) -> Result<String, String> {
    let build = |name: &str, script: &str, tags: &str, body: &str| {
        format!(
            "You are qa.tester. Run this QA scenario now and report what you find.\n\
             Run id: {run_id}\n\n\
             Scenario: {name}\n\
             Runner script: {script}\n\
             Tags: {tags}\n\n\
             {body}\n\n\
             {video}\n\
             {caps}\n\n\
             This run plays the main checkout's copy of the scenario, what the QA tab shows, even from your worktree: when you read it with qa.read_scenario, give this run's runId.\n\n\
             Orders, in this order:\n\
             1. Call qa.begin_run first, with runId \"{run_id}\" and the branch you test (toCommit and target when you know them).\n\
             2. Start the Runner script {script:?} in its own worktree with runner.start, and wait until the app is ready.\n\
             3. Drive the app with the browser tools and follow the steps, checking what is expected. On each screen you reach, run browser.audit and browser.layout, and look at a browser.screenshot of the window for what neither can see (a wrong or missing icon, a wrong colour, odd spacing, text hidden by a neighbour). browser.layout guesses: report a defect it names only once the screenshot shows it, and never take a clean answer as proof the screen looks right.\n\
             4. Record each problem you find with qa.add_finding (runId \"{run_id}\"), once each. {KNOWN_RULE} Save its screenshots under .papote/qa/runs/{run_id}/ and give them as evidence with the path runs/{run_id}/<file>: each finding gets the screenshot taken at that moment (a ui finding without one is refused). For a display issue, take it with browser.screenshot highlight [{{selector, label}}] on the faulty element; for a problem over time (animation, flicker, jump, scroll, wrong sequence), also attach a few seconds of browser.record_start/record_stop as video evidence.\n\
             5. Stop the Runner run you started with runner.stop.\n\
             6. Call qa.end_run last, whatever happens: state done when you went through the scenario, stopped when a limit stopped you, failed when you could not go on; a summary of what you saw, and the cost when you know it.\n\
             Never edit a file, commit or push: you only look and report.",
            video = video_line(settings.video, run_id),
            caps = caps_line(settings.cost_cap_usd, settings.time_cap_minutes),
        )
    };
    let tags = tags_text(&scenario.tags);
    let whole = format!(
        "Goal:\n{}\n\nSteps:\n{}\nExpected:\n{}",
        scenario.goal,
        steps_text(&scenario.steps),
        scenario.expected
    );
    let full = build(&scenario.name, &scenario.script, &tags, &whole);
    if full.chars().count() <= MAX_TASK {
        return Ok(full);
    }
    let id = &scenario.id;
    let read = format!(
        "The scenario {id:?} is too long to be given here. Right after qa.begin_run, read it whole with qa.read_scenario {{ id: {id:?} }} and this run's runId: when it answers in parts, call it again with from set to its next until next is null and join the texts. Then play exactly its steps and check its Expected; never play it from its name alone."
    );
    checked(build(
        &label(&scenario.name, LABEL),
        &label(&scenario.script, LABEL),
        &label(&tags, LABEL),
        &read,
    ))
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
