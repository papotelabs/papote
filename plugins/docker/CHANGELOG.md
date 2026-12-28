# Changelog

All notable changes to the Docker plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Changed

- A program the plugin may not run says which button cures it, in the words every plugin uses: **Grant again** beside it (**Unblock** first if it is blocked) under What it may touch in Settings › Plugins › Docker, instead of "it was not found when the plugin was added".
- Docker missing, or its engine stopped, is one state on Containers and on Connections: "Docker is not set up" with the one link that cures it (the Docker command setting, or Docker's plugin page, where Detect again finds Docker or Podman once installed), or "Docker is not running". It is no longer red text on Connections, and no notification is raised for it; one still is when an engine that answered stops answering. "Show every container on this machine" shows only with a list.
- An engine that could not list the containers is not asked again for 30 seconds, by either sub-tab: opening the tab and switching sub-tab no longer wait on it, nor repeat the refusal of a program the plugin may not run. Read again, an engine start or stop and a changed Docker command setting ask at once.
- A first read shows as "Reading the …" with a spinner in the place of the list; the links to compose files and Dockerfiles are quiet.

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
