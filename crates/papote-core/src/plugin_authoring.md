# Writing a Papote plugin

This guide is for an agent working in a person's workspace. The person asked for something no shared plugin does: a page, a panel, a command, a tool. You build it into the workspace's own **power plugin**, in `.papote/plugin/` in the workspace folder. Everything here was checked against Papote's code. Section 8 holds a whole working plugin you can copy. Sandboxed example plugins (a wasm backend, views, cards, a slot lent to another plugin) are in https://github.com/papotelabs/papote-example-plugins.

A **power plugin** has `"power": true`. It may have a **native backend**: any program, run on the person's computer as them, with no sandbox. Its views may run in Papote's own window, with every web API. It is code the person trusts because they asked for it, so keep it to what they asked.

## 1. The workflow

1. **Write the files** in `.papote/plugin/` with the Files tools: `plugin.json`, the backend, the views.
2. **The first time only:** call `papote__add_plugin_source` (no arguments: its `path` defaults to `.papote/plugin`). The person confirms on a card at every level but Never ask, where it is added with no card. The result gives the source's id and the plugin's id. Then call `papote__propose_plugin { "id": "<plugin id>", "reason": "…" }`. The person sees the add card (at Never ask the plugin is added with no card, as if they had pressed Add), marked **Power plugin**, with the permissions, and adds it or declines. Tell them it runs on their computer as them, with no Papote sandbox, and holds only what they asked for.
3. **After each change:** call `papote__reload_plugin_source {}`. It reads `plugin.json` again and puts it in force at once. Your approval level judges the call: a sandboxed plugin's reload is small and runs with no card but at Ask every; a reload of a plugin with a native backend is large and asks the person on a card at every level but Never ask (and so does `papote__restart_plugin` of it). A running backend is stopped and started again from a fresh copy of the folder; open views start again. If the manifest now asks for permission items beyond the plugin's grant, the result lists each one with your next step: call `papote__request_permission { "plugin": "<id>", "item": "<item>", "reason": "…" }` for each. A request for a program is large: it asks the person on a card at every level but Never ask. A small or medium item is added at once at Only most important and Never ask, and asks at Ask every and Ask for shells. A file item applies once the plugin restarts (`papote__restart_plugin`).
4. **Check it.** Call one of the plugin's own tools (section 4), `<plugin id>__<tool>`, from your next step: a good answer means the backend starts and reads its files. At Ask every and Ask for shells, the first call of a plugin's tool in a workspace asks the person once; at Only most important and Never ask it runs with no card, unless the tool is large (then Only most important asks on every call). Then ask the person to open the tab or the panel.

**Only the person can** turn `power` on, add a backend to a plugin added without one, or change the backend's kind. What a person grants, they grant to one plugin from one place, with the kind of code it had: the grant records the copy it was given to (this folder, for `.papote/plugin`) and the backend's kind and digest. Another copy that takes the plugin's id (another folder, an install from another place) or the same plugin gaining a backend it did not have never runs under that grant: it is listed as failed, every call refused, with the reason ("it has a backend now and was added without one, so its permissions here were not given to that code: remove it from this workspace and add it again to grant them to it"; a manifest of another kind: "its backend changed from wasm to native since it was added: remove it from this workspace and add it again to grant the new kind"; a plugin added with no backend counts as wasm). Reloading your own folder with changed code of the same kind keeps running as before. Otherwise the person removes the plugin in Settings › Plugins and you propose it again. So give a new plugin a native backend from the start, even one that does nothing yet (the smallest backend, section 4). If a plugin was already added without one, tell the person they must remove it and add it again before the backend runs.

**A page view changes Papote's interface.** A view with `"runtime": "page"` (section 3) applies at once on reload. Write one only for what the person asked for, and say what changed. While a page view is open, Papote shows approval cards in its own consent panel instead of in the conversation.

### What errors look like

| When | What you get |
|---|---|
| `plugin.json` does not read, when adding the source | The call fails: `plugin.json is not a valid manifest: <why>. Fix it, then call this again.` |
| `plugin.json` does not read, on reload | The result is an error ending with `Refused:` and a line saying why (an unknown key is named, with the keys allowed there). The plugin keeps running as it was. |
| The backend does not start (a typo in `run`, Node missing, a crash) | The plugin is marked failed. Its tab shows the failure with a **Reload** button, and every call fails with `could not start: <why>; stderr ends with: <its last lines>`. Fix it and reload. |
| A handler fails | The view's `ctx.call` rejects with the backend's error (section 3). |
| A page view throws, or its module does not load | Its place shows `The view failed: <why>` or `The view could not start: <why>`, with **Reload**. The rest of Papote is not touched. |

## 2. plugin.json

Strict JSON: no comments, no trailing commas. **An unknown key is refused**, at the top level and inside every entry of a core slot, so a typo never passes silently. The top-level keys are `$schema`, `id`, `name`, `description`, `category`, `version`, `api`, `papote`, `logo`, `icon`, `mark`, `backend`, `contribute`, `permissions`, `programs`, `tools`, `confirm`, `settings`, `offer`, `requires`, `agents`, `guide`, `note`, `instructions`, `experimental`, `power`, `ui`, `frames`, and the store-page keys (`publisher`, `about`, `screenshots`, `keywords`, `homepage`, `repository`, `support`, `license`, `releaseNotes`).

| Key | What to write |
|---|---|
| `$schema` | Optional: `"https://papote.dev/schema/plugin/1.json"`. |
| `id` | Keep the workspace plugin's id (`<workspace slug>-power`). Lowercase letters, digits, `-`, `_`; at most 24 characters; never `__` or `.`. Never change it: grants and settings are keyed by it. |
| `name` | One line, at most 64 characters. It signs the plugin's toasts and cards. |
| `description` | One sentence, shown to the person. |
| `version` | Semver (`0.1.0`). Raise it when you change the plugin. |
| `api` | `1`. |
| `power` | `true`. |
| `icon` | A Lucide icon name (`table`, `list-checks`) or a relative `.svg` path. |
| `backend` | See below. Leave it out for a plugin with views only and no calls. |
| `permissions` | A list of items (below). |
| `tools` | The agent tools the backend lists, by bare name, with their size: `{ "summary": {}, "clear": { "size": "large" } }`. `small` (the default), `medium` or `large`; the approval level decides whether a call asks first. Mark the few tools an agent needs in almost every conversation `"upfront": true` (`{ "read": { "upfront": true } }`): an agent whose file lists `upfrontTools` gets their definitions at the start of each request, and the others' only when it loads them. The mark changes neither what is offered nor what is permitted. The real list comes from the backend's `tools/list`. |
| `contribute` | What the plugin lends: a map from slot id to a list of entries (section 6). |
| `settings` | Optional: a form Papote draws on the plugin's settings page; values reach the backend in `initialize` (section 4). Each key has a `type` (`boolean`, `integer`, `number`, `string`, `array`, `secret`), `title`, `default`, and may have a `description`, drawn as inline Markdown: put a glob or anything else holding `*` or `_` in a code span. |
| `guide` | Optional: a Markdown file of the plugin, served to agents by `papote__guide { "plugin": "<id>" }`. |
| `note` | Optional: one short line (at most 600 characters) added, under Plugin notes, to the instructions of every agent offered one of the plugin's tools (of every agent, when `tools` lists none). Say when to use the plugin and what its tool list does not say; never list the tools, the agent has them. |
| `instructions` | Optional: rules written with the note, in the plugin's words, each only where its `when` holds: `[{ "text": "…", "when": ["tool:git.stage", "git"] }]`. A term is `tool:<name or glob>` (the agent is offered it), `plugin:<id>` (added to the workspace) or `git` (the workspace's folder is a Git repository); every term must hold, none: always. Strict: an unknown term, an empty text, over 8 entries, over 600 characters an entry or 1,500 in all refuses the manifest. |
| `agents` | Optional: globs of agent files in the plugin, `["agents/*.md"]`. Each is Markdown with YAML front matter: `name` and `description` (required), `model` (`fast`, `balanced`, `best`), `effort`, `tools` (`[files.read, <plugin id>.*]`), `upfrontTools` (the tools whose definitions are sent at the start of each request, the others loaded on demand; absent: all of them), `icon` (a Lucide name) and `color` (`fig`, `lagoon`, `sage`, `iris`, `honey`, `neutral`) for its avatar. Quote any value holding `: `. Outside the plugin an agent is `<plugin id>.<name>`. |

