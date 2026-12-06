# Changelog

All notable changes to Papote are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Plugins keep their own release notes in their folders (for example `plugins/files/CHANGELOG.md`); this file covers Papote itself and the set of plugins it bundles.

## [Unreleased]

## [0.1.4] - 2026-12-06

### Added

- A sixteenth bundled plugin, Runner: the workspace's scripts (a dev server, a build, a test) in a Runner tab, each started only once you have allowed exactly what it runs, with a live log, every run's stored log and a History. Agents can write, start and stop scripts and read their runs; a script an agent writes or changes still waits for your OK. The Runner's own agent writes and fixes them.
- Settings › Agents has a "General default" (provider, model, effort, approval mode) that every agent of the workspace takes where neither its own default nor its file sets one.

### Changed

- The other 15 bundled plugins are rebuilt for Papote 0.1.4.

## [0.1.3] - 2026-12-05

### Added

- Two more bundled plugins, 15 in all:
  - Terminal (experimental): several terminals at once in a Terminal tab, each with any shell found on the computer (PowerShell, cmd, Git Bash, a WSL distribution…); rename, reorder, duplicate, and restore after a restart. Agents get their first terminal tools. The Marketplace lists it only while "Experimental plugins" is on in Settings › Experimental.
  - Monitor: what Papote costs the computer: the processes Papote started with their memory and CPU, and the disk its data takes, with alerts and a "Papote's health" Dashboard panel. Read-only; its one network request, the public IP address, can be turned off. A power plugin: it runs without Papote's sandbox.
- The Assistant can delete a workspace, after you confirm; its folder goes to the Recycle Bin.
- The Assistant can search the plugin catalogue and offer to add the plugins that fit what you ask.

### Changed

- Papote's own updates are on by default.
- A new conversation starts in the "important only" approval mode.
- "Ask the Assistant" opens a new conversation with the message box focused.
- The confirmation card is redrawn as a ladder of tones.

## [0.1.2] - 2026-12-04

### Changed

- Plugins rebuilt with plugin SDK 0.1.1.
- More reliable release tooling.

## [0.1.1] - 2026-12-04

### Added

- The Assistant can make a workspace for you: a new empty folder, an existing folder, or a clone of a git repository. Settings › General › New workspaces sets where new workspaces go.
- When Papote finds neither Claude Code nor an Anthropic API key, it says so after starting instead of falling back to the demo, with links to each provider's setup and a Detect again button.

### Changed

- Updates and the plugin catalogue try each release address in turn.

## [0.1.0]

### Added

- A local desktop app for Windows, for one use case: Dev, an AI IDE on a repository.
- Two agent providers: Papote's own agent loop (Anthropic) and Claude Code.
- A plugin host that runs plugins in a sandbox.
- Updates of Papote itself. Plugins come from the built-in source only: plugin updates and remote plugin sources are not in this release.
- Bundled plugins (13): files, git, wiki, claude, diagrams, mockups, screenshot, dashboard, browser, security, rust, typescript, docker.
  - Dev core: Files, Git, Wiki, Claude.
  - Helpers: Diagrams, Mockups, Screenshot, Dashboard, Security.
  - Languages: Rust, TypeScript.
  - Experimental: Browser and Docker. The Marketplace lists them only while "Experimental plugins" is on in Settings › Experimental.
