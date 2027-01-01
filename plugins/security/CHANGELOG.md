# Changelog

All notable changes to the Security plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Changed

- **The tab comes back as you left it**, after switching tabs, a reload or a restart: the scanner selected and the section are in the address (`?scanner=semgrep&section=code`), so the Dashboard panel's sections now open the tab on their own section; Show marked safe, the notes you folded or unfolded and Show more are remembered, as are the width between the list and the findings and each side's scroll. A Mark safe dialog left open comes back on its finding with the reason you typed and your choice of the whole folder; nothing is marked safe until you press Mark safe, and the dialog is dropped once its finding is gone or marked. TruffleHog's consent is never remembered, and no secret's value is ever kept.

- `security.scan` and `security.run_all` answer `checks`, the built-in checks' state (with `outOfDate` once HEAD moved since they ended, and `commit`, the one they read), and their `notes` start with one naming the leak checks, and each scanner that is on, when they have not read the current commit (interrupted, failed, stopped, unavailable, not run, starting, running, out of date), saying that no finding from them does not mean all clear. A scanner's state in `scans` carries a `findings` count only for a run that is done; an out-of-date run's count is of an older commit.
- The **Investigate all findings** prompt counts the workspace's open findings, and says none are counted yet, rather than "0 open now", when not every check has read the repository.

### Fixed