**`backend`.** A workspace plugin uses `"kind": "native"`:

```json
"backend": { "kind": "native", "run": ["node", "backend.mjs"] }
```

- `run` is an argv. A bare program (`node`, `python`) is found on the person's `PATH` and must be declared in `permissions` as `program:<name>`, else the manifest is refused. A program with a `/` is a file of the plugin (`./bin/tool`).
- `windows`, `macos`, `linux`: optional argv that replaces `run` on that system.
- `keepAlive: true` keeps a started backend up. Otherwise it stops after a time idle (10 minutes by default) and starts again on the next call, so keep state in files, not in memory. It does not start the backend: after Papote restarts, a timer in it runs again only once something starts it (an agent working in the workspace, a call from a view or a command, or, with a `shell.status` item that has a `handler`, opening the workspace).
- `"kind": "wasm"` (a WebAssembly component built with Rust) runs in Papote's sandbox. It needs a Rust toolchain and a build: do not use it for a workspace plugin.

**`permissions`.** Each item is `kind:target`, or an object `{ "item": "…", "why": "…" }`. Kinds: `files.read`, `files.write`, `files.cache` (a folder: `${workspace}/data`, `${data}`, `${cache}`, `${home}/.tool`; no globs, no `..`), `program:<name>`, `network:https://host`, `embed:https://host` (a site a view may show in a frame), `secret:<id>`, `account:<provider>` (one of the person's connected accounts, below), `capability:<name>`. For a native backend Papote records them and shows them on the add card but does not enforce them: the backend can do what the person can. Still declare what it touches, honestly: the person reads the list. `embed:` is enforced for views; an account is given only as its grant says, whatever the backend.

**An account** is asked by provider, with the scopes the plugin needs, all granted or none: `{ "item": "account:google", "scopes": ["gmail.readonly"], "why": "Reads your invoices" }`. Providers: `google`, `microsoft`, `meta`. Scopes are the catalogue's short names (`gmail.readonly`, `calendar.readonly`, `Mail.Read`…) or a full value, shown raw and sized large. `"optional": true` offers it unticked (a plugin that works with Google *or* Microsoft). The plugin never learns the person's other accounts, and only the person connects one, in Settings › Connected accounts (Settings › Experimental while it is new). No token ever reaches an agent or a sandboxed plugin; a native backend reads one per use, and each read is logged. A plugin that uses an account its grant lacks during an agent's tool call raises the account card itself, sized by the scopes its manifest declares.

**Sizes.** Each item has a size (as Papote ships them; the person can change sizes in Settings › Agents & models › Risk sizes), which the approval level judges when an item is requested with `papote__request_permission`: `files.read` and `files.cache` small; `files.write` medium in the workspace and the plugin's data and cache folders, large elsewhere; `network`, `page`, `embed` small for one origin, large for a glob; `secret` medium; `account` small to know who the person is, medium to read calendars or contacts, large to read mail or to write, send, delete or post; `capability` large, small for `clipboard.write`, `capture.window` and `conversations.read`. A request for any `program` is large (every program runs as the person), and so is a `network` or `secret` item the manifest did not declare. A large item asks the person on a card at every level that asks at all; Never ask adds it at once.

## 3. Views

A view is a JavaScript module of the plugin, named by a `view` path: relative to the plugin folder, `/`-separated, no `..`, ending in `.js` or `.mjs`. The file must exist, else the manifest is refused. At most 2 MiB.

Each view entry may say where it runs:

- `"runtime": "worker"`, the default: the module runs in a Web Worker and draws with Papote's own components through the view toolkit (`@papote/plugin/view`), bundled into the file. That toolkit ships with Papote's source and is not on npm, so in a person's workspace you cannot build such a view. **Use page views.**
- `"runtime": "page"` (power plugins only): the module runs in Papote's window and draws with the DOM.
- `"shadow": false` (only beside `"runtime": "page"`): draw into the host element itself rather than into a shadow root of its own. Leave it out: the shadow root keeps your styles in and Papote's out.

**A page view** exports `mount(root, ctx)`. `root` is the view's shadow root. `mount` may return a cleanup function, or a promise of one, which runs when the view goes. The module is imported from a Blob URL: it must be **one self-contained file**, with no `import` of another file or of a web address. Put its CSS in a `<style>` element inside `root`.

`ctx` holds:

| Member | Meaning |
|---|---|
| `call(handler, args?)` | Calls a method of the plugin's backend (below). Answers its result. |
| `on(name, fn)` | Listens; answers what stops listening. `"event"`: `{ name, data }` from the backend. `"context"`: the slot's new context. `"environment"`: `{ size, theme, locale }`. `"visible"`, `"hidden"`. A callback that throws fails the view. |
| `context` | The slot's context: a tab gets `{ tab, path, query }`, its part of the address; a Dashboard panel gets the Dashboard's (section 6). |
| `theme` | `{ mode: "light" \| "dark", tokens }`. Tokens: `surface`, `surface2`, `text`, `muted`, `border`, `accent`, `success`, `warning`, `danger`, `font`, `chart1` to `chart8`. Set them as CSS variables so the view follows the theme. |
| `size`, `locale` | The view's size class and the person's language. |
| `workspace`, `plugin` | The workspace's slug and the plugin's id. |
| `navigate(to)` | Moves Papote's address: a route such as `"/w/<workspace>/<tab id>"` (a plugin tab's address); in a tab, `{ path: ["a", "b"], query: { "k": "v" } }` changes only the tab's own part of the address. |
| `toast({ text, tone?, id?, action?, onAction?, timeoutMs? })` | A short message in the window's corner the person chose for toasts (bottom left unless they changed it; on a phone always at the bottom, full width), signed with the plugin's name. `tone`: `neutral`, `primary`, `success`, `warning`, `danger`. One with the `id` of a toast still shown replaces it, whichever view of the plugin showed that one. `action: { label }` adds one button that runs `onAction` (it needs the `id`). This is how a view tells a failure or a start (below). |
| `signal` | An `AbortSignal` aborted when the view goes. |
| `frame({ src, title, height? })` | An `<iframe>` element of a site the plugin's `embed:` items grant. |

**Calls.** `ctx.call("load", { … })` sends the backend a JSON-RPC request whose method is `load` and whose params are the object you gave (`{}` when none); the backend's `result` is what the promise answers. A handler name starts with a letter and holds letters, digits, `_` and `.`; `initialize`, `ping` and names starting `papote:` are not yours. A call has 15 seconds. When the backend answers an error `{ code, message }`, the promise rejects with an error whose `message` is `plugin error <code>: <message>` and whose `data.message` is the backend's own message: show `data.message` to the person.

**Events.** The backend tells every open view of the plugin something changed by writing the notification `{ "jsonrpc": "2.0", "method": "view.event", "params": { "name": "changed", "data": { … } } }`. Each view hears it as `ctx.on("event")`. `name` is a bare identifier; `data` is any JSON up to 64 KiB. Nothing is stored: a view that opens later asks with `call`.

### Failures and starts go through toasts

**A view never draws a failure as text in its layout**: no red line, no error banner, for a call that failed, a load that timed out or a save refused. Failures go through Papote's notifications.

