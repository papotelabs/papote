# @papote/plugin

Write Papote plugins in TypeScript. Dependency-free. Plugin backends are Rust WebAssembly components; this package offers the view toolkit and the contract's types.

| Import | For | Offers |
|---|---|---|
| `@papote/plugin/view` | a view (a tab, a card, a status item), run by the shell in a Web Worker | nodes and mutation records of the `ui-*` components, `call` to the backend, `init`, events, the backend's view events (`onViewEvent`), ping/pong, `dispose` |
| `@papote/plugin` | views and Papote's shell | the contract's types and constants: the worker↔shell messages, the component list, the backend types generated from Papote's Rust (`StatusValue`, `PluginCard`, `Tone`, the manifest's entries) |

It is a workspace package of the Papote repository, not published yet: a plugin in `plugins/` depends on it with `"@papote/plugin": "workspace:*"`. The plugin `plugins/demo` uses its views (`@papote/plugin/view`); its backend is a Rust WebAssembly component.

## A view

A view is one JavaScript module, bundled (`esbuild view.ts --bundle --format=esm --outfile=dist/view.js`; at most 2 MiB), named by a `view` path in plugin.json. The shell runs it in a Web Worker: it cannot touch the page, the socket or Papote's token.

```ts
// views/counter.ts
import { ROOT_ID, call, el, insert, onInit, onViewEvent, send, setText, text } from "@papote/plugin/view";

const count = text("…");
const button = el("ui-button", { tone: "primary", icon: "plus" }, ["Greet"], {
  press: async () => {
    const { greetings } = await call<{ greetings: number }>("count");
    send(setText(count, greetings));
  },
});

onInit(() => {
  send(insert(ROOT_ID, 0, el("ui-row", { gap: 2 }, [button, el("ui-text", {}, [count])])));
});

// The backend's pushEvent("greeted", { greetings }): follow it without a call. Check the data.
onViewEvent("greeted", (data) => {
  const greetings = (data as { greetings?: unknown } | null)?.greetings;
  if (typeof greetings === "number") send(setText(count, greetings));
});
```

