# Core slot handlers

Specifies the core slots whose handlers the core calls: `shell.link` (what a link handler returns), `shell.search`, `shell.menu` and commands, and `conversation.workingFolder` (the methods its filler answers). For plugin authors who own a link scheme, supply palette results or give conversations their own folder. Slots are listed in [[Plugin manifest]]; the wire is JSON-RPC over stdio ([[Plugin runtime]]).

## How a handler is called
- `shell.link`: `handler` is **one method name** (`"resolveLink"`).
- `conversation.workingFolder`: `handler` is a **prefix**; the core calls `<handler>.create`, `<handler>.resolve`, … (one manifest field).
- Params and results are JSON objects. A whole-call failure is a JSON-RPC error; per-item errors below are results. Notifications go plugin → core, no reply.
- Handlers run under the host's handler timeout (15 s).

## `shell.link`

### Resolving, batched
The shell asks `link.resolve` (shell → server) `{ workspace, links, conversation? }` and gets `{ results }`, **one per link, in the order asked**. At most **200** links a call (`-32602` beyond: the shell splits); an unknown workspace is `-32001`. A link that does not resolve is a result with `error`, never an error of the call.

The core groups the links by owner and calls each owner's `handler` **once** (once per handler, when an owner opening several schemes names several), all owners at once:

```json
{ "workspace": "dev", "links": ["wiki:Runner#restarts", "wiki:Backlinks"] }
```
```json
{ "results": [
    { "route": "/w/dev/wiki/Runner", "target": { "heading": "restarts" }, "title": "Runner › restarts", "icon": "book" },
    { "error": "not-found", "message": "No page called Backlinks." }
] }
```

- `links` are as written, scheme included; `workspace` is the slug, so the plugin can build the route.
- **Owner:** for each scheme, the **first plugin added** to the workspace whose manifest opens it (two claimants are not refused at add yet).