- **Tell the failure in a toast**, in the danger tone, with what failed and the backend's own words: `ctx.toast({ id: "load", tone: "danger", text: "Could not read data/items.json: " + why, action: { label: "Retry" }, onAction: load })`. Give each failure its own `id`: told again (a refresh that keeps failing), it replaces its toast and never stacks. An `id` is the plugin's, not the view's: two views that fail on the same read (a tab and its pane) give it the same `id` and the person sees one toast, whose **Retry** is the last view's; two different failures never share an `id`. Add a **Retry** action when trying again can help.
- **The place that could not load shows a neutral empty state**, in the muted colour, naming what is missing and not the error: "Items not loaded", with a **Retry** button.
- **What is the view's subject may stay on screen**, since it is a state and not a failure: a program not installed, signed out, a limit reached, a count of removed lines, the danger colour of a delete confirmation.
- **An action that starts something long** (a scan, a run, a fetch, a build) says so at once: `ctx.toast({ id: "scan", text: "Scan started" })`. The toast of its end, with the same `id`, replaces it.

A worker view has both as helpers of the toolkit (`@papote/plugin/view`): `fail(text, { id?, action?, lasting?, cause? })` and `started(text, { id? })`. `fail` shows the danger toast (at most 600 characters of `text`), with **Investigate** unless `cause` is `null` (`cause`: the caught error, when the text does not hold it); `action` is `{ label: "Retry", run }`; `lasting: true` also raises an entry in the bell, once for a failure however often it repeats, for one the person must still find later (a background job, a load that keeps failing). The toolkit also has what views built on them share, each taking the plugin's own words (`retry` is `{ label: "Retry", run }`): `new ReadTeller(id).end(failure, asked, retry)` tells the failure of a read the view redoes by itself only when it is new or the person asked; `tellWrite(id, "Saving…")` tells a write's start once it has run a second (`SLOW_MS`) and answers `{ done(text), failed(text) }` for its end; `notLoaded(what, retry)` and `notLoadedPage(what, retry, { hint?, more? })` build the muted "Items not loaded" place with its Retry button. A page view has no bell entry of its own: its empty state stays until the load works.

### What the person set comes back

A view's worker stops when its tab, pane or card goes, so whatever it holds only in memory is lost on a plain tab switch. The person must find the view as they left it, after a switch, a reload or a restart:

- **What is shown** (the selected item, the open sub-tab, an open file) goes in the address: `navigate({ path: ["logs"], query: { run: id } })` in a tab, read back from the context. Links, Back and the restart then agree.
- **Lasting choices** (a filter, the sort, a mode, a toggle, a collapsed group, a size) and **typed text** are kept. A worker view declares them with `keptState()` of the toolkit, on the view's store (`viewState`: JSON by key, kept per plugin and workspace, keys of `[A-Za-z0-9._-]` up to 64 characters, at most 16 KiB a value and 200 keys):

  ```js
  const kept = keptState();
  const sort = kept.field("list.sort", "name", (v) => (v === "name" || v === "date" ? v : undefined));
  const note = kept.field("note.draft", "", (v) => (typeof v === "string" ? v : undefined), { typed: true });
  const places = kept.map("file.places", (v) => (typeof v === "number" ? v : undefined), { max: 100 });
  onInit(async () => { await kept.load(); draw(); });
  ```

  `keptState()` answers the same store everywhere in the view: each module (the tab, a form, a dialog) declares its own fields at module level, and one `await keptState().load()` reads them all. `load()` reads every declared key at once: await it before the first draw. A choice is written at once, typed text 300 ms after the last keystroke; `clear()` removes it at once (sent, saved, cancelled); a value equal to its default removes its key. A `map` holds one value per item, the least recently set dropped past `max`. What is still waiting is written when the view goes. A read that failed gives the defaults and writes nothing over what is kept.
- **Awaiting before the first draw** loses nothing. From the start of an `onInit` handler that awaits to the view's first `send`, what the shell says of the view's surroundings waits (a new size, theme, locale or folder; a new context; hidden, visible; focus), and your handlers hear it, in order, right after that `send` (or when the handler is done, and after 5 s at most). So build the view from the `init` and the context you were given, and have in place what your handlers reach by the time you first `send` (`tab = new Tab(init.size)`, then draw). Answers to your calls and view events never wait: a view-event handler can run before the first draw, so make it harmless then (`tab?.changed()`).
- **Validate** every kept value in its reader (`undefined`: the default), and fall back silently from a file or item that no longer exists.
- **Never keep** a password, token, key or consent answer, nor what is transient: an open menu, hover, focus, a busy flag.
- **What an element owns and the view never reads** (a splitter's dragged size, a scroll position) is kept by Papote when you name the element with the shared prop `keep`: `keep: "panes"` on a `ui-splitter`, `keep: "scroll:" + path` on a `ui-scroll`. The name is 1 to 200 characters with no control character, unique in the view; it is kept per plugin, view and workspace (a card: per conversation). What each element keeps: the scroll place of `ui-scroll`, `ui-table`, `ui-item-list`, `ui-list`, `ui-tree`, `ui-blame`, `ui-code-block`, `ui-commit-list` (its region's) and `ui-markdown` (a `scrollTo` you set wins); in a `ui-markdown` also each `<details>` folded or opened, each diagram's zoom and its "Show source" fold, by their place in the text; the zoom and pan of `ui-image` and `ui-svg` with `zoom` and of `ui-graph`; the groups folded in `ui-findings`; the choices made in `ui-conflict` while one is still unchosen (a complete set is never kept), tied to the text they were made on, which you hear again as `change` with `restored: true` when they come back (show the progress, never act on it as on a press); the height dragged in `ui-text-area`; the text typed and not committed in `ui-tag-input`, `ui-path-field` and `ui-number-field`; the folder browsed to in `ui-file-dialog`. A prop you set but seldom track follows the splitter's rule: your value is where it starts, the person's wins when drawn again, a later value you set wins again (`ui-splitter`'s `value`, `ui-disclosure`'s `open`, `ui-callout`'s `detailsOpen`). Anything the view's logic reads (a field's text, a selection, a filter) stays in `keptState()` or the address.
- **Unsaved editor buffers** are Papote's: a `ui-code-editor`'s documents outlive the view, and their unsaved edits a reload or a restart. Do not track "unsaved" in the view alone: at start, `await unsavedDocuments()` lists the view's own documents holding unsaved edits, `{ doc, path?, loaded }` (`loaded: false`: kept over a reload or restart, dirty again when an editor opens that `doc`), so close and rename can ask first before any editor is open. It never rejects (what Papote cannot read within a second is left out) and never holds the text. When the person chose Don't save on one that no editor shows (its file gone, say), `await forgetUnsavedDocument(doc)` drops it for good, loaded or only kept; ask the person first, as for `doc.close`, which stays the way for a document an editor shows (refused there).

