# Changelog

All notable changes to the Ollama plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Fixed

- The Dashboard panel, at one column, sets **Models** over its value: beside it, the value broke between the size's number and its unit ("7.93" then "GB").
- The panel's heading **Loaded now** is one level under the panel's title for assistive software, no longer its sibling: the panel draws it at the default level, which the Dashboard places under its title.

## [0.1.2] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.1.1] - 2026-12-18

### Changed

- Bundled with Papote for the first time, in Papote 0.1.16.
- Rebuilt for Papote 0.1.16.

## [0.1.0] - 2026-12-17

### Added

- An Ollama tab: whether the local Ollama server answers at http://127.0.0.1:11434 (and, when it does not, that Ollama is not running and how to start it), its version, the models loaded now with their memory, GPU share and unload time, and the local models with their parameters, quantization, size and last change.
- An Ollama panel for the Dashboard: up or down, the version, how many models and their size on disk, and the models loaded now.
- One permission: `network:http://127.0.0.1:11434`.
