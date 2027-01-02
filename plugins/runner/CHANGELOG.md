# Changelog

All notable changes to the Runner plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Changed

- **The tab comes back as you left it**, after switching tabs, a reload or a restart: the New script or Edit form still open with what you typed (an Edit form only on its script, dropped when that script is gone; nothing is saved or allowed until you press Save; the environment comes back with its names only, an Edit form taking each value again from the saved script, since a value may be a token), several scripts still selected, the width between the list and the script, and the list's scroll. Run or History is now in the address (`?script=dev&view=history`), so History no longer reopens on a past run after you went back to Run. The Quick start panel's picker comes back open with its ticks until you save or cancel it. A run's log keeps whether you follow its end, and every log of the Runner takes your last choice of line wrap and time column; Delete and Allow are never remembered.
- **A failed action in the tab** (Start, Stop, Restart, Allow, Delete) is a toast in the danger tone instead of a red message in the tab, at every width: the script and the reason, or, for several scripts, how many failed and the first reason, the whole list behind **Investigate**. **Retry** repeats a Start, Stop or Restart for the scripts it failed for, unless the script needs your OK or is gone; an Allow or a Delete is never repeated from the toast.

## [0.2.5] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.2.4] - 2026-12-29

### Added

- **Decline** on the card an agent leaves to allow a script, next to **Allow**. The card then says "Declined. {name} will not run." and keeps only its link to the Runner tab. Agents are told you declined and not to ask again: `ask_allow`, `start` and `restart` show no new card for that line (`reason: "declined"`), `allow_script` is refused, and `list_scripts` gives `declined: true`. Allow in the Runner tab, or saving the script there, clears it; a changed line is a new question. The note is kept beside the approvals; an approvals file written before still loads.
- The form says which fields are required, and an empty **Name** or **Command** says what to enter when you press Save, until you type in it.
- The scripts' names, and nothing else of them, are lent to the QA plugin for its scenario form's **Runner script** field: the Runner fills QA's slot `qa.scripts` with the handler `scriptNames`, which reads `runner.json` only and never asks the core. No new permission; an update gains this slot, so it waits for you to apply it.

### Changed

- **The form** scrolls its fields and keeps **Cancel** and **Save** in view, with the error above them. At a narrow width, or with no script yet, it takes the page, under **All scripts** when there is a list; what you typed stays when the layout changes.
- **A run's view** says how the run ended once, in the script's head: its state and time, "exit code 3", how long it took and who started it. The run's id and the process id are gone from the tab, History and the logs' names: a run is named by when it started. The log ends with "End of the run". The red panel of a failed run shows only its last error lines, and no longer shows when there are none.
- **History** has no run id column; an opened log is headed "Run of {when}".
- **The list** shows each script's state alone; the head and Quick start keep the time. Times follow Papote's format for your language.
- "in the workspace folder" and "in {folder}" replace "Folder the workspace". The tab no longer says the scripts file is shared through git: "Kept in {path}."; the advice never to put a secret in it stays.
- **The allow card and Needs your OK** name no tool: "An agent wrote this script in the conversation {title}. It cannot run until you allow it." What Allow does not cover is always said, except for a bare program asked only `--version` or `--help`.
- **The tab's failed read** is a toast with the reason and **Retry**, told once, and the tab says "Scripts not loaded" only when it has nothing to show; what was read before stays.
- **Quick start**'s picker has **Cancel** then **Save** at the end.
- **The Dashboard panels** tell a failed read in a toast with **Retry**, told once for the same failure; with nothing read yet their place says "Runs not loaded" or "Scripts not loaded", with Retry, and what was read before stays on a later failure. A refused Start, Stop or Restart, and picks that were not saved, are toasts too, no longer red banners in the panel. **Runs** with no run yet has one button, **Open Runner**, and no second link; **Quick start** in a workspace with no script says "No scripts yet" with **Open Runner**, else **Pick scripts**.
- A failed Start, Stop or Restart says the reason alone: "broken did not start: no-such-program was not found on your PATH", without the core's request name (`run.start: `) in front, in the tab, the panels and the allow card.
- The settings **Log keep days** and **Log keep MiB** are now **Days logs are kept** and **Space for logs**. The store page says that an agent may also allow a script itself when your approval level lets it, without naming the tool.
- Rebuilt for Papote 0.2.0.

