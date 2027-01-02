# Browser plugin redesign

Proposal of 2026-12-24. The tab strip, sharing a tab and the control card are built since; what the code does is kept on the [[WIP]] page's Browser entry, and the rules built differently from this proposal are dated below. Before it, the Browser tab showed one page of the person (address bar, Back, Forward, Reload) and a Page picker to watch an agent's headless page read-only, with Take over and Release.

The redesign draws a Chrome window **inside** Papote's Browser tab. Two tab levels exist and must not be confused: Papote's own tabs (Chat, Git, Browser…, the thin header at the top of every mockup) and the browser's tabs (the rounded tabs under it, which belong to the plugin's view). Because Papote's `ui-tabs` cannot draw favicons, a spinner, an agent badge or overflow, the plugin view draws its own tab strip.

## Decisions (the person, 2026-12-24)

- **The agent drives the same tab the person sees**, not a copy.
- **Control is shared**: while an agent has control, the person can still click, type and scroll. There is no lockout and no "Take back control". The tab shows who can control it, with Stop sharing and Revoke, and the agent's cursor and actions live next to the person's own.
- **Shared profile**: agents' pages keep using the person's signed-in profile, as today.
- **Permission lasts for a session, per site**: "Allow on <site> until restart" lasts until Papote restarts and covers only the site of the granted page. If the agent navigates to another site, it asks again.
- **The person wins a conflict**: if the person types in a field the agent is acting on, the agent's action on that field pauses, the agent is told, and it retries afterwards. **Built 2027-01-02** wider: see Conflicts below.
- **One controller at a time**: several agents may read a tab, but only one controls it. Another agent asking for control waits until the first finishes or the person decides.
- **Agents' pages are always tabs**, each with a robot badge.
- **When a conversation ends**, the agent's tab stays open as a normal tab for the person, and the agent's access is revoked. Since 2027-01-02 it becomes a tab of the conversation's workspace (below).

## Decisions (the person, 2027-01-02)

- **Each workspace has its own tabs.** The person's tabs, their order and the active tab belong to the workspace they were opened in; before, they were one list for all of Papote. The engine and the browser profile (cookies, sign-ins) stay shared by every workspace.
- **The workspace is never a parameter.** It comes from the runner a call goes through, or, for a stream, from the workspace the server allowed it for. Another workspace's tab is answered exactly as one that does not exist, in requests and in streams.
- **Agents stay in their workspace**: they list, are lent or ask for only the tabs of their own conversation's workspace.
- **The cap stays engine-wide**: at most 20 tabs, every workspace's counted, to bound the one engine's memory. Tab numbers stay unique across the engine and are never reused.

## 1. Chrome-like window

Rounded tabs with favicon, title and ×, a "+" button, the active tab merged into the toolbar: Back, Forward, Reload or Stop, the address bar with a site-security icon (Local, Secure, Not secure), a bookmark star and a menu. The Page picker goes away: agents' pages become tabs.

