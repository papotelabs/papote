# Changelog

All notable changes to the QA plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- A finding's screenshot can be zoomed, panned, fitted and maximised (`ui-image` with `zoom`), as a diagram can. A click on the picture no longer opens the Files tab; its "Open image" link still does.
- Tool `read_scenario { id }`: one scenario whole (name, dir, tags, script, proposed, goal, steps, expected, last run), refused clearly for an unknown id. `begin_run` also answers the scenario's full text in `scenario`.
- Scenarios in folders (backend): a scenario file may sit in sub-folders of `.papote/qa/scenarios/` (`auth/login/sign-in.md`), and its id is then its path without `.md` (`auth/login/sign-in`; each part lower case letters, digits and `-`, at most 8 parts). Top-level ids are unchanged. The list answer gains `dirs` (every folder, empty ones too) and each scenario a `dir`. `saveScenario` and `save_scenario` take an optional `dir`; new `moveScenario` / tool `move_scenario` (move and/or rename, the runs follow the new id), `createScenarioDir`, `renameScenarioDir` and `deleteScenarioDir` (empty folders only).
- Batch run: the backend's `createBatch` makes one pending run per scenario (2 or more, all with the same `batch` id) and one task for a single `qa.tester` conversation that sets up one environment (one worktree, one app start, one browser) for all of them.
- The scenario list takes several selected scenarios (Ctrl/Cmd+click, Shift+click, Ctrl/Cmd+A) and a right-click menu (Run, Edit, Delete) that acts on the selection; two or more scenarios, and Run all, run in ONE conversation with one environment through `createBatch`, one scenario keeps its own conversation.
- The form's **Runner script** field offers the workspace's Runner scripts as you type, read again each time the form opens, and still takes a name typed in full (the Runner not added, or a script not written yet). QA offers a slot, `qa.scripts` (`many`, data), which the Runner fills with its scripts' names; the backend's new handler `runnerScripts` asks it through the core's `slot.call`. No new permission: QA still never reads `.papote/runner`. Without the Runner, or when the call fails, the field offers nothing and nothing is said.
- Batch task: each scenario is given by its run id, scenario id, Runner script, tags and file path instead of its whole text; the tester reads its goal, steps and expected with `qa.read_scenario` when it plays it, which keeps the agent's context small. Children of a split batch get ids too.

### Changed

- The QA tab comes back as you left it when you switch tabs, reload or restart Papote: the scenario or finding shown, or All findings, is in the tab's address (`?scenario=<id>`, `?view=findings&finding=<id>`); the ticked scenarios, the list's filter and tag chips, the folders collapsed, the findings' filters, the split between the list and the centre, and the scrolls and zooms of the evidence are kept. The New or Edit scenario form, the Ignore dialog and the folder prompts left open come back with what was typed; each is dropped when the scenario or finding it is about is gone.
- **Most a run may cost** is $5 by default instead of $2: a long scenario whose app had to be built first was stopped halfway. A value you set yourself is kept.
- Tool `list_scenarios` is compact (id, name, dir, tags, script, proposed, last run; no goal, steps or expected), so hundreds of scenarios fit an answer; the tab's `scenarios` handler still answers everything.
- `qa.tester` reads each scenario with `qa.read_scenario` before playing it, never with `files.read`, never improvises steps from the goal, and ends a run `failed` when it cannot read its scenario.

### Changed

- **Run all** runs every scenario the filter shows in one press: the 10-per-press cap is gone, in the tab and in `createBatch`.
- The **Proposed by agent** badge is gone from the scenario list and the scenario's header; the detail's note still says the agent proposed it.
- New permission `capability:conversations.read`: the backend reads the workspace's conversation metadata (titles, states, tags, agents, dates, costs and turn counters, never what is said in them), to settle runs whose agent stopped.

### Fixed

