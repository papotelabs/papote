//! The task of a batch: several scenarios run by one `qa.tester` conversation that sets up one
//! environment (one worktree, one app start, one browser). It is what the tab starts that
//! conversation with (`createBatch`'s `task`).
//!
//! A task holds at most [`MAX_TASK`] characters. A batch that fits is listed in the task, one
//! block per scenario; a larger one is named by its id, with the order to read it with
//! `qa.read_batch` page by page: that text has the same size whatever the number of scenarios.

use crate::prompt::{KNOWN_RULE, MAX_TASK, Settings, caps_line_of, checked, video_line};
use crate::scenario::Scenario;
use crate::store::shown;

/// More scenarios than this may be split among child conversations.
pub const DELEGATE_ABOVE: usize = 3;
/// The most run ids a child's task lists; past it, the child is given positions of the batch.
pub const CHILD_RUN_IDS: usize = 50;

/// The file of a scenario, relative to the workspace.
pub fn scenario_path(id: &str) -> String {
    shown(&["scenarios", &format!("{id}.md")])
}

/// How the parent waits for its children of batch `batch` and ends the runs they left: a child
/// waiting for the person's answer (`needs-you`) is still at work. Says the same as the agent
/// file's "A large batch", steps 2 and 3.
fn wait_for_children(batch: &str) -> String {
    format!(
        "Then wait for the children with papote.wait_conversation. A child whose state is working or needs-you is still at work. Wait on a working child with a long timeoutSeconds (up to 600). \
         needs-you means it waits for the person's answer on a card: say in a message which child (its title and scenarios) waits for the person, once per wait, and go on waiting. \
         A wait on a needs-you child answers at once, so do not call it again and again: wait on the working children or play your own scenarios first; only when every child left is needs-you, pause between two waits with runner.read_run on the app's run with timeoutS 10 (it holds the Runner tab meanwhile). \
         Only once every child has finished its turn (your-turn, done or ended) or was stopped on purpose, end each run a child left: qa.read_batch {{ batch: {batch:?} }} gives each run's state, and only pending or running ones are left. \
         Begin a pending one first (qa.end_run refuses a pending run), then end it failed with the reason when its child finished without ending it, stopped when a cap or a stop on purpose ended the child. \
         Then stop the app yourself. Past a cap, stop each child still at work with papote.stop_conversation, then end its runs stopped, not failed."
    )
}

/// The rule every child is given.
const CHILD_RULE: &str = "a child never starts or stops the app, never opens a worktree of its own, never calls papote.call_agent, and calls qa.begin_run, qa.add_finding and qa.end_run itself, for its own runs only";

/// The paragraph on splitting the work, for `n` scenarios of batch `batch`; `share` says what a
/// child is given.
fn delegation(n: usize, batch: &str, share: &str) -> String {
    if n <= DELEGATE_ABOVE {
        return String::new();
    }
    format!(
        "\nSplitting the work: as there are more than 3 scenarios, you may split them among child conversations. \
         Start each with papote.call_agent, mode \"start\", agent \"qa.tester\" and workingFolder \"caller\" (so it shares your folder and your app). \
         Give each child {share}, the app's URL and this rule: {CHILD_RULE}. \
         {wait} \
         Keep for yourself the scenarios you do not give away.\n",
        wait = wait_for_children(batch),
    )
}

/// Steps 1 to 6 and the last rule; `scripts` says which Runner scripts step 2 starts.
fn orders(scripts: &str) -> String {
    format!(
        "Orders, in this order:\n\
         1. Call qa.begin_run for every run you do yourself (all of them unless you give some to children), each with its own runId and the branch you test (toCommit and target when you know them).\n\
         2. Set up the environment ONCE: start each Runner script the scenarios need ({scripts}) once, in its own worktree, with runner.start (never once per scenario), and wait until the app is ready. Open the browser once.\n\
         3. Go through the scenarios one after another, in the same app and the same browser: follow the steps, checking what is expected, and bring the app back to a known state between two scenarios instead of restarting it. On each screen you reach, run browser.audit and browser.layout, and look at a browser.screenshot of the window for what neither can see (a wrong or missing icon, a wrong colour, odd spacing, text hidden by a neighbour). browser.layout guesses: report a defect it names only once the screenshot shows it, and never take a clean answer as proof the screen looks right.\n\
         4. Record each problem you find with qa.add_finding, with the runId of the scenario it belongs to, once each. {KNOWN_RULE} Save its screenshots under .papote/qa/runs/<runId>/ and give them as evidence with the path runs/<runId>/<file>: each finding gets the screenshot taken at that moment (a ui finding without one is refused). For a display issue, take it with browser.screenshot highlight [{{selector, label}}] on the faulty element; for a problem over time (animation, flicker, jump, scroll, wrong sequence), also attach a few seconds of browser.record_start/record_stop as video evidence.\n\
         5. End each run with qa.end_run as soon as its scenario is done, without waiting for the others: state done when you went through the scenario, stopped when a limit stopped you, failed when you could not go on; a summary of what you saw, and the cost when you know it.\n\
         6. Once every scenario is done, stop what you started (the Runner runs) with runner.stop, once.\n\
         Never edit a file, commit or push: you only look and report.\n"
    )
}

