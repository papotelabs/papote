# Changelog

All notable changes to the Anthropic API plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only; this file holds all versions, newest first.

## [Unreleased]

## [0.1.0] - 2026-12-17

### Added

- The API key as the secret `secret:anthropic/apiKey`, saved in the plugin's settings and sent by reference: the plugin never holds it.
- A tab, hidden until **Show the tab** is on: the provider's state, where the key is, the rate limits the API reports, the models it lists, and the API's status on status.claude.com.
- A Dashboard panel, **Anthropic API**: the state, the key, the API's status and what is left of each rate limit.
