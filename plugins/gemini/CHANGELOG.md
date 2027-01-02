# Changelog

All notable changes to the Gemini plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only; this file holds all versions, newest first.

## [Unreleased]

## [0.1.10] - 2027-01-02

### Changed

- Rebuilt for Papote 0.3.0.

## [0.1.7] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.6] - 2026-12-29

### Changed

- `gemini` on the plugin's Blocked list is told apart from not granted: the tab and the panel say to press **Unblock**, then **Grant again**. The card for a CLI that is not set up, its words and links, is the one every CLI provider shares. A read that failed (the CLI, the sign-in, the status) shows a quiet line with **Retry** in its place instead of a red block, and a refusal of Papote's sandbox explains itself with no notification. Needs Papote 0.2.0-beta.1 or later.
- The Gemini tab is hidden until **Show the tab** is on in the plugin's settings (off by default: the Dashboard panel shows the essentials). The panel no longer links to the tab.
- The tab is laid out as the Claude and Codex tabs are: one **Refresh** in the header runs `gemini --version` again and reads everything again (**Look again** is gone), with one "Updated" time beside it instead of "Status read at", "Detected" and "asked every … minutes". Links and words name **Settings › Agents & models › Providers**. Each loading state names what is read.
- Rebuilt for Papote 0.2.0.

### Fixed

- Without the Gemini CLI, the tab and the panel no longer run `gemini`: opening them raised "gemini was refused program gemini" as a toast, an Activity line and a bell count. The plugin now asks Papote how the program stands, which runs nothing.
- The Gemini CLI not found is drawn as not set up, not as a red "Not found" with the runner's own sentence under it: one sentence says what to do, with its links. When `gemini` is not among the plugin's programs (the usual case: it is unticked when the plugin is added), install the CLI, then press **Grant again** beside `program:gemini`, or **Detect again** when it is already granted, under What it may touch on the plugin's page; when `gemini` was recorded but its file is gone, install it, then press **Detect again** there. What to run to sign in shows only once the CLI is found. The Dashboard panel says the same in short, no longer "not installed", which the plugin cannot know.
- The Dashboard panel shows the line "Quota: none reported by the CLI" whether or not the CLI is found, as the tab's Quota section says it; the plugin's About text says so too.
- Once the person installs, grants, unblocks or blocks `gemini`, the panel and the tab say so at their next read, no longer the first detection's words until a **Refresh**: the plugin detects again whenever Papote's state of the program changes, and still runs `gemini --version` only once per state.
- The panel's headings (**Services**, **Gemini CLI**) are one level under the panel's title for assistive software, no longer its siblings: the panel draws them at the default level, which the Dashboard places under its title.

## [0.1.1] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.1.0] - 2026-12-17

### Added

- The Gemini tab: the Gemini CLI's version (`gemini --version`), its sign-in read from `~/.gemini` (method, cached Google sign-in, account, the variables `~/.gemini/.env` sets by name), a Quota section saying the CLI reports none, and the open incidents of Gemini Code Assist and the Vertex Gemini API from Google Cloud's status feed.
- The Dashboard's Gemini panel: the services and the CLI's version and sign-in, without the account.