| Field | Meaning |
|---|---|
| `route` | Address **under the plugin's own tab**: `/w/<ws>/<tab>/…`, query hints such as `line` included ([[URL format]]). Must be `/w/<ws>/<tab>` followed by the end, `/`, `?` or `#`, `<tab>` being one of the owner's own `shell.tab` ids (lowercase), with no control character, no `\` and no `.` or `..` segment. Segments are judged percent-decoded, as the browser reads them: `%2e%2e` (any case) is a `..` segment, and a segment that decodes to holding `/`, `\` or a control character (`%2f`, `%5C`, `%00`) is refused too (`papote-core/src/plugin/link_route.rs` `check_route`). |
| `target` | Optional, what to ring after navigating: exactly one of `{ "selector": "<css>" }`, `{ "lines": "<from>[-<to>]" }` (1-based, `from` ≤ `to`) or `{ "heading": "<anchor>" }`. |
| `title` | Text of the link chip. Not blank; cut at 200 characters. |
| `icon` | Optional. A Lucide name only (a result is data); otherwise the shell uses the scheme owner's `icon`. See [[Plugin manifest]]. |
| `error` | Replaces the four above, with an optional `message` (cut at 500 characters). |

**What the core checks in an answer** (a result is data): `results` must have exactly one entry per link, else every link of that batch is `unavailable` (likewise when the call fails or times out, `message` saying why). An entry that breaks a rule becomes `unavailable` with `"<plugin> answered a link Papote cannot open: <why>"`.

**Error codes:** `not-found` (gone), `forbidden` (exists, not openable), `invalid` (malformed for this scheme), `unavailable` (cannot tell, e.g. source offline). An unknown code reads as `unavailable`. The core adds `no-owner` (below).

**Result shapes** (`bindings/LinkResult.ts`): resolved `{ plugin, route, target?, title, icon? }`, or failed `{ error, message?, plugin?, scheme?, offeredBy }`. `plugin` names the owner, so the shell can drop its cache entries when that plugin is removed or sends `link.changed`.

**Not routed by the core:** a link with no scheme, a malformed scheme, a link over 2048 bytes or with a control character, and the core's own `conversation:` and `show:` are `invalid` without asking anyone. The core resolves no scheme itself: without Files added, a `file:` link is `no-owner` like any other.

### The working folder as `base`
When `link.resolve`'s `conversation` works in a folder of its own in that workspace, each owner's call carries `base`: the folder's saved `path`, relative to the workspace folder, `/`-separated. It is absent otherwise (`PluginGateway::resolve_links_of`, `crates/papote-core/src/plugin/links.rs`).

### Cache and change
- The shell caches resolved links and errors **for the session**, keyed by workspace and link text. It drops every entry on each reconnect (the connection may have missed a `link.changed`, and a link that failed while the socket was down must not stay failed); the chips on screen ask again. Entries of the text on screen stay; of the others, only the last 1,000 let go are kept, and a link still waiting for its answer is kept until it comes.
- `linksChanged` (plugin → core) `{ schemes?, links? }` is relayed as the server notification **`link.changed`** `{ workspace, plugin, schemes?, links? }` to the connections watching `workspace/<slug>/plugins`, like `plugin.event`: not a patch, no `seq`, lost with nobody watching.
  - The core keeps only the plugin's **own** schemes and the links of them; an event left naming nothing it asked for, or from a plugin that opens no scheme, is dropped and logged.
  - More than 200 `links` widen to their schemes. **Neither list** means every entry of the plugin; **both** mean both.
  - The core does not throttle it: the owner keeps its pace (Files: at most once every 2 s).
- The shell drops entries as the core relays them (`links`, `schemes`, or every entry of the plugin), and also the `no-owner` entries of those links or schemes. When a plugin leaves the workspace its entries go; when one is added every `no-owner` entry goes (it may open the scheme). A dropped link on screen is asked again. An answer for a link dropped while asked is ignored.
- A call that fails, or answers a different number of results, makes its links `unavailable` with the reason.

### No owner
`no-owner` carries `scheme` and `offeredBy`: the plugins **found but not added** whose manifest opens the scheme (`{ id, name }`). The chip is dashed grey; its tooltip reads "Add <plugin> to open <scheme>: links." (else "No plugin handles <scheme>: links."), and a click opens that plugin's store page when exactly one offers it, else the Marketplace searching the scheme.

### Reserved schemes
The core owns `conversation:` and `show:` (and `papote:`, the shell's links to a workspace's pages); the add check refuses a plugin declaring them. `show:` is read by the shell alone, with no `link.resolve` and no owner (built 2026-12-10: [[Show links]]). It also refuses `javascript:`, `vbscript:`, `data:` and `blob:`: a browser runs or embeds what they carry, and the shell never draws them as links ([The shell's side](#the-shells-side)). Any other scheme has one owner; a second claimant is a conflict at add time ([[Plugin runtime]]).

### The shell's side
Code: `shell/src/state/{linkText,linkCache,links}.ts`, `shell/src/ui/links/`, `ui-link` in `shell/src/ui/lib/Link.tsx`.
- **Where links are found:** in the text of conversation messages (the person's and the agent's), a question card's question and a plugin card's fallback text, and a view's `ui-link` `href`. Messages are plain text, so the shell reads two forms: `[[<link>]]` / `[[<link>|<label>]]` ([[Plugin anatomy]]) and Markdown's `[<label>](<link>)`.
- **What stays text:** a link is `<scheme>:<rest>`; `http:`, `https:`, `mailto:`, the core's own `conversation:`, a `show:` link that breaks its rules, and the four a browser runs or reads inline (`javascript:`, `vbscript:`, `data:`, `blob:`) stay text, in every form (`[[…]]`, `[label](…)`, reference), as does a link in backticks, one over 2048 characters or with a control character, and a bare `file:x` with no brackets. At most 200 links per text. A valid `show:` link is a chip that the shell opens itself, never asked of an owner (`chipLink` in `linkText.ts`, [[Show links#The link]]).
- **When:** a message's links are asked once it has settled; the block text streams into stays plain text until then.
- **Batches:** every link asked in the same tick goes in **one** `link.resolve` per workspace and conversation, split at 200, with `conversation` set. A conversation outside any workspace resolves nothing: its links show as waiting chips with the tooltip "Opens in a workspace".
- **The chip:** resolved, an in-app link with the owner's `icon` (`link` when absent) and `title`; a label written in the link wins over `title`, which then goes in the tooltip; a view's `ui-link` shows its own children. Waiting, `no-owner` and errors: a dashed grey chip with the scheme in small capitals and the label or the link as written.
- **Click, resolved:** navigates to `route` keeping the open conversation (`?c`). `{ lines }` is left to the owner's view, which reads it from its route (Files: `?line=`); `{ selector }` and `{ heading }` (an element of that `id`) are found in `#work-area` once drawn (up to 3 s) and ringed for 2.4 s (`data-link-ring`, an accent outline; no animation under reduced motion). A modified click is the browser's.
- **Click, other errors:** opens the owner's first tab at its root (when it has one here) and shows a toast signed by the plugin carrying `message` (the shell's words when absent); the tooltip carries `message` too.

