# Changelog

All notable changes to the Codex plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

## [0.1.0] - 2026-12-17

### Added

- A Codex tab: whether `codex` is found and its version (`codex --version`, **Look again** runs it again), that the sign-in is not read by the plugin and where Papote checks it, that the CLI reports no plan or usage limits, and every one of OpenAI's services with the open incidents from status.openai.com.
- A Dashboard panel: the services that are not operational, the open incidents and the CLI's version.
- The setting **Refresh (minutes)**, how often both read OpenAI's status again.