/// The limits of a batch of `n` runs: a run's limits times `n`.
fn caps(settings: &Settings, n: usize) -> String {
    caps_line_of(
        &format!("the batch of {n} runs"),
        settings.cost_cap_usd * n as f64,
        settings.time_cap_minutes * n as u64,
        "end each run still running with state stopped",
    )
}

/// One scenario of the task: its identity and the path of its file, never its text, so the task
/// stays small however long the scenarios are.
fn block(i: usize, n: usize, run_id: &str, s: &Scenario) -> String {
    let tags = crate::prompt::tags_text(&s.tags);
    format!(
        "### Scenario {num} of {n}: {name}\n\
         Run id: {run_id}\n\
         Scenario id: {id}\n\
         Runner script: {script}\n\
         Tags: {tags}\n\
         File: {path}\n\
         Read its goal, steps and expected result with qa.read_scenario (id {id}, runId {run_id}) just before you play it, not before, never with files.read: with the runId it gives the main checkout's copy, what the QA tab shows, even from your worktree. Never play it from its name or goal alone; when you cannot read it, end its run failed with that reason.\n\n",
        num = i + 1,
        name = s.name,
        id = s.id,
        script = s.script,
        path = scenario_path(&s.id),
    )
}

/// The task listing every scenario of batch `batch`.
fn listed(settings: &Settings, batch: &str, runs: &[(&str, &Scenario)]) -> String {
    let n = runs.len();
    let list: String = runs
        .iter()
        .map(|(run_id, s)| format!("- {run_id}: {} ({})\n", s.name, s.id))
        .collect();
    let videos: String = runs
        .iter()
        .map(|(run_id, _)| format!("- {run_id}: {}\n", video_line(settings.video, run_id)))
        .collect();
    let mut scripts: Vec<&str> = runs.iter().map(|(_, s)| s.script.as_str()).collect();
    scripts.sort_unstable();
    scripts.dedup();
    let scripts = scripts
        .iter()
        .map(|s| format!("{s:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    let share = "its run ids, its scenario ids and scenario file paths (for the child to read with qa.read_scenario, not their text)";
    let blocks: String = runs
        .iter()
        .enumerate()
        .map(|(i, (run_id, s))| block(i, n, run_id, s))
        .collect();
    format!(
        "You are qa.tester. Run these {n} QA scenarios now, in this one conversation, and report what you find.\n\
         There is one run per scenario. Run ids, in the order of the scenarios below:\n{list}\n\
         One environment for all of them: set it up once, then go through the scenarios one after another and reuse it.\n\n\
         Per run:\n{videos}\
         {caps}\n\n\
         {orders}\
         {delegation}\n\
         Scenarios:\n\n{blocks}",
        caps = caps(settings, n),
        orders = orders(&scripts),
        delegation = delegation(n, batch, share),
    )
}

/// The task naming batch `batch` of `n` runs, to read with `qa.read_batch`: the same size
/// whatever `n` and the scenarios.
fn named(settings: &Settings, batch: &str, n: usize) -> String {
    let share = format!(
        "the batch id {batch:?} and its share as a range of positions (the child reads it with qa.read_batch {{ batch, from }} from its first position and plays only its own), or at most {CHILD_RUN_IDS} run ids with their scenario ids"
    );
    format!(
        "You are qa.tester. Run these {n} QA scenarios now, in this one conversation, and report what you find.\n\
         There is one run per scenario, all of the batch {batch}. The list is too long to be given here: before anything else, read it with qa.read_batch {{ batch: {batch:?} }}, page after page (from set to the next it answers) until next is null. \
         Each entry gives a position, a runId, a scenario id, its name, Runner script, tags and state; every scenario of it is to be run, in the order of the positions. \
         An entry with a note names a scenario that no longer exists: begin and end its run failed with that note.\n\
         One environment for all of them: set it up once, then go through the scenarios one after another and reuse it.\n\n\
         Per run: {video} (<runId> is the run's id.)\n\
         {caps}\n\n\
         {orders}\
         Each scenario: read its goal, steps and expected result with qa.read_scenario (its scenario id, whole, and the runId of its run) just before you play it, not before, never with files.read: with the runId it gives the main checkout's copy, what the QA tab shows, even from your worktree. When it answers in parts, read them all (from set to its next until next is null). Never play a scenario from its name alone; when you cannot read it, end its run failed with that reason.\n\
         {delegation}",
        video = video_line(settings.video, "<runId>"),
        caps = caps(settings, n),
        orders = orders("the Runner script of each entry"),
        delegation = delegation(n, batch, &share),
    )
}

/// The task for `qa.tester` to run the batch `batch`, `runs` being its run ids and scenarios in
/// order, at most [`MAX_TASK`] characters: every scenario listed when that fits, else the batch
/// named for `qa.read_batch`. Never cut: what would not fit is an error.
pub fn batch_task(
    settings: &Settings,
    batch: &str,
    runs: &[(&str, &Scenario)],
) -> Result<String, String> {
    let all = listed(settings, batch, runs);
    if all.chars().count() <= MAX_TASK {
        return Ok(all);
    }
    checked(named(settings, batch, runs.len()))
}

#[cfg(test)]
#[path = "prompt_batch_tests.rs"]
mod tests;
