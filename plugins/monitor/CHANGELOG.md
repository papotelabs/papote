# Changelog

All notable changes to the Monitor plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Changed

- The Memory page's "Memory by kind" keeps the kinds you hid through its legend, and Fit or To the alert, when you change page, switch tabs or restart Papote; the Processes tree keeps the parents you collapsed.

## [0.1.22] - 2026-12-31

### Fixed

- The tab's scroll bar no longer runs up beside the header: the page tabs and the page are one body under the header, which the shell scrolls while the header stays still. The page tabs still scroll away with the page.

## [0.1.21] - 2026-12-30

### Fixed

- On Linux, a process's threads (such as papote-server's `tokio-rt-worker`) are no longer listed as processes of their own, each with the process's whole memory: the status bar, the totals and the alerts counted Papote's memory many times over.

## [0.1.20] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

### Fixed

- Monitor starts on a Windows without the Microsoft Visual C++ runtime.

## [0.1.19] - 2026-12-29

### Changed

- The header no longer shows the public IP in clear: it is drawn as dots until **Show the public IP** is pressed, and is hidden again each time the tab is left or opened; the last good address of an unavailable lookup is masked the same way. Copy works without showing it.
- The header's facts fit on two lines in a narrow tab: the copy buttons are icons, and the start time, the computer's cores and memory and the sampling period are tooltips. The number of processes is on the Processes tab only. As no key reaches those tooltips, a quiet line under every page says when papote-server started and how often it is sampled.
- The header's badge says "up" once the server is sampled, where it said "running" beside rows that said "idle".
- Processes: a row is one line. The name stands beside the tree's chevron, indented under its parent; the owner has its own column, cut with an ellipsis past 28 characters (the details say it whole), hidden with kind and uptime in a narrow table, where the name never wraps; the CPU bar is gone, the column sorts instead. A right-click anywhere on a row, or the Menu key, opens its menu. The selected row's name is no longer bold.
- Memory › Top consumers and Overview › Top by memory: a row is one line, what the process is beside its name.
- Rebuilt for Papote 0.2.0.

### Fixed

- A size never wraps between its figure and its unit ("85.1" then "MB"), in the tab and in the Dashboard panels.
- Memory › Top consumers, Memory › By conversation and Overview › Top by memory: a long name or title is cut with an ellipsis, where it could wrap beside what the process is.
- A row's secondary text cut at 28 characters (an owner, what a process runs) is cut between characters as a reader sees them: an emoji with its skin tone, or a letter with its accent, is never split.
- A first read said "Reading Papote's processes…" twice, and the badge "waiting for", cut by the header: the words are said once, and the badge says "not sampled".
- The Dashboard panels draw for the dashboard's columns whatever their width: at Half and Three quarters width (a compact box, under 768 px) they now show the hour of history and each row's top consumer, which only Full width showed; in **Papote's health** from two columns, the rows stand further apart than a row's own lines, so "top: …" reads as its own row's.

## [0.1.15] - 2026-12-18

### Added

- Four Dashboard panels beside **Papote's health**: **Papote's CPU**, **Papote's memory**, **Papote's disk** (one metric each, in the alert's tone while it holds) and **Monitor's alerts** (every alert that holds, not only the first).

## [0.1.14] - 2026-12-18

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
