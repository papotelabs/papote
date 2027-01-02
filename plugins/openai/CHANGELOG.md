# Changelog

All notable changes to the OpenAI plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

## [0.1.7] - 2027-01-02

### Changed

- Rebuilt for Papote 0.3.0.

## [0.1.4] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.3] - 2026-12-29

### Changed

- The OpenAI tab is hidden until **Show the tab** is on in the plugin's settings (off by default: the Dashboard panel shows the essentials). The key's setting no longer says to press Refresh in the tab: press Detect in **Settings › Agents & models › Providers**.
- With no key, the tab's one sentence ends with where a key is made, "Get a key in your OpenAI account's API settings", a link to platform.openai.com/api-keys; a refused key says where to make a new one. The store page, the key's setting and its permission link to that page too.
- Rebuilt for Papote 0.2.0.

## [0.1.0] - 2026-12-20

### Added

- The OpenAI tab: Papote's OpenAI provider's state and detail, where its API key was found (`OPENAI_API_KEY`, Papote's secret store, none, or the store locked) and where to set a missing one, a key OpenAI refused and where to replace it, its models (the chat models of OpenAI's API or Papote's built-in list) with their prices in US dollars per million tokens, its tier mapping, when it was last detected, **Refresh** (detects the providers again) and a link to status.openai.com.
- The Dashboard panel **OpenAI**: the state, whether a key was found or refused, the model count and the default model.
- The **OpenAI API key** setting (`secret:openai/apiKey`), read by the provider when `OPENAI_API_KEY` is not set; the plugin never reads it.
