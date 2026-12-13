# Changelog

All notable changes to the Dashboard plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

## [0.1.13] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.1.12] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.12.

## [0.1.11] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.1.10] - 2026-12-10

### Changed

- Rebuilt for Papote 0.1.10.

## [0.1.9] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.1.8] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.1.7] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7.

## [0.1.6] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.1.5] - 2026-12-08

### Changed

- Small change, no new permission: the Assistant's `rename_dashboard` and `delete_dashboard` take an optional version and are refused when the dashboards changed since it read them, as the panel tools are.

## [0.1.4] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

## [0.1.3] - 2026-12-05

### Changed

- Rebuilt with the current plugin SDK; no change in behaviour.

## [0.1.1]

### Fixed

- Small fix, no new permission: the Ctrl K results of the Dashboard plugin take their group heading from a table of words picked by the shell’s language (English only for now), as Files does.
