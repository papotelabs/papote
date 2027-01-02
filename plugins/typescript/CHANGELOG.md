# Changelog

All notable changes to the TypeScript plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

## [0.1.9] - 2027-01-02

### Changed

- The store page and the agents' guide give the largest file given to the server as 4 MB (1 KB being 1,024 bytes), as the rest of Papote writes sizes. The limit is unchanged.
- Rebuilt for Papote 0.3.0.

## [0.1.6] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.5] - 2026-12-29

### Changed

- When typescript-language-server is not installed, the Diagnostics panel says what to do under its title, and no longer that it was not found a second time: "Install it with TypeScript, globally: `npm install -g typescript-language-server typescript`. Then press Detect again under What it may touch in Settings › Plugins › TypeScript, then press Retry." A tool's answer, which stands alone, says first that it was not found. No TypeScript beside the server, and `node` not found, are sentences too, and name the TypeScript plugin as Papote does.
- A program the plugin may not run is no longer said "not installed": with `node` not granted, or typescript-language-server not granted or blocked on the plugin's page, the Diagnostics panel says the server did not start and which button to press (**Grant again**, or **Unblock** then **Grant again**, under What it may touch). The plugin asks Papote how the server's program stands, which raises no refusal; it needs Papote 0.2.0-beta.1 or later.
- Rebuilt for Papote 0.2.0.

### Fixed

- The TypeScript diagnostics panel says in how many files its problems are at every width, not only at the Dashboard's Full width.

## [0.1.0] - 2026-12-18

### Added

- A Dashboard panel, **TypeScript diagnostics** (`typescript.diagnostics`, lent to the Dashboard plugin's `dashboard.panel`, 2 columns, its height fitted): typescript-language-server's state (running, loading the project, not running, not installed, did not start, with why), its error and warning counts for the files it has opened, and its first five problems, errors first, each with its path and line, opening the file at that line in Files. Not running, it has a Start button; not installed or not started, Try again and a link to the plugin's settings.
- The handlers `diagnosticsPanel` and `startServer`, and the view event `diagnostics.changed` (with the panel's answer), sent when the server publishes diagnostics or its state changes, at most once a second while the state stays the same. The panel reads what the plugin saw the server write (a watch on its pipes): showing it never starts the server, never asks it anything, and never keeps it from its idle stop. No new permission.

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

- Rebuilt for Papote 0.1.14.

## [0.0.12] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.0.11] - 2026-12-13

### Changed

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
