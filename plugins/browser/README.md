# Browser

Lets each conversation's agent drive its own headless browser page, with eighteen browser tools: it can save a screenshot into the workspace (`saveTo`) and record the page as a WebM video (`record_start`, `record_stop`), to illustrate a problem. A screenshot can also outline elements (`highlight`: up to 10 selectors, each with an optional label) so a display issue shows exactly where it is; the outlines are drawn for the shot only and removed right after. It also adds a Browser tab, where you use several tabs of your own with an address bar, share a tab with an agent, and watch the agents' pages, `browser:` links, and a **URL check** panel for the Dashboard, which checks one address every few minutes while shown.

## Telling sites an agent browses

By default (setting **Tell sites when an agent browses**, `tellSites`), the page loads an agent makes carry the request header `Papote-Agent: 1`, so a site can tell an agent's visit from a person's. It goes on main-frame document loads only, never on images, scripts, `fetch`/XHR or frames (a custom header there could trigger CORS preflights), and the User-Agent is never changed. On an agent's own page, every main-frame navigation carries it. On a tab you shared with an agent, only the navigations the agent's own `open`, `click`, `type`, `press` or `navigate` causes: those that start while the call runs or within 1.5 s after it (one you make in that window is marked too). Your own tabs, and the Dashboard's URL check, never send it. It is a disclosure, not a way around bot checks: it does not avoid CAPTCHAs.

## API for the Browser tab's views

The views call the backend with `plugin.call`; the view must be marked `actsForPerson`. Polling is the way to follow state (no push events): call `page.tabs` every second or so, and after each action (every answer below that lists tabs is a fresh `page.tabs`).

| Call | Params | Answer |
| --- | --- | --- |
| `page.tabs` | none | `BrowserTabs` `{ tabs: BrowserTab[], active: "t3" \| null }` |
| `page.tab_new` | `{ url? }` (http, https or `about:blank`; a bare host gets a scheme) | `BrowserTab` (the new tab, now active) |
| `page.tab_close` | `{ tab }` | `BrowserTabs` |
| `page.tab_activate` | `{ tab }` | `BrowserTabs` |
| `page.tab_duplicate` | `{ tab }` | `BrowserTab` (new, behind the original, active) |
| `page.share` | `{ tab, conversation, level: "read" \| "control", duration?: "turn" \| "untilStopped" }` | `BrowserTabs`; refused when the tab is not on an http(s) page or another conversation controls it |
| `page.unshare` | `{ tab, conversation? }` (every share of the tab when left out) | `BrowserTabs`; also drops the site permission, so the agent asks again |
| `page.open`, `page.navigate`, `page.history`, `page.status` | as before, plus optional `tab` (`"t3"`); none: the active tab | as before |
| `page.agents` | none | as before |
| `page.conversations` | none | `{ conversations: [{ id, title }] }`: the workspace's open conversations (ended ones left out), last active first, to share a tab with; needs `capability:conversations.read` |

`BrowserTab` (`bindings/BrowserTab.ts`): `id` (`"t3"` for a person's tab, the conversation id for an agent's page), `page` (what a stream names: `{ tab: 3 }` or `{ conversation: "c_…" }`), `owner` (`"person"` or `{ conversation }`), `url`, `title` (page content), `favicon` (an address, or `null`), `loading`, `active`, `closed`, `shares` (`BrowserTabShare[]`: `conversation`, `level`, `site`, `duration`; person tabs only) and `access` (`null` for the person's list). Order: the person's tabs, then the agents' pages.

Streams (`ui-browser`): `page` is `"person"` (the active tab), `{ tab: 3 }` or `{ conversation: "c_…" }`. The person's keys and text over a stream mark them as typing: an agent acting on the same field then fails with "the person wins" and retries.

Each workspace has its own tabs: every call above lists and acts on the tabs of the view's workspace, with its own order and active tab, and another workspace's tab is answered as one that is not there. The browser profile is shared by every workspace. At most 20 tabs are open at once, counting every workspace's; `page.tab_new` and `page.tab_duplicate` are refused past that. Deleting a workspace closes its tabs.

When a conversation ends, its shares end and its page becomes a tab of the person's in that conversation's workspace (behind the active one); a conversation of no workspace's page closes.

## Agent tools of tabs

`list_tabs`, `request_access { tab, level, reason }` (a card: **Allow once**, **Allow on `<site>` until restart**, **Deny**) and `release { tab? }`; `status`, `open`, `read`, `logs`, `wait_for`, `click`, `type`, `press`, `wheel`, `screenshot`, `audit` and `layout` take an optional `tab`. A tab is shared with, or asked for by, conversations of its own workspace only. `layout { selector? }` is a heuristic check for display defects (the page wider than the window, images and icons that did not load, text cut off, a control covered or outside the window, content spilling out, overlaps, near-misses in alignment): it answers the kinds found worst first, each with a count and up to five examples, and never replaces a look at a screenshot.
