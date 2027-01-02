# Changelog

All notable changes to the Web search plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only; this file holds all versions, newest first.

## [Unreleased]

## [0.1.7] - 2027-01-02

### Changed

- Rebuilt for Papote 0.3.0.

## [0.1.4] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.3] - 2026-12-29

### Added

- The `search` tool, over the Brave Search API: `query`, `count`, `freshness`, `country` and `language`; a compact list of title, address, snippet and age, marked untrusted.
- The secret `braveApiKey`, saved in the plugin's settings and sent by reference: the plugin never holds it.
- Plain errors for a missing or refused key, a rate limit (with when to retry), a timeout and an empty result.

### Changed

- The store page, the key's setting and its permission link to the Brave Search API's page, where a key is made, instead of writing its address.
- Rebuilt for Papote 0.2.0.
