# QA

A Papote plugin: a **QA** tab of scenarios that a QA agent runs against the app, as a person would, each run's problems recorded as findings to read, ignore or send to be fixed. Everything is kept in `.papote/qa/`: `scenarios/<id>.md`, `findings.json`, `ignored.json` and `runs/<runId>/` (`run.json`, with the run's screenshots and videos). The backend is `backend/` (crate `papote-plugin-qa`, a wasm component), the tab `views/`, the agent `agents/tester.md` (`qa.tester`). The handlers, the tools and the shapes they answer are listed in `shared/types.ts`.

## Scenarios

One Markdown file per scenario, `.papote/qa/scenarios/<id>.md`: front matter (`name`, `script` the Runner script that serves the app, `tags`, and `proposedBy: agent` when the QA agent wrote it), then `## Goal`, `## Steps` (a list, one step per item) and `## Expected`. The id is the name in lower case with other characters made `-`. The tab creates, edits, renames and deletes them in its form, whose **Runner script** field offers the workspace's Runner scripts and takes a typed name too. QA cannot read `.papote/runner`: it offers a slot, `qa.scripts` (`many`, data), and its handler `runnerScripts` asks the slot's contributors through the core's `slot.call`; the Runner fills it with the names alone. Without the Runner, or when the call fails, the field offers nothing and says nothing. A hand-edited file is read too, and one that cannot be read is named in the tab. The agent proposes new ones with `save_scenario`; their detail says so until the person saves them.

## The tab

Left, the scenarios, filtered by text and tags, each with its last result: passed, failed with N findings, running, or never run. Centre, the selected scenario and its results, newest run first: status, duration, cost when the agent gave it, the agent's summary, a link to the run's conversation, and the run's findings with their evidence (screenshots drawn inline through the `evidence` handler, videos as looping clips, both with a link to their file).

## Run and Run all

**Run** starts one scenario, **Run all** every scenario the filter shows, in one press (two or more run in one conversation through `createBatch`). For each, the backend's `createRun` writes a `pending` run and the agent's task (the run id, the whole scenario, the video rule and the cost and time caps from the settings); then one `startConversations` call starts a `qa.tester` conversation per run, after the shell's go-ahead card, each in its own Git worktree. A started run keeps its conversation (`attachConversation`); a cancelled or failed one is dropped (`dropRun`).

The agent calls `begin_run` with the run id, starts the scenario's Runner script with `runner.start` (a script marked worktree runs in the agent's worktree, as a run of its own, so each run tests a fresh copy of the app), drives the app with the browser tools, saves screenshots (`browser.screenshot` with `saveTo`) and videos (`browser.record_start` / `record_stop`) under `.papote/qa/runs/<runId>/`, records each problem with `add_finding`, stops its Runner run and calls `end_run` with its state, summary and cost. A pending run the agent never begins is shown failed after an hour. A running run whose agent's turn ended without `end_run` (a crash, a stop, a closed or deleted conversation, a batch that skipped some) is shown stopped, with a note saying so: the backend reads the workspace's conversations (`conversation.list`, behind `capability:conversations.read`) and watches the conversation that called `begin_run`, else the one the run is attached to. The run stops once that conversation is listed with no turn in progress, or with a turn started after the agent last acted on the run; a conversation waiting on the person mid-turn keeps its runs. When that cannot be checked (no grant, a deleted conversation, an automation's hidden one), a run whose agent has not acted on it for 24 hours is stopped. Should the agent come back to a run stopped so (`add_finding`, `mark_fixed`, `end_run`), it runs again; pruning keeps such a run a week for that. Several runs may go at once.

## Fix and Fix all

**Fix** starts one conversation for a finding, **Fix all** one per New finding the filters show (10 at most per press), in one `startConversations` call. A bug goes to `rust.debugger` or `typescript.debugger` when the files it names are all Rust or all TypeScript/JavaScript, else to `assistant`; a spec gap and a UI issue go to `assistant`. A started finding is marked `fixing` with its conversation. It becomes `fixed` when the person marks it, or when a later run rechecks it and calls `mark_fixed`.

## Agent tools

`list_scenarios` (compact: id, name, dir, tags, script, proposed, last run; no goal, steps or expected), `read_scenario { id }` (one scenario whole; the tester calls it before it plays a scenario, as the scenario files are not in its worktree), `save_scenario`, `begin_run { runId | scenario, branch, toCommit?, target? }`, `add_finding` (see Evidence below), `end_run { runId, state, summary?, costMicros? }`, `last_run { scenario? }`, `list_findings`, `mark_fixed { id, runId }`.

**Evidence.** Each finding carries the screenshot taken at that moment (`browser.screenshot` with `saveTo .papote/qa/runs/<runId>/<name>.png`, `highlight: [{ selector, label }]` for a display issue), and a short clip (`browser.record_start` / `record_stop`) for a problem over time. Evidence paths are relative to `.papote/qa/`: `{ kind: screenshot | video, path: runs/<runId>/<name> }`. `add_finding` checks that a screenshot or video path is in the finding's own run folder and that the file exists, and refuses it otherwise. A `ui` finding with no screenshot or video is refused; a `bug` or `spec` one is added and answered with a `warning`. When the browser could not save files, a `log` evidence whose caption holds "no screenshot" (any case) stands for it.

## Limits

- A video (WebM) plays inline as a looping, muted clip (`ui-video`, fed by the same `evidence` handler) and still has its link. Over 2.5 MB it is not drawn inline; its link still opens it. It does not start by itself when the person prefers reduced motion.
- Screenshots over 2.5 MB are not drawn inline (the `ui-image` limit); their link still opens them.
- The cost of a run is the one the agent reports to `end_run`; a run whose agent did not give it shows none.
