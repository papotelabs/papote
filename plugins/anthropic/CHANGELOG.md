# Changelog

All notable changes to the Anthropic API plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only; this file holds all versions, newest first.

## [Unreleased]

### Changed

- **Not configured** is drawn as a warning, on the tab and the Dashboard panel, as the Mammouth, Mistral and OpenAI plugins draw the same state.

### Fixed

- The Dashboard panel names the API's status: **API status** stands before its badge, which read "Operational" with nothing saying what was.
- With no accepted key, the panel says "Rate limits show once the API accepts a key saved in Papote." (and the same for a key from `ANTHROPIC_API_KEY`) instead of "Shown once…", which named no subject and stood alone in the right column from two columns.
- Not configured, the panel says where to set the key, with a link to the plugin's settings.

## [0.1.1] - 2026-12-18

### Changed

- Where the key is comes from Papote's `anthropic.status`: saved in Papote, `ANTHROPIC_API_KEY` in Papote's environment, the store locked, or none. A key from the environment now shows as **Key from ANTHROPIC_API_KEY** on the tab and the Dashboard panel, instead of "not configured in Papote"; the tab says the models and rate limits need the key saved in Papote's secret store.
- The tab's two key facts are one, **Key used**. `api.read` answers `apiKey` instead of `key: { secret, environment }`, and sends the models request only for a key saved in Papote.
- Rebuilt for Papote 0.1.17.

## [0.1.0] - 2026-12-17

### Added

- The API key as the secret `secret:anthropic/apiKey`, saved in the plugin's settings and sent by reference: the plugin never holds it.
- A tab, hidden until **Show the tab** is on: the provider's state, where the key is, the rate limits the API reports, the models it lists, and the API's status on status.claude.com.
- A Dashboard panel, **Anthropic API**: the state, the key, the API's status and what is left of each rate limit.
