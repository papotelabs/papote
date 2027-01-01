# Changelog

All notable changes to the Wiki plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Changed

- The Wiki tab and the Pages pane come back as you left them after a tab switch, a reload or a restart: New page, a page's Settings or Add source open with what was typed (a page's Settings only while the page is still there, Add source only on its own page), the Sources fold of each page, a page's scroll and its sources', the Pages pane's search and its open folders. A delete question is not kept.

## [0.3.20] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.3.19] - 2026-12-29

### Changed

- What fails is told in a toast, never drawn in the tab or the Pages pane: a wiki, a page or search results that could not be read say "… not loaded" in their place, with **Retry** (on the toast too), and what was read before stays shown. A read the Wiki makes again by itself tells the same failure once.
- In Ctrl K, the line under a page's name is its folder, then a line of what matched (the start of the description when the name matched); it was the folder alone.
- New page is a dialog, as Page settings and Add source are. A field that will not do says what to type under it, and the error goes as soon as it is edited; a write the backend then refuses says why at the top of the dialog, which stays open with what was typed. A dialog or a delete is busy while its write runs, and a second submit does nothing. Its button names the act: **Create page**, **Save**, **Add source**, **Delete page**.
- Every change that ends well says so in one short toast ("Page created", "Saved", "Source added", "… deleted"); the green line in the tab is gone. A new page opens once made.
- A delete asks "Delete {name}?", and says which file goes and what stays.
- **Edit** is **Edit in Files**, named for its page; the page's actions fold into its menu as the tab narrows (Page settings, Delete page), Edit in Files last, and the wand sits in the header.
- A page not written yet says so, with **Write it in Files**, which opens its file as Text, making it first when it is missing. Cards say only "Not written yet".
- Sources: one icon a row (a file's link has its own), long paths stay in the pane, a long list scrolls in its box, and **Add source** and **Edit list in Files** are two alike buttons.
- The Pages pane's search reads "Search the wiki"; a result is its page's name as a link, then its folder and an excerpt with no Markdown marks.
- A slow adoption or source removal says so ("Saving …"), then how it ended, in the same toast.
- Rebuilt for Papote 0.2.0.

### Fixed

- **Edit** on an open page, and **Edit** in a page's right-click menu, now open the page's file in Files as Text. They opened it Rendered, where nothing can be typed and `[[links]]` show as written; the Edit links of a page's card and of a page with no text yet already opened it as Text.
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
