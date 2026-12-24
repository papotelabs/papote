//! The task of a batch: several scenarios run by one `qa.tester` conversation that sets up one
//! environment (one worktree, one app start, one browser). It is what the tab starts that
//! conversation with (`createBatch`'s `task`).

use crate::prompt::{MAX_TASK, Settings, caps_line_of, cut, steps_text, video_line};
use crate::scenario::Scenario;
use crate::store::shown;

/// More scenarios than this may be split among child conversations.
pub const DELEGATE_ABOVE: usize = 3;

/// The file of a scenario, relative to the workspace.
pub fn scenario_path(id: &str) -> String {
    shown(&["scenarios", &format!("{id}.md")])
}

/// How a scenario is written in the task.
enum Form {
    /// Goal, steps and expected result, whole.
    Whole,
    /// Goal and expected result cut to `room` characters each, the steps left to the file.
    Paths { room: usize },
}

fn block(i: usize, n: usize, run_id: &str, s: &Scenario, form: &Form) -> String {
    let tags = if s.tags.is_empty() {
        "none".to_owned()
    } else {
        s.tags.join(", ")
    };
    let (goal, steps, expected) = match form {
        Form::Whole => (
            s.goal.clone(),
            steps_text(&s.steps, usize::MAX),
            s.expected.clone(),
        ),
        Form::Paths { room } => (
            cut(&s.goal, *room),
            format!(
                "(too long to give here: read them with files.read in {})\n",
                scenario_path(&s.id)
            ),
            cut(&s.expected, *room),
        ),
    };
    format!(
        "### Scenario {num} of {n}: {name}\n\
         Run id: {run_id}\n\
         Scenario id: {id}\n\
         Runner script: {script}\n\
         Tags: {tags}\n\n\
         Goal:\n{goal}\n\n\
         Steps:\n{steps}\n\
         Expected:\n{expected}\n\n",
        num = i + 1,
        name = s.name,
        id = s.id,
        script = s.script,
    )
}

/// Everything of the task but the scenarios' blocks.
fn head(settings: &Settings, runs: &[(&str, &Scenario)]) -> String {
    let n = runs.len();
    let list: String = runs
        .iter()
        .map(|(run_id, s)| format!("- {run_id}: {} ({})\n", s.name, s.id))
        .collect();
    let videos: String = runs
        .iter()
        .map(|(run_id, _)| format!("- {run_id}: {}\n", video_line(settings.video, run_id)))
        .collect();
    let usd = settings.cost_cap_usd * n as f64;
    let minutes = settings.time_cap_minutes * n as u64;
    let caps = caps_line_of(
        &format!("the batch of {n} runs"),
        usd,
        minutes,
        "end each run still running with state stopped",
    );
    let mut scripts: Vec<&str> = runs.iter().map(|(_, s)| s.script.as_str()).collect();
    scripts.sort_unstable();
    scripts.dedup();
    let scripts = scripts
        .iter()
        .map(|s| format!("{s:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    let delegation = if n > DELEGATE_ABOVE {
        "\nSplitting the work: as there are more than 3 scenarios, you may split them among child conversations. \
         Start each with papote.call_agent, mode \"start\", agent \"qa.tester\" and workingFolder \"caller\" (so it shares your folder and your app). \
         Give each child its run ids, its scenarios (whole, with their steps), the app's URL and this rule: a child never starts or stops the app, never opens a worktree of its own, and calls qa.begin_run, qa.add_finding and qa.end_run itself, for its own runs only. \
         Then wait for the children with papote.wait_conversation, and stop the app yourself once they are all done. \
         Keep for yourself the scenarios you do not give away, and end the run of a scenario a child could not finish.\n"
    } else {
        ""
    };
    format!(
        "You are qa.tester. Run these {n} QA scenarios now, in this one conversation, and report what you find.\n\
         There is one run per scenario. Run ids, in the order of the scenarios below:\n{list}\n\
         One environment for all of them: set it up once, then go through the scenarios one after another and reuse it.\n\n\
         Per run:\n{videos}\
         {caps}\n\n\
         Orders, in this order:\n\
         1. Call qa.begin_run for every run you do yourself (all of them unless you give some to children), each with its own runId and the branch you test (toCommit and target when you know them).\n\
         2. Set up the environment ONCE: start each Runner script the scenarios need ({scripts}) once, in its own worktree, with runner.start (never once per scenario), and wait until the app is ready. Open the browser once.\n\
         3. Go through the scenarios one after another, in the same app and the same browser: follow the steps, checking what is expected, and bring the app back to a known state between two scenarios instead of restarting it. On each screen you reach, run browser.audit and browser.layout, and look at a browser.screenshot of the window for what neither can see (a wrong or missing icon, a wrong colour, odd spacing, text hidden by a neighbour). browser.layout guesses: report a defect it names only once the screenshot shows it, and never take a clean answer as proof the screen looks right.\n\
         4. Record each problem you find with qa.add_finding, with the runId of the scenario it belongs to, once each. Save its screenshots under .papote/qa/runs/<runId>/ and give them as evidence with the path runs/<runId>/<file>: each finding gets the screenshot taken at that moment (a ui finding without one is refused). For a display issue, take it with browser.screenshot highlight [{{selector, label}}] on the faulty element; for a problem over time (animation, flicker, jump, scroll, wrong sequence), also attach a few seconds of browser.record_start/record_stop as video evidence.\n\
         5. End each run with qa.end_run as soon as its scenario is done, without waiting for the others: state done when you went through the scenario, stopped when a limit stopped you, failed when you could not go on; a summary of what you saw, and the cost when you know it.\n\
         6. Once every scenario is done, stop what you started (the Runner runs) with runner.stop, once.\n\
         Never edit a file, commit or push: you only look and report.\n\
         {delegation}\n\
         Scenarios:\n\n"
    )
}

/// The task for `qa.tester` to run `scenarios` in one conversation, `runs` being their run ids in
/// the same order, at most [`MAX_TASK`] characters. When the whole would be longer, each
/// scenario keeps its goal and its expected result (cut when it must be) and its steps are
/// replaced by the path of its file, for the agent to read.
pub fn batch_task(settings: &Settings, runs: &[(&str, &Scenario)]) -> String {
    let n = runs.len();
    let head = head(settings, runs);
    let blocks = |form: &Form| -> String {
        runs.iter()
            .enumerate()
            .map(|(i, (run_id, s))| block(i, n, run_id, s, form))
            .collect()
    };
    let full = format!("{head}{}", blocks(&Form::Whole));
    if full.chars().count() <= MAX_TASK {
        return full;
    }
    let fixed = head.chars().count() + blocks(&Form::Paths { room: 0 }).chars().count();
    let paths = MAX_TASK.saturating_sub(fixed).saturating_sub(200) / n.max(1);
    let text = format!("{head}{}", blocks(&Form::Paths { room: paths / 2 }));
    // A last guard: what is cut here is the end.
    text.char_indices()
        .nth(MAX_TASK)
        .map_or_else(|| text.clone(), |(end, _)| text[..end].to_owned())
}

#[cfg(test)]
#[path = "prompt_batch_tests.rs"]
mod tests;
