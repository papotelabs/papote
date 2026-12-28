# Changelog

All notable changes to the Wiki plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Changed

- What fails is told in a toast, never drawn in the tab or the Pages pane: a wiki, a page or search results that could not be read say "… not loaded" in their place, with **Retry** (on the toast too), and what was read before stays shown. A read the Wiki makes again by itself tells the same failure once.
- A page not added, settings or sources not saved, a page or an unlisted file not deleted or not added to the wiki say why in a toast; the New page form, the Settings and the Add source dialogs stay open with what was typed, with no red line of their own.
- A change that takes over a second says so ("Saving …", "Deleting …"), then how it ended, in the same toast.
- In Ctrl K, the line under a page's name is its folder, then a line of what matched (the start of the description when the name matched); it was the folder alone.

### Fixed

- In Ctrl K, when more pages match than are listed, the pages whose name starts with what was typed are the ones listed. Pages whose name only held it could take their place.
- In a conversation that works in a Git worktree of its own (`.papote/work/<name>`), `wiki.list`, `wiki.create`, `wiki.update` and `wiki.delete` now read and write the index and the pages in that worktree, as the Files plugin's tools do. They wrote in the workspace folder, so a page an agent wrote for its branch was left uncommitted in the main checkout. A working folder outside the workspace folder, or a worktree that is gone, is refused with nothing written. The Wiki tab still shows the workspace folder's wiki.
- In a workspace with no folder, the Wiki tab's "This workspace has no folder" and the Pages pane's line now offer **Choose a folder…**, a link to the workspace's folder in Settings › This workspace. They said why there was no wiki and gave no way forward.

## [0.3.15] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.3.14] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.16.

## [0.3.13] - 2026-12-17

### Changed

- Rebuilt for Papote 0.1.15.

## [0.3.12] - 2026-12-16

### Changed

- Rebuilt for Papote 0.1.14.

## [0.3.11] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.3.10] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.12.

### Fixed

- On Windows, a write that came just as another write was releasing the wiki's lock could fail with "access denied": that moment is now waited out like a held lock.

## [0.3.9] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.3.8] - 2026-12-10

### Changed

- Rebuilt for Papote 0.1.10.

## [0.3.7] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.3.6] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.3.5] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7, which fixes plugin tabs that could not load their data since 0.1.6 ("unknown argument _meta").

## [0.3.4] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.3.3] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.5.

## [0.3.2] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

Versions before 0.3.2 predate this file.
