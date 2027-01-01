# Changelog

All notable changes to the Terminal plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Changed

- Sizes are written as the rest of Papote writes them, 1 KB being 1,024 bytes: the **Replay buffer** setting is in KB (its key, `replayKiB`, and its values are unchanged), **Scrollback lines** says about 30 MB a session, and a custom profile's argument or variable that is too long says its limit in KB, in the editor and in the backend's refusal.

### Fixed

- In a workspace with no folder, a new terminal says plainly that the workspace has no folder to start it in, with a **Set the folder** link to Settings › This workspace, instead of Papote's words for agents ("terminal.create: … give an absolute cwd"). A custom profile with a folder of its own still starts there.
- When a tab's folder is no longer there (deleted or moved), **Restart** says so in plain words, naming the folder and saying to close the tab and open a new terminal, instead of "terminal.create: no folder …". A new terminal whose folder is gone says so too.
- The **Custom profiles** dialog comes back as it was left after a tab switch, a reload or a restart: its list, or its editor with what was typed. An environment row comes back by its name only, with the saved profile's value for that name or an empty one: a value, which may be a secret, is never kept. A kept draft never saves or starts a profile; closing the dialog forgets it.

## [0.2.5] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.2.4] - 2026-12-29

### Changed

- The tab of an agent's session shows a small robot pill without the conversation's title, which is in the tab's tooltip and in the line above the screen. The strip of tabs starts at the page's edge.
- Rebuilt for Papote 0.2.0.

### Fixed

- **Closing a terminal asks when Papote cannot tell whether something still runs in it.** Papote now says a session is busy, at its prompt, or that it cannot tell (its check failed, or the shell does not come back to its prompt, as with PowerShell’s `Start-Sleep` or a program inside WSL). In that last case, and when the sessions could not be listed just before closing, the ✕ asks “Something may still be running in … Close and stop it?” instead of closing at once. A session at its prompt still closes at once. The Dashboard’s **Terminals** panel says neither busy nor at the prompt for such a session.
- The agent tool `list_sessions` describes `busy` as it is: true, false, or null when Papote cannot tell (it said `busy` named the programs running).

## [0.2.0] - 2026-12-18

### Added

- The **Terminals** Dashboard panel (`terminal.sessions`, 2 columns, fit), lent to the Dashboard plugin's `dashboard.panel` and marked `actsForPerson` (the plugin's `terminal.person` grant): the workspace's sessions in the Terminal tab's order, each with its name, its shell's name and icon, its state (running, exited with its code, or ended when Papote restarted, from the tabs the plugin keeps), busy or at the prompt, who opened it (you, or the agent's conversation by its title) and how long ago it last printed; never its output. A session's name opens the Terminal tab selected on it; with no session, **Open Terminal**. At most 8 rows, then "and N more". It reads again on the core's `terminal.sessions_changed`, when shown, and once a minute while shown. No new permission.

## [0.1.14] - 2026-12-18

### Added

- Agents can type into a terminal session and read it: `write` (text, keys, Enter, and an optional wait that returns the output since the write) and `read` (the output after a cursor, the last lines, or the visible screen). They work on the agent's own sessions and on those the person shared, never while the person has taken the session over. `write` is a large tool, so the approval mode asks first as it does for a shell.

### Changed

- Rebuilt for Papote 0.1.17.

## [0.1.13] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.16.

## [0.1.12] - 2026-12-17

### Changed

- Rebuilt for Papote 0.1.15.

## [0.1.11] - 2026-12-16

### Changed

- Rebuilt for Papote 0.1.14.

## [0.1.10] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.1.9] - 2026-12-13

### Changed

- After a server restart, the tabs it ended start again by themselves, once, each in its place with its profile, folder and name; their earlier output is still not kept. Only a tab whose restart is refused stays shown ended, with Restart and Close, and the error says why. An address naming a tab's old session leads to the one started in its place.
- Rebuilt for Papote 0.1.12.

## [0.1.8] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.1.7] - 2026-12-10

### Changed

- Rebuilt for Papote 0.1.10.

## [0.1.6] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.1.5] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.1.4] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7, which fixes plugin tabs that could not load their data since 0.1.6 ("unknown argument _meta").

## [0.1.3] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.1.2] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.5.

## [0.1.1] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

Versions before 0.1.1 predate this file.