### The `file:` link
Files fills `shell.link` for `file:` ([[Files plugin]]). The batch protocol above is unchanged; what Files adds:

| Part | Rule |
|---|---|
| **Syntax** | `file:<path>[#<from>[-<to>]]`, also `#L12`. `<path>` is `/`-separated and relative to the root of the conversation that wrote the link; `\` is read as `/`; `%XX` escapes are decoded; a leading `/`, a drive letter or a path leaving the root by `..` is `forbidden` |
| **The root** | `base` (above): the route reads `<base>/<path>`, so a link an agent wrote in its worktree opens the worktree's file |
| **Route** | `/w/<ws>/files/<path>` with each segment percent-encoded, and `?line=<from>[-<to>]` for the fragment. A line range past the end of the file still resolves; the editor clamps and says so |
| **Target** | `{ "lines": "16-17" }`, so the editor rings them |
| **Title** | The file name, with the lines (`restart.rs:16-17`); a folder ends in `/` |
| **Icon** | A Lucide name by file type (`file-code`, `file-text`, `image`…), `folder` for a folder |
| **Errors** | `not-found` (the file is gone), `forbidden` (outside the grant), `invalid` (malformed), `unavailable` (the workspace folder is missing) |
| **Resolves** | Excluded and `.gitignore`d files (readable when named) and binary files; a folder opens the Explorer with it revealed; the canonical letter case of the real file, on a case-insensitive system |
| **Cost** | One `stat` per link; no file is read |

After a file is created, renamed or moved, Files sends `linksChanged { "schemes": ["file"] }`, at most once every 2 s; a held one goes out with the next message (no timers). Files' resolver does not apply `base` yet.

## `shell.search`
The Ctrl K palette is the shell's; a plugin that fills `shell.search` ([[Plugin manifest]]) supplies results below the commands. Files is the first provider: file names, then two text-search rows ([[Files plugin]]). A provider may return actions as well as targets. The shell stays generic: it draws and runs, and knows nothing of find bars or panes.

**Request**, the method named by `handler`, one call per provider per query. The shell calls it through `plugin.search` `{ workspace, query, seq, limit, context, locale? }` (`limit` 1–50, default 8; `locale` from `navigator.language`, only when the shell sent one):
```json
{ "workspace": "dev", "query": "rest", "seq": 7, "limit": 8,
  "context": { "route": "/w/dev/files/server/src/runner/restart.rs" } }
```
`seq` rises with each query; `limit` is the shell's cap per provider; `context.route` is the address the palette opened over, so Files can tell whether a file is open.

**Answer:**
```json
{ "seq": 7, "results": [
  { "id": "f1", "group": "Files", "title": "restart.rs", "detail": "server/src/runner", "icon": "file-code",
    "target": "file:server/src/runner/restart.rs", "score": 0.92 },
  { "id": "find", "group": "Search", "title": "Find \"rest\" in restart.rs", "icon": "search",
    "action": { "route": "/w/dev/files/server/src/runner/restart.rs?find=rest" },
    "secondary": true, "shortcut": "Alt+Enter" },
  { "id": "all", "group": "Search", "title": "Search \"rest\" in all files", "icon": "search",
    "action": { "route": "/w/dev/files?search=rest" }, "secondary": true } ],
  "more": 0 }
