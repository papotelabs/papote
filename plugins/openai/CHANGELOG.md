# Changelog

All notable changes to the OpenAI plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

## [0.1.0] - 2026-12-17

### Added

- The **OpenAI** tab: Papote's OpenAI provider (its state, whether an API key is set and where it comes from, never the key), its models, and the status of OpenAI's services from status.openai.com with the open incidents. **Refresh** reads everything again; **Look again** asks Papote to look at the provider again.
- The Dashboard's **Status** panel: the services that are not operational and the provider's state, in one column or two.
- The setting **Refresh (minutes)**, 1 to 60, 5 by default.
- The provider's part reads Papote's OpenAI provider through the runner's `providers.status` import, **Look again** with `refresh`; when Papote lists no OpenAI provider, it says so.
- One permission: `network:https://status.openai.com`.
