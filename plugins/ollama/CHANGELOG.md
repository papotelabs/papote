# Changelog

All notable changes to the Ollama plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

## [0.1.11] - 2027-01-02

### Changed

- Rebuilt for Papote 0.3.0.

## [0.1.8] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.7] - 2026-12-29

### Changed

- The Dashboard panel's two parts have headings of the same kind, **Server** and **Loaded now**; the models on disk are one line ("2 models · 2.14 GB on disk"), and none loaded reads "No model is loaded." A read that failed shows a quiet line with **Retry** in its place instead of a red block, and **Refresh** tells a failure that lasts again.
- The Ollama tab is hidden until **Show the tab** is on in the plugin's settings (off by default: the Dashboard panel shows the essentials). The panel no longer links to the tab.
- The tab says what every provider tab says, in the same words: one **Refresh** in the header, with one time beside it, "Updated 14:49", instead of "Read at". Each loading state names what is read ("Reading Ollama's models…"), and every failure ends with a full stop.
- Ollama not running, or not installed, is drawn as not set up and no longer as a red "Not running": one sentence says how to start it (the Ollama app, or `ollama serve`) and where to get it, with a link to ollama.com/download. The Dashboard panel says the same in one line.
- Rebuilt for Papote 0.2.0.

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
