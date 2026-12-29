# Changelog

All notable changes to the Codex plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Changed

- `codex` on the plugin's Blocked list is told apart from not granted: the tab and the panel say to press **Unblock**, then **Grant again**. The card for a CLI that is not set up, its words and links, is the one every CLI provider shares, and the overall state is the same pill as theirs. A read that failed shows a quiet line with **Retry** in its place instead of a red block, and a refusal of Papote's sandbox explains itself with no notification. Needs Papote 0.2.0-beta.1 or later.
- The Codex tab is hidden until **Show the tab** is on in the plugin's settings (off by default: the Dashboard panel shows the essentials). The panel no longer links to the tab.
- The tab is laid out as the Claude and Gemini tabs are: **Codex CLI**, **Sign-in** (a card of its own), **Usage limits**, **Service status**. One **Refresh** in the header runs `codex --version` again and reads the status again (**Look again** is gone), with one "Updated" time beside it instead of "Status read at", "Checked" and "asked every … minutes". Links and words name **Settings › Agents & models › Providers**. Each loading state names what is read.

### Fixed

- Without the Codex CLI, the tab and the panel no longer run `codex`: opening them raised "codex was refused program codex" as a toast, an Activity line and a bell count. The plugin now asks Papote how the program stands, which runs nothing.
- The Codex CLI not found is drawn as not set up, not as a red "Not found" with the runner's own sentence under it: one sentence says what to do, with its links. When `codex` is not among the plugin's programs (the usual case: it is unticked when the plugin is added), install the CLI, then press **Grant again** beside `program:codex`, or **Detect again** when it is already granted, under What it may touch on the plugin's page; when `codex` was recorded but its file is gone, install it, then press **Detect again** there. The sign-in shows only once the CLI is found. The Dashboard panel says the same in short.
- Once the person installs, grants, unblocks or blocks `codex`, the panel and the tab say so at their next read, no longer the first detection's words until a **Refresh**: the plugin detects again whenever Papote's state of the program changes, and still runs `codex --version` only once per state.
- The panel's headings (**Services**, **Codex CLI**) are one level under the panel's title for assistive software, no longer its siblings: the panel draws them at the default level, which the Dashboard places under its title.

## [0.1.0] - 2026-12-17

### Added

- A Codex tab: whether `codex` is found and its version (`codex --version`, **Look again** runs it again), that the sign-in is not read by the plugin and where Papote checks it, that the CLI reports no plan or usage limits, and every one of OpenAI's services with the open incidents from status.openai.com.
- A Dashboard panel: the services that are not operational, the open incidents and the CLI's version.
- The setting **Refresh (minutes)**, how often both read OpenAI's status again.