- An agent working in its own Git worktree now keeps its scenarios there: `save_scenario` and `move_scenario` write in that worktree's `.papote/qa/scenarios/` (the answer gives the `file` and its `folder`), and `list_scenarios`, `read_scenario`, `begin_run { scenario }` and the duplicate-id check see them, the worktree's copy of a scenario winning over the main checkout's; such a run notes the worktree in `worktree`. Before, every scenario it proposed landed untracked in the main checkout, off its branch. The folder comes from the core's call context, never from an argument; a folder that is not one of Papote's worktrees, or one that cannot be reached, is refused rather than replaced by the main checkout. A run the tab started still plays the main checkout's copy, what the tab shows (edits not committed yet included): `begin_run { runId }`, `read_batch` and `read_scenario` with the new optional `runId` (refused for a run of another scenario; the tasks and `qa.tester` pass it) read only the main checkout, and need neither the worktree nor the new permission, like `add_finding`, `end_run`, `list_findings`, `mark_fixed` and `last_run`. `read_scenario` answers the `folder` it read from. Runs, findings and evidence stay in the main checkout's `.papote/qa/`. The tab and an agent with no worktree are unchanged. New permission `files.write:${workspace}/.papote/work`, to reach the worktrees: until it is granted, the tools an agent uses on its worktree's scenarios (`save_scenario`, `move_scenario`, `list_scenarios`, `read_scenario` without a tab run's `runId`, `begin_run { scenario }`) are refused from a worktree.
- Run retention no longer loses results when several batches run at once: pruning past `keepRuns` spares a run that first found a finding still open (new, fixing) and the newest begun run of each scenario (what `last_run` answers). Before, three parallel batches began more than 20 runs within an hour, and each `begin_run` deleted the batches' own runs with their open findings and the older fixed ones.
- **New scenario** and **Edit**: the fields scroll and **Cancel** and **Save** stay in sight under them, with the backend's refusal just above the buttons; the form takes the whole pane instead of a short scroll box. Alone (the compact size, or before the first scenario) the form is the tab's body, with **Back** above it when there is a list to go back to.
- **Name** and **Runner script** say they are required and take at most 120 and 60 characters, as the backend does. Save with one of them empty sends nothing and says what to enter under that field, until it is typed in, instead of "script must be 1 to 60 characters".

- A run no longer shows **Running** for ever when its agent's turn ended without `end_run` (a crash, a stop, a closed or deleted conversation, a batch that skipped some of its runs): it is shown stopped, with a note, once its conversation (the one that called `begin_run`, else the one attached) is listed with no turn in progress, or with a turn started after its agent last acted on the run. When that cannot be checked (no grant, a deleted conversation, an automation's hidden one), after 24 hours with no act of its agent. The tab reads again on `conversations.changed` while a run goes on. An agent that comes back to such a run (`add_finding`, `mark_fixed`, `end_run`) finds it running again, and pruning keeps it a week for that.
- A run whose conversation's turn ended before its agent began it (the turn failed, was stopped, or the conversation was ended or closed) no longer shows **Running · Starting** for an hour: it is shown failed at once, with that reason. A run of a batch is failed so only once its conversation is ended, as its parent may still begin it.
- The go-ahead card of **Run** shows the task with its line breaks, not a literal `\u{000A}` (a fix in Papote's shell).

- **Run** and **Run all** no longer delete old runs before you say yes: a cancelled start deletes nothing, and older runs go only as the new ones really begin.
- A scenario that still fails on a problem already in the list shows **Failed**, not **Passed**; its results list that problem as **Already known**. The older run that first found it is kept as long as a newer one refers to it.
- When a batch is shared out, a test that waits for your answer is no longer ended as failed, and the app it uses is not stopped under it.
- Shift and click over a long list selects every scenario in between, also those off screen.
- With several scenarios selected, **Run** and **Delete** always act on the ones selected now, also when two have the same name.
- A **Run all** of any size, and a scenario of any length, reach the agent whole: a large batch is read page by page with the new tool `read_batch { batch, from? }`, and `read_scenario` gives a long scenario in parts (`from`).

- A scenario with no goal, steps or expected result no longer draws an empty panel above Results.

- The scenario list is a `ui-tree`, not a `ui-list`: only a tree draws a folder's open/close arrow and opens and closes it with Right and Left, so folders can now be collapsed.

## [0.2.0] - 2026-12-22

### Added

- Scenarios: one Markdown file each in `.papote/qa/scenarios/` (name, Runner script, tags; goal, steps, expected result), created, edited and deleted in the tab's form. Agent tools `list_scenarios` and `save_scenario`; a scenario the agent wrote shows **Proposed by agent** until the person saves it.
- The tab lists the scenarios with their last result, and shows the selected one's runs, newest first: status, duration, cost, summary, conversation, and the findings with their screenshots inline and their videos as links.
- **Run** and **Run all** (10 at most per press) start one `qa.tester` conversation per scenario, after the shell's go-ahead card, each in its own Git worktree; several runs may go at once.
- `end_run` takes the agent's `summary`; `last_run` takes a `scenario`.

### Changed

- `begin_run` begins the run the tab created (`runId`), or a run of a `scenario` asked for in chat.
- `qa.tester` runs one scenario: starts its Runner script in its worktree, drives the app with the browser tools, saves screenshots and videos under `.papote/qa/runs/<runId>/`.

### Removed

- **Run QA**, the unattended automation, with its permission `capability:automation` and its settings what to test, copies of the app and what to check.

## [0.1.0] - 2026-12-21

### Added

- The findings of a QA agent's runs kept in `.papote/qa/`: `findings.json`, `ignored.json` and one folder per run, the newest ones as many as the **Runs kept** setting says.
- Agent tools: `begin_run`, `add_finding`, `end_run`, `last_run` and `list_findings`. A problem already ignored, or already reported and still open, is not added twice.
- Settings: what to test, copies of the app, what to check, videos, the most a run may cost and take, and runs kept.
- **Run QA** runs the agent `qa.tester` as an automation (`capability:automation`): **Approve Run QA** on a computer where it is not approved, then Run now; **Stop run** while it runs, with the elapsed time, the cost and the findings so far. An unattended run records what it was refused as "QA could not …" findings.
- **Fix** and **Fix all** start one conversation per finding, after the shell's go-ahead card, with a debugger or the Assistant chosen from the finding; the finding shows "Fixing in: …".
- Agent tool `mark_fixed`, for a finding a later run no longer reproduces, and `files` on `add_finding`.
