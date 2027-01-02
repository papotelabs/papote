# Changelog

All notable changes to the Anthropic API plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only; this file holds all versions, newest first.

## [Unreleased]

## [0.1.10] - 2027-01-02

### Changed

- Rebuilt for Papote 0.3.0.

### Fixed

- A key the API refuses (401 or 403) is said as "Unauthorized" or "Forbidden", never with the API's own message, which could quote part of the key. No new permission.

## [0.1.7] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.6] - 2026-12-29

### Changed

- No key is **No key found**, instead of **Not set up**, on the tab and the panel. The Dashboard panel's **API status** has a heading, a pill and a link to status.claude.com, as the other providers' **Services**. A read that failed shows a quiet line with **Retry** in its place instead of a red block, and a refusal of Papote's sandbox explains itself with no notification.
- The tab says what the other provider tabs say, in the same words: one **Refresh** in the header, with one time beside it, "Updated 14:49" (no seconds), instead of "Read at"; **Service status** names the API's status card, last after **Provider**, **Rate limits** and **Models**; links and words name **Settings › Agents & models › Providers**. A loading state names what is read ("Reading the Anthropic API…"), and every failure ends with a full stop.
- No key is **Not set up**, in one badge: **Key used** shows only when there is a key (saved in Papote, or `ANTHROPIC_API_KEY`), on the tab and the Dashboard panel, so "Not configured" and "Key used: None" no longer stand together. A key the API refused is drawn in danger on both badges.
- When the API cannot be reached, the tab says so once, in the Provider card; Rate limits and Models say "Shown once the Anthropic API can be reached."
- The Dashboard panel no longer links to the tab, which is hidden until **Show the tab** is on.
- The store page, the key's setting and its permission link to the Claude Console's keys page.
- Rebuilt for Papote 0.2.0.

### Fixed

- The Dashboard panel names the API's status: **API status** stands before its badge, which read "Operational" with nothing saying what was.
- With no accepted key, the panel says "Rate limits show once the API accepts a key saved in Papote." (and the same for a key from `ANTHROPIC_API_KEY`) instead of "Shown once…", which named no subject and stood alone in the right column from two columns.
- Not set up, the panel says where to set the key, with a link to the plugin's settings.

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
