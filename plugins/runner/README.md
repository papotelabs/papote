# Runner plugin

Papote's Runner (wiki: Runner plugin): the workspace's scripts in `.papote/runner/runner.json`,
the person's approval of each, and their runs, which the core holds (`permissions.host: ["run",
"run.person"]`). This version is **build steps 4 to 8**: the file, its checks, the approvals,
the backend handlers, the tab's scripts (the list with each state and ▶ / ■, the selected
script's head with Start / Stop / Restart / Edit / Delete, **Needs your OK** with **Allow**, the
form, the empty states), the Run tab's live log with a failed run's banner, every run's **stored
log**, **History**, the **agents' tools**, and (step 9) the agent `runner.engineer`
(`agents/engineer.md`) with the guide every agent can read (`GUIDE.md`, `papote.guide`). The
Dashboard panel is step 10.

## Layout

| Path | What |
|---|---|
| `plugin.json` | The manifest: the `run` grant, `files.write` of `${workspace}/.papote/runner` only, `backend.keepAlive`, the tools, the settings, the tab marked `actsForPerson` |
| `backend/` | The wasm component (Rust, `papote-plugin-sdk`): `split.rs` (a command line, no shell), `script.rs` (one entry, checked), `file.rs` (`runner.json`), `approval.rs` (the digests in `${data}`), `pump.rs` (the timer that stores every log), `pieces.rs` (a read cut into records), `stored.rs` (the log files), `history.rs` (`history.json`, rotation), `tail.rs` (a failed run's last error lines), `plugin.rs`, `plugin_logs.rs` (the handlers), `tools.rs` (the tools' schemas), `plugin_tools.rs`, `plugin_read.rs` (what they do), `logtext.rs` (a log as plain lines, the pattern, the untrusted fence) |
| `views/tab.ts` | The tab: reading the list, the actions, what is drawn where; hands `run.log` events to the log shown; reads again on `run.ended`, and, through the SDK `poller`, every 2 s while a run is live (30 s otherwise); the poller pauses while the tab is hidden and reads again when it is shown. Each read redraws only what changed |
| `views/runLog.ts`, `views/logReader.ts`, `views/logModel.ts` | A run's `ui-log` and its place in the stored log; records into whole lines; the events and answers checked |
| `views/historyPane.ts`, `views/history.ts`, `views/historyModel.ts` | History: the table, a past run's log, **Delete log** |
| `views/model.ts` | The `scripts` answer checked and reshaped: states, the old and new lines, the address (`?script=`, `?run=`) |
| `views/rows.ts`, `views/detail.ts`, `views/form.ts`, `views/layout.ts` | The list's rows, the selected script's side, the form, the whole-tab states |
| `views/strings.ts`, `views/place.ts` | The words (English, the locale's numbers, times and sizes), a place redrawn only when what it shows changed |
| `test/` | The manifest, the view's logic, the tab and History against a stand-in shell (`fakeShell.ts`) and backend (`backend.ts`) (vitest); the backend's tests are `cargo test` |

## The gate

A script starts only when the SHA-256 of what it runs (name, program, every argument, folder,
environment) equals the digest the person recorded by saving it in the tab or clicking **Allow**.
The plugin reads the file again at each start and sends the core exactly what it digested. A
file changed by a pull, a hand edit or an agent shows **Needs your OK**.

## Handlers

| Handler | Params | Answer |
|---|---|---|
| `scripts` | none | `{ file: { state, version, path, problem }, scripts: [...], runs: [...], runsProblem? }`; `runs` the core's, then the history's it no longer holds |
| `save` | `name`, `command` (a line or `{ program, args }`), `cwd?`, `env?`, `previous?`, `version?` | `{ version, script, running }` |
| `delete` | `name`, `version?` | `{ version, stopped, forgotten }`; the script's history and stored logs go too |
| `allow` | `name`, `digest` (the one `scripts` gave) | `{ script }` |
| `start`, `restart` | `name` | the core's run record; the pump starts storing it |
| `stop` | `run` | the core's final run record |
| `log` | `run`, `from?` | `{ run, state: kept \| removed \| none, from, next, size, skipped, records }`: a page (192 KiB) of the stored log |
| `history` | `name` | `{ runs }`: the script's runs, newest first, each the core's record shape plus `log`, `logSize`, `endedOnRestart` |
| `deleteLog` | `run` | `{ run }`: an ended run's stored log removed, its row kept |
| `tail` | `run` | `{ run, lines: [{ text, stream }] }`: the last error lines, from the last 16 KiB of the stored log |

## Stored logs and the history

**The pump is a timer** (`pump`, 250 ms) and the only reader of the core's ring: the core answers a
tick's `run.list`, `run.read` and `run.forget`. It is set by every handler call and by the
settings at `initialize`, and stops when nothing is left to store. Each tick lists the core's runs
now and then (every 4 s), reads each open run up to four times 48 KiB, appends what it read to
`${data}/logs/<run>.log`, and sends it to every view as `run.log`. At most twelve events a tick
(48 a second, under the 60 Papote takes); a flood waits in the ring. When a run has ended and its
log is read to the end, the pump writes its end record, ends its history row, applies the
rotation, calls `run.forget`, and sends `run.ended { run, size }`.

**A stored log** is JSON lines, each what the log widget's `append` takes plus `c`, the core's
cursor after it: `{ c, stream, ts, text }`, `{ c, close: true }`, `{ c, lines: [...] }` (a note:
"N bytes were not kept", in English since it is stored), and last `{ c, end: { state, exitCode?,
endedAt?, endedOnRestart? } }`. On start the plugin resumes each run from its file's last `c`,
cutting a line left half-written.

**`history.json`** is `{ version: 1, runs: [{ id, script, owner, startedAt, endedAt?, state,
exitCode?, bytes, dropped, log: kept | removed, logSize, endedOnRestart? }] }`, oldest first,
`owner` as the core gives it (an agent's with its conversation's `title`). A run is added when the
pump first sees it. One with no end that the core no longer holds, found at the first tick, ended
when Papote restarted. Rotation: past `historyRuns` the oldest ended runs go with their logs; an
ended run's log older than `logKeepDays`, then the oldest while all logs weigh more than
`logKeepMiB`, go and leave the row marked `removed`. A live run is never touched.

**`run.log`** is `{ run, at, next, records }`: the records (without `c`) and the place they span in
the file. A view keeps its own place per run: a piece that starts there is taken, one it has is
skipped, one past it makes it read the missed part with `log` first. So two windows on one run
each show every line once. An empty `ui-log` reads the file from the start in pages, split into
whole lines (`append { lines }`, 2,000 at most), the open line left open; one holding lines the
view has no place for is cleared and read again. A log longer than 4 MiB is shown from its last
4 MiB, with a line saying how much is left out.

**No idle stop.** The manifest sets `backend.keepAlive: true`: Papote never stops the backend for
being idle, so the pump stores every run's log as it comes, with no view open. (Without it, ten
minutes after the last view closed the backend stopped, and what a run printed waited in the
core's ring, `logRingMiB`, until it started again.) A Reload or a crash still stops it for a
moment; the ring holds what comes meanwhile, and what it dropped is said in the log.

## Agent tools

Seven tools, `runner__<name>` to a model, each schema closed (an unknown argument is refused,
`owner` included). The core takes the owner from the tool call; **no tool reaches `allow`**, nor
any path that records an approval.

| Tool | Arguments | Answer | Asks the person |
|---|---|---|---|
| `list_scripts` | none | `{ file, scripts: [{ name, command, cwd, env, approval, problem?, needs?, savedByAgent?, run }] }` | no |
| `save_script` | `name`, `command` (a line or `{ program, args }`), `cwd?`, `env?` | text: saved or replaced, and that the person must **Allow** | no card: it lands as **Needs your OK**, even over a script the person had allowed (the old line kept for Allow to show); a notification tells the person |
| `start`, `restart` | `name`, `wait?`, `timeoutS?` (1–10, default 10), `until?` | `{ run, waited?: { until: ended \| matched \| timeout, lines }, matched?, dropped?, text? }`, `text` the last 40 lines, fenced | the core holds `run.start` under the conversation's approval mode, a restart as one card while the old run keeps going; `agentsMayStart` off refuses. A script that needs the person's OK is refused by the plugin first |
| `stop` | `run` | the final record | the core holds a stop of another conversation's or the person's run |
| `list_runs` | `script?`, `limit?` (1–200, default 30) | `{ runs: [{ id, script, state, startedAt, endedAt?, exitCode?, owner }], more?, problem? }`, live first, then newest | no |
| `read_run` | `run`, `cursor?`, `lines?` (default 200), `grep?`, `maxChars?` (1,000–100,000, default 20,000), `until?`, `timeoutS?` (1–10) | `{ run, script, state, exitCode?, cursor, lines, matched?, waited?, truncated?, dropped?, log, text }` | no |

- **Who saved it.** `save_script` writes, in `approved.json`, a record with no digest (so it
  allows nothing) holding `savedByAgent: { digest, by: "agent", conversation, title, at }`; the
  tab's **Needs your OK** says "saved by an agent: <conversation>" while the file holds that very
  line. Papote's tool call does not name its conversation yet: the plugin reads
  `_meta["papote/conversation"] = { id, title }` when it comes, and says "saved by an agent" until
  then. The person's save or **Allow** replaces the record.
- **Log text is untrusted.** `read_run` and a waiting start answer plain lines (colours and cursor
  moves taken out, a progress line as it last read) between `[untrusted run output: …]` and
  `[end of untrusted run output]`; a marker the program printed is defused (`(`…`)`).
- **`read_run`** brings the run's stored log up to date from the core first, then reads it: from
  the start of its last 4 MiB, or from `cursor` (the place a read gave back), then `grep`, then
  the last `lines`, then `maxChars` keeping the end. A run the core forgot reads from the history.
  With `until` or `timeoutS` it repeats that read every 250 ms until a line (after `grep`) holds
  an `until` word, the run has ended, or `timeoutS` (default 10) has passed, and says which in
  `waited.until`. `start`'s wait returns no cursor, so there is none to reconcile: the first
  `read_run` after it reads the last lines.
- **`grep` and `until`** are words split at `|`, matched anywhere in a line ignoring case; not
  regular expressions.
- **A wait holds the plugin.** The backend serves one call at a time, so while `start` waits (up to
  `timeoutS`), the tab's calls and the pump wait too: the tab is still, and a view call waiting
  past Papote's 15 s handler limit fails (measured: a tab call took 11.2 s during a 15 s wait).
  So a wait is at most **10 s**; the tool's description and the guide tell the agent to call
  `read_run` again for a longer one.

A refusal is `-32000` with `data.reason`: `needs-ok`, `changed`, `exists`,
`unknown`, `invalid` or `unreadable`. After `save`, `delete` and `allow` every view gets the
event `scripts.changed`; after a history change, `history.changed`. The reason does not reach a
view today (Papote passes a view the error's code and message only), so the tab shows the message
and reads the list again.

## Build and test

```sh
pnpm build        # views, then the component into dist/backend/runner.wasm
pnpm typecheck && pnpm lint && pnpm test
```