```mockup-html
<meta name="mockup-size" content="1000x520">
<style>
:root{--bg:#fff;--fg:#202124;--chrome:#dee1e6;--line:#c4c7cc;--acc:#1a73e8;--soft:#e8eaed}
@media(prefers-color-scheme:dark){:root{--bg:#202124;--fg:#e8eaed;--chrome:#35363a;--line:#5f6368;--acc:#8ab4f8;--soft:#3c4043}}
body{margin:0;background:var(--bg);color:var(--fg);font:13px system-ui,sans-serif}
.ph{display:flex;gap:16px;align-items:center;height:30px;padding:0 12px;border-bottom:2px solid var(--line);font-size:12px;opacity:.7}
.ph b{border-bottom:2px solid var(--acc);padding:6px 0}.hint{margin-left:auto;font-size:10px}
.ch{background:var(--chrome);padding:6px 8px 0}.strip{display:flex;align-items:flex-end;gap:1px}
.tab{position:relative;display:flex;align-items:center;gap:6px;height:32px;padding:0 8px 0 10px;border-radius:9px 9px 0 0;flex:0 1 180px;min-width:0;font-size:12px}
.t{flex:1;overflow:hidden;white-space:nowrap;text-overflow:ellipsis}.on{background:var(--bg)}
.fav{width:14px;height:14px;border-radius:3px;font-size:9px;color:#fff;display:grid;place-items:center;flex:none}
.x{width:16px;height:16px;border-radius:50%;display:grid;place-items:center;font-size:13px;flex:none;opacity:.7}
.plus{width:28px;height:28px;border-radius:50%;display:grid;place-items:center;font-size:18px;align-self:center;margin-left:4px}
.bar{display:flex;align-items:center;gap:6px;padding:6px 8px;background:var(--bg);border-bottom:1px solid var(--line)}
.ib{width:28px;height:28px;border-radius:50%;display:grid;place-items:center;font-size:15px}.dis{opacity:.35}
.addr{flex:1;display:flex;align-items:center;gap:8px;height:30px;border-radius:15px;background:var(--soft);padding:0 12px}
.sec{color:#188038;font-size:12px}.page{padding:28px 32px}
.card{display:inline-block;width:260px;margin:0 12px 12px 0;padding:14px;border:1px solid var(--line);border-radius:10px;vertical-align:top}
.ok{color:#188038;font-weight:600}
</style>
<div class="ph"><span>Chat</span><span>Git</span><b>Browser</b><span>Runner</span><span class="hint">Papote's own tabs: not the browser's tabs</span></div>
<div class="ch"><div class="strip">
<div class="tab"><span class="fav" style="background:#7c4dff">P</span><span class="t">Papote docs</span><span class="x">×</span></div>
<div class="tab on"><span class="fav" style="background:#1a73e8">D</span><span class="t">localhost:5173 · Dashboard</span><span class="x">×</span></div>
<div class="tab"><span class="fav" style="background:#e65100">R</span><span class="t">docs.rs · tokio</span><span class="x">×</span></div>
<div class="plus">+</div></div></div>
<div class="bar"><span class="ib">←</span><span class="ib dis">→</span><span class="ib">↻</span>
<div class="addr"><span class="sec">🔒 Local</span><span>localhost:5173/dashboard</span></div><span class="ib">☆</span><span class="ib">⋮</span></div>
<div class="page"><h2 style="margin:0 0 16px">Dashboard</h2>
<div class="card"><b>URL check</b><br><span class="ok">Up · 200 · 84 ms</span></div><div class="card"><b>Runs</b><br>3 running, 1 failed</div><div class="card"><b>Git</b><br>dev, 4 changes</div></div>
```

[1 Chrome-like window](mockup:browser/redesign/1%20Chrome-like%20window)

## 2. Tab management

Tabs shrink to favicon only, then the strip scrolls (‹ ›), and ⌄ searches all tabs. A loading tab shows a spinner in place of its favicon. A tab an agent uses shows a "Claude" badge, and its hover card names the agent and conversation. The right-click menu: Reload, Duplicate, Pin, Share with an agent…, Stop sharing, Close, Close other tabs, Close tabs to the right.

[2a Tab management (many tabs, menu)](mockup:browser/redesign/2a%20Tab%20management%20%28many%20tabs%2C%20menu%29)

[2b New tab page](mockup:browser/redesign/2b%20New%20tab%20page)

The new-tab page has a search or address box and recent sites. Agents' pages are not listed there: they are always open as tabs with a robot badge.

## 3. Share a tab with an agent

From the tab menu or the toolbar menu, a modal asks for the conversation, the access and the duration. The agent then works in this same tab. A shared tab shows an eye badge, a toolbar chip and a banner with Allow control (upgrade) and Stop sharing.

[3a Share dialog](mockup:browser/redesign/3a%20Share%20dialog)

[3b Shared tab (banner and badge)](mockup:browser/redesign/3b%20Shared%20tab%20%28banner%20and%20badge%29)

## 4. An agent asks for control

When an agent calls a browser tool on a page it has no right to, the person gets a card in the conversation. Once allowed, the tab shows a bar "<agent> can control this page" with Open conversation, Stop sharing and Revoke. The agent's cursor and caret appear next to the person's own, with a live list of its steps. Nothing is locked.

[4a Control request card](mockup:browser/redesign/4a%20Control%20request%20card)

[4b Tab under agent control](mockup:browser/redesign/4b%20Tab%20under%20agent%20control)

## Proposed behaviour

