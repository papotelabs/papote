//! What the QA agent is told for a run: the plugin's settings, read as the manifest describes
//! them, and the task [`task`] makes of them, the run id and the scenario. The task is what the
//! tab starts the conversation of `qa.tester` with (`createRun`'s `task`).

use crate::scenario::Scenario;
use serde_json::Value;

/// The most characters a task holds.
pub const MAX_TASK: usize = 20_000;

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

/// The first `max` characters of `text`, with `…` when it was cut.
pub(crate) fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

/// The numbered steps that fit in `room` characters, and a line saying how many were left out.
pub(crate) fn steps_text(steps: &[String], room: usize) -> String {
    let mut text = String::new();
    let mut used = 0;
    for (i, step) in steps.iter().enumerate() {
        let line = format!("{}. {step}\n", i + 1);
        used += line.chars().count();
        if used > room {
            let left = steps.len() - i;
            text.push_str(&format!(
                "(… {left} more step(s) left out here: the scenario is too long to give whole.)\n"
            ));
            break;
        }
        text.push_str(&line);
    }
    text
}

/// The task for `qa.tester` to run `scenario` as run `run_id`, at most [`MAX_TASK`] characters:
/// when the scenario is too long, its goal and its last steps are cut, never the run id.
pub fn task(settings: &Settings, run_id: &str, scenario: &Scenario) -> String {
    let tags = if scenario.tags.is_empty() {
        "none".to_owned()
    } else {
        scenario.tags.join(", ")
    };
    let build = |goal: &str, steps: &str| {
        format!(
            "You are qa.tester. Run this QA scenario now and report what you find.\n\
             Run id: {run_id}\n\n\
             Scenario: {name}\n\
             Runner script: {script}\n\
             Tags: {tags}\n\n\
             Goal:\n{goal}\n\n\
             Steps:\n{steps}\n\
             Expected:\n{expected}\n\n\
             {video}\n\
             {caps}\n\n\
             Orders, in this order:\n\
             1. Call qa.begin_run first, with runId \"{run_id}\" and the branch you test (toCommit and target when you know them).\n\
             2. Start the Runner script {script:?} in its own worktree with runner.start, and wait until the app is ready.\n\
             3. Drive the app with the browser tools and follow the steps, checking what is expected. On each screen you reach, run browser.audit and browser.layout, and look at a browser.screenshot of the window for what neither can see (a wrong or missing icon, a wrong colour, odd spacing, text hidden by a neighbour). browser.layout guesses: report a defect it names only once the screenshot shows it, and never take a clean answer as proof the screen looks right.\n\
             4. Record each problem you find with qa.add_finding (runId \"{run_id}\"), once each. Save its screenshots under .papote/qa/runs/{run_id}/ and give them as evidence with the path runs/{run_id}/<file>: each finding gets the screenshot taken at that moment (a ui finding without one is refused). For a display issue, take it with browser.screenshot highlight [{{selector, label}}] on the faulty element; for a problem over time (animation, flicker, jump, scroll, wrong sequence), also attach a few seconds of browser.record_start/record_stop as video evidence.\n\
             5. Stop the Runner run you started with runner.stop.\n\
             6. Call qa.end_run last, whatever happens: state done when you went through the scenario, stopped when a limit stopped you, failed when you could not go on; a summary of what you saw, and the cost when you know it.\n\
             Never edit a file, commit or push: you only look and report.",
            name = scenario.name,
            script = scenario.script,
            expected = scenario.expected,
            video = video_line(settings.video, run_id),
            caps = caps_line(settings.cost_cap_usd, settings.time_cap_minutes),
        )
    };
    let full = build(&scenario.goal, &steps_text(&scenario.steps, usize::MAX));
    if full.chars().count() <= MAX_TASK {
        return full;
    }
    let room = MAX_TASK
        .saturating_sub(build("", "").chars().count())
        .saturating_sub(200);
    let goal_room = (room / 3).min(scenario.goal.chars().count());
    let goal = cut(&scenario.goal, goal_room);
    let steps = steps_text(&scenario.steps, room - goal_room);
    let text = build(&goal, &steps);
    // A last guard: what is cut here is the end, where the run id is not.
    text.char_indices()
        .nth(MAX_TASK)
        .map_or_else(|| text.clone(), |(end, _)| text[..end].to_owned())
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
