# Changelog

All notable changes to the Browser plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Changed

- **The Browser plugin is no longer experimental**: the Marketplace lists it for everyone, and its tab stands after Terminal, shown as soon as the plugin is added.
- **A web link the person clicks in Papote opens in the Browser tab at once.** When the shell's context carries `clickedLink`, the same address as the route's `?open=`, the tab loads it in a new tab of the person's and shows it (the active tab is reused only while it is still the new-tab page, shared with no agent and loading nothing); it never replaces a page the person has, nor touches an agent's or a shared tab. Two links clicked quickly open two tabs; the same click arriving again while it opens, a reload or a poll opens nothing more. A failure (the limit on tabs, no browser found, a page that does not load) shows the tab's usual message with the address kept in the bar. An `?open=` with no matching `clickedLink` still only fills the bar and waits for Enter.

### Fixed

- **The Browser tab comes back as it was left**, after a tab switch, a reload or a restart: the text typed in each page tab's bar and not opened yet (never text holding `@`, `?` or `#`, where a user name, a password or a token may sit, nor an address a `browser:` link put there, which may come from a secret conversation); the agent's page being watched (now in the address, `?agent=…&kept=1`, written by the tab itself); and, after a restart, the person's page tabs in their order (those reached by a clicked web link too), the one in front opened and the others opening their address when selected. An address is kept without its user name, query or fragment; a share with an agent, the history and the Share dialog's choices are never kept. A kept agent's page that closed since falls back to the person's tab without a message; a `browser:agent:` link still says when the agent has no page, whether it opens the tab or arrives later.
- The URL check panel keeps its settings form open with what was typed until Save or Cancel (an address holding `@`, `?` or `#` is not kept, the interval is), and its one-column Details fold, per panel.
- **A reload of Papote's window right after Enter on a tab that showed an error page** no longer brings back the old address and its error page: the bar shows the address asked for, with Stop, and follows its load. The earlier error page no longer counts as this load's failure; the address is still let go when its own load fails, is stopped, or has not begun within a few seconds, and a load the page starts by itself is still never followed. Another Papote window open on the workspace no longer erases the address kept for the reload.
- **A tab whose page is no longer open in the browser** (the browser stopped after sitting idle, or crashed) no longer stays on "The page is not open" for good once chosen: it opens its address again, once, as a browser restores its tabs (also when the person left the tab and came back before the browser answered, and never over an address they opened meanwhile), and Reload opens it again if that failed. Its bar shows no "Secure" mark while the page is not open.
- **A tab that is loading, with no title of its own yet** (a new tab, or an error page), is titled with the site it loads, such as "10.255.255.8", instead of "New tab", whenever its bar may show that address (never for a load the page started by itself). A tab not shown follows its load too: a redirect, or the page it ended on, no longer keeps the first address's site until the tab is chosen.
- **An agent's tab shows its title again**: in the Browser strip, the conversation's name pushed the title out and ran under the ✕. Now the name is cut first, down to its icon, and tabs keep their full width while the strip has room.
- **The Browser tab keeps the keyboard focus.** The strip keeps one node per tab and changes only what changed in it, so a tab's focus survives a new title, a share or another tab being opened; the new-tab page keeps its recent sites when one comes or goes; the URL check panel no longer rebuilds its settings form when a check starts or ends (the minutes being typed stay, and the focus no longer jumps to the address), and Check now stays the same button through its check.
- **The share dialog says which tab it shares**: its title and host, and "the one you see" only for the tab shown. When the tab went to another host while the dialog was open, nothing is shared: the dialog names the new host, and a second press shares it there.
- Conversation names are read again when a tab names a conversation not known yet, and a failed read is tried again after a wait that grows (2 s to a minute), never on each poll. A conversation whose title is unknown reads "Conversation …id" (an empty title is still "Untitled conversation (…id)"), and two conversations with the same title carry their short id.
- A click on a tab is no longer undone by an older read of the tab list, and showing the tab reads the list once, not twice. A refused switch puts the tab shown back and says why on it. An address opened before the first tab list keeps its Stop and its address in the first tab shown. A `browser:agent:` link that arrives while the tabs cannot be read waits for a good read rather than say the agent has no page.
- The tab list no longer relies on answers coming in order: a read of the list that overlapped a switch, a close or another action is dropped, and so are the answers of actions that overlapped each other; the list is read again once they all end. A refused switch no longer undoes a tab chosen after it. A web link clicked while a switch is pending opens in its new tab, no longer leaving it blank; an agent's page a link asked for while the tabs could not be read no longer replaces a tab the person chose, or an address a newer link asked for; and the share dialog shares nothing when it could not read the tab just before sharing, and asks to press Share again.
- **After Stop, the bar shows the address of the page on screen**, as the page and Reload do; the address stopped stays in the bar, to edit or open again, only when the tab had loaded nothing yet, and what the person is typing stays.
- An address that redirects to the page already shown (`http://example.com` on `https://example.com/`) no longer leaves the typed text in the bar beside "Secure": once the load ends the bar shows the real address, unless the person is editing it.
- A tab whose load failed (a certificate refused, a host not found…) is named by its host in the strip and the share dialog, no longer by the engine's error page's title ("Privacy error").
- The URL check panel at two columns puts each fact's value under its label beside the thumbnail, so "19s ago" no longer wraps in a squeezed column. The share dialog with no conversation yet says to start one.
- **The URL check panel keeps its last result** when the person leaves the Dashboard and comes back: it shows that address's last answer or failure, with its "Last checked" time, while it checks again, instead of "Checking for the first time…". The few addresses checked last are kept in the views' store of the workspace, never shown for another address; the thumbnail comes with the new check.
- **The toolbar wraps when the window is too narrow for the address bar**: the bar goes to a second line, the whole width, with the menu after it, so the host can be read (at 400 px it showed "https://exa…"); a wider window keeps one line. The bar stays the same through a resize, with what is typed in it and the focus, and holds the whole address, to edit or copy.
- A link's warning in the bar goes once the person types over the address, and stays on Back or Reload while the link's address is still there. The URL check panel's thumbnail and the About text say it puts the address in the bar (it opens on Enter); the share dialog no longer says a conversation is listed only once its agent has a page.
- The new-tab page no longer says there are no recent sites when they could not be read: it says so, and reads them again after a wait that grows.
- **Close your other tabs** (was "Close other tabs") says it closes the person's own tabs only, the agents' pages staying, and is off on an agent's page, where it closed every tab of the person's.
- **Stop sharing acts at once while an agent works in the tab.** An agent's `wait_for` (up to 60 s), `open` (up to 90 s) or `request_access` waiting on its card held every call of the Browser tab: Stop sharing waited behind it and could be dropped after 15 s, the tab list and the tab menu froze. The tab list, closing, activating and duplicating a tab, sharing, Stop sharing, back, forward, reload and the bar's address now answer within about a second whatever an agent does; the access ends there, and the agent's call in flight fails saying its access ended. Typing a new address and **New tab** still wait for the agent's call to end. Needs a Papote whose runner knows view relays; an older one serves these calls as before.
- Lowering a share from control to read now stops the agent's click, typing or open already under way on that tab, with words saying the access became read only.
- `open`'s `timeoutMs` is at most 90 000 (was 120 000, the whole call's own limit): a slow page now fails with the open's own words instead of ending the call and restarting the plugin. The tool's description says so.
- **No black block while a page loads in the light theme.** A page the engine has not drawn yet was painted in the system's scheme (dark on a dark Windows); the person's tabs now prefer Papote's theme, and follow it when it changes. Agents' pages keep their own.
- The tab list gives a loading tab's destination (`loadingUrl`), so the address is not lost when Papote's window reloads while a tab loads: the address bar shows it, with its redirects, only for the load already under way when the Browser tab starts, until that load ends, and at any time on a tab that loaded nothing yet. A load a page starts, a link clicked in it or an agent's load keeps the page's own address until it commits, as in any browser, so a page cannot show itself under another site's address. An agent is told `loadingUrl` only on a tab shared with it, and only when it is on the share's site.
- The Browser tab no longer stays stuck on "The tabs could not be read: plugin timed out" after an address that does not answer (e.g. `192.168.0.1`): the open gives up after 10 s, under the 15 s the tab waits for, so the tab's next calls (tab list, Stop, new tab) go through.
- The Browser tab refuses at once an address that can never open (text with spaces, `file:`, `ftp://`, `javascript:`…), and Stop ends the loading state at once, even while a slow open runs; a late answer of an older call no longer overwrites a newer one.
- **Every page's words an agent gets are marked untrusted.** `open`, `status`, `click`, `audit` and `layout` answered the page's title as it was, and `click`, `type`, `press`, `wheel` and `screenshot` an element's description quoting the page: they now come between the "[untrusted page content…]" markers, and a marker spelt in any of the page's words (a title, an address, a selector, a core error quoting the page; with other spaces, hidden characters, fullwidth letters or look-alike brackets too) is defused, as the core does for `read`. The tools' descriptions say so. The Browser tab's own calls are unchanged.
- A `browser:` link or the URL check panel's thumbnail that arrives while the Browser tab has no tab open puts its address in the bar of the first tab made for it, with its note; it opens only on Enter. The address was lost.
- An open that fails late no longer draws its error page over another tab shown meanwhile (the person's or an agent's): its answer touches only the tab it started on.
- The address bar no longer says "Secure" for a page that did not load: such a page has no mark, and one whose certificate failed (`https://expired.badssl.com`) shows "Certificate not valid" as a warning.
- A tab shared with several conversations names each one with its level, in the banner and the chip ("Claude · control, Codex · read only"); Stop sharing says whom it stops ("Stop sharing with Codex", "with both conversations"), and each reader has its own "Allow … to control", so control goes to the one named.
- **A slow page in the Browser tab.** Papote's open now answers within about a second while the page goes on loading: Stop shows as long as the tab loads, the bar keeps the address typed (never about:blank, and a blank tab shows the loading page, not the new-tab page), and a failure that comes later shows the error page on its own tab, also when the person was on another tab and comes back to it. Each tab keeps its own state while another is shown: switching shows the other tab at once, a closed tab's late answer is dropped, and Reload from another tab's menu no longer turns the shown tab's Reload into Stop.
- **The address bar never reads about:blank.** Stop on a new tab loading an address keeps that address in the bar, to edit or open again; an address opened from a link in the first tab made for it shows the page's address once it loaded (the tab list read right after the open may still give the tab's last state); Back to a tab's first entry shows the new-tab page under an empty bar, with Reload off.
- A tab shared with several conversations shows their count in the strip, so its title and its × keep their room; its accessible name says each share with its level.
- The tab's menu says "Stop sharing with both conversations" (or "with all N conversations") when the tab is shared with several, as the banner does: it ends every share.
- **Other hosts agents may open** is checked when saved (`"format": "host"`): Papote refuses an entry that is not a host. An entry with a port above 65535 is left out of what `status` lists, as Papote's rules leave it out.
- In a narrow window the share chip leaves the toolbar (the banner still names who shares the tab), and at other widths it is cut past 16 rem: the address bar keeps its room.
- **The recent sites survive a reload of Papote's page.** The new-tab page's recent sites and the ones removed with **Remove** are kept for the workspace (the view's own store), so a removed site no longer comes back, and the sites of tabs closed since are still listed. At most 30 addresses are kept, without their user name, query or fragment, and never an agent's page; a site removed and then opened again (typed in the bar, a web link clicked in Papote, or reached by a link from another site) is listed again. A store that cannot be read is never written over.
- A tab shared with one conversation shows its eye or robot alone in the strip, as a tab shared with several shows their count: the conversation's name in the mark cut the tab's title to "Ex…". The tab's name, the chip and the banner say who.
- The **URL check** panel no longer says "Leads to http://localhost:60311/" for the address `http://localhost:60311`: the slash the browser adds to an empty path, a host's case or a default port is the same page. Another path, host, scheme, port or query still shows.
- Sharing a tab with control while another conversation controls it says so in the share dialog, in a plain sentence naming that conversation and what to do ("QA one controls this tab. Stop its share first, or share read only."), rather than the core's words for agents.
- The note under the toolbar has **Retry** only when the tab list could not be read, which Retry reads again; any other error ("… is not an address", a refused close) has **Dismiss**: its Retry only dismissed it.
- **A shared tab gives the agent nothing of another site.** When the tab is on another site as the agent's call runs, or leaves the shared site during it, the agent's answer is dropped and its message names the shared site only; `wait_for` ends when the tab leaves the site.
- **Always allow on a card writes `host (from a card)`** into **Other hosts agents may open**: such a host opens without asking but is still refused when it leads to a private network address; `status` lists it without the mark. Hosts typed there by hand are unchanged.
- **The person wins on the whole tab**: while the person typed in it in the last 3 s, an agent's `click`, `type` and `press` are refused on any field, checked again right before each focus and key.
- **`open` on a shared tab refuses `width`, `height` and `localStorage`** with a message saying the tab keeps the person's size and storage.
- **A call dropped halfway releases its keys and mouse button**, and a page dropped while being made closes its window.
- **An agent's `list_tabs` never ends its own share**; it only reads the share of the site the tab shows.
- **The access card cuts a long site from the left**, keeping its registrable end.
- **Page words quoted in an error are marked untrusted**: the core's marked spans are kept and the rest of the error is defused.
- **An agent's page bypasses service workers** (`Network.setBypassServiceWorker`, page and frames): a worker the person's browsing installed for the site answered the agent's requests, documents included, unseen by the guard. The person's tabs are unchanged.
- **An agent's page on a public site reaches neither this computer nor the local network by WebSocket**, nor through a name that resolves to them: the browser's own Local Network Access refuses it in every frame and worker (measured on Chrome and Edge 159, now pinned by a real-engine test). Not covered: a page that is itself on a local address, and a window's first load.
- **A `browser:` link with `\` in its address is refused**, so its chip names the host it opens.
- **No site mark beside an address still loading.** While an address opened from the bar loads over another page, the bar no longer shows it beside the old page's "Secure": the mark comes back when the load ends or is stopped, for the page then on screen. A plain Reload keeps its mark, and so does what the person is typing.
- **No site mark beside a link's address waiting in the bar.** An address a URL check's thumbnail or a `?open=` link puts in the bar, waiting for Enter, no longer sits beside the "Secure" of the page on screen; the mark comes back once the bar shows the page's address again, or when the person types. A link to the page's own address keeps it.
- **A reload of Papote's window just after Enter keeps the address asked for.** The view keeps the person's last open (tab, address, time) for a few seconds; a view that starts before the engine began that load shows it, and follows the tab's load only when it is that same address (then its redirects). A load the page starts itself is still never followed, and after about 5 s at rest the bar shows the page again. No address with a user name or password is kept.
- **The menu no longer stands alone on the toolbar's second line.** In a narrow window (about 480 px, 400 px with no site mark), the address bar, the share chip and the ⋮ menu stay together: on the first line with the buttons, or on the second line, which they fill. On an older Papote, the bar keeps its own width with the menu beside it.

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