**Tab model.** The view holds several tabs, each a page of the person's browser profile with its own history, title, favicon and loading state. A tab has an owner state: *own*, *shared read-only*, *shared with control*, or *opened by an agent* (robot badge, always shown as a tab). Pinned tabs sit first and show only the icon. This replaces today's Page picker. When the conversation of an agent that opened a tab ends, the tab stays open as a normal tab (badge removed) and the agent's access is revoked.

**Built 2027-01-02: tabs per workspace.** The engine keeps, for each workspace, its tabs in order and its active one, and the workspace of each open tab ([tabs.rs](file:crates/papote-browser/src/tabs.rs)). Every engine call names the workspace it is for: the host takes it from the runner's workspace (`BrowserAccess::workspace` in [requests_browser.rs](file:crates/papote-plugin-host/src/requests_browser.rs)), the server from the workspace a stream was allowed in (`watch_for` in [screencast_methods.rs](file:crates/papote-server/src/screencast_methods.rs)). So the view lists, opens, closes, activates and duplicates its workspace's tabs only, and the person's page is that workspace's active tab.

| Case | What happens |
|---|---|
| A tab of another workspace named in a request or a stream | Refused as a tab that is not there: "there is no tab t*n*: it was closed, or never opened" (`no_tab` in [tabs.rs](file:crates/papote-core/src/plugin/browser/tabs.rs)). Closing or Stop sharing it changes nothing |
| An agent names a person's tab | Reached or asked for (`request_access`) only when its conversation is of the runner's workspace, else the same refusal (`agents_tab` in [requests_browser_home.rs](file:crates/papote-plugin-host/src/requests_browser_home.rs)) |
| A conversation ends with its page open | The page becomes a tab of the conversation's workspace, behind its active tab; it is closed when the conversation has no workspace or the engine has 20 tabs ([pages_tabs.rs](file:crates/papote-browser/src/pages_tabs.rs), [lifecycle.rs](file:crates/papote-core/src/engine/lifecycle.rs)) |
| A workspace is deleted | Its tabs close and their shares end ([workspaces.rs](file:crates/papote-core/src/engine/workspaces.rs)) |
| A 21st tab, whatever the workspace | Refused: "the browser has 20 tabs open, counting every workspace's: close one here or in another workspace's Browser tab first" (`MAX_TABS`) |
| A new tab's number | The engine's next number, never reused, whatever the workspace |

**Sharing model.**
- Access: *Read only* (page text, accessibility tree, screenshots, logs) or *Control* (adds click, type, press, wheel, navigate). Both act on the person's own tab.
- Readers and controllers: several agents may read one tab; only one controls it at a time.
- Duration: *This turn* or *Until I stop sharing*. A turn share ends with the agent's turn; a share also ends with its conversation.
- Revocation: Stop sharing in the banner, the tab menu or the toolbar chip; Revoke on a control grant also drops the stored session permission for the site; closing the tab ends the share. Upgrading read to control is always the person's action.

**Control-request flow.** An agent calls a browser tool on a page. Papote checks, in order: a live share that covers the call; a session grant for that site; else it shows the card. States: *Pending* (the agent waits, the tab pulses; also while another agent controls the tab, until it finishes or the person decides), *Allowed once* (this call), *Allowed on <site> until restart* (every call on that site until Papote restarts), *Denied* (the agent gets a refusal it can read), *Revoked* (the running call stops, the agent is told). If the agent navigates to another site, the grant does not carry over and the card appears again. While control lasts, the person is never locked out; the agent's cursor and current step are shown, and the page content stays marked untrusted for the agent.

**Conflicts.** The person wins. When the person types in a field the agent is acting on, the agent's action on that field pauses, the agent is told, and it retries afterwards.

**Built 2027-01-02**, on the whole tab rather than one field: for 3 s after the person typed in the page, an agent's `click`, `type` and `press` fail on any field (moving the focus would take the person's next keys), with a message saying why, and the agent may try again; it is checked again right before each focus, key and text ([typing.rs](file:crates/papote-browser/src/typing.rs)). Stop sharing, the tab list, back, forward and reload answer within about a second while an agent's call runs, and the agent's call then fails saying its access ended ([[Plugin system › Runtime]]); lowering a share to read stops a control call under way. A shared tab answers the agent for the shared site only: an answer from a tab that left it is dropped. `open` on a shared tab refuses a window size and `localStorage`: the tab keeps the person's.

## Open questions

None left from the first review. New ones will be added here as the design is built.
