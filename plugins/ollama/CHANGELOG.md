# Changelog

All notable changes to the Ollama plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Added

- **Start Ollama** on the tab when Ollama is not running: Papote runs `ollama serve`, the `ollama` program found on your PATH, as one of its runs, and waits up to 30 seconds for it to answer; with no `ollama` found, the tab says where to get it and keeps **Start Ollama** for once it is installed. An Ollama started from the tab listens on this computer only, whatever `OLLAMA_HOST` says, and stops when Papote closes. **Stop Ollama** stops an Ollama started from this workspace; one that was not (the Ollama app, a terminal, another workspace) is shown as such, with how to stop it, and no Stop.
- **Add model**, in two steps that fit the dialog: first a search of ollama.com's catalogue (what each model is, its sizes, downloads and age; community models marked; none chosen in advance), with a field for an exact name, its size and **Download** right under the search, which works when the catalogue cannot be read; then, once a model is chosen, its description and page, its sizes, the exact size of the chosen tag from registry.ollama.ai and **Download**, with **Back to results**, which keeps the search. A name the registry does not know holds **Download**, and so does a download under way, until it ends. A description stands apart from the facts after it, whatever its last punctuation.
- Downloads run as `ollama pull`, shown on the tab with how much, how fast (measured over several changes, and left out while it stalls) and how long is left, and in the status bar; **Cancel** stops one, and one that finished first stays done. A download goes on when the tab is closed and is found again when it opens; the bell says once when it is done or why it failed, in Ollama's words. After **Cancel**, the tab says what Ollama keeps of it (the files downloaded so far, which a new download resumes from and Ollama deletes when it next starts, unless `OLLAMA_NOPRUNE` is set), with **Download again** and **Dismiss**.
- Each model's row says whether it is loaded (its memory, its share on the GPU, when Ollama unloads it), with **Load** or **Unload**, and a menu with **Update (download again)** and **Delete…**, which asks first (**Unload and delete** when it is loaded) and says how much space is freed at most. A load that takes longer than a few seconds goes on as `ollama run` and is followed until the model is loaded, or says why it did not; **Unload** and **Delete** stop it. An embedding model that loads too slowly is said as a failure.

### Changed

- The Ollama tab is shown by default, after ComfyUI's, and now acts for you (`capability:run`, `capability:run.person`); new permissions `network:https://ollama.com` and `network:https://registry.ollama.ai`.
- The tab's sections are one: the models, each with its state, in place of Server, Loaded now and Local models; the server's state, address, version and who started it are in the header.
- The plugin's description and store page say what it does now, and that conversations run on Ollama's models once the providers are detected.

## [0.1.8] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.7] - 2026-12-29

### Changed

- The Dashboard panel's two parts have headings of the same kind, **Server** and **Loaded now**; the models on disk are one line ("2 models · 2.14 GB on disk"), and none loaded reads "No model is loaded." A read that failed shows a quiet line with **Retry** in its place instead of a red block, and **Refresh** tells a failure that lasts again.
- The Ollama tab is hidden until **Show the tab** is on in the plugin's settings (off by default: the Dashboard panel shows the essentials). The panel no longer links to the tab.
- The tab says what every provider tab says, in the same words: one **Refresh** in the header, with one time beside it, "Updated 14:49", instead of "Read at". Each loading state names what is read ("Reading Ollama's models…"), and every failure ends with a full stop.
- Ollama not running, or not installed, is drawn as not set up and no longer as a red "Not running": one sentence says how to start it (the Ollama app, or `ollama serve`) and where to get it, with a link to ollama.com/download. The Dashboard panel says the same in one line.
- Rebuilt for Papote 0.2.0.

### Fixed

- The Dashboard panel, at one column, sets **Models** over its value: beside it, the value broke between the size's number and its unit ("7.93" then "GB").
- The panel's heading **Loaded now** is one level under the panel's title for assistive software, no longer its sibling: the panel draws it at the default level, which the Dashboard places under its title.

## [0.1.2] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.1.1] - 2026-12-18

### Changed

- Bundled with Papote for the first time, in Papote 0.1.16.
- Rebuilt for Papote 0.1.16.

## [0.1.0] - 2026-12-17

### Added

- An Ollama tab: whether the local Ollama server answers at http://127.0.0.1:11434 (and, when it does not, that Ollama is not running and how to start it), its version, the models loaded now with their memory, GPU share and unload time, and the local models with their parameters, quantization, size and last change.
- An Ollama panel for the Dashboard: up or down, the version, how many models and their size on disk, and the models loaded now.
- One permission: `network:http://127.0.0.1:11434`.