A page view keeps its choices in its address too, and the rest through its backend (files in the plugin's `data` folder).

## 4. The native backend

A native backend is a program that speaks JSON-RPC 2.0 with Papote: **one JSON message per line** on stdin and stdout. Nothing else may go to stdout; write logs to stderr (the last lines are shown when it fails to start).

- It runs in a **copy** of the plugin folder, made at each start, not in `.papote/plugin` itself. Do not write files next to it.
- **`initialize`** comes first. Answer `{ "protocolVersion": "2025-06-18", "capabilities": { "tools": {} }, "serverInfo": { "name": "…", "version": "…" } }`. Its `params._meta` gives you:
  - `"papote/workspace"`: `{ slug, name, folder }`, with `folder` the workspace folder's absolute path (absent when the workspace has none);
  - `"papote/folders"`: `{ data, cache }`, absolute folders that are the plugin's own in this workspace, for state the person need not see (create them when you first write);
  - `"papote/settings"`: the plugin's settings, by key.
- **`tools/list`** comes next. Answer `{ "tools": [ { "name", "description", "inputSchema" } ] }`, `[]` when there are none.
- **`tools/call`** `{ name, arguments, _meta }`: an agent called a tool. Papote alone sets `_meta`: `"papote/workspace"` `{ slug, name }`; `"papote/workingFolder"`, the absolute folder the call works in (the conversation's own worktree, else the workspace folder); `"papote/workspaceFolder"`, the workspace folder, written the same way (both absent when the workspace has none); `"papote/conversation"` `{ id, title }` when a conversation calls, to show, never to trust. Answer `{ "content": [ { "type": "text", "text": "…" } ] }`. A tool's own failure is that answer with `"isError": true`, not a JSON-RPC error. A tool call has 120 seconds.
- **Handlers**: any other method is a call from a view (or a slot, section 6). Answer `{ "id", "result" }`, or `{ "id", "error": { "code", "message" } }`. Answer an unknown method with code `-32601`.
- **Notifications** (no `id`) need no answer: `notifications/initialized`, `papote/settings.changed` `{ changed, settings }`, and others. Ignore what you do not use.
- It may send `view.event` (section 3), `status.changed` `{ id, value }` (a status item's new value) and `notify` `{ title, body? }` (a bell entry for the person).
- **Long work** (a fetch, an index, a sync of more than a second or two) is told to the person by the tray at the end of the status bar, with three more notifications, under an `id` of your choosing (at most 64 bytes): `background.begin` `{ id, label, detail?, estimate?, progress? }`, `background.update` `{ id, label?, detail?, estimate?, progress? }` (`null` clears a field) and `background.end` `{ id }`. `label` is a few plain words ("Fetching origin", cut at 80 characters), `detail` one more line (cut at 200), `estimate` `{ "remainingMs": n }` or `{ "endAt": <ms since the Unix epoch> }`, `progress` from 0 to 1. No permission is needed. Always end what you begin; Papote also ends a plugin's activities when its process stops. At most 8 run at once per plugin and workspace: a begin past that is dropped. A backend in Rust uses `papote_plugin_sdk::BackgroundActivity`, which ends when dropped and clears its progress with `clear_progress()`; a native one calls `papote_plugin_sdk::background::send_on_stdout()` once when it starts. An agent's turn is never an activity.
- Its environment is cleared down to a short list (`PATH`, `TEMP`, `HOME` or `SystemRoot`…, and `PAPOTE_WORKSPACE`, the slug). Take the workspace folder from `initialize`, not from the environment or the current folder.
- Requests arrive as soon as they are made, several at once: handle each line on its own.

**Connected accounts.** The backend asks Papote on the same channel, a request of its own (`{ "jsonrpc": "2.0", "id": "acc-1", "method": "account.list", "params": {} }`), and reads the answer with that `id`:
- `account.list` `{}`: `{ "accounts": [{ "account": "google/me@gmail.com", "provider", "label", "scopes", "status" }] }`, the accounts granted to the plugin in this workspace, never another.
- `account.token` `{ "account": "google/me@gmail.com" }`: `{ "token", "expiresAt" }`, renewed by Papote when needed. Send it as `Authorization: Bearer <token>` to the provider's API (`gmail.googleapis.com`, `graph.microsoft.com`…) and nowhere else, ask again for each use rather than keep it, and never write it to a file or a log: each read is in Activity.
- `account.ensure` `{ "provider": "google", "scopes"?: […], "account"?: "me@gmail.com", "serving": <id of the tools/call you answer> }`: while serving an agent's tool call, an account of a provider the manifest asks for, granted already or once the person allows it on a card; `{ "account": "google/me@gmail.com" }`.
- A refusal is a JSON-RPC error whose message ends with a code after `; `: `account-not-granted`, `account-missing` (not connected, or signed out), `needs-sign-in` (the person reconnects it), `missing-scopes: <names>`, `store-locked`, `host-not-allowed`, `unavailable` (try later). Say it to the person in your words.
- Papote sends the notification `account.changed` `{ "account", "status" }` when a granted account changes; `status` is `missing` once the person signed it out.

**The workspace's conversations**, for a dashboard: declare `capability:conversations.read` (small: read only, never what is said in a conversation) and ask on the same channel `{ "jsonrpc": "2.0", "id": "c-1", "method": "conversation.list", "params": { "states"?: ["needs-you", "working"], "tag"?: "pr-ready", "since"?: <ms since the epoch>, "limit"?: 50 } }`, from any message (a view's call, a timer):
- It answers `{ "conversations": [...], "total", "caps": { "maxStepsPerTurn", "maxCostPerTurn" } }`, this workspace's conversations only, last active first, at most `limit` (1 to 200, 50 by default); `total` counts every match. `states` are `your-turn`, `working`, `needs-you`, `interrupted` (a restart or crash cut its turn off; a card offers Resume or Stop), `done`, `ended`; the filter `needs-you` also keeps the `interrupted` ones; `tag` is written as tags are kept (lower case, spaces as `-`); `since` keeps those active since then.
- Each row: `{ id, title, state, tags, agent, createdAt, lastActiveAt, costMicros, turn?, waitingOn?, spend? }`. Times are milliseconds since the epoch, costs millionths of a US dollar. `turn` (a turn in progress): `{ status: "running" | "waiting", startedAt, steps, stepAllowance, costMicros, costAllowanceMicros }`, an allowance of 0 meaning no cap. `waitingOn` (needs-you only): `approval`, `question`, `cap` or `other`. `spend` (with `since` only): `[{ startedAt, costMicros }]`, the conversation's turns started since, to sum by day or week. Never a message, a prompt, a tool's input or output, or a card's content.
- Refused `-32001` without the grant (logged in Activity), `-32602` for bad params.
- After the list changes (a state, a title, a tag, a cost, a conversation made or deleted), every view of the plugin hears `ctx.on("event")` with `{ name: "conversations.changed", data: null }`, at most about once a second: list again then, rather than poll. The backend is not told.

**Items on a conversation** (a pull request's pill in the conversation list): no grant, as for tags. A backend sets, removes and lists its own items with `conversation.meta.set { "item": {...}, "conversation"?: "c_…", "serving": <id of the request you answer: the tools/call, or the <handler>.end> }` → `{ "items" }` (the plugin's own items on that conversation after), `conversation.meta.remove { "key", "conversation"?, "serving" }` → `{ "items" }` and `conversation.meta.list { "kind"?, "state"? }` → `{ "items": [{ "conversation", "item" }] }` (the plugin's own items across the workspace, from any message). A wasm plugin sends the same without `serving` (the runner fills it) through `papote:plugin/conversation`. The conversation is the one whose `tools/call` is served, or, while the core's `<handler>.end` of a `conversation.workingFolder` end action runs, the one whose End the person pressed: the host knows it from its own call, never from the params (`conversation` may only name one the plugin already attached to).
- The item: `{ key, kind, label, state?, url?, title?, data?, actions? }`. `key` is unique per plugin per conversation (`pr:owner/repo#123`): setting a key again replaces the item in place. `kind` says what it is (`pull-request`: the shell draws a pill), `label` is the pill's text (`#123`), `state` a short word `[a-z][a-z0-9-]*` the shell colours (`open`, `draft`, `merged`, `closed`, `failed`), `url` an `http` or `https` address without a name or password (the shell adds **Open in browser** and **Copy link** itself), `title` the tooltip, `data` a small JSON object for your commands, and `actions` up to 4 `{ id, label, command }`, `command` being the id of one of your own `shell.command`s, which the shell runs with the item as its argument. The owner (`plugin`) is the one asking: an item that carries a `plugin` is refused (`-32602`), and so is an action whose command your manifest does not declare.
- Which conversation: the one whose tool call you serve. `conversation` names another one instead, only when you attached an item to it before (to refresh a state later, from a timer or a view's call); else `-32001`. You never touch another plugin's items.
- Limits, all counted in UTF-16 code units (JavaScript's `string.length`; `data` as compact JSON text): 20 items per conversation and 10 per plugin (a new key past them is `-32001`; replacing one never is), key 200, kind 40, label 40, state 24, title 200, url 2000, data 4096, action id 32, label 40, command 64. Anything past them is `-32602` naming the field.
- Each set and remove is logged in Activity (never the item's text, url or data). The items are saved with the conversation; the conversation's list and its open view receive the new items at once (`meta` on the `Conversation`, absent or empty when none).

A wasm (sandboxed) plugin never gets a token: it writes `Bearer account:google/me@gmail.com` in its request's `Authorization` header (`Get::account` in the SDK) and Papote puts the token in, only over https to that provider's API hosts.

**The smallest backend** (`backend.mjs`, run as `node backend.mjs`): a new workspace plugin starts with this, so code can be added later without changing the backend's kind.

```js
import { createInterface } from "node:readline";
const send = (m) => process.stdout.write(JSON.stringify({ jsonrpc: "2.0", ...m }) + "\n");
createInterface({ input: process.stdin }).on("line", (line) => {
  let m;
  try { m = JSON.parse(line); } catch { return; }
  if (m.id === undefined) return; // a notification
  if (m.method === "initialize") {
    send({ id: m.id, result: { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "workspace", version: "0.1.0" } } });
  } else if (m.method === "tools/list") {
    send({ id: m.id, result: { tools: [] } });
  } else {
    send({ id: m.id, error: { code: -32601, message: `unknown method ${m.method}` } });
  }
});
```

## 5. Reading and writing workspace files

**A view never reads files.** It has no file API and no connection to Papote but `ctx.call`. The path that works is: page view → `ctx.call` → the native backend → the file, with the backend's own file functions, under the workspace folder that `initialize` gave.

- Name files by fixed paths relative to the workspace folder (`data/items.json`). Never build a path from what a view sends without refusing absolute paths and `..`.
- Write to a temporary file beside the target, then rename it over the target, so no reader sees half a file.
- Send a version with what you load (a hash of the text) and refuse a save whose version is no longer the file's: the person or git may have changed it. Say so in words the person can act on.
- After a save, send `view.event` so the plugin's other views (a panel, another window) redraw.
- Answer errors with a message that names the file and what is wrong (`data/items.json is not valid JSON: …`).

Permissions to declare: `program:node` (or your program; the reader requires it) and the folders you write, `files.write:${workspace}/data`. When a reload reports one of them as not granted, ask for it with `papote__request_permission`. For a native backend they are recorded, not enforced, but the person sees them.

## 6. Slots

`contribute` maps a slot id to a list of entries. Core slots are typed: an unknown field refuses the manifest. Every `view` entry also takes `runtime` and `shadow` (section 3). `icon` is a Lucide name or a relative `.svg`. `when` hides an entry unless each condition holds: `{ "file": "<glob of the open file>", "workspaceHas": ["<path>"], "setting": { "<key>": <value> } }`. Handlers are methods of the backend.

| Slot | Required | Optional | What it is |
|---|---|---|---|
| `shell.tab` | `id`, `title`, `view` | `icon`, `after`, `when`, `actsForPerson`, `places` | A page with a tab in the header. Its address is `/w/<workspace>/<id>`. `after` is another plugin's id: the tab follows that plugin's tabs; the field is ignored when that plugin is absent, or when only one of the two is `experimental` (experimental plugins' tabs come after all the others). |
| `shell.status` | `id`, and `handler` **or** `view` | `title`, `icon`, `side` (`left`, `right`), `area` (`status`, `header`, `workspace`), `when`, `actsForPerson` (view only) | A small item in the status bar or top bar. A `handler` gets `{ workspace, id }` and answers `{ text, icon?, tone?, tooltip?, link? }` (`tone`: `neutral`, `primary`, `success`, `warning`, `danger`); the backend may push a new value with `status.changed`. |
| `conversation.card` | `kind`, `view` | | Draws a tool result as a card in the conversation. The tool's result adds `_meta: { "papote/card": { "kind", "data", "fallback" } }`; the card's view draws it from `data`; `fallback` is the plain text shown when the plugin is gone. |
| `shell.pane` | `id`, `title`, `bar`, `view` | `icon`, `order`, `badge` (`{ "handler" }`), `when`, `actsForPerson` | A side pane: `bar` is `tab:<tab id>` (the left column of that tab) or `right`. Its context is `{ pane, tab, route }`. |
| `shell.command` | `id`, `title`, and one of `handler`, `link`, `event` | `icon`, `keys` (`"Mod+Shift+J"`), `scope`, `group`, `global`, `when` | A command of the Ctrl K palette. A `handler` gets `{ workspace, command, context }` and may answer `{ route: { tab, path?, query?, pane? } }` to open one of the plugin's tabs: `path` is the segments under the tab, `query` string values (never the shell's own keys: `c`, `pane`, `q`…), and `pane` the bare id of one of the plugin's own `shell.pane` entries whose `bar` is `tab:<that tab>`, shown beside it (a pane of another tab, of the `right` bar or of another plugin fails the call). `event` sends the plugin's open views that event. |
| `shell.menu` | `id`, `place` (or `places`, a `prepared` item's), and one of `command`, `handler`, `submenu`, `prepared`, `copy` | `title` (required unless `command`), `icon`, `group`, `priority`, `danger`, `keys`, `when` | An item of a right-click menu. `place`: `tab:<tab id>/title`, `pane:<pane id>/title`, `pane:<pane id>/item`, `conversation/message`, `conversation/item`, or a menu a plugin offers (`files.tree-row`). A `handler` gets `{ workspace, place, context, item }` and may answer a `route` as a command's does. `conversation/item` is a conversation's own menu (a right-click on its row, its `⋯` menu, the open conversation's header). It takes only `handler`, `command` and `copy` items (a `submenu` or `prepared` item there refuses the manifest), and is left out when several conversations are selected. Its `context`: `conversation` (the id), `title`, `workPlace` (`"own"`: a folder of its own; `"shared"`: a folder made for another conversation; `"own-pending"`: its own folder, not made yet; `"workspace"`: the workspace folder) and `folder` (the working folder's path relative to the workspace folder, only for `"own"` and `"shared"`). A `prepared` item is `{ prompt, syntax?, choice?, inputs? }`: picking it opens a new conversation with that setup (`choice` never sets `approvalMode`) and the prompt filled in. It may name `places`, one to 8, instead of `place`, among them `start` (the New-conversation form's wand) and `new-menu` (the split part of **+ New**, which takes `prepared` items only); their facts are only `workspace` and `plugin`. `syntax: "jinja"` writes the prompt in MiniJinja (`{{ fact.path }}`, `{{ papote.branch }}`, `{{ input.ticket }}`); absent, the older `{path}` form. `inputs` declares the fields of a Start dialog, each read as `input.<name>`: `{ name, type, label?, choices?, default?, required? }`, `type` one of `text` (one line), `multi` (several lines), `choice` (one of `choices`, the only type that takes them), `bool` (a boolean), `list` (a list of strings, one per line), `file` (a file of the workspace the person picks: its path relative to the workspace folder, `/`-separated, never its content; an absolute, drive, UNC or `..` path is refused, a default too) and `conversation` (a conversation of the same workspace: the line `"Title" (c_…)`, never its messages; it takes no `default`). An optional input left empty is `""`, an empty list or `false`. A plugin's prompt may not read `env.*`: the manifest is refused, since only the person's own prepared conversations read the machine's variables. |
| `shell.viewer` | `id`, `title`, `match` (`{ "mime": [], "glob": [] }`, one not empty), `view` | `icon`, `priority`, `actsForPerson` | Shows files of a type, in Files and elsewhere. Context: `{ name, path?, mime, size?, source }`; the viewer reads the file itself. |
| `shell.search` | `id`, `title`, `handler` | `icon`, `when` | Results in the Ctrl K palette. The handler gets `{ workspace, query, seq, limit, context }` and answers `{ seq, results: [ { id, title, detail?, icon?, target or action, score? } ], more? }`. |
| `shell.link` | `scheme`, `handler` | `preview` | Opens links `<scheme>:…` written in conversations. The handler gets `{ workspace, links }` and answers `{ results }`, one per link: `{ route, title, icon?, target? }` (the route under one of the plugin's tabs) or `{ error, message? }`. |
| `shell.fence` | `id`, `langs`, `frame` | `title`, `priority` | Draws Markdown code blocks of those languages with a render frame module. Its contract is not covered here. |
| `shell.widget` | `id`, `view`, `props` (`{ "<name>": "string" }`…) | `title`, `icon`, `when` | A view other plugins' worker views may place. Rarely needed. |
| `conversation.workingFolder` | `handler` (a prefix) | `end` | At most one entry: gives each new conversation a folder of its own. Papote calls `<handler>.create { conversation, title, workspaceFolder }` → `{ path, label, details? }` (`path` relative to the workspace folder) and `<handler>.resolve { conversation }` → `{ path, label }` or `{ gone: true }`. `end`: at most 5 ways to end it (`{ id, title, icon?, danger?, safeTitle?, safeIcon?, immediate? }`), each through `<handler>.endPlan` (→ `{ summary, warnings, blockers, options, loses? }`) and `<handler>.end` (→ `{ ok: true, removed, message?, warnings?, link? }` or `{ ok: false, reason, message }`); an action with a `safeTitle` shows it, not red, when its plan answers `loses: false`. `immediate: true` (default false) runs the action as soon as the person picks it, with no dialog: its `end` gets no options from the person, so it must need none, and its toast's `message` is the only place it says what it did. Picked under its `safeTitle` from a menu, an immediate action's `end` gets `options: { onlyIfNothingLost: true }`: it must then refuse, with `reason: "would-lose"` and a plain sentence, whenever the act would delete work, as the plan that showed the safe title may be up to 15 s old. `message` (≤ 500 characters) and `warnings` (≤ 5) make the end's toast; `link: { title, url }` adds one clickable link to what the action made (a pull request): `title` one line, cut to 120 characters, `url` an `https:` address with a host and no credentials, ≤ 2,000 characters. A link out of shape is dropped and the end still succeeds. |

`actsForPerson` is for views that drive the person's browser page, terminals or runs, with matching `capability:` items (`permissions.host` `"browser.person"`, `"terminal.person"` or `"run.person"`, each beside its family's own); you will rarely need it. An entry lent to another plugin's view slot (a `dashboard.panel`) may set it too: it is the lending plugin's flag, judged against the lending plugin's grant exactly as for its own tab, and the slot's owner gains nothing from it.

### Lending to another plugin's slot

A plugin may offer a slot of its own; other plugins lend entries to it under the slot's full id, `<owner id>.<name>`. Such an entry is kept as written and read against the owner's offer when the owner asks for the list: fields the offer does not know are dropped, not refused, and a field of the wrong type leaves that entry out (the owner says why). `id` and `view` are required; `title`, `icon`, `when`, `priority`, `runtime`, `shadow` are always read. The entry is inactive, with no error, while the owner plugin is not added.

**`dashboard.panel`** (the Dashboard plugin's) takes:

| Field | Meaning |
|---|---|
| `id` | Required; outside the plugin the panel is `<plugin id>.<id>`. |
| `view` | Required; a page view works (`"runtime": "page"`). |
| `actsForPerson` | `true`: the panel's calls act for the person, as the plugin's own tab marked so does (a Runner Start button, a Terminal session list); needs the plugin's `*.person` grant. |
| `title`, `icon` | The panel's name in the Dashboard's chooser and its frame. |
| `description` | One sentence in the chooser. |
| `width` | Columns when added: 1 to 4. |
| `height` | Rows when added: 1 to 8, or `"fit"`. |

The panel's context is `{ instance, dashboard, columns, rows, config }`: its own id on the dashboard, the dashboard's id, the size it was given, and `config`, its saved settings (a JSON object from a file that may come from git: treat it as untrusted). The Dashboard draws the frame and the title: draw only the content. A panel reaches its own backend with `ctx.call`, like any view. A worker-view panel can save its `config` with the toolkit's `saveConfig`; **a page-view panel cannot**: it has no `saveConfig` today, so keep a panel's settings in the backend's files instead. To place the panel, call `dashboard__add_panel { "dashboard": "<id>", "plugin": "<plugin id>", "panel": "<entry id>" }` (`dashboard__list_dashboards` gives the ids), or let the person add it from the Dashboard.

## 7. Before you finish

- `plugin.json` is strict JSON with no unknown key; every `view` file exists.
- The backend writes only JSON lines to stdout and answers every request that has an `id`.
- No view draws a failure in its layout: each one is a danger toast, and its place a neutral empty state (section 3).
- `papote__reload_plugin_source` answered without `Refused:`, and you asked for every item it listed.
- You called one of the plugin's tools, or the person opened the page, and it worked.

## 8. A whole example: a JSON file edited in a form, and a Dashboard panel

The person asked: "give me a page that reads `data/items.json`, lets me edit it in a form and writes it back, plus a summary on the Dashboard." The file is a JSON array of flat objects (`[{ "name": "Milk", "done": false }]`). No build step: every file runs as written. Node must be on the person's `PATH`. In the workspace, keep your plugin's own `id` and `name` and merge these entries into its `plugin.json`. The tab's address is `/w/<workspace>/<tab id>`: if you rename the tab's `id` (`json-editor` here), change the panel's `navigate` too.

`plugin.json`:

```json
{
  "$schema": "https://papote.dev/schema/plugin/1.json",
  "id": "json-editor",
  "name": "JSON editor",
  "description": "Edits data/items.json in a form, and lends a summary panel to the Dashboard.",
  "version": "0.1.0",
  "api": 1,
  "power": true,
  "icon": "table",
  "backend": { "kind": "native", "run": ["node", "backend.mjs"] },
  "permissions": [
    { "item": "program:node", "why": "Runs the plugin's backend, backend.mjs" },
    "files.write:${workspace}/data"
  ],
  "tools": { "summary": {} },
  "contribute": {
    "shell.tab": [
      { "id": "json-editor", "title": "Items", "icon": "table", "view": "views/editor.js", "runtime": "page" }
    ],
    "dashboard.panel": [
      {
        "id": "items",
        "title": "Items",
        "icon": "table",
        "description": "How many items data/items.json holds, and how many are done.",
        "view": "views/summary.js",
        "runtime": "page",
        "width": 1,
        "height": "fit"
      }
    ]
  }
}
```

`backend.mjs`:

```js
// The JSON editor's backend: a power plugin's native backend, run as `node backend.mjs`.
// It speaks JSON-RPC 2.0 with Papote, one JSON message per line on stdin and stdout. Nothing
// else may go to stdout: log with console.error (stderr). No dependency, no build step.
//
// Handlers the views call with ctx.call: `load`, `save`, `summary`. One agent tool: `summary`.
import { createHash } from "node:crypto";
import { mkdir, readFile, rename, writeFile } from "node:fs/promises";
import path from "node:path";
import { createInterface } from "node:readline";

/** The file edited, relative to the workspace folder. */
const FILE = "data/items.json";
/** The most items the editor keeps. */
const MAX_ITEMS = 1000;

/** The workspace folder, absolute, as `initialize` gives it; null when the workspace has none. */
let folder = null;

const send = (message) => process.stdout.write(JSON.stringify(message) + "\n");
const answer = (id, result) => send({ jsonrpc: "2.0", id, result });
const fail = (id, code, message) => send({ jsonrpc: "2.0", id, error: { code, message } });
/** Tells every open view of this plugin something changed (`ctx.on("event")`). */
const tellViews = (name, data) => send({ jsonrpc: "2.0", method: "view.event", params: { name, data } });

/** A refusal the person should read: its message reaches the view as the call's error. */
class Refusal extends Error {}

function filePath() {
  if (folder === null) throw new Refusal("This workspace has no folder, so there is no file to edit.");
  return path.join(folder, ...FILE.split("/"));
}

/** What `save` compares, so it never overwrites a change made elsewhere since `load`. */
const versionOf = (text) => (text === null ? "missing" : createHash("sha256").update(text).digest("hex"));

async function readText() {
  try {
    return await readFile(filePath(), "utf8");
  } catch (error) {
    if (error.code === "ENOENT") return null;
    throw error;
  }
}

/** The items, checked: an array of flat objects (text, numbers, true/false, null). */
function checkItems(items, where) {
  if (!Array.isArray(items)) throw new Refusal(`${where} must be a JSON array of objects.`);
  if (items.length > MAX_ITEMS) throw new Refusal(`${where} holds more than ${MAX_ITEMS} items.`);
  items.forEach((item, i) => {
    if (item === null || typeof item !== "object" || Array.isArray(item)) {
      throw new Refusal(`${where}: item ${i + 1} is not an object.`);
    }
    for (const [key, value] of Object.entries(item)) {
      if (value !== null && !["string", "number", "boolean"].includes(typeof value)) {
        throw new Refusal(`${where}: item ${i + 1}'s "${key}" is a list or an object; this editor edits text, numbers and true/false only.`);
      }
    }
  });
  return items;
}

function parseItems(text) {
  if (text === null) return [];
  let value;
  try {
    value = JSON.parse(text);
  } catch (error) {
    throw new Refusal(`${FILE} is not valid JSON: ${error.message}`);
  }
  return checkItems(value, FILE);
}

async function load() {
  const text = await readText();
  return { file: FILE, exists: text !== null, items: parseItems(text), version: versionOf(text) };
}

async function save(params) {
  const items = checkItems(params.items, "items");
  const current = await readText();
  if (typeof params.version !== "string" || versionOf(current) !== params.version) {
    throw new Refusal(`${FILE} changed since it was loaded. Reload it, then make your changes again.`);
  }
  const target = filePath();
  const text = JSON.stringify(items, null, 2) + "\n";
  await mkdir(path.dirname(target), { recursive: true });
  // Written beside it, then renamed over it: a reader never sees half a file.
  const temporary = `${target}.${process.pid}.${Date.now()}.tmp`;
  await writeFile(temporary, text, "utf8");
  await rename(temporary, target);
  const version = versionOf(text);
  tellViews("changed", { version });
  return { version, count: items.length };
}

async function summary() {
  const { exists, items } = await load();
  const withDone = items.filter((item) => typeof item.done === "boolean");
  return {
    file: FILE,
    exists,
    count: items.length,
    done: withDone.length === 0 ? null : withDone.filter((item) => item.done).length,
  };
}

const TOOLS = [
  {
    name: "summary",
    description: `How many items ${FILE} holds, and how many are done.`,
    inputSchema: { type: "object", properties: {}, additionalProperties: false },
  },
];

async function handle(method, params) {
  switch (method) {
    case "initialize":
      folder = params._meta?.["papote/workspace"]?.folder ?? null;
      return { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "json-editor", version: "0.1.0" } };
    case "tools/list":
      return { tools: TOOLS };
    case "tools/call":
      if (params.name !== "summary") return { content: [{ type: "text", text: `No tool ${params.name}.` }], isError: true };
      try {
        return { content: [{ type: "text", text: JSON.stringify(await summary()) }] };
      } catch (error) {
        // A tool's own failure is a result with isError, not a JSON-RPC error.
        return { content: [{ type: "text", text: error.message }], isError: true };
      }
    case "load":
      return load();
    case "save":
      return save(params);
    case "summary":
      return summary();
    default:
      return undefined;
  }
}

createInterface({ input: process.stdin }).on("line", async (line) => {
  let message;
  try {
    message = JSON.parse(line);
  } catch {
    console.error("json-editor: a line that is not JSON");
    return;
  }
  const { id, method, params = {} } = message;
  // A notification (no id) needs no answer: `notifications/initialized`, `papote/settings.changed`…
  if (id === undefined || id === null || typeof method !== "string") return;
  try {
    const result = await handle(method, params);
    if (result === undefined) fail(id, -32601, `json-editor has no method ${method}`);
    else answer(id, result);
  } catch (error) {
    if (!(error instanceof Refusal)) console.error("json-editor:", error);
    fail(id, error instanceof Refusal ? 1 : -32603, error.message);
  }
});
```

`views/editor.js`, the tab:

```js
// The JSON editor's tab: a page view ("runtime": "page"). It runs in Papote's own window and
// draws with the DOM into `root`, its own shadow root. It is imported from a Blob URL, so it is
// one self-contained file: no `import` of another file. It reaches the file only through its
// backend: ctx.call("load") and ctx.call("save", { items, version }).

const STYLE = `
:host { display: block; overflow: auto; }
.page { font-family: var(--font); color: var(--text); background: var(--surface); padding: 16px; display: grid; gap: 12px; }
h1 { font-size: 1.1rem; margin: 0; }
.bar { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
button, input { font: inherit; color: inherit; }
button { border: 1px solid var(--border); background: var(--surface2); border-radius: 6px; padding: 4px 10px; cursor: pointer; }
button:disabled { opacity: 0.5; cursor: default; }
button.primary { border-color: var(--accent); color: var(--accent); }
input[type="text"], input[type="number"] { border: 1px solid var(--border); background: var(--surface); border-radius: 4px; padding: 3px 6px; min-inline-size: 6rem; }
table { border-collapse: collapse; }
th, td { border-block-end: 1px solid var(--border); padding: 4px 8px; text-align: start; }
th { color: var(--muted); font-weight: 600; }
.status { color: var(--muted); }
.status.error { color: var(--danger); }
`;

/** The message to show for a failed call: the backend's own words when it gave some. */
function errorText(error) {
  const data = error && typeof error === "object" ? error.data : undefined;
  if (data && typeof data.message === "string") return data.message;
  return String(error && typeof error === "object" && "message" in error ? error.message : error);
}

/** The kind of input a value gets. */
function kindOf(value) {
  if (typeof value === "boolean") return "boolean";
  if (typeof value === "number") return "number";
  return "text";
}

export function mount(root, ctx) {
  const el = (tag, props = {}, ...children) => {
    const node = document.createElement(tag);
    for (const [key, value] of Object.entries(props)) {
      if (key.startsWith("on")) node.addEventListener(key.slice(2), value);
      else if (key in node) node[key] = value;
      else node.setAttribute(key, value);
    }
    node.append(...children);
    return node;
  };

  const style = el("style", {}, STYLE);
  const page = el("div", { className: "page" });
  root.append(style, page);

  /** Papote's colours, from ctx.theme, as CSS variables of the page. */
  const paint = (theme) => {
    for (const [name, value] of Object.entries(theme.tokens)) page.style.setProperty(`--${name}`, value);
  };
  paint(ctx.theme);

  let items = [];
  let columns = [];
  let version = null;
  let dirty = false;
  let busy = false;

  // The parts drawn once; the table is drawn again when rows or fields change. A cell's edit
  // only updates the bar, so the field being typed in keeps its focus.
  const title = el("h1", {}, "data/items.json");
  const saveButton = el("button", { type: "button", className: "primary", onclick: () => void save() }, "Save");
  const reloadButton = el("button", { type: "button", onclick: () => void load() }, "Reload");
  const addItemButton = el("button", { type: "button", onclick: () => addItem() }, "Add item");
  const newField = el("input", { type: "text", placeholder: "New field", "aria-label": "New field name" });
  const addFieldButton = el("button", { type: "button", onclick: () => addField() }, "Add field");
  const statusLine = el("p", { className: "status", role: "status" }, "Loading…");
  const errorLine = el("p", { className: "status error", role: "alert" });
  const table = el("div");
  page.append(title, el("div", { className: "bar" }, saveButton, reloadButton, addItemButton, newField, addFieldButton), statusLine, errorLine, table);

  /** The bar as the state says: which buttons work, and one line of status or of error. */
  const showBar = (text, error = false) => {
    saveButton.disabled = busy || !dirty;
    for (const b of [reloadButton, addItemButton, addFieldButton]) b.disabled = busy;
    statusLine.textContent = error ? "" : text;
    errorLine.textContent = error ? text : "";
  };
  const edited = () => {
    dirty = true;
    showBar("Changed, not saved.");
  };

  const columnsOf = (list) => {
    const seen = [];
    for (const item of list) for (const key of Object.keys(item)) if (!seen.includes(key)) seen.push(key);
    return seen;
  };
  /** The kind of a column: that of its first value that is not null. */
  const columnKind = (key) => kindOf(items.map((item) => item[key]).find((v) => v !== null && v !== undefined));

  async function load() {
    busy = true;
    showBar("Loading…");
    try {
      const answer = await ctx.call("load");
      items = answer.items;
      columns = columnsOf(items);
      version = answer.version;
      title.textContent = answer.file;
      dirty = false;
      busy = false;
      drawTable();
      showBar(answer.exists ? `${items.length} items.` : `${answer.file} does not exist yet: Save creates it.`);
    } catch (error) {
      busy = false;
      showBar(errorText(error), true);
    }
  }

  async function save() {
    busy = true;
    showBar("Saving…");
    try {
      const answer = await ctx.call("save", { items, version });
      version = answer.version;
      dirty = false;
      busy = false;
      showBar(`Saved ${answer.count} items.`);
    } catch (error) {
      busy = false;
      showBar(errorText(error), true);
    }
  }

  function addItem() {
    const item = {};
    for (const key of columns) {
      const kind = columnKind(key);
      let empty = "";
      if (kind === "boolean") empty = false;
      else if (kind === "number") empty = null;
      item[key] = empty;
    }
    items.push(item);
    drawTable();
    edited();
  }

  function addField() {
    const name = newField.value.trim();
    if (name === "" || columns.includes(name)) return;
    columns.push(name);
    for (const item of items) item[name] = "";
    newField.value = "";
    drawTable();
    edited();
  }

  function cell(item, key, rowLabel) {
    const value = item[key];
    const kind = value === undefined || value === null ? columnKind(key) : kindOf(value);
    const label = `${key}, ${rowLabel}`;
    if (kind === "boolean") {
      return el("input", { type: "checkbox", checked: value === true, "aria-label": label, onchange: (e) => { item[key] = e.target.checked; edited(); } });
    }
    if (kind === "number") {
      return el("input", {
        type: "number", value: value ?? "", "aria-label": label,
        oninput: (e) => { item[key] = e.target.value === "" ? null : Number(e.target.value); edited(); },
      });
    }
    return el("input", { type: "text", value: value ?? "", "aria-label": label, oninput: (e) => { item[key] = e.target.value; edited(); } });
  }

  function drawTable() {
    if (columns.length === 0) {
      table.replaceChildren(el("p", {}, "No fields yet: add one, then add items."));
      return;
    }
    const head = el("tr", {}, ...columns.map((key) => el("th", { scope: "col" }, key)), el("th", { scope: "col" }, "Remove"));
    const rows = items.map((item, i) => {
      const rowLabel = `item ${i + 1}`;
      const remove = () => {
        items.splice(i, 1);
        drawTable();
        edited();
      };
      return el(
        "tr", {},
        ...columns.map((key) => el("td", {}, cell(item, key, rowLabel))),
        el("td", {}, el("button", { type: "button", "aria-label": `Remove ${rowLabel}`, onclick: remove }, "Remove")),
      );
    });
    table.replaceChildren(el("table", {}, el("thead", {}, head), el("tbody", {}, ...rows)));
  }

  const offTheme = ctx.on("environment", (env) => paint(env.theme));
  // The backend says the file changed: a save here (its version is then ours), or elsewhere.
  // While a call is out, its own answer says what happened.
  const offEvent = ctx.on("event", ({ name, data }) => {
    if (name !== "changed" || busy || data?.version === version) return;
    if (dirty) showBar("The file was saved elsewhere. Reload to see it; your changes here are not saved.", true);
    else void load();
  });
  void load();
  return () => {
    offTheme();
    offEvent();
  };
}
```

`views/summary.js`, the Dashboard panel:

```js
// The JSON editor's Dashboard panel: a page view lent to `dashboard.panel`. It draws only its
// content (the Dashboard draws the frame and the title). ctx.context is the Dashboard's
// `{ instance, dashboard, columns, rows, config }`; this panel needs none of it.

const STYLE = `
.panel { font-family: var(--font); color: var(--text); display: grid; gap: 6px; padding: 2px 0; }
.count { font-size: 1.6rem; font-weight: 600; }
.muted { color: var(--muted); }
.error { color: var(--danger); }
button { font: inherit; color: var(--accent); background: none; border: none; padding: 0; cursor: pointer; text-align: start; text-decoration: underline; }
`;

function errorText(error) {
  const data = error && typeof error === "object" ? error.data : undefined;
  if (data && typeof data.message === "string") return data.message;
  return String(error && typeof error === "object" && "message" in error ? error.message : error);
}

export function mount(root, ctx) {
  const panel = document.createElement("div");
  panel.className = "panel";
  const style = document.createElement("style");
  style.textContent = STYLE;
  root.append(style, panel);
  const paint = (theme) => {
    for (const [name, value] of Object.entries(theme.tokens)) panel.style.setProperty(`--${name}`, value);
  };
  paint(ctx.theme);

  const line = (className, text) => {
    const p = document.createElement("p");
    p.className = className;
    p.style.margin = "0";
    p.textContent = text;
    return p;
  };
  const open = document.createElement("button");
  open.type = "button";
  open.textContent = "Open the editor";
  // The plugin's own tab: /w/<workspace>/<tab id>.
  open.addEventListener("click", () => ctx.navigate(`/w/${ctx.workspace}/json-editor`));

  async function refresh() {
    try {
      const s = await ctx.call("summary");
      const count = line("count", String(s.count));
      const what = s.done === null ? `items in ${s.file}` : `items in ${s.file}, ${s.done} done`;
      panel.replaceChildren(count, line("muted", s.exists ? what : `${s.file} does not exist yet.`), open);
    } catch (error) {
      panel.replaceChildren(line("error", errorText(error)), open);
    }
  }

  const offs = [
    ctx.on("environment", (env) => paint(env.theme)),
    ctx.on("event", ({ name }) => { if (name === "changed") void refresh(); }),
    ctx.on("visible", () => { void refresh(); }),
  ];
  void refresh();
  return () => { for (const off of offs) off(); };
}
```

Then: `papote__reload_plugin_source {}` (or, the first time, add the source and propose the plugin), `papote__request_permission` for `program:node` and `files.write:${workspace}/data` if the reload lists them, call the tool `<plugin id>__summary` to check the backend, and place the panel with `dashboard__add_panel`.
