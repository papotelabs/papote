# Changelog

All notable changes to the Mistral plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

## [0.1.9] - 2027-01-02

### Changed

- Rebuilt for Papote 0.3.0.

## [0.1.6] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.5] - 2026-12-29

### Changed

- The Mistral tab is hidden until **Show the tab** is on in the plugin's settings (off by default: the Dashboard panel shows the essentials). The key's setting no longer says to press Refresh in the tab: press Detect in **Settings › Agents & models › Providers**.
- With no key, the tab's one sentence ends with where a key is made, "Get a key in your Mistral account's API settings", a link to console.mistral.ai/api-keys; a refused key says where to make a new one. The store page, the key's setting and its permission link to that page too.
- The tab and the Dashboard panel are drawn by the views the key-based provider plugins share (`@papote/plugin-common/keyed`, with Mammouth and OpenAI). On screen, one line is new: when Papote knows no price for any listed model, the Models section says its cost cap counts each at Mistral's dearest price.
- Rebuilt for Papote 0.2.0.

## [0.1.1] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.1.0] - 2026-12-17

### Added

- The Mistral tab: Papote's Mistral provider's state and detail, where its API key was found (`MISTRAL_API_KEY`, Papote's secret store, none, or the store locked) and where to set a missing one, a key Mistral refused and where to replace it, its models (from Mistral's API or Papote's built-in list) with their prices in US dollars per million tokens, its tier mapping, when it was last detected, **Refresh** (detects the providers again) and a link to status.mistral.ai.
- The Dashboard panel **Mistral**: the state, whether a key was found or refused, the model count and the default model.
- The **Mistral API key** setting (`secret:mistral/apiKey`), read by the provider when `MISTRAL_API_KEY` is not set; the plugin never reads it.
