# Changelog

All notable changes to the Browser plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Added

- `screenshot` takes an optional `saveTo`, a path relative to the workspace folder (`.papote/qa/runs/<run>/login-error.png`): the image is also written there, folders created, an existing file replaced, and the answer names it (`savedTo`). The extension chooses the format: `.png`, or `.jpg`/`.jpeg` for JPEG; a PNG over 2 MiB is refused with a `.png` name. An absolute path, a `..`, or a path that leads outside the workspace (through a link or junction too) is refused. Without `saveTo`, nothing changes.
- `screenshot` takes an optional `highlight`, an array of at most 10 `{ selector, label? }` (a label is at most 60 characters), to show exactly where a display problem is. Before the image is taken, every element each selector matches gets a 3 px solid outline in #e11d48 with a 2 px offset, and a label adds a badge (white on the same red, 12 px) just above its top-left corner, kept inside the window. The outlines are drawn in a container the plugin adds to the page (in the browser's top layer, above everything, taking no pointer event, its content in a closed shadow root and made by a script of the core's own world), never by changing the page's own elements, and are removed right after the shot, also when it fails. They line up with a window, a `fullPage` or an element shot. The answer adds `highlighted`: each entry's selector and how many elements it matched; a selector that matches nothing (or is not valid) is reported with 0, not refused. The page can still see that the container is in its document while the shot is taken.
- `record_start { path }` and `record_stop`: a WebM video of the conversation's page, saved at `path` (relative to the workspace, `.webm`, the same checks). The recording joins the page's screencast as one more viewer (about 12 frames a second, at most 1280 px a side), encoded by the browser itself (`MediaRecorder`, VP8) in a hidden page, and written to disk every second. One recording per page; capped at 5 minutes, after which it stops and saves itself; a page that closes or a conversation that ends saves it too. `record_stop` answers the path, the duration, the size, the frames and what stopped it (`request`, `cap` or `pageClosed`). Agents' pages only. No new permission: the core writes the file under `capability:browser`.

### Fixed

- The **URL check** panel shows its wide layout (the facts inline, the thumbnail beside them) from two columns, at Half and Three quarters width too, not at Full width only; a failed check's words no longer start with the core method's name (`browser.check: `), which agents' answers keep.

## [0.2.0] - 2026-12-18

### Added

- The **URL check** Dashboard panel (`browser.urlcheck`, 1 column, fit), lent to the Dashboard plugin's `dashboard.panel`: one address, set with an interval (5 min by default, 1 at least) in the panel's settings (its `config`), checked by the core's `browser.check` in a throwaway page of no owner, at once, then every interval while the panel is shown, and on **Check now**. It shows up (a status below 400), down (400 or more, a timeout, a failed load) or no HTTP status, the status, the response time, the page's title, where a redirect landed, the problems the page logged (console errors, exceptions, failed and blocked requests), when it was checked, and a thumbnail (at most 320 px a side, kept in the backend's memory only) that opens the address in the Browser tab's bar through `?open=`, as `browser:` links do. A host neither local nor in `allowedHosts` is refused at once, never on a card: the panel says the host is not allowed and links to that setting. "Another check runs now" is tried again quietly after 5 s. With no address, an empty state with **Set the URL**. No new permission: `browser.check` is answered under `capability:browser`, for any view of the plugin.
- Backend handlers `url.check { url }` (the core's answer, its thumbnail replaced by `{ width, height, rev }`; a refusal's `data` is `{ kind, message }` with `kind` `host`, `busy`, `timeout` or `failed`) and `url.thumbnail { url }` (`ui-image`'s `{ mime, data }`).

## [0.1.15] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.1.14] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.16.

## [0.1.13] - 2026-12-17

### Changed

- Rebuilt for Papote 0.1.15.

## [0.1.12] - 2026-12-16

### Changed

- Rebuilt for Papote 0.1.14.

## [0.1.11] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.1.10] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.12.

## [0.1.9] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.1.8] - 2026-12-10

### Changed

- Rebuilt for Papote 0.1.10.

## [0.1.7] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.1.6] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.1.5] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7, which fixes plugin tabs that could not load their data since 0.1.6 ("unknown argument _meta").

## [0.1.4] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.1.3] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.5.

## [0.1.2] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

Versions before 0.1.2 predate this file.
