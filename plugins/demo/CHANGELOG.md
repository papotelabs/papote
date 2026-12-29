# Changelog

All notable changes to the Demo plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Changed

- The views tell failures as toasts, never as red text: a failed roll, read, probe, ticker call, save, or a command the log refused. Rolls never read say "Rolls not loaded" with Retry; while reading, "Reading the rolls…".
- Dice tab: two equal cards (Rolls; Last roll "7 of 12" with the dice), no progress bar; the hosted widget `demo.lastroll` moved to a section of its own at the end.
- Log tab: a one-line header; the facts say only what matters now (scrolled back, lines dropped, a filter on).
- Dashboard panel: before the first roll, an empty state with Roll as its one action; a save says nothing when quick and is a toast when slow or refused.

## [0.7.0] - 2026-12-05

### Added

- The demo now really uses `dice-faces`, which it `requires`: it offers a slot, `demo.face`, and dice-faces fills it with the face of each die of a d6, which the Dice tab, the dice card and the Dashboard panel draw (⚀ 1). If dice-faces fails or is switched off, they show plain numbers and say why. No new permission.

## [0.6.1]

### Changed

- The Log tab opens a path link's workspace file in Files at its line at once (`navigate` with a `papote:` address), and says in a line what it opened, instead of offering a link to click. No new permission.

## [0.6.0]

### Added

- The Log tab's ticker is a timer the backend holds (`out.every`, one line every 100 ms on its own clock), so it keeps filling the log while the tab is hidden; the tab asks the backend whether it runs and says how far it went. The log shows the widget's stage L2: its whole toolbar (find, filter by text and level, wrap, the time column, follow, copy), and links: `https:` and loopback `http:` URLs open outside Papote, and a path with its line, read from the plugin's folder (`cwd`), opens the file in Files. **Send 100,000 lines** replaces Flood 5,000, and the log asks to hold the most the person's setting allows. No new permission.

## [0.5.0]

### Added

- A Log tab, the first user of Papote's log widget (`ui-log`). **Generate a build** writes a fake build from the tab through `logAppender` (ANSI colours, levels, a progress line that overwrites itself, a time on each line); **Start ticker** has the backend send a line every 100 ms and **Flood 5,000 lines** sends them at once, both as the notice `log.feed` the widget takes straight from the shell; the log holds 2,000 lines, so a flood shows the oldest ones dropped. **Clear** empties it. No new permission.

## [0.4.1]

### Fixed

- The backend now reports its own version (0.4.1) in `initialize`; it said 0.3.1. Nothing else changes, no new permission.

## [0.4.0]

### Added

- A Dice rolls panel for the Dashboard plugin (`dashboard.panel`): the last roll, how many so far, a Roll button, and the dice it rolls, a setting each panel keeps on its dashboard (`saveConfig`). No new permission.

## [0.3.1]

### Changed

- The Dice tab and the dice card follow Papote’s language for their numbers and plurals, and take every word from one table (`views/strings.ts`, English for now, as Files does), so the tutorial shows how a view is translated. The demo answers the one MCP revision it speaks.
