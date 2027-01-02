# Changelog

All notable changes to the Mammouth plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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

- The Mammouth tab is hidden until **Show the tab** is on in the plugin's settings (off by default: the Dashboard panel shows the essentials). The key's setting no longer says to press Refresh in the tab: press Detect in **Settings › Agents & models › Providers**.
- The store page, the key's setting and its permission link to the page where a Mammouth account makes its API keys, instead of writing its address.
- The tab and the Dashboard panel are drawn by the views the key-based provider plugins share (`@papote/plugin-common/keyed`, with Mistral and OpenAI). The Models table always shows its Id column (the model id, in code text), also in a narrow tab, where it was hidden: columns Model, Id, Input, Output.
- Rebuilt for Papote 0.2.0.

## [0.1.1] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.1.0] - 2026-12-17

### Added

- The Mammouth tab: Papote's Mammouth provider as it last detected it (state, where the API key was found or that Mammouth refused it with where to replace it, the models with their prices in US dollars per million tokens, the tiers), Refresh to detect again, and a link to Mammouth's API docs.
- The Dashboard panel Mammouth: state, key found, refused or missing, model count and default model.
- The setting **Mammouth API key**, kept in Papote's secret store and read by the provider only.
