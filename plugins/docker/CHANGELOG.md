# Changelog

All notable changes to the Docker plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Added

- A scanner run of the Security plugin can hide folders under the repository (`hide`, the folders git ignores): each gets an empty, read-only tmpfs of 4 KiB, at most 128 folders and 8 KiB of paths, none outside `/src` and none whose name `--mount` would read as another option. `papote-semgrep`, the scanners image's Semgrep on a copy of the repository, is a program a run may start.

### Changed

- **The tab comes back as you left it**, after switching tabs, a reload or a restart: the page and the container whose log is open are in the address (`/containers?logs=<id>`; a container no longer listed is dropped quietly), and Show every container, the Connections project, Graph or Table and the focused service are remembered. A read no longer draws the whole tab again: the log pane's width, the scroll of each side and the graph's zoom and pan stay put between reads, and come back after a restart. Up's and Stop engine's confirmations are still asked each time.
- **A failed action shows one toast, not two.** An Up, a Start, a Stop or an engine start or stop refused at once, or that could not even start, is told by the tab alone, with no notification in the bell. One that fails in the background is told by a notification in the bell, with its toast, even when the tab is closed; the open tab no longer tells it again, unless Papote would not show that notification (the same failure again within ten minutes, or another one a few seconds before), and then the tab tells it. A scan that fails is still told by the tab; "The Docker engine is not answering" stays.

## [0.0.22] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.0.21] - 2026-12-29

### Changed

- A program the plugin may not run says which button cures it, in the words every plugin uses: **Grant again** beside it (**Unblock** first if it is blocked) under What it may touch in Settings › Plugins › Docker, instead of "it was not found when the plugin was added".
- Docker missing, or its engine stopped, is one state on Containers and on Connections: "Docker is not set up" with the one link that cures it (the Docker command setting, or Docker's plugin page, where Detect again finds Docker or Podman once installed), or "Docker is not running". It is no longer red text on Connections, and no notification is raised for it; one still is when an engine that answered stops answering. "Show every container on this machine" shows only with a list.
- An engine that could not list the containers is not asked again for 30 seconds, by either sub-tab: opening the tab and switching sub-tab no longer wait on it, nor repeat the refusal of a program the plugin may not run. Read again, an engine start or stop and a changed Docker command setting ask at once.
- A first read shows as "Reading the …" with a spinner in the place of the list; the links to compose files and Dockerfiles are quiet.
- **A failure is a toast, no longer a red box in the tab.** A failed Up, Start, Stop, engine start or stop, scan, scan Stop or log read is a danger toast that names what failed and on what ("Bringing up docker/compose.sonar.yml failed") with Docker's own words, whether it was refused at once or failed later in the background; an open tab tells each once, not at each refresh, and not those that failed before it opened. The ended action stays as a quiet row ("failed", and what it was); a compose up keeps its last output lines, neutral. A read that fails is a toast with **Retry**, told once while it keeps failing the same way; what was read stays on screen, and with nothing read yet the place says "Containers not loaded" (or the files, the connections, the log) with **Retry**. "Docker is not set up" and "Docker is not running" stay states, with no toast.
- Rebuilt for Papote 0.2.0.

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