- **`el(tag, props, children, on)`** builds an element: `tag` and `props` are typed by component (`ComponentProps`), strings and numbers in `children` become text nodes, `on` holds handlers of its events (`press`; a text field's `input` and `submit`, each handler getting `(payload, seq)`). **`text(data)`** builds a text node; keep it to change it.
- **`richText(text, parts)`** turns a translated sentence that holds elements into `el` children, so the sentence stays one string a translator can reorder: `el("ui-text", {}, richText(t("signIn"), { command: el("ui-code", {}, ["claude auth login"]), providers: () => el("ui-link", { href }, ["Providers"]) }))` for `"Run {command} in a terminal, then press Detect in {providers}."`. Each `{name}` becomes `parts[name]`: a string or number joins the text around it (fill values and nodes in one pass, so a value holding `{…}` is never read again), a function is called at each use, a node may be used once (a second use throws: give a function). A placeholder missing from `parts` stays as written. Fill placeholders of the same sentence with your `t()` and then `richText` only when `t()` leaves unknown names as written, as the demo's does; or give the catalogue a `rich(key, parts, vars)` that formats `vars` and passes them with `parts`, as the Claude plugin's `views/strings.ts` does.
- **Layout:** `ui-stack` (a column) and `ui-row` take `gap` and an inset, `pad`, both steps of the spacing scale, `0` to `6` (`--space-1` 0.25rem, `2` 0.5rem, `3` 0.75rem, `4` 1rem, `5` 1.5rem, `6` 2rem). `pad` insets all four sides; `padInline` (start and end) and `padBlock` (top and bottom) each override it on their axis. Absent, or any other value, there is no inset. Both take `align` (`start`, `center`, `end`); a row also `justify` (`start`, `between`, `end`) and `wrap`. A head row over a filling tab's content (which runs edge to edge): `el("ui-row", { justify: "between", padInline: 3, padBlock: 2 }, […])`.
- **`insert(parent, index, node)`**, **`remove(parent, index)`**, **`setText(node, data)`**, **`setProp(node, name, value | null, seq?)`** build the four mutation records; `parent` is an element or `ROOT_ID`. **`send(...records)`** sends them in one message: one batch per update.
- **A removed node cannot come back.** `remove` drops the handlers of the whole removed subtree, and the shell forgets it; `insert`, `setText`, `setProp`, `command`, `remove` with it as parent, or `el` with it as a child then **throw** for any node of that subtree (`insert: ui-tree n32 was removed; a removed node cannot be used or inserted again, build a new one`). To show it again (one side of a tab swapped for another), build a new node from the state you kept. Nodes built but not yet inserted are unaffected.
- **`call<T>(handler, args, options?)`** calls a backend handler; the promise resolves with its value (typed as you assert) or rejects with a `CallError { code, message, data? }`. `data` is the handler's own error `data` when it was a JSON object of at most 4 KiB (`{ reason: "needs-approval" }`), so the view can branch on why; absent otherwise. A handler has 15 s to answer.
  - **A long call:** `call("index", { root }, { onProgress: ({ progress, total, message }) => … })` asks for the handler's progress (the backend sends it with `Outbox::progress`). Each report runs `onProgress`, in order and all before the promise settles (at most 4 a second), and gives the handler another 15 s from then, 10 minutes at most in all (then `CallError` `-32005`). `onProgress` is not run once the call settled or the view went away; a throw in it fails the view. Without `onProgress` the call is sent and timed as before.
- **`onViewEvent(name, (data) => …)`** runs each time this plugin's backend sends the event `name` with `pushEvent` (the shell's `view-event` message), from `init` on; several handlers of one name all run, in the order added. Every running view of the plugin in the workspace gets it, whatever its slot. Nothing is replayed: read the current state with `call` in `onInit`. `data` is `unknown`: check it.
- **`onInit((context, init) => …)`** runs when the shell is ready: `context` is `{ tab }` in a tab (`TabContext`), `{ id, kind, data }` in a card (`CardContext`: check `data`, a card saved by an older version may differ), `{ id }` in a status item. `init.size` is the slot's size class: a status-bar item's is always `compact`; a top-bar item's (`area` `header` or `workspace`) is the top bar's, so `compact` means a phone. **`onDispose(fn)`** runs when the view goes away.
- **`environment()`** answers `{ size, theme, locale }` as the shell last told them (`null` before `init`); `size` is the slot's size class, `compact`, `regular` or `wide`, never pixels. **`onEnvironmentChange((environment, changed) => …)`** runs when the shell resends `init` because one of them changed (the slot was resized, the person switched theme or language); `changed` lists which. The view is not remounted and `onInit` does not run again: change the layout with records. The first `init` does not call it: read `init.size` in `onInit`.
- Pings are answered for you. What `onInit`, `onDispose`, `onViewEvent`, `onEnvironmentChange` or a handler throws (or rejects with) fails the view: the shell stops it and shows the error with Reload. **`fail(message)`** does the same on purpose. A record the shell refuses is logged to the console.
- **`viewState`**: the view's own small store, kept by Papote for its plugin in its workspace across restarts (a sort, a collapsed group, a last filter), shared by every view of the plugin there. `viewState.get<T>(key): Promise<T | undefined>`, `viewState.getAll(keys?): Promise<Record<string, unknown>>`, `viewState.set(key, value): Promise<void>` (`null` removes the key). Keys are 1 to 64 characters of `[A-Za-z0-9._-]`; a value is any JSON of at most 16 KiB (sent as its JSON: a `Date` comes back a string); at most 200 keys and 256 KiB in all. Rejects with a `CallError`: `invalid` (checked before sending), `no-workspace`, `disposed`, or the core's `-32602` (a limit) and `-32001` (the plugin is not added). Check a value's shape after `get`: an older version of the view may have written it.
- **`saveConfig(config)`**: in a view another plugin hosts (a Dashboard panel), asks the host to save `config` as the view's settings. Resolves once saved; rejects with a `CallError` (`no-host`, `timeout`, `refused`, `disposed`).
- **`onContext(fn)`**: runs `fn(context)` each time the shell sends the slot's context again (a tab's `path` and `query` moved; in a pane, the work area; in a hosted view, the new `config`).
- **`navigate({ path?, query?, route?, replace? })`**: changes the address: in a tab `path` (an array of segments) and `query` replace its part, `route` goes to any in-app address (a pane and a status item take `route` only; a status item's open popovers and menus then close, with `close { reason: "navigate" }`, as they do whenever the address moves); `replace: true` for hints and scrolling, so Back skips them. **A view lent to another plugin's slot** (a Dashboard panel) takes `route` too, and moves the address itself, not through its host: to its own plugin's tab (`navigate("/w/dev/acme/runs/r1")`, or `navigate(workspaceLink(["acme", "runs", "r1"]))` without the slug), to any other page of the workspace, or to its plugin's settings (`navigate(settingsRoute("token") ?? "")`). Its `path` and `query` are ignored: they are a tab's own part of the address. A card is not listened to.
- **`viewWorkspace()`** answers `{ slug, name }`, the workspace the view is drawn in, as it was when the view started (`init.workspace`, also in `onInit`'s `init`), in every slot: a tab, a pane, a status item, a card, a viewer, a Dashboard panel. `null` before `init`, and from a shell older than it. `init.plugin` is the view's own plugin id. A panel that links to its tab writes `/w/${viewWorkspace()?.slug}/<tab>/<path>`, or `workspaceLink([tab, ...path])`, which needs no slug.
- **`settingsRoute(key?)`** answers the route of this view's own plugin's settings page in its workspace, `/settings/plugins/<plugin>?ws=<slug>`; with `key`, `#setting-<key>`, which Settings scrolls to and rings (opening Advanced when the setting is there). Use it as a `ui-link` `href` or a `navigate` route, so an error can say "Check the token in Settings": `el("ui-link", { href: settingsRoute("token") ?? "" }, ["Settings"])`. `null` before `init` or from an older shell. `pluginSettingsRoute(workspace, plugin, key?)` (also in `@papote/plugin`) builds it for any plugin; `workspaceLink(["settings", "plugins", id])` plus `#setting-<key>` is the same page written without the slug.
- **`toast(text, options?)`**: shows a toast with at most one action (`{ label, run?, open? }`); answers its id, which a later `toast` may pass to replace it. `open` is an `https:` address the shell opens in the system's browser when the person presses the button (the button shows the host, `github.com ↗`, and the whole address on hover): `toast("Papote 0.2 is out", { action: { label: "Release notes", open: "https://github.com/papotelabs/papote/releases" } })`. An `open` that is not a well-formed `https:` address is dropped with a console warning, and the action with it when it has no `run`.
- **Leaving the view: an address, the clipboard.** A view has no window and no clipboard; the shell does these for it, only on the person's press.
  - **On a menu item, no code:** a `ui-menu-item` with `open: "https://…"` opens that address when chosen, showing its host under the label and the whole address on hover; with `copyText: "…"` it puts that text on the clipboard (needs `capability:clipboard.write`). An `open` that is not `https:`, both props at once, or a `copyText` without the grant draws the item disabled, with a console warning. The item's `select` is still sent when you listen to it. A failed copy is said by the shell in a toast; saying "Copied" is yours.
  - **`openExternal(url): Promise<void>`**, from an event handler: opens an `https:` address. The shell honours it only within about a second (`ACT_GESTURE_MS`, 1000 ms, `ui-capture`'s window) of a press or key of the person's that reached this view as an event or a toast action, and one address per press. Rejects with a `CallError`: `not-https` (checked before anything is sent), `no-gesture`, `open-failed`, `disposed`. No grant is needed: the person pressed something of yours.
  - **`copyText(text): Promise<void>`**, from an event handler: puts `text` on the clipboard. Needs `capability:clipboard.write` (the shell checks the grant it serves) and the same press. Rejects with a `CallError`: `too-large` (over `COPY_TEXT_MAX_BYTES`, 999,000 bytes as the text travels, its JSON in UTF-8: a quote or a newline counts 2; checked before sending), `not-granted`, `no-gesture`, `clipboard-failed`, `disposed`. A copy of a fixed text the person sees is better a `ui-copy-button`.
  - Call them straight from the handler, not after awaiting a backend `call` (a slow answer leaves the second), and handle the refusal: a handler's rejected promise fails the view. `press: () => copyText(pid).then(() => toast("Copied"), (e: CallError) => toast(e.message, { tone: "danger" }))`.
- **Asking the person through Papote: a conversation, a notification, the end of a turn.** The shell sends these with the view's own workspace and plugin; a view never names them.
  - **`proposeConversation({ agent, task, title?, workingFolder? }): Promise<{ conversation }>`**, from an event handler: a new conversation of the view's workspace for `agent` (`assistant`, `<plugin>.<agent>`), `task` (at most `PROPOSE_TASK_MAX`, 20,000 characters) put in its composer unsent, `title` (one line, at most 120) or one made from the task, `workingFolder` (an absolute folder, the workspace folder or inside it). The shell opens it in the panel with "Proposed by <plugin> — review the task, then Send"; nothing is sent by itself. Honoured only within about a second of the person's press in the view, as `openExternal`, and one proposal per press. Resolves with the new conversation's id. Rejects with a `CallError`: `invalid` (a field of the wrong type or over its limit, checked before sending), `no-gesture`, `no-workspace`, `disposed`, or the core's own code and words: `-32602` for an agent the workspace lacks (the message lists those it has), `-32001` for a folder outside the workspace or more than ten a minute. `press: () => proposeConversation({ agent: "rust.debugger", task: "Find why the last run failed." }).catch((e: CallError) => toast(e.message, { tone: "danger" }))`.
  - **`notify({ title, body?, action?: { label, route } }): Promise<void>`**: a bell entry "<Plugin>: <title>", with a toast, a sound and a desktop notification as the person's settings say. `title` one line of 1 to 120 characters, `body` at most 2,000, `action.label` 1 to 40; `action.route` a page of the view's own workspace: `papote:<route>` (what `workspaceLink` builds), `/w/<workspace>/…`, or a `show:` link. Pressing the entry, its button or its desktop notification opens that page. No press needed; five a minute at most. Rejects with a `CallError`: `invalid` (also a route of none of those forms), `no-workspace`, `disposed`, or the core's `-32602` / `-32001` (a link outside the workspace, the rate). `notify({ title: "Build finished", body: "3 warnings", action: { label: "Open runs", route: workspaceLink(["runner", "runs"]) } })`.
  - **`onTurnEnd(handler): () => void`**: runs `handler({ conversation, outcome })` each time a turn of a conversation of the view's workspace ends: `completed` (the agent replied, the person's turn), `closed` (the agent ended the conversation), `stopped` (the person stopped it); never for a turn waiting on a card. Answers what removes the handler. The shell relays turn ends only to a view that has one (its first handler sends `watch-turns { on: true }`, removing the last `on: false`), so other views are not woken. Nothing is replayed: a view that starts later reads what it needs with `call`. A throw fails the view, as in `onInit`.
- **`announce(text, { assertive? })`**: says `text` to a screen reader without showing it, polite unless `assertive`.
- **`virtualRows(options)`**: keeps the rows of one `ui-list` for you: `count()` is the row count, `row(index)` builds row `index` (or answers null when it cannot yet), so a long list holds only the rows on screen.
- **`workspaceLink(segments, query?)`** (also in `@papote/plugin`): a `ui-link` `href` to a page of the workspace the view is drawn in, e.g. `workspaceLink(["settings", "plugins", "runner"])`.
- **`createView(port)`** gives the same toolkit on a port of your own (a fake one in tests).

A `ui-text-field` draws its `label` above it; with `labelHidden: true` the label is only its accessible name and the `placeholder` stands in the field (a filter at the top of a popover). `search: true` makes it a filter: a search icon at its start, and Escape empties it while it has text; the next Escape reaches its popover or dialog, which closes (open suggestions close first, the same way). `keyHint` shows a key at its end, as a hint only (`"Esc"`, at most 12 characters): `el("ui-text-field", { label: "Filter branches", labelHidden: true, placeholder: "Filter branches", search: true, keyHint: "Esc" })`. A `ui-link` inside a `ui-text` or `ui-heading` takes that text's size; standing alone in a row or a stack, the body text's.

Text fields belong to the shell: what the person types shows at once, and each `input` carries a `seq`. To set a field's value, pass the `seq` of the latest input you saw to `setProp(field, "value", v, seq)`; a value for an older input is dropped. Left out, `setProp` passes the latest `seq` the field has had, so a value you set on your own (clearing the field) shows unless the person typed since.

A `ui-list` or `ui-tree` selection works the same way: the shell shows the person's choice at once and sends `select { key, index, via, mods, selected, anchor? }` with a `seq`. `via` is `click` (a left click, Ctrl or Shift in `mods`), `key` (arrows, Home/End, Page Up/Down, Space, type-ahead) or `menu` (a right-click on a row not yet selected): act on `click` alone to open a folder on one click without opening each one arrowed past. To select a row on your own (a file opened elsewhere), `setProp(list, "selected", [key])` without a `seq`, with `focusKey` and a new `scrollTo` to bring it into view.

### Choices, pickers, pane rails and splitters

A choice the person makes is shown at once (the shell sets the prop in the tree), then sent as the event; set the prop back if you refuse it. An option of a radio group or a list box is a `ChoiceOption` `{ value, label, detail?, badge?, badgeTone?, icon?, disabled?, trailing?, group? }`: `detail` is a second line (or a note at the end of a list item), `badge` a short mark (`default`, `Recommended`). A list box alone draws `trailing`, plain muted text at the end of the row (`↑3 ↓1`, `2 days`), and `group`, the `key` of the heading it is listed under.

| Tag | Props | Event | For |
|---|---|---|---|
| `ui-radio-group` | `value`, `options`, `label` (its accessible name), `disabled` | `change { value }` | one choice among a few, each shown in full (a setting's options) |
| `ui-listbox` | `value`, `options` (at most 500), `label`, `disabled`, `mono` (labels in the code font), `check` (`start`: the chosen item's check in a leading column, where the others show their `icon`; `end`, the default: after the label), `groups` (`ListboxGroup[]` `{ key, label, trailing? }`, at most 50) | `change { value }`, also when the chosen item is chosen again | a list of items with an icon, a label and a note: inline, or in a `ui-popover` as a picker |
| `ui-chip` | `caret`, `size` (`large`), `label` (its name, cut with an ellipsis when the chip is too narrow), `mono` (the label in the code font), `dashed` (a dashed border), `maxWidth` (in rem, 4 to 40), besides `icon`, `tone` (`warning`, `danger`, `success`: filled in the tone), `selected`, `disabled` | `press` | with `caret`: the trigger of a picker; its children (counts, a badge) follow the label and may be any nodes |
| `ui-rail` of `ui-rail-item`s (and `ui-divider`s) | rail: `label`, `side` (`start`, `end`), `orientation` (`vertical`, `horizontal`: a bottom bar with labels). Item: `key`, `label`, `icon`, `detail` (its tooltip's second line), `badge` (4 characters), `badgeTone`, `pressed`, `lent` | `select { key }` on the rail; you set `pressed` | a bar of buttons that show or hide panes |
| `ui-splitter` | `label`, `value` (the first region's share, percent, 50), `min`, `max` (10, 90), `direction` (`row`, `column`) | `change { value }` when a drag ends or a key moves the bar | two regions (its first two children) and a bar between them |
| `ui-checkbox` | `detail`, `badge`, besides `checked`, `indeterminate`, `label`, `disabled` | `change { checked }` | a choice of "choose any" drawn like a radio's |

A picker is three nodes: the chip, a popover anchored on it, and the list in the popover. Close the popover when the list says `change`:

```ts
const chip = el("ui-chip", { caret: true }, ["In dev"], { press: () => send(setProp(pop, "open", true)) });
const list = el("ui-listbox", { label: "Workspace", value: "dev", options: [{ value: "dev", label: "dev", icon: "folder", detail: "with its plugins" }] }, [], {
  change: ({ value }) => send(setProp(pop, "open", false), setText(chipText, `In ${value}`)),
});
const pop = el("ui-popover", { anchor: chip.id, label: "Where it lives" }, [list], { close: () => undefined });
```

A list of branches, in groups, as Git's branch switcher draws it: a heading is drawn before each run of options with its `group`, with its `trailing` at the right; a disabled option is greyed and still read. ↑ ↓ move across the groups.

```ts
const branches = el("ui-listbox", {
  label: "Branches", value: "main", mono: true, check: "start",
  groups: [{ key: "local", label: "Local branches", trailing: "5" }, { key: "remote", label: "Remote branches", trailing: "without a local one" }],
  options: [
    { value: "main", label: "main", detail: "origin/main", trailing: "↑3 ↓1", group: "local" },
    { value: "fix/runner-restart", label: "fix/runner-restart", detail: "in the worktree of “Fix runner restart race”", icon: "lock", disabled: true, group: "local" },
    { value: "origin/fix/ci-cache", label: "origin/fix/ci-cache", detail: "new local fix/ci-cache, tracking it", trailing: "5 h", icon: "globe", group: "remote" },
  ],
});
```

A `ui-panel` with a `tone` (`danger`, `warning`, `success`, `primary`) is a notice box: filled and bordered in the tone, its text and links in the tone's colour, padded, its children 4 px apart, as tall as its content: a refused action (`danger`), an operation under way (`warning`). Without a tone, or `neutral`, it is the framed surface, unpadded. `el("ui-panel", { tone: "danger" }, [el("ui-text", { size: "small", emphasis: "high" }, ["Can't switch to release/0.4"]), el("ui-text", { size: "small" }, ["It would overwrite uncommitted changes."])])`.

A popover is as wide as its content, from 14rem to 26rem. `width` (in rem, 10 to 40; any other value is none) fixes it, so it stays steady as its content changes (a filtered list); it is never wider than the window. `compactWidth: "fill"` makes it the window's width less its margins at compact size, as a picker under a top-bar chip on a phone: `el("ui-popover", { anchor: chip.id, label: "Branches", width: 23, compactWidth: "fill" }, …)`. While a popover or menu is open, its anchor's `ui-tooltip` is hidden, and it shows again only once the pointer comes back over the anchor after it closed.

The keys are the shell's: a radio group's arrows move the choice; a list box's ↑ ↓ Home End and a typed letter move among the items, Enter or Space chooses; a rail's arrows along it, Home and End move among its buttons; a splitter's ← → (↑ ↓ when stacked), with Shift by ten, Home and End resize. None of them reaches the view but the event.

### A Markdown document

`ui-markdown` draws a Markdown text (a README, a wiki page) in the shell: `{ text, path? }`, no children. `text` is CommonMark with GitHub's tables, task lists, strikethrough and autolinks, at most 512 KiB (`MAX_MARKDOWN_TEXT`; the rest is cut and the shell says so). Raw HTML shows as text and no image is loaded: each shows its alt text. `path` is the document's own path; relative links resolve against its folder. In a tab's main area it fills the room left and scrolls alone.

An `https:` link opens outside Papote, and a `#anchor` of one of its headings (`#install` for `## Install`) is scrolled to by the shell. Any other local link the person follows is sent as `link { href, path?, anchor? }` (`MarkdownLinkPayload`): open `path` yourself, or ignore it. `file:`, `http:` and `mailto:` links are drawn as text.

```ts
const doc = el("ui-markdown", { text: readme, path: "docs/README.md" }, [], {
  link: ({ path, anchor }) => { if (path) openFile(path, anchor); },
});
```

### Keeping a tab's place

A view that reopens a tab can put it back where the person left it.

- **`ui-markdown`** sends `scroll { block, top, anchor? }` (`MarkdownScroll`, at most every 100 ms, while it scrolls itself): `block` the top-level block at the top edge (from 0), `top` the pixels of it hidden above, `anchor` the last heading at or above the edge. Give it back as the prop `scrollTo { block, top, seq }` (`MarkdownScrollTo`), followed once per new `seq` once the text of the same update is drawn, so it may come with the reloaded `text`. Without `block`, `{ anchor, top?, seq }` goes to that heading: the safer way back when the text changed.
- **`ui-code-editor`** sends `scroll { first, last, top }` (`EditorScroll`): the lines on screen and the pixels of `first` hidden above. Go back with `command(editor, "reveal", { line: first, align: "start", top, cursor: false })`, exact to the pixel, and `select { anchor, head, focus: false, scroll: false }` to restore the selection without moving the view or taking the focus. Commands sent before the text is drawn wait and run in order: the last one that scrolls wins.

```ts
const doc = el("ui-markdown", { text: readme, path: "README.md", ...(saved ? { scrollTo: { ...saved, seq: 1 } } : {}) }, [], {
  scroll: (place) => { saved = { block: place.block, top: place.top }; },
});
```

### Rows that move, row events, submenus, cards and badges

- **Moving rows.** A `ui-list` (not a `ui-tree`) or a `ui-table` with `reorderable: true` shows a grip on each row; the person drags a row, or presses Alt+↑/↓ on the focused one, and the view hears `reorder`: `{ key, from, to }` on a list (indexes in the whole list), `{ key, from, to, before }` on a table (indexes among its rows that move: those with a `key`, neither `span` nor of a `kind`; `before` the movable row it now stands before, `null` at the end). **You own the order**: the shell moves nothing. Send the rows in their new order (a list: the row at its new `index`); once it sees the row there, it says the move aloud and puts the focus back on it. Ignore a move you refuse: nothing changes. `ui-item-list` keeps its own `reorderable` (`{ keys, index, before }`, the selection moves together).
- **Table rows.** A row with a `key` takes focus (one Tab stop for the table, ↑ ↓ move) once the table is `selectable` or `reorderable`, names a `menu`, or listens to `rowclick` or `rowcontextmenu`. `rowclick { key, via }`: a click on the row (not on a control in it), or Enter or Space (`via: "key"`). `rowcontextmenu { key, x, y, via }`: a right-click, the Menu key or Shift+F10; `x`, `y` are the view's, for a `ui-menu`'s `at`. With `menu: "<place>"` on the table the shell opens that `shell.menu` place with the row's `menuContext` instead, and sends no `rowcontextmenu`. Enter still sends `activate`, Space still selects a `selectable` table's row.
- **A row across all columns.** `el("ui-table-row", { key: "r1-log", span: true, detailOf: "r1" }, [el("ui-log", …)])` is one cell over every column holding any nodes: an expanded log under its run. Send it right after its row; with `detailOf`, that row tells a screen reader it controls this one (give it `expandable` and `expanded`). Keep span rows out of a `virtual` table: it sizes its rows by the first.
- **Menus.** `el("ui-menu-heading", { label: "Run" })` names the items after it, up to the next heading: not an item (arrows pass over it), the name of their group. A `ui-menu-item` holding items is a submenu, marked `›`: a click, hovering, Enter, Space or → opens it beside the item, ← or Escape closes it. Opening it sends nothing; choosing an item inside closes the whole menu. At most `MAX_MENU_DEPTH` (3) levels: deeper is refused (`bad-node`).
- **Cards.** `ui-card` is a bordered box. Its `title` is optional: without a title, a `ui-card-header` or `ui-card-actions` it has no head. A `ui-card-header` child (one) stands in the head instead of `title` and `subtitle`. `label` names a card without a title.
- **Badges.** `ui-badge` takes `icon` (a Lucide name) and `mark: true`, a dot in its tone before the text (`● Running`), decorative.

```ts
const runs = el("ui-table", { label: "Runs", columns, reorderable: true }, rows, {
  rowclick: ({ key }) => { toggleLog(key); },
  rowcontextmenu: ({ key, x, y }) => { openRunMenu(key, x, y); },
  reorder: ({ key, to }) => { moveRun(key, to); redraw(); },
});
```

### A page header: `ui-page-header` and `ui-page-toolbar`

Every tab and sub-view starts with one `ui-page-header`: the shell draws the title (a one-line heading, the same size everywhere), a `badge` and `icon` before it, a quiet `meta` line under it, fixed padding and a divider. Put the view's controls and actions in one `ui-page-toolbar` inside it: its children are the controls (drawn small, 32 px high; a `ui-select` shows its label inline), its `items` the actions, folded into ⋯ as a `ui-toolbar`'s (give them `show: "auto"`). Richer facts go in a `ui-page-meta` child. When narrow, the actions fold first, then the controls move to a row of their own, then the title is cut (`truncate: "middle"` keeps a path's file name).

```ts
el("ui-page-header", { title: path, truncate: "middle", badge: { label: "M", tone: "warning" }, meta: t("modified") }, [
  el("ui-page-meta", {}, [el("ui-text", { tone: "success" }, ["+28"]), el("ui-text", { tone: "danger" }, ["−29"])]),
  el("ui-page-toolbar", { label: t("fileActions"), overflowLabel: t("more"), items: [
    { key: "editor", label: t("openInEditor"), icon: "file-pen", show: "auto" },
    { key: "refresh", label: t("refresh"), icon: "refresh-cw", iconOnly: true },
  ] }, [
    el("ui-segmented", { label: t("layout"), value: "split", options: layouts }, [], { change: onLayout }),
    el("ui-select", { label: t("whitespace"), value: ws, options: whitespace }, [], { change: onWhitespace }),
  ], { press: ({ key }) => act(key) }),
]);
```

### An image: `ui-image`

`ui-image` shows a raster image or an SVG (`ImageProps`, `packages/plugin/src/image.ts`). No children. The bytes never go through the view: a view's message over 1,000,000 bytes stops it. The shell calls your plugin's own handler `source` with `args` itself, as `ui-diff` reads a side, and calls it again whenever `rev` changes.

| Prop | Type | Meaning |
|---|---|---|
| `label` | string | Required, not blank: the image's alt text. |
| `source` | string | A handler of the view's own plugin (`preview.image`). |
| `args` | object | Passed to the handler (Files: `{ path }`); `{}` when left out. |
| `rev` | string \| number | When it changes, the shell fetches again (Files: the file's version, so the preview follows the file on disk). |
| `fit` | `"contain"` \| `"none"` | `contain` (the default) fits the image in its box, centred, never scaled past its natural size. `none` shows it at its natural size, scrollable (the box then takes the keyboard focus). |
| `backdrop` | `"plain"` \| `"checker"` | `checker` shows transparency on a checkerboard; `plain` is the default. |

The handler answers `{ mime, data }` (`ImageAnswer`) in one call, with no chunking. `mime` is one of `IMAGE_MIME_TYPES`: `image/png`, `image/jpeg`, `image/webp`, `image/gif`, `image/svg+xml`. `data` is standard base64 with its `=` padding, at most `MAX_IMAGE_BYTES` (2,621,440 bytes, 2.5 MiB) once decoded, which keeps the answer under a handler's 4 MiB line. Check a file's size against `MAX_IMAGE_BYTES` before you read it. The shell draws the image only as `<img src="data:…;base64,…">`. An SVG is never inlined, so its scripts never run. `checkImageAnswer(answer)` runs the shell's own checks, and `imagePropsProblem(props)` says why props cannot fetch.

Events (`ImageEvents`):
- `load { width, height }`: the image is drawn, at this natural size. Sent for each fetch.
- `error { code, message }`: no image could be shown. `code` is one of these:
  - `bad-props`: no `label`, a `source` that is no handler name, `args` that is not an object, or a `rev` that is neither text nor a number.
  - `bad-answer`: the answer is not `{ mime, data }`.
  - `bad-mime`, `bad-base64` or `too-large`: the answer was refused.
  - `decode`: the browser could not draw the image.
  - The handler's own code.

  The shell shows a short line in the image's place. While the image loads, a quiet "Loading the image…" stands there.

```ts
el("ui-image", { label: name, source: "preview.image", args: { path }, rev: version, backdrop: "checker" }, [], {
  load: ({ width, height }) => { setSize(`${width} × ${height}`); },
  error: ({ code, message }) => { if (code === "too-large") offerOpenOutside(path); else log(message); },
});
```

### An embedded page: `ui-frame`

`ui-frame` shows a page of another site in a view (`FrameProps`, `packages/plugin/src/frame.ts`). Any plugin may use it; no children, no events.

| Prop | Type | Meaning |
|---|---|---|
| `src` | string | An `http:` or `https:` address whose origin the plugin's grant has as an `embed:` item (exact, or `:*` for any port). Never Papote's own pages. |
| `title` | string | Required: the frame's name for a screen reader. |
| `height` | number | In rem, kept within `FRAME_HEIGHT` (4 to 80); absent, it fills its box. |
| `allow` | string[] | Permission policy features (`fullscreen`, `clipboard-write`); only those the manifest's `frames` gives the origin are set. |
| `sandbox` | boolean | A power plugin's frame is sandboxed only when this is `true`; any other plugin's always is. |

```ts
// plugin.json: "permissions": ["embed:https://grafana.example.com"],
//              "frames": { "https://grafana.example.com": { "allow": ["fullscreen"] } }
el("ui-frame", { src: "https://grafana.example.com/d/build", title: "Build times", height: 24, allow: ["fullscreen"] });
```

A `src` that is not granted is drawn as "This frame was not shown. …", and the view is sent an `error` of code `bad-frame`.

## A page view (power plugins only)

A power plugin's view entry with `"runtime": "page"` runs in Papote's own window instead of a worker, with every web API, and draws with the DOM itself. The manifest reader refuses it without `"power": true`; the shell runs it only when the plugin's grant records `power`, and never in safe mode. The types are in `@papote/plugin` (`@papote/plugin/page`, `packages/plugin/src/page.ts`, type-only exports): the module is a `PageModule`.

```json
{ "id": "board", "title": "Board", "view": "views/board.js", "runtime": "page" }
```

```ts
// views/board.ts, bundled to views/board.js
import type { PageContext } from "@papote/plugin";

export function mount(root: ShadowRoot | HTMLElement, ctx: PageContext) {
  const out = document.createElement("output");
  root.append(out);
  const show = (context: Record<string, unknown>) => { out.textContent = `${ctx.plugin} in ${ctx.workspace}: ${JSON.stringify(context)}`; };
  show(ctx.context);
  const stop = ctx.on("context", show);
  ctx.signal.addEventListener("abort", () => { console.log("the view went"); });
  return stop;
}
```

- **`mount(root, ctx)`** draws into `root`: an open shadow root of the view's host element `<papote-view>`, or the host itself for an entry with `"shadow": false`. It answers nothing, a cleanup (`PageCleanup`, run when the view goes), or a promise of either. A throw or a rejection fails the view: its place shows the failure line with **Reload**, as a worker view's.
- **`PageContext`**: `api` (`VIEW_API`), `slot`, `context`, `theme`, `locale`, `size` (the last four read as they are now), `workspace` (the slug), `workspaceName` (its name as when the view started; absent from an older shell), `plugin`.
  - `call(handler, args?)`: a handler of the plugin's backend; rejects with its error.
  - `toast(toast)`: a `PageToast`, a worker toast's fields with `onAction` run when its action is pressed.
  - `navigate(to)`: a route string, or a worker `navigate`'s fields; checked as a worker's, a refused one moves nothing.
  - `on(name, fn)`: `context`, `environment` (`{ size, theme, locale }`), `visible`, `hidden`, `event` (`{ name, data }` from the backend's `view.event`); answers what stops listening. A callback that throws or rejects fails the view.
  - `signal`: an `AbortSignal` aborted when the view goes.
  - `frame(options)`: a checked `ui-frame` element (`PageFrameOptions`, the props above), or the refusal line.
  - `papote?`: the `PapoteHost` below, when the plugin's `ui.hooks` declares any.
  - `original?`: in a `ui.replace` view with `"mode": "wrap"`, the element holding the shell's own view, in the host's light DOM; place it with a `<slot>`.
  - `emit?(name, payload?)`: in a view that replaces a component (`ui.replace` of a `ui-<tag>`, whose `context` is `{ tag, props }`), sends the node's event to the worker view that drew it.
- An error the window reports from the module's own file (`error`, `unhandledrejection`) fails the view too.

## Papote's interface: `PapoteHost` (power plugins only)

A power plugin's `ui.hooks` in plugin.json declares which parts of Papote its page code may follow (`"read"`) or follow and drive (`"write"`). Its page views get them as `ctx.papote`, and its `ui.module` as the argument of `start` (`UiModule`). A namespace is there only when declared; its writers (marked *write*) only with `"write"`.

| Namespace | Members |
|---|---|
| `navigation` | `current()`, `onChange(fn)`; *write* `go(to, { replace? })`, `to` an address of Papote's starting with `/` |
| `workspaces` | `list()` (`{ slug, name }`), `current()`, `onChange(fn)`; *write* `open(slug)` |
| `tabs` | `list()` (`{ id, title, plugin? }`), `current()`, `onChange(fn)`; *write* `open(id)` |
| `conversations` | `list()` (`{ id, title, updated }`, most recent first), `current()`, `onChange(fn)`; *write* `open(id)`, `start({ prompt? })` (opens the New conversation form, never sends) |
| `theme` | `mode()`, `tokens()`, `onChange(fn)`; *write* `setTokens(record \| null)`, CSS custom properties on the page's root |
| `commands` | `list()`; *write* `add({ id, title, keys?, run })`, `remove(id)` |

Every `onChange` answers an unsubscribe and is called on a change, not at once. A writer throws a `TypeError` for what it refuses (an unknown slug, tab or conversation, a key Papote keeps). Everything ends when the plugin's interface changes end (switched off, removed, another workspace shown, safe mode): subscriptions stop, tokens and commands go. A callback that throws is caught and logged with the plugin's name.

```ts
// ui/start.ts, the module of "ui": { "module": "ui/start.js", "hooks": { "theme": "write", "navigation": "read" } }
import type { PapoteHost } from "@papote/plugin";

export function start(papote: PapoteHost) {
  papote.theme?.setTokens?.({ "--accent": "#c33" });
  const stop = papote.navigation?.onChange((address) => { console.log("now at", address); });
  return () => stop?.();
}
```

The manifest side (`runtime`, `shadow`, `ui`, `frames`) and what Papote guards from page code: wiki *Plugin manifest* and *Plugin sandbox*, "Power plugins".

## The contract (`@papote/plugin`)

- `WorkerMessage`, `ShellMessage` (`init`, `event`, `result`, `notice`, `ping`, `error`, `dispose`), `InitMessage`, `NoticeMessage`, `MutationRecord`, `WireNode`, `VIEW_API`, `ROOT_ID`, `TabContext`, `CardContext`, `StatusContext`: the worker↔shell messages, Papote's one definition (the shell imports it from here).
- `COMPONENTS`, `componentSpec(tag)`, `ComponentProps`, `ComponentEvents`, `Tag`, `TONES`: the `ui-*` components with their props and events, as data (what the shell checks) and as types (a test holds the two equal).
- `ImageProps`, `ImageEvents`, `ImageAnswer`, `ImageMime`, `ImageErrorCode`, `IMAGE_MIME_TYPES`, `MAX_IMAGE_BYTES`, `checkImageAnswer`, `imagePropsProblem`: `ui-image`.
- `FrameProps`, `FRAME_HEIGHT`: `ui-frame`. From `@papote/plugin/page`: `PageModule`, `PageContext`, `PageCleanup`, `PageEvent`, `PageEventPayloads`, `PageEnvironment`, `PageToast`, `PageNavigate`, `PageFrameOptions`, `PapoteHost` and its namespaces, `UiModule`: a power plugin's page code (types only).
- `StatusValue`, `PluginCard`, `Tone`, `TabEntry`, `StatusEntry`, `CardEntry`, `PluginPermissions`, `Side`, `When`: generated from Papote's Rust by ts-rs (the repository's `bindings/`), re-exported, never copied by hand. The build emits each one the sources use into `dist/bindings/`, so the package needs nothing outside itself; it fails when an import in `dist/` leaves it, is missing, lacks its `.js`, or names a package it does not declare (`scripts/distCheck.mjs`).

## Build and test

```sh
pnpm --filter @papote/plugin build      # dist/: JavaScript and .d.ts (tsc), with the generated types in dist/bindings/
pnpm --filter @papote/plugin test       # vitest: the view toolkit and the contract
pnpm --filter @papote/plugin typecheck
pnpm --filter @papote/plugin lint
```

`pnpm build:plugins` at the repository root builds this package, then every plugin in `plugins/`. Papote's shell reads the sources directly (an alias in `shell/vite.config.ts` and `shell/tsconfig.json`), so it needs no build; plugins use `dist/`, so build it after a change.