```

| Field | Meaning |
|---|---|
| `id`, `title` | Required, unique in the answer (a repeated `id` is dropped); `title` is cut at 200 characters |
| `group` | The group heading; default the provider's `title`. Groups appear in order of first result |
| `detail` | Plain text under the title, cut at 300 characters |
| `icon` | A Lucide name |
| `target` | A link string; the shell resolves it through `link.resolve` and navigates to its route |
| `action` | `{ "route": "<in-app route>" }` (checked as a status link is, [[URL format]]) **or** `{ "command": "<command id of the provider>", "args": {…} }`. Exactly one of `target` and `action` |
| `score` | Orders results inside a group, higher first, ties as answered; the shell never compares scores across providers |
| `secondary` | Never the palette's default. The default is the first result that is not `secondary`, commands included |
| `shortcut` | A key, read as a canonical key, that runs this result from anywhere in the palette |
| `more` | How many results the provider left out |

- **Actions are routes with hints.** "Find in the open file" navigates to the file's own address with `?find=<query>`, and "Search in all files" to `/w/dev/files?search=<query>`: the Files view reads the hint from its context and opens the find bar or the Search pane. This works when the Files tab is not open yet, which a `notice` would not ([[Remote rendering]]).
- **Late data:** the provider may push the notification `search.update` `{ seq, id, detail }` (through the plugin's events, like `status.changed`); the shell applies it only if `seq` is the latest, and it replaces a detail.
- **Concurrency:** the shell asks all providers at once, **120 ms** after the typing pauses; an answer for an older `seq`, a failed call or a malformed answer is dropped (a console warning names the provider, without its data). A provider that has not answered in **1.5 s** shows nothing and its late answer is added **below** what is on screen, never reordering the row under the selection. What the last query showed stays until the new answers come.
- **Order in the palette:** the commands matching the query first (titles that start with it, then titles holding it, then those matching only by owner or id; an empty query lists every command), then each provider's groups, providers in plugin order, groups in the order of their first result. A Search row is never the default.
- **Limits:** at most **50** results in all. An empty query asks no provider.
- **Running a result:** a command runs as a key would, with `context: { route }` of the address the palette opened over; a `target` goes through `link.resolve` then to its route; an `action.route` is checked as a status link and followed; an `action.command` runs that command of the provider's own plugin with `context: { route, args }`. A failure is a toast signed by the plugin.
- **The palette:** a modal dialog dropping from the top (a sheet on a phone), a combobox over a listbox; the top bar has its opener (`[data-action="open-palette"]`). Code: `shell/src/keys/{paletteSearch,searchResults,commandMatch}.ts`, `shell/src/state/palette.ts`, `shell/src/ui/keys/Palette.tsx`.

## Commands, menu items and search through the core
Code: `crates/papote-core/src/plugin/{slot_route,gateway_slots}.rs`, server `plugin_rpc.rs`, `plugin_methods.rs` (methods in [[Backend design]]). The shell runs these through `plugin.runCommand`, `plugin.runMenuItem` and `plugin.search`, so the core can check what a handler answers. `plugin.call` stays, and still accepts command, menu and search handlers.

- **Handlers get** `{ workspace, command, context }` (a command), `{ workspace, place, context, item }` (a menu item) and the search params above. A missing `context` is `{}`. A menu item that names a `command` runs through `runCommand`.
- **A menu item's `handler`** answers `{}` or `{ error, message }`; a failure is a toast signed by the plugin.
- **A dynamic `submenu`** method is called with `{ workspace, place, context }` through `plugin.call` and answers `{ items: [ { title, icon?, handler, args?, danger? } ] }`; it is asked each time the submenu opens. Its sub-items also run through `plugin.call` and cannot answer a route.
- **`shell.viewer`** has no method: its `view` is hosted by `ui-slot` and receives the context in `init`. What a viewer reads, it reads with its own grants. Fields: [[Plugin manifest]].

### A `route` answer
A command or menu-item handler may answer `route: { tab, path?: string[], query?: { <key>: string } }`; the result is `PluginRunResult` `{ value, route? }` and the core turns the route into `/w/<ws>/<tab>/<segments>?<query>` (`encodeURIComponent`, keys sorted).
- `tab` is required and is exactly one of the plugin's own `shell.tab` ids (the core cannot evaluate `when`).
- `path`: at most 64 segments, each 1 to 1,024 characters, not `.` or `..`, no control or bidi character; a `/` inside a segment is encoded.
- `query`: at most 20 keys, each `[A-Za-z0-9_.-]{1,64}` and not `c`, `pane`, `rpane`, `plugin`, `palette`, `preview`, `ws` or `q` (`RESERVED` in `crates/papote-core/src/plugin/slot_route.rs`, `SHELL_PARAMS` in `shell/src/state/pluginAddress.ts`); values are strings of at most 2,048 characters with no control or bidi character.
- An unknown key, a route that is not an object, or a string route is refused.

A bad route is `-32005` with reason `protocol` and the message "<plugin> answered a route Papote cannot open: <why>"; the handler has already run. Refused before any call: `-32001` and `-32005` `unavailable` as for `plugin.call`; `-32602` for a command with a `link`, a menu item with a `command` or `submenu`, a `limit` outside 1–50 or a malformed `locale`.

### The shell follows it
Code: `shell/src/state/shellMenu.ts`, `shell/src/state/pluginAddress.ts`. A returned route is checked with `statusLinkRoute`, then followed, keeping the shell's own parameters (`c`, `pane`, `rpane`, `palette`, `preview`, `ws`, `q`) from the current address unless the route sets them (`keepShellParams`), as a view's `navigate` does; the plugin's own query keys are not carried over. A link chip keeps only `c`. A palette `action.command` runs with `context: { route, args }`.

## `slot.call`: a plugin's own slots
Not a core slot but the core's handler for **plugins'** slots (`crates/papote-core/src/plugin/{offer,slot_call,slot_plan}.rs`, `crates/papote-plugin-host/src/slot_calls.rs`). The owner of a `data` slot it declared in `offer` sends `slot.call` `{ slot, args, live? }`; the core calls each contributor's `handler` with `{ workspace, slot, args }` and checks what comes back against the offer: `args` and each chain step must carry the offer's `context` fields with their types; a result is at most 1 MiB, an answer 3 MiB; the whole call ends within 10 s. Only the owner may call (the slot id's prefix is the caller's id); the owner's own entries are never called. The rules and the answer's shape: [[Plugin runtime]]. **No shell method reaches it**: Files' editor asks Files' backend (`<source>.extend`, `<source>.live`, [[Code editor widget]]), which calls `slot.call`.

## `conversation.workingFolder`
Code: `crates/papote-core/src/plugin/working_folder.rs`, `crates/papote-core/src/engine/working_folder.rs`.

### The life of a working folder
```mermaid
stateDiagram-v2
    [*] --> Creating: first turn of a conversation that chose its own folder
    Creating --> InUse: create ok
    Creating --> Failed: create fails
    Failed --> Creating: Retry
    Failed --> Workspace: Work in the workspace folder
    InUse --> InUse: reopen after a restart (resolve)
    InUse --> Failed: resolve says gone
    Workspace --> [*]
