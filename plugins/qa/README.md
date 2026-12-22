# QA

A Papote plugin: a **QA** tab for what a QA agent finds when it runs the project and compares it with its spec, each problem a finding to read, ignore or send to be fixed, kept in `.papote/qa/` (`findings.json`, `ignored.json`, `runs/<runId>/run.json`). The backend is `backend/` (crate `papote-plugin-qa`), the tab `views/`, the agent `agents/tester.md` (`qa.tester`).

## Run QA

Run QA runs `qa.tester` unattended, as an automation the backend lists with `automation.sync` (key `run-qa`, manual trigger; permission `capability:automation`). The prompt is built from the settings (what to test, copies, checks, videos, cost and time caps), so a change to them asks for approval again. In the tab:

- not approved on this computer: the button reads **Approve Run QA** and approves it;
- approved: **Run QA** starts a run (Run now);
- while a run goes on: the run panel shows the elapsed time, the cost once known and the findings so far, with **Stop run**, which stops the automation and ends the QA run `stopped` (handler `stopRun { runId? }`; it also ends a run a crashed agent left `running`).

An unattended run gets no cards: what the approval level would ask is refused, and the agent records each refusal as a finding titled "QA could not …". When the automation ends, a QA run still `running` is ended `stopped` or `failed`, and the run keeps the agent's conversation and its last message as `summary`.

## Fix and Fix all

**Fix** starts one conversation for a finding, **Fix all** one per New finding the filters show (10 at most per press), in one `startConversations` call: the shell shows its go-ahead card, and Cancel changes nothing. A bug goes to `rust.debugger` or `typescript.debugger` when the files it names are all Rust or all TypeScript/JavaScript, else to `assistant`; a spec gap and a UI issue go to `assistant`. The task holds the whole finding and asks for a fix with a test, then a report. A started finding is marked `fixing` with its conversation ("Fixing in: …"). It becomes `fixed` when the person marks it, or when a later QA run reruns its steps and calls `mark_fixed`.

## Agent tools

`begin_run`, `add_finding` (with optional `files`), `end_run`, `last_run`, `list_findings`, `mark_fixed { id, runId }`.

## Limits

- Screenshots and videos: the browser saves screenshots outside the workspace and nothing records video, so the agent gives log lines and captions as evidence for now.
- The cost of a run going on is not readable by the plugin (an automation's conversation is hidden); the panel shows the cost once the run ends with one.