## [0.2.1] - 2026-12-20

### Changed

- Rebuilt for Papote 0.2.0-beta.1, with updated dependencies. Nothing changes in the Runner itself.

## [0.2.0] - 2026-12-18

### Added

- **Quick start**, a second Dashboard panel: the scripts you pick in its settings (kept with the panel on its dashboard), each with its state (running, or how its last run ended) and **Start**, or **Stop** and **Restart** while it runs. It acts for you (its entry is marked `actsForPerson`, under the Runner's `run.person` grant): a run started there is yours, as from the Runner tab, and goes through the same checks. A script that needs your OK, or cannot run as written, shows so with a link to it in the Runner tab, where Allow and Edit are: the panel never allows. A picked script no longer in the scripts file shows as missing, with **Remove**. A script's name opens it in the Runner tab. Needs a Papote that honours `actsForPerson` on a lent panel.

### Changed

- The store page no longer says the Dashboard only shows runs.

## [0.1.14] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.1.13] - 2026-12-18

### Added

- **Allow from the conversation.** An agent's `ask_allow` shows a card in the conversation with what a script that needs your OK runs (the program and each argument, the folder, the environment, the worktree mark, who saved it, the line you allowed before beside the new one), **Allow** and a link to the script in the Runner tab. Allow sends the line the card shows: one changed since is refused, never allowed unseen. Drawn again later, the card says whether the script is allowed, changed or gone.
- `start` and `restart` of a script that needs your OK answer `started: false` with the same card, rather than an error.
- `allow_script` lets an agent allow a script itself. It is a large tool, so the workspace's approval level judges each call (you confirm it at the shipped levels); the `digest` `list_scripts` now gives is required, and a call without it, or for a script changed since, is refused. The Runner tab shows such a script as "allowed by an agent", with its conversation.

## [0.1.12] - 2026-12-18

### Added

- **Runs in the agent's worktree**: a script can be marked so (a checkbox of the form, `"worktree": true` in `runner.json`, `save_script`'s `worktree`). An agent working in a folder of its own inside the workspace (a Git worktree) that starts or restarts it runs it there, its folder taken inside that one, as a run of its own: the workspace's run of the script and other worktrees' runs are left alone. Started from the Runner tab, or by a conversation without its own folder, it runs in the workspace folder as before.
- A worktree's runs show under their script, marked with their folder: the live ones under its head with their log and Stop, all of them in its History, and on the Dashboard's Runs panel. The agents' tools say each run's `worktree` (`start`, `restart`, `list_runs`, `read_run`, and `list_scripts`'s `worktreeRuns`); `list_runs`' `script` matches them too.
- A run Papote stopped because its worktree's conversation ended says so: "Stopped: worktree ended" in History, on the Runs panel and at the end of its log, and `stoppedBy: "worktree-end"` in the agents' tools.
- Worktree runs need a Papote that names the workspace folder on each tool call (`papote/workspaceFolder`); with an older one, an agent's start of a marked script is refused and nothing runs.

### Changed

- The mark is part of what you allow: adding it to a script, or taking it away, needs your Allow again. A script without it keeps its approval.
- Rebuilt for Papote 0.1.16.

## [0.1.11] - 2026-12-17

### Changed

- Rebuilt for Papote 0.1.15.

## [0.1.10] - 2026-12-16

### Changed

- Rebuilt for Papote 0.1.14.

## [0.1.9] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.1.8] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.12.

## [0.1.7] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.1.6] - 2026-12-10

### Changed

- Rebuilt for Papote 0.1.10.

## [0.1.5] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.1.4] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.1.3] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7, which fixes plugin tabs that could not load their data since 0.1.6 ("unknown argument _meta").

## [0.1.2] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.1.1] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.5.

## [0.1.0] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

Versions before 0.1.0 predate this file.
