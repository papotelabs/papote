# Changelog

All notable changes to the Wiki plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Fixed

- In a workspace with no folder, the Wiki tab's "This workspace has no folder" and the Pages pane's line now offer **Choose a folder…**, a link to the workspace's folder in Settings › This workspace. They said why there was no wiki and gave no way forward.

## [0.3.15] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.3.14] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.16.

## [0.3.13] - 2026-12-17

### Changed

- Rebuilt for Papote 0.1.15.

## [0.3.12] - 2026-12-16

### Changed

- Rebuilt for Papote 0.1.14.

## [0.3.11] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.3.10] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.12.

### Fixed

- On Windows, a write that came just as another write was releasing the wiki's lock could fail with "access denied": that moment is now waited out like a held lock.

## [0.3.9] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.3.8] - 2026-12-10

### Changed

- Rebuilt for Papote 0.1.10.

## [0.3.7] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.3.6] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.3.5] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7, which fixes plugin tabs that could not load their data since 0.1.6 ("unknown argument _meta").

## [0.3.4] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.3.3] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.5.

## [0.3.2] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

Versions before 0.3.2 predate this file.
