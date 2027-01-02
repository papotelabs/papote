# Changelog

All notable changes to the Claude plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

## [0.1.24] - 2027-01-02

### Changed

- A new plan quota shows sooner after Papote's reading of it ends. While the reading runs, the tab and the Dashboard panel ask again about a second after each answer for the first five asks, then every 4 seconds as before for a slow reading; the count starts anew with each reading. A known quota stays drawn, with the quiet "Being updated" line, meanwhile. No new permission or setting.
- Rebuilt for Papote 0.3.0.

### Fixed

- The plan quota no longer reads "not loaded" when Claude Code is slow to report it. While Papote is still reading it (`claude -p /usage`), the tab and the Dashboard panel show the last quota known with a quiet "Being updated" line, or, with none yet, say that Claude Code is slow to answer and the quota is still being read; they ask again by themselves every few seconds while shown, one ask at a time, for about a minute. Then, or when the reading ends with no quota, the quota is not loaded, with **Retry**, as before. `quota.read` and `cli.inspect` pass on the core's `planPending: true` (left out otherwise); a Papote that does not send it changes nothing. No new permission.

## [0.1.21] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.20] - 2026-12-29

### Changed

- The Dashboard panel's **Services** block (its heading, its pill and its link to status.claude.com) is the one of the Codex and Gemini panels, with the plan quota beside or under it; the tab's overall state is the same pill. A read that failed (Claude Code, the plan quota, the services) shows a quiet line with **Retry** in its place instead of a red block, and a refusal of Papote's sandbox explains itself with no notification.
- The Dashboard panel is titled **Claude** instead of **Status**, as the other provider plugins' panels carry their provider's name: in the Dashboard's chooser and on a panel added from now on. A panel already placed keeps the title saved with it.
- The Claude tab is hidden until **Show the tab** is on in the plugin's settings (off by default: the Dashboard panel shows the essentials). The panel no longer links to the tab.
- The tab is laid out as the Codex and Gemini tabs are: **Claude Code**, **Sign-in** (a card of its own), **Plan quota**, **Service status**. One **Refresh** in the header detects Claude Code again and reads everything again (**Look again** is gone), with one "Updated" time beside it instead of "Status read at", "Detected" and "asked every … minutes". Links and words name **Settings › Agents & models › Providers**.
- Claude Code not found is drawn as not set up, with the one thing to do, instead of a red "Not found" (on the panel too); the sign-in then waits for Claude Code instead of showing as not signed in. Each loading state names what is read.
- Rebuilt for Papote 0.2.0.

### Fixed

- The Dashboard's Claude panel: its headings (**Services**, **Plan quota**) are one level under the panel's title for assistive software, no longer its siblings: the panel draws them at the default level, which the Dashboard places under its title.

## [0.1.15] - 2026-12-18

### Changed

- The store page says the plugin is for the Claude Code provider (the CLI on a Claude plan), and that the Anthropic API provider (an API key billed per token) has its own plugin, Anthropic API.
- The tab and the Dashboard panel are drawn by the plugin SDK's shared provider views (`@papote/plugin/provider`), which the Gemini plugin uses too.
- Rebuilt for Papote 0.1.17.

## [0.1.14] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.16.

## [0.1.13] - 2026-12-17

### Changed

- The Dashboard's Claude Status panel, at two columns, puts **Open the Claude tab** right under the services rather than below the taller plan quota, with no gap under the status link.
- Rebuilt for Papote 0.1.15.

## [0.1.12] - 2026-12-16

### Changed

- Rebuilt for Papote 0.1.14.

## [0.1.11] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.1.10] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.12.

## [0.1.9] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.1.8] - 2026-12-10

### Added

- The Claude Code section shows the account signed in: its email, and its organization when Claude Code names one. It is shown only in the Claude tab, never in the Dashboard panel, and never logged or sent. No new permission.

### Changed

- Rebuilt for Papote 0.1.10.

## [0.1.7] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.1.6] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.1.5] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7, which fixes plugin tabs that could not load their data since 0.1.6 ("unknown argument _meta").

## [0.1.4] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.1.3] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.5.

## [0.1.2] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

Versions before 0.1.2 predate this file.