```

### Chosen at start
- `conversation.create` takes `ownWorkingFolder`; the conversation keeps it as `own_working_folder`. It is `false` without a filler.
- The filler **creates the folder when the first turn is driven**, so the title the first message gave is known. Without a filler, or without the choice, the conversation works in the **workspace folder** ([[Conversations and agents]]).
- Chosen once. The core saves `{ plugin, path, label }` (`Conversation::working_folder`) with the conversation, so the folder stays its root if the filler is later switched off.

### Methods
Called by the core on the filler; both take `conversation` (id).

| Method | Params | Result |
|---|---|---|
| `create` | `{ conversation, title, workspaceFolder }` (absolute) | `{ path, label, details? }`. `path` **relative to the workspace folder**, `/`-separated (`.papote/work/fix-runner-restart`); absolute or `..` refused. Every segment is checked, not only the first: a `:` anywhere (a drive, `a/C:x`, or an NTFS stream), any of `<` `>` `"` `|` `?` `*`, a trailing `.` or space, and a Windows device name (`CON`, `nul.txt`, `COM1`, `LPT¹`, `CONIN$`…) refuse the path, whatever the OS, so it means the same folder everywhere and cannot leave the workspace folder. `label` is the header text; `details` short Markdown for the popover. |
| `resolve` | `{ conversation }` | `{ path, label }` or `{ gone: true }`. On reopen after a restart, before the next turn; answer kept for the session. |

### Creation failure: a card, never a silent fallback
If `create` fails, `resolve` says `gone`, or the saved path no longer passes the path rule above (it is treated as a folder found gone), **the turn does not start**. The core raises a `working-folder-failed` card ([[Core tools and cards]]) with the reason, **Retry** and **Work in the workspace folder** (which clears `own_working_folder` for this conversation). Retry makes a new folder. **Nothing writes to the workspace folder behind the person's back.** Stopping the turn expires the card.

### How the path reaches tools
On every tool call of a plugin that speaks MCP the core sets `params._meta["papote/workingFolder"]` (`tools/call`) to the **absolute path** of the working folder, or the workspace folder when none (`crates/papote-core/src/engine/plugin_call.rs`). It also sets `params._meta["papote/conversation"] = { id, title }`, the conversation making the call, for display only ([[Agent protocol#Context on every tool call]]). Plugins use it as their **root**: relative paths and a command's default `cwd` resolve there ([[Token savings]]). Filler folders sit inside the workspace folder, so existing folder grants cover them.
