# Changelog

All notable changes to the Git plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

## [0.3.0] - 2026-12-14

### Added

- A Git worktree per conversation: with **Own working folder** on, a conversation works in `.papote/work/<name>` on a branch `papote/<name>`, and ends with **End and merge into the current branch** (squash, rebase or merge commit: the setting **How End and merge joins the branch**), **End and push to a branch** or **End and discard**, each from a dialog that says what will happen first. Uncommitted files are committed first, with a message you edit. The merge dialog names the branch and commit it merges into, and the merge is refused if that branch moved since; a discard counts ignored files as lost too. A worktree's name is never given to another conversation, even after it is removed.
- The agent's tool `git.finish`: in a conversation that has its own worktree, asks you on a card with those three choices and **Cancel** how it ends, waits for your answer and the dialog's options, then does the action. Nothing the agent writes reaches git. It answers `pushed`, `merged`, `discarded` or `cancelled`; a failed action is the tool's error and the conversation goes on.

## [0.2.8] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.2.7] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.12.

## [0.2.6] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.2.5] - 2026-12-10

### Added

- Compare two refs as a pull request shows them, no new permission: a read-only view of the Git tab, opened by address (`papote:git?view=compare&base=…&head=…`), lists the files changed from the merge base to `head`, with their additions and removals, and shows each file's diff. A ref the repository lacks is never fetched: the view says to fetch it first.

### Changed

- Rebuilt for Papote 0.1.10.

## [0.2.4] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.2.3] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.2.2] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7, which fixes plugin tabs that could not load their data since 0.1.6 ("unknown argument _meta").

## [0.2.1] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.2.0] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.5.

## [0.1.2] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

Versions before 0.1.2 predate this file.
