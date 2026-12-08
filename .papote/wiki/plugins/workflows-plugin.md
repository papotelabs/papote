# Workflows plugin

**The Workflows plugin keeps named workflows for the workspace, starts them by hand, on a schedule or on an event, and keeps a record of each step of every run.** It is for the person who repeats the same chain of work (run the tests, ask an agent to fix what failed, tell me) and for the agents that must start such a chain or answer a question it paused on. It lends the Workflows tab, a Dashboard panel, agent tools and an authoring agent. Its id is `workflows`.

**Status, 2026-12-08: designed 2026-12-08, not built.** Nothing below exists in the code yet; where a sentence names code, it says whether it was *verified* in the repository. Like the [[Runner plugin]], the work lives in the core and the plugin stays a thin WebAssembly component. The pictures of the tab are three mockup pages in `.papote/design/papote/dev/` ([Mockups](#mockups)).

## What it does

| Part | In short |
|---|---|
| Workflow files | one JSON file per workflow in `.papote/workflows/` ([The file](#the-file)) |
| Triggers | by hand, on a cron schedule, or on an event ([Triggers](#triggers)) |
| Steps | `agent`, `command`, `pause`, `notify`, `http`, in order ([Step kinds](#step-kinds)) |
| Runs | one record per start, with each step's state and output ([Runs](#runs)) |
| Approval | a file is allowed once; an edit needs the person's OK again ([Approval](#approval)) |
| Workflows tab | the list on the left, **Steps** and **Runs** on the right ([The Workflows tab](#the-workflows-tab)) |
| Dashboard | a panel of recent runs and those waiting on the person |
| Agents | MCP tools and the agent `workflows.author` ([Agent tools](#agent-tools)) |

## Where the work lives

**Decided 2026-12-08 (Person): the executor, the scheduler and the event bus live in the core, in a new crate `papote-workflows`; the plugin stays a wasm component that draws the tab and relays calls.** Checked in the code on 2026-12-08, a plugin cannot do the job itself:

- **A plugin cannot start an agent turn.** `conversation.send` is answered `-32601` (*verified*, `crates/papote-plugin-host/tests/hostile_plugins.rs:287` lists it among the methods a plugin may not call, and line 299 asserts the code).
- **There is no event bus and no plugin-to-plugin call.** `crates/papote-plugin-runner/wit/plugin.wit` has the interfaces `rpc`, `host`, `process`, `secrets`, `settings` and `slots`, none for events; the [[Roadmap#6. Plugins and slots]] lists "services and triggers, plugin-to-plugin calls" as planned.
- **A timer tick cannot start a run.** A tick serves no message, so it has no caller; the host answers `run.list`, `run.read` and `run.forget` for it and refuses `run.start` and `run.stop` (*verified*, `crates/papote-plugin-host/src/requests_run.rs`, header comment). A scheduled workflow could not start a command through the plugin.
- **Timers do not survive.** The plugin's timers (`crates/papote-plugin-runner/src/timers.rs`) belong to the plugin's process; a Reload or the idle stop (`crates/papote-plugin-host/src/lifecycle.rs`) ends them. A schedule must outlive both.

```mermaid
flowchart LR
    A["Agent<br/>(tool call)"] --> P["Workflows plugin backend<br/>(wasm, thin)"]
    V["Workflows tab, panel<br/>(views)"] -->|"plugin.call"| P
    P -->|"core request workflow.*"| W["Core: papote-workflows<br/>executor, scheduler, event bus"]
    S["Scheduler<br/>(cron, while Papote runs)"] --> W
    E["Event bus<br/>(Runner, agent, Git, files)"] --> W
    W -->|"command, Runner script"| R["papote-runs<br/>owner workflow:run id"]
    W -->|"agent step"| T["Agent turn service<br/>(open point)"]
    W -->|"notify, http, pause"| N["Core notify, network grants, bell"]
    P -->|"reads, writes"| F[(".papote/workflows/*.json")]
    W -->|"digests, run records"| D[("core store")]
```

## The file

One file per workflow, **`.papote/workflows/<id>.json`**; the file name is the id (letters, digits, `-`, `_`). The plugin's `files.write` grant is `${workspace}/.papote/workflows` and nothing wider, as the Runner's is. The file is committed, so it holds **no secret**: a value that must be secret is written `secret:<name>` ([http](#step-kinds)).

```json
{
  "name": "Fix a failed build",
  "description": "When the build fails, ask an agent to fix it and tell me.",
  "inputs": [ { "name": "branch", "type": "string", "default": "main" } ],
  "triggers": [
    { "manual": true },
    { "schedule": "0 9 * * 1-5" },
    { "event": "runner.run.ended", "when": { "script": "build", "state": "failed" } }
  ],
  "steps": [
    { "id": "log", "kind": "command", "script": "build-log" },
    { "id": "fix", "kind": "agent", "agent": "rust-engineer",
      "prompt": "The build failed on {{inputs.branch}}:\n{{steps.log.output}}", "onError": "continue" },
    { "id": "ok", "kind": "pause", "ask": "approve", "text": "Keep the agent's fix?", "if": "steps.fix.ok" },
    { "id": "tell", "kind": "notify", "text": "Fix ready: {{steps.fix.conversation}}" }
  ]
}
```

| Field | Meaning |
|---|---|
| `name` | Shown in the tab; unique ignoring case, at most 60 characters |
| `description` | One or two sentences |
| `inputs` | Typed values asked at a **manual** start (`string`, `number`, `boolean`, `choice`), each with an optional `default`. A schedule or an event uses the defaults |
| `triggers` | A list; see [Triggers](#triggers). An empty list is a workflow started only by tools |
| `steps` | Ordered. Each has an `id` (unique in the file), a `kind`, an optional `if` and `onError` |
| `if` | A condition, a plain expression ([Conditions](#conditions)); a false one marks the step *skipped* |
| `onError` | `stop` (default): the run ends `failed`. `continue`: the step is `failed`, the run goes on |

**Values.** Text fields hold `{{inputs.x}}`, `{{trigger.*}}` (what started the run: the event's fields, the scheduled time) and `{{steps.<id>.output}}` (and the other fields a kind gives). An unknown name is refused by `check` before any run. A value taken from a step's output or an event is **untrusted text**: it goes into a prompt fenced, as the Runner fences logs ([[Runner plugin#Logs and history]]), and is never run as a command line (a `command` step's arguments are whole values, not re-split).

`{{ }}` has one meaning: text put into prompts, bodies, URLs and titles. A condition is not a template ([Conditions](#conditions)).

### Conditions

**Decided 2026-12-08 (Person): `if` is a plain expression, not a `{{ }}` template.**

```json
{ "if": "steps.test.failed" }
{ "if": "inputs.apply == 'yes' && steps.test.exit != 0" }
```

| Part | Allowed |
|---|---|
| Names | `steps.<id>.<field>`, `inputs.<name>`, `trigger.<field>` |
| Literals | strings in single quotes, numbers, `true`, `false` |
| Comparison | `==` `!=` `<` `>` `<=` `>=` |
| Logic | `&&` `||` `!` and parentheses |
| Not allowed | function calls |

- **Comparisons are typed, with no string coercion:** `steps.test.exit == 0` compares numbers, `inputs.apply == 'yes'` compares text.
- **`check` verifies every name**, not only the syntax: the step id must exist in the workflow, the field must be one the step kind gives ([Step output fields](#step-output-fields)), and the input must be declared.
- **Why:** it reads like the conditions of GitHub Actions and of AIDE workflows, which agents already write. The template form compared text, broke on values holding quotes or spaces, and failed only at run time.
- **Open point for build step 1:** what `failed` and `ok` mean for a step that was *skipped* (false, an error in `check`, or a third state).

**No loops and no parallel branches in v1.** A workflow is a straight line with skips.

## Triggers

| Trigger | Written | Fires |
|---|---|---|
| Manual | `{ "manual": true }` | when the person or an agent starts it |
| Schedule | `{ "schedule": "0 9 * * 1-5" }` | at each time the five-field cron expression names, in the machine's local time |
| Event | `{ "event": "runner.run.ended", "when": { "script": "build", "state": "failed" } }` | when an event of that name arrives whose fields match `when` |

**Scheduler.** It lives in the core and fires **only while Papote runs**. **Decided 2026-12-08 (Person): a time that passed while Papote was closed is skipped, not run late, and the tab lists it as "missed 09:00 (Papote closed)".**

**Event bus.** Four events in v1 (**Decided 2026-12-08, Person**); **none is emitted today**, and each is its own work item ([Build order](#build-order)):

| Event | Fields for `when` and `{{trigger.*}}` |
|---|---|
| `runner.run.ended` | `script`, `state`, `exitCode`, `run` |
| `agent.turn.finished` | `agent`, `conversation`, `outcome` |
| `git.changed` | `kind` (`commit` or `branch`), `branch`, `commit` |
| `file.changed` | `glob` (matched against the changed path), `path` |

A workflow started by its own last step's effect (a `git.changed` after its own commit) is stopped by a rule the core keeps: a workflow does not start while one of its runs is live, and the second trigger is listed as "skipped: still running".

## Step kinds

| Kind | Does | Gives |
|---|---|---|
| `agent` | Prompts an agent, in a **new conversation** or in **the one this run already opened** (`"conversation": "new"` or `"same"`); waits for its turn to end | `output` (its last message), `conversation` (a link to it) |
| `command` | Runs `{program, args, cwd?}` with no shell, or a [Runner](#runner-scripts-in-a-command-step) script by `script` name ([fields](#command-step-fields)) | `ok`, `failed`, `exit`, `output` (the tail of what it printed) |
| `pause` | Waits for the person: **approves**, **picks an option** or **edits a value**; an optional `timeoutMinutes`, after which the step takes `onTimeout` (`stop` or `continue`); a run waits at a pause at most `pauseTimeoutHours` ([Settings](#settings)) | `answer` |
| `notify` | A toast in Papote, optionally a desktop notification (`"desktop": true`) | none |
| `http` | A URL call (`method`, `url`, `headers`, `body`); a header value `secret:<name>` is filled in by the core and never stored in the run | `status`, `body` (capped) |

A step is `ok` when it ended without failing (`command` with exit code 0, `http` with a 2xx, `agent` with a finished turn). Each step's output is capped when kept; the record says so when it was cut.

### Step output fields

The fields an expression or a `{{steps.<id>.<field>}}` can read. `check` refuses any other.

| Kind | Fields |
|---|---|
| `command` | `ok`, `failed`, `exit` (number), `output` |
| `agent` | `ok`, `output`, `conversation` |
| `pause` | `answer` |
| `http` | `ok`, `status` (number), `body` |
| `notify` | none beyond `skipped` |
| every kind | `skipped` (true when the step was skipped) |

`failed` is given by `command` here; whether the other kinds give `failed` is for build step 1 to settle with the skipped-step point in [Conditions](#conditions). The `exitCode` of the `runner.run.ended` event ([Triggers](#triggers)) is an event field, not a step field.

### Command step fields

**Decided 2026-12-08 (Person): a `command` step is either `{program, args, cwd?}` or `{script: "<Runner script name>"}`; exactly one of `program` or `script`.**

- `program`, `args`, `cwd?`: run **with no shell**, as the Runner's `run.start` does; `args` is a list of whole values, never re-split.
- `script`: runs in the Runner's table and needs the Runner's approval ([Runner scripts in a command step](#runner-scripts-in-a-command-step), decided earlier).
- `check` refuses a step with both or neither.

- **`http` and the network:** the call follows the same network grants a plugin's `network` permission gets ([[Plugin sandbox]]); a host not granted is refused with the reason in the step.
- **`agent`:** the core needs a service that starts a turn of a named agent in a conversation and returns when it ends. **Open point for `rust-engineer`, unverified:** whether a reusable one exists. What was checked: `papote.call_agent` (`crates/papote-core/src/call_agent.rs`) has a `nested` mode that runs the called agent in a turn of its own inside an existing conversation and returns its last message, and a `new` mode that only prepares a conversation without running it; neither starts a turn in a conversation with no calling turn, which is what a scheduled run needs. Whether the engine's code behind `nested` (`crates/papote-core/src/engine/call_agent.rs`) can be called without a parent turn is not established.
- **The approval mode.** An `agent` step started by a schedule has no person at the keyboard: the conversation it opens takes the workspace's default approval mode, and a tool call it cannot make unattended waits on a card in that conversation (the run shows the step as *waiting on the person*).

### Runner scripts in a command step

**Decided 2026-12-08 (Person): a Runner script started by a `command` step runs in the Runner's own table of runs**, so it appears in the Runner tab and in its History and still fires `runner.run.ended`. The Runner's own approval must already allow the script: a script that **Needs your OK** there fails the step with that reason, whoever started it ([[Runner plugin#Approval]]). A program with arguments (no `script`) runs through `papote-runs` too, under owner `workflow:<run id>`.

## Runs

A run is one start of a workflow. The core's executor holds it; the tab only shows it.

```mermaid
stateDiagram-v2
    [*] --> running: start
    running --> waiting: a pause step, or a step waiting on a card
    waiting --> running: answered
    running --> succeeded: last step done
    running --> failed: a step failed, onError stop
    running --> stopped: Stop
    waiting --> stopped: Stop, or the pause timed out with stop
    succeeded --> [*]
    failed --> [*]
    stopped --> [*]
```

- A run record has an id `w_<ULID>`, the workflow's id, **who started it** (the person, an agent with its conversation, a schedule, an event with its fields), a state, and per step: state (`pending`, `running`, `waiting`, `succeeded`, `failed`, `skipped`), start and end, output, and links (an agent step's conversation; a command step's Runner run).
- **A server restart ends a live run**, as it ends the Runner's ([[Runner plugin#Runs]]); the record says "ended when Papote restarted". A paused run does not survive it either in v1.
- **Stop** stops the step under way (a command's tree, an agent's turn) and marks the rest *skipped*.
- **A paused run also appears in the bell**, with the question; answering from the bell or from the tab is the same call.
- The history keeps the last `historyRuns` runs per workflow and each run for `keepRunsDays` ([Settings](#settings)).

## Approval

**Decided 2026-12-08 (Person): approve the file once.** A workflow can run commands and prompt agents, and the file can arrive with `git pull`, so it is not trusted ([[Runner plugin#Approval]] keeps the same rule for scripts).

- The core keeps a **digest** of each file the person allowed (in its own store, never in the workspace), with the folder's identity as the Runner does, so a file counts only in the folder it was allowed in.
- **Schedules and events fire only while the file matches its digest.** Any edit, by hand, by `git pull` or by an agent, shows **Needs your OK** on the workflow until the person clicks **Allow**; a new file is the same.
- **A manual start by the person runs** the file as it is: the click is the person's own decision, and the tab shows what is about to run. **A start by an agent follows the conversation's approval mode** ([[Core tools and cards]]), and is refused for a file that **Needs your OK**.
- **Allow** shows the steps in words (each command, URL and prompt in full, the triggers), and the changed lines against the file the person last allowed. Only a person's click allows: the tab's view acts for the person, and no tool allows.
- Approval covers the file, not what a Runner script or a program then does; that is the Runner's trust ([[Runner plugin#Security]]).

## The Workflows tab

One `shell.tab` `workflows`, marked `actsForPerson`. A list on the left, the selected workflow on the right; below a container width of about 56 rem the two become a master-detail pair ([[UI component guidelines]]).

- **Left:** each workflow with its triggers (as short text: *manual*, *weekdays 09:00*, *on build failed*), its last result, and **Needs your OK** when the file is not allowed; ▶ starts it (asking for its inputs first). Missed schedule times are listed under the workflow ("missed 09:00 (Papote closed)").
- **Right, two tabs:**
  - **Steps:** the workflow drawn as a flow, one box per step with its kind and condition; **Allow** and the exact contents here when it Needs your OK.
  - **Runs:** the history; opening a run shows each step's state and output, the link to an agent step's conversation, and a **paused step answered there** (**Approve**, the options, or the edit field).
- Creating and editing a workflow is by the agent `workflows.author` or by hand in the file; the tab has no step editor in v1.
- **Empty state:** "No workflows yet", with what the author agent does. **No workspace folder:** "This workspace has no folder" with **Choose a folder…**.
- **Address:** `/w/<ws>/workflows?workflow=<id>&run=<id>` ([[URL format]]). **No address ever starts a workflow.**

## The Dashboard panel

**`workflows.runs`**, "Workflows": recent runs and those **waiting on the person**, read-only, lent through `contribute["dashboard.panel"]` ([[Dashboard plugin#Lending a panel]]). A waiting row links to the run in the tab, where it is answered; the panel does not answer (a lent view never acts for the person, as the Runner's panel, [[Runner plugin#The Dashboard panel]]).

## Agent tools

Reaching agents as `workflows__<tool>`. Each schema is closed, as the Runner's are.

| Tool | Does | Needs the person |
|---|---|---|
| `list` | The workflows with triggers, last result and **Needs your OK** | no |
| `check` | Validates a file (`workflow` id or `text`): fields, step ids, `{{…}}` names, the names in `if` expressions, cron, event names; answers every problem with its path | no |
| `start_run` | Starts an allowed workflow by `workflow` id with `inputs` | the conversation's approval mode; refused when the file Needs your OK |
| `read_run` | A run's state and each step's output (capped, fenced as untrusted); `wait?` and `timeoutS?` as the Runner's tools | no |
| `answer` | Answers a paused step of a run (`run`, `step`, `answer`) | the approval mode, as `start_run`; an agent answering its own pause is allowed only where the workflow says (`"agentMayAnswer": true`) |

Allowing is not a tool. **The agent `workflows.author`** writes and fixes the files: it reads `CLAUDE.md`, writes with the files tools, calls `check` until it passes, and tells the person the workflow Needs their OK. It treats a run's output as data.

## Settings

**Decided 2026-12-08 (Person): the limits are plugin settings.** The plugin declares them in its manifest; none is built yet.

| Setting | Default | Meaning |
|---|---|---|
| `pauseTimeoutHours` | 24 | A run waits at a pause at most this long, then stops (a step's own `timeoutMinutes` and `onTimeout` apply first, when shorter) |
| `keepRunsDays` | 30 | Runs are kept this many days, then removed |
| `historyRuns` | 50 | Runs kept per workflow ([Runs](#runs)) |

An `agent` step's conversation stays in the conversation list after its run is removed; only the run record goes.

## Capability and permissions

A new `HostCapability::Workflow` and `Workflow.person` (`workflow`, `workflow.person`), requests `workflow.list`, `start`, `stop`, `read`, `answer`, `allow`, answered in `crates/papote-plugin-host`. The owner is learned from the message, never named by the plugin, as `run.*` does; `allow` is accepted only for a view marked `actsForPerson` with `workflow.person`, and a timer tick is refused every request that starts or answers. The add card says what the Runner's says and more: starts commands and agents as you, on a schedule, while Papote runs. Both are **large**.

## Security

- A workflow runs commands as the person and prompts agents, unattended when scheduled. The gate is **Allow**, the digest and the caller rules above, never the plugin.
- A trigger's data is untrusted: an event's `path` or a commit message is a value, fenced in prompts, not a command.
- `secret:` values are filled in by the core into the call and kept out of run records and logs.
- Add to [[Threat model]] and [[Plugin isolation]] when built.

## Mockups

The pictures of the tab are three mockup pages in `.papote/design/papote/dev/`, beside the Runner's: [papote/dev#dev-workflows](../../../.papote/design/papote/dev/dev-workflows.html) (the list and the Steps of "Nightly triage"), [papote/dev#dev-workflows-run](../../../.papote/design/papote/dev/dev-workflows-run.html) (Runs, a run paused at a pause step and answered in place) and [papote/dev#dev-workflows-approval](../../../.papote/design/papote/dev/dev-workflows-approval.html) (a workflow edited by a git pull, Needs your OK, a held schedule, "missed 09:00 (Papote closed)"). Where they and this page differ, this page is the specification.

## Not built

Everything: this page is the design. Left out of v1 on purpose: loops, parallel branches, a step editor in the tab, running a missed schedule time late, a run that survives a server restart, a step kind for a Git operation (a `command` does it).

## Build order

Every step is **one** `call_agent` task ([[Terminal plugin#Build order]] has the rule). Owners as in `CLAUDE.md`.

| # | Step | Owner | Needs | Status |
|---|---|---|---|---|
| 1 | The file format and `check` (schema, ids, `{{…}}` names, `if` expressions, cron) | `rust-engineer` | none | not built |
| 2 | The executor `papote-workflows` with `notify`, `command` and `http` steps, runs on `papote-runs` (owner `workflow:<run id>`) | `rust-engineer` | 1 | not built |
| 3 | The `agent` step, after settling the open point on a reusable turn service ([Step kinds](#step-kinds)) | `rust-engineer` | 2 | not built |
| 4 | The `pause` step: the answer, the timeout, the bell entry | `rust-engineer` | 2 | not built |
| 5 | The capability `workflow` and `workflow.person`, the requests, the plugin base and the tools `list`, `check`, `start_run`, `read_run`, `answer` | `rust-engineer`, then `plugin-writer` | 2 to 4 | not built |
| 6 | The Workflows tab: list, **Steps**, **Runs**, the answer to a pause; the shell's add-card lines | `plugin-writer`, `shell-engineer` | 5 | not built |
| 7 | Approval: the digests, **Needs your OK**, **Allow** | `rust-engineer`, `plugin-writer` | 5 | not built |
| 8 | The scheduler: cron, only while the file is allowed, missed times listed | `rust-engineer` | 7 | not built |
| 9 | The event bus, **one event per task**: `runner.run.ended`, `agent.turn.finished`, `git.changed`, `file.changed` | `rust-engineer` | 7 | not built |
| 10 | The Dashboard panel and the agent `workflows.author` | `plugin-writer` | 6 | not built |

Steps 3 and 4 touch the executor and run one after another; 8 and 9 touch different files and could run at once.

## Decisions

Made by the person, 2026-12-08.

| # | Decision |
|---|---|
| 1 | **The work lives in the core** (`papote-workflows`), the plugin stays a thin wasm component ([Where the work lives](#where-the-work-lives)) |
| 2 | **A missed schedule time is skipped** and listed in the tab ([Triggers](#triggers)) |
| 3 | **Four events in v1:** Runner run ended, agent turn finished, Git commit or branch change, file changed ([Triggers](#triggers)) |
| 4 | **Runner scripts in a `command` step run in the Runner's table**, so they show in its tab and fire "run ended"; the Runner's approval must already allow them ([Runner scripts in a command step](#runner-scripts-in-a-command-step)) |
| 5 | **Approve the file once;** an edit needs the person's OK again; a manual start by the person runs, an agent's follows the approval mode ([Approval](#approval)) |
| 6 | **No loops or parallel branches in v1** ([The file](#the-file)) |
| 7 | **Conditions (`if`) are plain expressions,** not `{{ }}` templates; `check` verifies every name ([Conditions](#conditions)) |
| 8 | **A `command` step is `{program, args, cwd?}` with no shell, or `{script}`;** exactly one ([Command step fields](#command-step-fields)) |
| 9 | **The limits are plugin settings:** `pauseTimeoutHours` 24, `keepRunsDays` 30 ([Settings](#settings)) |

## Open questions

- Whether a reusable core service starts an agent turn and awaits its answer without a calling turn ([Step kinds](#step-kinds)); `rust-engineer` settles it in build step 3.
- What `failed` and `ok` mean for a skipped step in a condition, and which kinds give `failed` ([Conditions](#conditions)); `rust-engineer` settles it in build step 1.
