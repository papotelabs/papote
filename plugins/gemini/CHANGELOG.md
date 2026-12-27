# Changelog

All notable changes to the Gemini plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only; this file holds all versions, newest first.

## [Unreleased]

### Fixed

- The Dashboard panel says "The Gemini CLI is not found.", as the tab's badge does, instead of "not installed", which the plugin cannot know; and why, when the plugin knows it (`gemini` is not among the programs granted to the plugin, say), on a small line before the link to the plugin's permissions.
- The Dashboard panel shows the line "Quota: none reported by the CLI" whether or not the CLI is found, as the tab's Quota section says it; the plugin's About text says so too.
- The panel's headings (**Services**, **Gemini CLI**) are one level under the panel's title for assistive software, no longer its siblings: the panel draws them at the default level, which the Dashboard places under its title.

## [0.1.1] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.1.0] - 2026-12-17

### Added

- The Gemini tab: the Gemini CLI's version (`gemini --version`), its sign-in read from `~/.gemini` (method, cached Google sign-in, account, the variables `~/.gemini/.env` sets by name), a Quota section saying the CLI reports none, and the open incidents of Gemini Code Assist and the Vertex Gemini API from Google Cloud's status feed.
- The Dashboard's Gemini panel: the services and the CLI's version and sign-in, without the account.
