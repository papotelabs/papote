# Changelog

All notable changes to the Browser plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Fixed

- The Browser tab no longer stays stuck on "The tabs could not be read: plugin timed out" after an address that does not answer (e.g. `192.168.0.1`): the open gives up after 10 s, under the 15 s the tab waits for, so the tab's next calls (tab list, Stop, new tab) go through.
- The Browser tab refuses at once an address that can never open (text with spaces, `file:`, `ftp://`, `javascript:`…), and Stop ends the loading state at once, even while a slow open runs; a late answer of an older call no longer overwrites a newer one.

## [0.3.4] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.3.3] - 2026-12-29

### Added

- **`layout` tool.** The core's `browser.layout { selector?, tab? }`: a script run in the core's own world of the page over the visible elements' boxes and styles. It answers display defects worst first (`page-overflow`, `broken-image`, `clipped-text`, `covered`, `off-viewport`, `overflowing`, `overlap`, `misaligned`, `truncated`), each with a count and up to five examples (selector, summary, box), and counts of the elements checked. A heuristic, never a review: pair it with a screenshot. Needs read access on a shared tab.
- **Tabs.** The person has several pages: the core's `browser.tabs`, `tab_new`, `tab_close`, `tab_activate` and `tab_duplicate` (the person's view only) list and manage them (id `t3`, address, title, favicon address, loading, active, owner), and the Browser tab's backend answers `page.tabs`, `page.tab_new`, `page.tab_close`, `page.tab_activate` and `page.tab_duplicate`. `page.open`, `page.navigate`, `page.history` and `page.status` take an optional `tab`. The agents' pages are listed as tabs too, marked with their conversation. A stream names a tab as `{ "tab": 3 }`; `"person"` is the active tab.
- **Sharing a tab with an agent.** `page.share { tab, conversation, level: read | control, duration? }` and `page.unshare { tab, conversation? }`: the agent drives the same tab, at read (see the page) or control (click, type, press, wheel, open on the same site). Control is shared with the person: when both act on the same field, the person wins and the agent's call fails saying so. One controller per tab, several readers. Revoking drops a call in flight. A share covers the tab's site only and ends when the tab goes to another. When a conversation ends its shares end and its page stays open as a tab of the person's.
- **Agent tools** `list_tabs`, `request_access { tab, level, reason }` and `release { tab? }`; `request_access` puts a card to the person (**Allow once**, **Allow on the site until restart**, **Deny**) through `confirm.ask`'s mechanism; the permission lasts for the Papote session. `status`, `open`, `read`, `logs`, `wait_for`, `click`, `type`, `press`, `wheel`, `screenshot`, `audit` and `layout` take an optional `tab`, checked against the grant at each call (read refuses click, type, press, wheel and a cross-site open).

- `screenshot` takes an optional `saveTo`, a path relative to the workspace folder (`.papote/qa/runs/<run>/login-error.png`): the image is also written there, folders created, an existing file replaced, and the answer names it (`savedTo`). The extension chooses the format: `.png`, or `.jpg`/`.jpeg` for JPEG; a PNG over 2 MiB is refused with a `.png` name. An absolute path, a `..`, or a path that leads outside the workspace (through a link or junction too) is refused. Without `saveTo`, nothing changes.
- `screenshot` takes an optional `highlight`, an array of at most 10 `{ selector, label? }` (a label is at most 60 characters), to show exactly where a display problem is. Before the image is taken, every element each selector matches gets a 3 px solid outline in #e11d48 with a 2 px offset, and a label adds a badge (white on the same red, 12 px) just above its top-left corner, kept inside the window. The outlines are drawn in a container the plugin adds to the page (in the browser's top layer, above everything, taking no pointer event, its content in a closed shadow root and made by a script of the core's own world), never by changing the page's own elements, and are removed right after the shot, also when it fails. They line up with a window, a `fullPage` or an element shot. The answer adds `highlighted`: each entry's selector and how many elements it matched; a selector that matches nothing (or is not valid) is reported with 0, not refused. The page can still see that the container is in its document while the shot is taken.
- `record_start { path }` and `record_stop`: a WebM video of the conversation's page, saved at `path` (relative to the workspace, `.webm`, the same checks). The recording joins the page's screencast as one more viewer (about 12 frames a second, at most 1280 px a side), encoded by the browser itself (`MediaRecorder`, VP8) in a hidden page, and written to disk every second. One recording per page; capped at 5 minutes, after which it stops and saves itself; a page that closes or a conversation that ends saves it too. `record_stop` answers the path, the duration, the size, the frames and what stopped it (`request`, `cap` or `pageClosed`). Agents' pages only. No new permission: the core writes the file under `capability:browser`.

### Changed

- The Browser tab's "Not yet: several pages in the tab" is gone from the plugin's description.
- **A page that does not load shows the plugin's own page**, never the engine's branded one: "This page did not load", what happened and what to do in plain words (connection refused, no such site, timed out, no internet, a certificate that is not valid, a port browsers do not open, and one general text), **Retry**, and the engine's code as a small detail. It reads the `loadError` the core gives each tab and goes away by itself when the page loads; an address refused before the page moves (`net::ERR_UNSAFE_PORT`) draws the same page, whose Retry opens that address again. An agent's tab shows it without Retry. Back, Reload and the address bar keep working over it. Failures that are not a page's load (the tab list not read) stay a notice.
- **The new-tab page** is an empty state with the recent sites: the address is typed in the toolbar's bar, the only one, which takes the focus when a new tab is shown. Each recent site has a **Remove** ("Remove {host}"), which holds until the Browser tab is loaded again, even with a tab open on that host; an address that failed to load is not kept as a recent site.
- **URL check panel**, in plainer words: the status code is said once ("Up", then "Status code 200"; no row when there is none), "Leads to" for a page that sends elsewhere, "error messages", "script errors", "files that did not load" and "files from hosts not allowed" for the page's problems; its form ends with Cancel, then Save.
- Rebuilt for Papote 0.2.0.

### Fixed

- The new-tab page no longer sits 20 px inside the tab while a loaded page runs edge to edge: the strip and the toolbar stay where they are when a page opens. The window's changing parts (notice, banner, page, menu, dialog) have no box of their own any more, so an empty one takes no room from the page.
- The URL check panel no longer says "Last checked" for a host that is not allowed: it was refused, never checked, and the notice says so.
- The **URL check** panel shows its wide layout (the facts inline, the thumbnail beside them) from two columns, at Half and Three quarters width too, not at Full width only; a failed check's words no longer start with the core method's name (`browser.check: `), which agents' answers keep.
- The **URL check** panel says why a check is down in plain words, as the tab's error page does (connection refused, no such site, too slow, no internet, a certificate not valid, a port browsers do not open, a page that leads to a host the check may not reach, with the way to the setting), in one message under "Down" that does not repeat the address; the core's words and the engine's code are behind **Details**. A page that does not finish loading in time is a timeout for the backend too (`url.check`'s `kind`), not a failure.
- **A host Papote blocked on an agent's page** (`net::ERR_BLOCKED_BY_CLIENT`) has its own words on the error page: Papote blocked it, an agent's page opens only local addresses and the hosts of the setting "Other hosts agents may open", with a link to that setting. It said "could not be reached. Check the address" before.
- The share dialog offers only this workspace's conversations: a conversation known only from a share label on a tab (possibly another workspace's) is no longer offered as a new reader. Existing shares stay shown on the tab and can still be stopped.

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
