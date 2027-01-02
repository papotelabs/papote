# Changelog

All notable changes to the ComfyUI plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Changed

- The plugin is now experimental: the Marketplace lists it only while "Experimental plugins" is on in Settings › Experimental.

### Fixed

- The ComfyUI tab comes back as it was left after a tab switch, a reload or a restart: the Change folder dialog with the path typed, and an Agent workflows dialog (Add, Replace file, Edit, Add input) with what was typed, until saved or cancelled; Remove's confirmation is never kept. The image shown among a run's images is in the address. The zoom of an image and the folds ("What the model received", "What the model reads") are kept by Papote, in a card per conversation; a card keeps nothing in the workspace.
- The tab says why Start ComfyUI is greyed when ComfyUI's folder is not known, and offers Choose folder beside it.
- A run or Test refused because ComfyUI cannot start no longer drops a finished run from the ones kept; a cancel keeps to one time (10 s, several runs included), tells the images it could not reach as not confirmed and stops them once ComfyUI shows them; an image gets the output folder only when it is made, never one read later; the Agent workflows screen shows a Test's outcome though it was opened again meanwhile, and refuses a default that is not of its kind (`42x` for the seed) instead of saving it as random.

## [0.1.0] - 2026-12-31

### Added

- A ComfyUI tab after Mockups: ComfyUI's own interface in a frame of http://127.0.0.1:8188, under a bar with its state, the image being made and the queue, Stop run, VRAM, Agent workflows, Reload, Stop ComfyUI and Change folder; when it is not running, Start ComfyUI from its folder and *Start it when an agent asks for an image*.
- Four tools in plain words for any model: `generate`, `list_workflows`, `status` and `cancel`.
- An image card in the conversation: the image, its facts, Open, Copy path, Show in folder, Make a variation, what the model received, and Cancel while it is made.
- Agent workflows: Z-Image Turbo built in, and workflows added from an API-format export, with their inputs, defaults, Test and on/off.
- Permissions: `network:http://127.0.0.1:8188`, `embed:http://127.0.0.1:8188`, `capability:run`, `capability:run.person`, `capability:clipboard.write` and `capability:reveal`.