- Gitleaks (the files), Trivy (the infrastructure files) and Semgrep no longer run out of time in Docker on a repository whose ignored folders hold millions of files (agents' worktrees under `.papote/work`, build output, `node_modules`). Their containers no longer see the folders git ignores (an ignored folder inside an untracked one included), and Trivy skips them when it runs here too; when git cannot list them, the scanner reads them, with a note. On Papote's own repository, each had stopped at its 20-minute limit; Gitleaks now takes 24 s and Trivy 282 s.
- Semgrep in Docker reads a copy of the repository in the container's own disk (the image's `papote-semgrep`: what git lists, tracked files and untracked ones it does not ignore, and the project's `.semgrep.yml` or `.semgrep` rules even when git ignores them). Through Docker Desktop's share of a Windows folder it read each file so slowly that Papote's repository took 38 to 50 minutes even with the ignored folders hidden; with the copy it takes 200 s. The scanners image is rebuilt the first time a scan needs it.
- On a slow computer the leak checks no longer end looking like "all clear". They are read a few steps at a time by the tab's timer, each git command stopped by the plugin before the 15 s after which Papote restarted the plugin (which also stopped the running scanners); they go on at the next turn of the timer, and a command that runs out of time twice in a row ends them as failed, saying which command, how long it had, and that the repository was not checked. They are no longer started again and again after they failed, and Scan again during a read starts it over. A commit, a checkout or a `git add` between two turns of the timer starts them over, so a file committed or staged meanwhile is not missed; a repository that changes four times in a row ends them as failed, saying so. A `security.scan` that reads the repository clears an earlier failure of the checks.
- Leak checks that ended before a commit or a checkout are out of date: the tab, its compact list, its section chips, its empty state, the wand's prompt and the **Security** panel claim no zero from them, say they read an older commit, and offer Scan again; what they found stays shown, as of their read. A file edited or staged after they ended is not seen by this.
- The Security tab reads the findings again when only a scanner's freshness changed, and the findings' Scan again is disabled while a read is pending.
- The Security tab claims a zero ("0 findings", "Secrets 0", "Nothing found here", a done state in the success colour) only once what could have found something has read the repository as it is now: the leak checks done, and each scanner concerned done at the current commit. Otherwise it shows no count (a count above zero is always shown), and the findings' place says the repository was not checked and why (cut short, failed, being read for the first time, not read yet), with Scan again for the leak checks or Run for the selected scanner, or a spinner while they read. A section under All scanners with no scanner on for it says so, with the way to turn them on. While the leak checks read again, or after they failed, the findings shown are said to be those of the earlier read, with its time. An unknown state of the checks is read as not read, never as done.
- The **Security** panel says "No open findings" only once the leak checks and every scanner that is on have read the repository as it is now; with a scanner that is on interrupted, failed or not finished, it says "Nothing open so far", keeping its list of the scanners that have not looked.

## [0.1.6] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.5] - 2026-12-29

### Added

- A failed scanner's error card in the Security tab has a magic wand, **Fix this scan**: it opens a new conversation with the operator agent, the prompt unsent, filled with the scanner's name and id and the end of its error, asking it to find the cause, fix it (handing a fault in Papote's own code to the right agent) and run the scan again.

### Changed

- A scanner's program that could not start says which button cures it, in the words every plugin uses, under What it may touch in Settings › Plugins › Security: **Grant again** beside it when it is not granted (**Unblock** first if it is blocked), **Detect again** once it is installed.
- **Mark safe** is a form dialog: its title, the finding, what is safe, the required reason, then Cancel and Mark safe, which stays off until a reason is given, shows the write under way, and shows a refusal as the form's error with what was typed kept.
- A scanner that ran is "done", not "ok", and is never drawn in the success colour while it has open findings. A scanner that is off says so when selected ("Gitleaks is off": it has not looked), with one Turn on… that opens its own setting. A finding's badge and source read in plain words ("in the history", "found by the leak checks"), and each Mark safe… and Take back button names its finding to a screen reader.
- In a narrow tab the scanners are one select above the findings, in place of a pane that showed two rows of nine.
- A read that failed is told in a notification with Retry, in the tab and in the Dashboard panel; the tab then says "Findings not loaded" only when it has nothing to show, and keeps what it read otherwise. A Stop or a Take back that failed is told in a notification without Retry; a Mark safe that failed is told in its form, with what was typed kept.
- The question before TruffleHog is turned on is the library's confirm dialog: Keep it off, then **Open the settings**, right-aligned. The main action opens TruffleHog's own setting and closes the dialog; it never turns the scanner on. The warning that the secrets found leave this machine stays, in its own emphasised line.
- Open in Files and Read more are quiet links at the size of the text around them. Open in Files is not offered for what was found in a commit, whose file may be gone.
- Rebuilt for Papote 0.2.0.

### Fixed

- The **Security** panel says "No open findings" (with its check-marked shield) only once the leak checks have read the repository; before, with nothing open, a neutral state says why (not run yet, running, failed, cut short) and what to do: opening the Security tab runs them, Scan again there runs them again.
- The findings' wand (**Investigate all findings**) in the Security tab now stands after **Show marked safe**, on the row of the section chips when there is room and with the checkbox on the next row when there is not, rather than alone on an empty band under the chips. A right-click on the row opens the same menu as before.
- In the **Security** panel, Retry pressed while an automatic read runs is kept for the read that follows: when that read fails for the same reason, it is told again, rather than the automatic read taking the request.

## [0.1.0] - 2026-12-18

### Added

- A Dashboard panel, **Security** (`security.findings`, 1 column, fit height), lent to the Dashboard plugin's `dashboard.panel`: the open findings (not marked safe) counted by section (Secrets, Dependencies, Code, Infrastructure) with the worst severity in each, and the scanners that are on but have not looked at the current commit (not run, starting, running, out of date, failed, stopped, interrupted, unavailable), with the leak checks when they have not read the repository. It says when there is no open finding, when every scanner is off (with a link to the plugin's settings) and while the scanners image is built or after its build failed. Each section opens the Security tab, which has no section in its address yet.
- The handler `summary`, which the panel reads: counts and states only, from what is kept (the last checks, the history's kept state, the scanners' results, the allowlist). It starts no check or scanner, reads no history and probes no program, and answers no finding, path or value.
- The view event `findings.changed` (`data.why`: `scans` or `allowlist`), sent when a scanner, the checks or the image change state, after an agent's `scan` or `run_all`, after a mark is made or taken back (by the person or an agent), and when the settings change. The panel reads again on it, and when it is shown again; otherwise only every 10 minutes.

## [0.0.16] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.0.15] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.16.

## [0.0.14] - 2026-12-17

### Changed

- Rebuilt for Papote 0.1.15.

## [0.0.13] - 2026-12-16

### Changed

- The scanners image downloads its tools over HTTPS only, redirects included, and installs pnpm without running npm install scripts. Its tag changes, so the next Docker scan rebuilds it.
- Rebuilt for Papote 0.1.14.

## [0.0.12] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.0.11] - 2026-12-13

### Changed

- The scanners image is built on a newer Node 22 base and takes in Debian's latest security fixes when it is built.
- Rebuilt for Papote 0.1.12.

## [0.0.10] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.0.9] - 2026-12-10

### Changed

- Rebuilt for Papote 0.1.10.

## [0.0.8] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.0.7] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.0.6] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7, which fixes plugin tabs that could not load their data since 0.1.6 ("unknown argument _meta").

## [0.0.5] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.0.4] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.5.

## [0.0.3] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

Versions before 0.0.3 predate this file.
