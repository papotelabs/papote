# Remote rendering

The contract between a view's Web Worker and the app shell: the messages that build a tree, the events that come back, the components that exist and the limits that keep a view in check. For people writing the shell, the view bindings or a view. The model (a view is code in a worker, drawn by the shell) is on [[Plugin runtime]].

Code: the contract is `packages/plugin/src/{protocol,components,componentSpecs,componentEvents}.ts` (the one definition the shell and views import, [[Plugin SDK]]); the shell side is `shell/src/plugins/` (runtime, tree, slots, limits, watchdog) and `shell/src/ui/plugins/` (the `Remote*.tsx` bridges to the component library in `shell/src/ui/lib/`). The shell checks the contract's `COMPONENTS` list against the prop types in tests.

## The app shell is SolidJS
- **SolidJS**, for fine-grained updates while agents stream ([[Frontend performance principles]]).
- **No `@remote-dom/*` package.** Papote wrote its own protocol and tree on both sides: a mutation sets one signal or inserts one node. The message format is Papote's own contract, versioned with the manifest's `api` ([[Plugin manifest]]), not "whatever a library does".
- **JS-only features stay out** (functions passed across): events and calls are named messages with JSON payloads.
- **Accessible primitives** (menus, popovers, dialogs, tooltips, comboboxes) are the shell's own, in `shell/src/ui/lib/`.

## What a view author writes
Official **React** and **Solid** bindings run in the worker; plain JS on raw elements (`document.createElement('ui-button')`) also works. The view toolkit is `packages/plugin/src/view/view.ts` ([[Plugin SDK]]).

| Choice | Cost |
|---|---|
| React | Its runtime loads in each view's worker: more memory |
| Solid | Small; fine-grained like the shell |
| Plain JS | No framework; most work by hand |

- **Only Papote's components exist in the worker**: libraries that draw HTML themselves (date picker, charts) do not work; rich widgets cover them.
- **One worker per view**: each tab, status view and card runs in its own, from a Blob URL. The module comes from `plugin.view` (at most 2 MiB, one self-contained file). Workers, idle stop and isolation: [[Plugin runtime]], [[Plugin isolation]].
- React and Solid DevTools cannot see into a worker.
- **A page-runtime view is not remote-rendered.** A power plugin's entry with `"runtime": "page"` runs its module in Papote's own window and draws with the DOM through `mount(root, ctx)`; none of this page's messages, components or limits applies to it, and in safe mode it does not run. A power plugin may also draw a `ui-<tag>` of any worker view itself (a component replacement). Both: [[Plugin sandbox#Power plugins]].

## Message kinds
Each message is a JSON object with a type `t`. Node ids are strings; the root is `"~"`.

| Direction | Kinds |
|---|---|
| Shell → worker | `init`, `context`, `event`, `result`, `call-progress`, `view-event`, `hidden`, `visible`, `ping`, `toast-action`, `turn-ended`, `error`, `dispose` |
| Worker → shell | `mutations`, `call`, `suggest`, `command`, `navigate`, `toast`, `announce`, `config`, `open-external`, `copy-text`, `propose`, `notify`, `watch-turns`, `state-get`, `state-set`, `pong`, `error` |

`open-external` and `copy-text`: [[Remote rendering#Leaving the view: an address, the clipboard]]. `propose`, `notify`, `watch-turns` / `turn-ended`, `state-get` / `state-set`: [[Remote rendering#Asks of the person, turn ends, view state]].

```mermaid
sequenceDiagram
    box rgba(100,150,240,0.15) App shell
        participant S as Shell
    end
    box rgba(240,180,60,0.15) Plugin slot
        participant W as View worker
    end
    box rgba(90,190,120,0.15) Core backend
        participant C as Core
    end
    box rgba(200,110,200,0.15) Plugin backend
        participant B as Plugin process
    end
    S->>W: init (api, slot, context, theme, locale, size)
    W->>S: mutations
    Note over S,W: init is sent again when the size class,<br/>theme or locale changes
    S->>W: init (again)
    S->>W: event (node, name, payload, seq)
    W->>S: call (handler, args)
    S->>C: plugin.call (handler, args)
    C->>B: handler
    B-->>C: result
    C-->>S: result
    S-->>W: result
    S->>W: context / visible / hidden
    B-->>C: view.event (name, data), at any time
    C-->>S: plugin.event
    S->>W: view-event (name, data)
    S->>W: dispose
```

### Worker → shell: mutations
One message holds the changes of one update: the view calls `send(...records)` once per update. The toolkit does not coalesce per frame.

```json
{ "t": "mutations", "records": [
  { "op": "insert", "parent": "~", "index": 0,
    "node": { "id": "n1", "kind": "element", "tag": "ui-button",
              "props": { "tone": "primary" }, "events": ["press"], "children": [] } },
  { "op": "prop",   "id": "n1", "name": "tone", "value": "danger" },
  { "op": "remove", "parent": "~", "index": 0 }
] }
```

| `op` | Meaning |
|---|---|
| `insert` | Insert a node (and subtree) as child `index` of `parent`; a text node is `{ id, kind: "text", data }` |
| `remove` | Remove child `index` of `parent` |
| `text` | Set a text node's data |
| `prop` | Set one element property; plain JSON, `null` clears |

`events` lists the event names the worker listens to; the shell sends only those. Records are named objects (no comments, attributes or event-listener kinds). An unknown tag or prop is refused with an `error`, never guessed; the rest of the batch is applied.

### Shell → worker: events
```json
{ "t": "event", "node": "n7", "name": "input", "payload": { "value": "wiki" }, "seq": 12 }
```
`payload` is plain JSON, defined per component (`packages/plugin/src/componentEvents.ts`). `seq` goes only with the events of a shell-owned value ([[Remote rendering#Text fields: the shell owns the value]]).

### Lifecycle

| Message | Meaning |
|---|---|
| `init` | First, shell → worker: `api` (`VIEW_API`, `1`), `slot` id, `context`, `theme` (`mode`, `tokens`), `locale`, `size` (a **size class**: `compact`, `regular`, `wide`; not pixels). The shell computes the class from the view's **container width** (compact under 48rem, regular 48 to under 75rem, wide 75rem and up, [[UI component guidelines]]) and **resends `init`** when it crosses a class; a theme or locale change resends it too (`ViewRuntime.setEnvironment`). A view must accept `init` more than once. The toolkit keeps a new `size`, `theme` or `locale` without remounting and tells the `onEnvironmentChange` handlers ([[Plugin SDK]]); a repeat that changes none of them is ignored, and `api`, `slot` and `context` stay as in the first `init`. *(Built 2026-12-10.)* Two more fields, in every slot (a tab, a pane, a status item, a card, a viewer, a lent view such as a Dashboard panel): `workspace` `{ slug, name }` (`ViewWorkspace`), the workspace the view is drawn in, and `plugin`, the view's own plugin id (for a lent view, the lending plugin's). The name is read once when the view starts (`viewWorkspaceOf`, `shell/src/plugins/viewWorkspace.ts`): a rename is not resent, and while the shell's workspace list does not hold the workspace yet the name is its slug. Both are absent when the view stands in no workspace, and from an older shell; a repeated `init` carries them again. SDK: `viewWorkspace()`, `settingsRoute(key?)` ([[Plugin SDK#Where the view is]]). Test: `shell/test/viewInitWorkspace.test.ts`. |
| `context` | `{ "t": "context", "context": { … } }`: the whole new context, sent when it changes (compared as JSON), never before `init`; a context set before the worker starts goes in its first `init`. |
| `hidden` / `visible` | See below. |
| `view-event` | The plugin backend's `view.event`, relayed by the core. See below. |
| `dispose` | The worker is stopped 1 s later. |

The context per slot (the SDK's `TabContext`, `PaneContext`, `ViewerContext`, `CardContext`, `StatusContext`):

| Slot | `context` |
|---|---|
| Tab | `{ tab, path, query }` |
| Pane | `{ pane, tab, route }` |
| Viewer | `{ name, path?, mime, size?, source }` |
| Card | `{ id, kind, data }` |
| Status view | `{ id }` |

A tab's context changes when the address under it does (a link, Back, Forward, its own `navigate`); a pane's when the work area moves; a viewer's when the hosting `ui-slot`'s `context` prop does. The address a tab gets: [[URL format]].

### Hidden and visible
`shell/src/ui/plugins/viewShown.ts`, `shell/src/plugins/watchdog.ts`; toolkit `visible()` and `onVisibilityChange(fn)`.

```json
{ "t": "hidden" }
{ "t": "visible" }
```

- **When:** `hidden` is sent once the view's frame has been out of sight for 1 s without a break: scrolled out of the window, under `display: none`, or the window hidden. One shared IntersectionObserver plus `visibilitychange` decide it. `visible` is sent at once when the view is back. Tabs and panes are unmounted when left, so for them only the window or scrolling hides.
- **Order:** never before `init`, never twice in a row. A view hidden before it starts gets `hidden` right after its first `init`.
- **Updates are not held back:** the shell keeps applying what a hidden worker sends. The view may pause its own work (polling, timers) and, on `visible`, send what changed.
- **Watchdog:** `ping` every 30 s instead of 5 s while hidden; the answer is still due in 10 s.

### View events: the backend tells a view something
```json
{ "t": "view-event", "name": "rolled", "data": { "value": 4 } }
```

- **Path:** the plugin backend sends the JSON-RPC notification `view.event` `{ name, data }` ([[Plugin runtime]]); the core relays it to the connections watching that plugin's workspace as `plugin.event` `{ workspace, plugin, name, data }` (typed by `bindings/PluginEventParams.ts`); the shell sends `view-event` to the workers. (The server's `notice` notification, a toast, is another thing.)
- **Registry:** `shell/src/plugins/viewEvents.ts` keeps the running views per workspace and plugin; each slot's view joins as it starts and leaves as it goes.
- **Who gets it:** every running view of that plugin in that workspace, whatever its slot (tab, status view, cards). Only the plugin's own views: no cross-plugin delivery.
- **`name`** is a bare identifier; **`data`** is any JSON, at most **64 KiB** (larger is dropped and logged by the core; the SDK's `pushEvent` throws before sending it).
- **An event, not state:** nothing is stored or replayed. A view that starts later asks with `call`. A view that has not started, is loading, or has ended drops view events: there is no queue.
- The toolkit ignores a `view-event` before `init` and still accepts the old tag `"notice"`. The SDK side: `pushEvent`, `onViewEvent` (`onNotice` is a deprecated alias), type `ViewEventMessage` ([[Plugin SDK]]). The demo's Dice tab follows the Assistant's rolls this way.

### Calls and errors
- **Calls:** only `call` leaves the worker; the shell relays it as `plugin.call` ([[Backend design]]). The worker never sees the socket or the token. The core checks permissions; `id` pairs the answer.
  `{ "t": "call", "id": 5, "handler": "listPages", "args": {…} }` → `{ "t": "result", "id": 5, "ok": true, "value": … }` or `"ok": false, "error": { "code", "message", "data"? }`. The code is a number or a string; a handler's own error keeps its code. `data` is the handler's own error `data` (`PluginErrorData.data` of a `-32006`), passed on only when it is an object of at most **4 KiB** of JSON; anything else is dropped, and another error's `data` (a `-32005`'s `reason`) is never passed. The SDK rejects with a `CallError { code, message, data? }`, so a view acts on why (`e.data?.reason === "needs-approval"`). Code: `shell/src/plugins/runtimeErrors.ts`, `packages/plugin/src/view/view.ts`.
- **Progress of a long call** *(built 2026-12-10)*: a `call` with `"progress": true` (the SDK sets it when `call` is given `{ onProgress }`) is relayed as `plugin.call` with `progress: true`, and each report the handler sends comes back as `{ "t": "call-progress", "id": 5, "progress", "total"?, "message"? }`, all before that id's `result`. Any other value of `progress` is read as none, and a call without it is relayed unchanged. The view API version stays `1`: an older shell ignores the flag and sends no reports. The whole path and its timing: [[Plugin runtime#Long handler calls]].
- **Errors** `{ "t": "error", "code", "node", "message" }`. Shell → worker: a record or message was refused (the shell ignores it and keeps the rest). Worker → shell: an uncaught error, `{ code, message }`, which stops the view ([[Remote rendering#Watchdog]]).

| Code | Refused |
|---|---|
| `bad-tag` | An unknown tag |
| `bad-prop` | A prop the tag does not have, or a shared `anchor` that is not 1 to 64 letters, digits, `_` or `-` |
| `bad-node` | A missing parent or index, a child the parent does not take (see `only`, `within` and `most` in `COMPONENTS`), more than 20,000 nodes in the view, a tree deeper than 64 |
| `bad-record` | A record that is not a mutation |
| `bad-command` | A `command` to a node that is not a widget, or a name the widget does not take |
| `bad-navigate` | A `navigate` that breaks the rules below |

**The shared `anchor` prop** (built 2026-12-10): every tag takes `anchor` besides its own props, listed once in `SHARED_PROPS` (`packages/plugin/src/componentSpecs.ts`) and checked by `shell/src/plugins/tree.ts`. The shell marks the first element the node draws `data-anchor="<plugin>.<anchor>"` (`shell/src/ui/plugins/NodeAnchor.tsx`), so a `show:` link from `papote.find_place` rings it; a rich widget or a `ui-frame` is marked on its host. `ui-popover` and `ui-menu` keep their own `anchor` (the node they open at), and an overlay is not marked. Which anchors are offered is the tab's `places` in the manifest ([[Show links#Plugin tabs]]).

### `command`, `navigate`, `config`, `announce`, `toast`
- **`command`** `{ "t": "command", "node", "name", "args" }`: a command to a rich widget (`ui-code-editor`, `ui-diff`, `ui-log`, `ui-slot`), typed in the SDK by `WidgetCommands`; `view.command(node, name, args)`. A `focus` command, and the focus part of a `select`, moves the focus only under the focus rule of [[Remote rendering#Menus, keys and focus]]; the selection is set either way (`shell/src/editor/reveal.ts` `selectForView`, `shell/src/terminal/TerminalWidget.tsx`). One sent before the widget is drawn waits for it (32 per node); the queue of a node that is removed from the tree before it is drawn is dropped (after each `mutations` batch), not kept. See [[Code editor widget]], [[Diff widget]], [[Log widget]].
- **`navigate`** `{ path?, query?, route?, replace? }`. Checked before anything moves: a `path` segment empty, `.`, `..`, over 1,024 characters or with a control character, more than 64 segments, a `query` that is not an object, or a `route` that is not an in-app route is answered with an `error` of code `bad-navigate`. A `route` may also be a `papote:` address of the view's own workspace ([[URL format]]). A query value that is not a string, a key outside `[A-Za-z0-9_.-]{1,64}` and the shell's own keys are dropped. `route` with `path` or `query` is refused. A message with nothing to do is ignored. **More than 10 a second are dropped.** A tab may send all of it; a pane and a status view only `route` (their `path` and `query` are ignored); a viewer and a card are not listened to. A view lent to another plugin's slot (a Dashboard panel) also sends only `route`, which goes straight to the router, never through the hosting view: to its own plugin's tab, any other page of the workspace, or a settings page such as `/settings/plugins/<plugin>?ws=<slug>#setting-<key>` *(built 2026-12-10, test `shell/test/panelNavigate.test.ts`)*.
- **`config`** `{ "t": "config", "id": 4, "config": { … } }`: a lent view saves its settings through its host ([[Remote rendering#Hosting a lent view, and the editable grid]]).
- **`announce`** `{ "t": "announce", "text", "assertive"? }`; toolkit `announce(text, { assertive? })`. An announcement is an event, not state, so it is a message and not a live-region node; the shell owns one region per view, drawn by `RemoteView` as two visually hidden regions (`role="status"` `aria-live="polite"`, and `aria-live="assertive"`, `data-view-live`). Limits, as the view is untrusted: one line (white space collapsed), cut to **300** characters (`ANNOUNCE_TEXT_MAX`), blank is nothing; `assertive` only when exactly `true`; at most one each **500 ms** (`ANNOUNCE_GAP_MS`): a sent-sooner one waits and a newer one replaces it, so a burst is said once; the same words twice in a row are read again; nothing after the view ended.
- **`toast`** `{ "t": "toast", "id"?, "text", "tone"?, "action"?: { "label", "open"? }, "timeoutMs"? }`, answered by `toast-action` `{ "id" }` (the toast's `id`) when the action is pressed. An action with `open`, an `https:` address, opens it in the system's browser in the press itself; its button shows the host (`github.com ↗`) and its tooltip the whole address; an `open` that is not one drops the action *(built 2026-12-10)*. A view raises a shell toast through the shell's one toast list (`shell/src/state/toastList.ts`, also the backend's `notice` toasts). `text` is cut to 200 characters, an `id` over 64 is dropped, an action `label` cut to 40; an action with neither `open` nor the toast's `id` is dropped. 6 s, 10 s with an action, the view's `timeoutMs` kept within 2 to 30 s; the time stops while the pointer or focus is on the toast. At most three toasts at once, the oldest going first. A toast with the `id` of one of the same view's still shown replaces it. When a view ends, its toasts with an action go; the others stay until their time. A message the person must not miss is a core `notify` card, not a toast. The SDK's `toast(text, { id?, tone?, action?: { label, run?, open? }, timeoutMs? })` answers the id and runs `run` once on `toast-action`.

### Leaving the view: an address, the clipboard
*(Built 2026-12-10.)* A view may open an `https:` address in the system's browser and write the clipboard, both only on the person's own press, since a worker runs whenever it likes. Contract: `packages/plugin/src/hostActs.ts` (shared by the SDK, which checks before sending, and the shell, which checks again); shell: `shell/src/plugins/viewActs.ts`, `shell/src/ui/plugins/menuItemAct.ts`, `menuItemActModel.ts`.

| Way | Message | Rule | Refusal codes (`CallError.code`) |
|---|---|---|---|
| SDK `openExternal(url)` | `{ "t": "open-external", "id", "url" }` → `result` | `https:` only, well-formed, no user or password, at most 2,048 characters (`httpsHref`); within the press; **one address per press**; no grant | `not-https` (checked before sending), `no-gesture`, `open-failed`, `disposed` |
| SDK `copyText(text)` | `{ "t": "copy-text", "id", "text" }` → `result` | grant `capability:clipboard.write` (`CLIPBOARD_GRANT`, as `PluginView.host` serves it); within the press; at most `COPY_TEXT_MAX_BYTES` (999,000) bytes, the text's JSON in UTF-8 (a quote, a backslash, a newline count 2) | `too-large` (checked before sending), `not-granted`, `no-gesture`, `clipboard-failed`, `disposed` |
| `ui-menu-item` `open` | none: the shell acts | an `https:` address, opened when the item is chosen; its host shows under the label, the whole address on hover | drawn disabled, console warning |
| `ui-menu-item` `copyText` | none: the shell acts | needs the grant; put on the clipboard when chosen; a failed copy is said by the shell in a toast | drawn disabled, console warning |
| toast action `open` | inside `toast` | as above; the press on the shell's button is the person's | the action is dropped |

- **The press.** For the two calls, the shell keeps when the person's press last reached **this view** (`ACT_GESTURE_MS`, **1000 ms**, as `ui-capture`'s window): the runtime notes it as it posts an `event` or a `toast-action`, reading the DOM event being dispatched (`window.event`), which must be **trusted** and of a press or key kind (`click`, `pointerdown`, `keydown`, `input`, `change`, `submit` …, `PERSON_EVENTS`). An event a widget sends on its own (a terminal's output, a scroll, a blur) is not a press, and a press elsewhere in the window reaches no view. This is stricter than `ui-capture`, which counts any event of the view.
- A menu item's or toast action's `open` and `copyText` need no window: the shell acts in the press itself. An item with both props, an `open` that is not `https:`, a `copyText` that is not a string or without the grant is drawn **disabled** with a console warning. The item's `select` is still sent when the view listens to it; opening a submenu runs neither ([[Remote rendering#Buttons, links, selects, tabs, overlays]]).
- Saying "Copied" is the view's (a `toast`). A fixed text the person sees is better a `ui-copy-button`.

### Asks of the person, turn ends, view state
*(Built 2026-12-10.)* The view never names its workspace or plugin: the shell fills both from the view's own identity and checks every field again (`shell/src/plugins/viewAsks.ts`, `viewState.ts`; contract `packages/plugin/src/viewAsks.ts`, `viewState.ts`).

| Message | Server method | Rule |
|---|---|---|
| `{ "t": "propose", "id", "agent", "task", "title"?, "workingFolder"? }` → `result` `{ conversation }` | `conversation.propose` | only within the person's press in this view (as `openExternal`), **one proposal per press**; the shell opens the new conversation ([[Plugin runtime#Proposed conversations and notifications]]) |
| `{ "t": "notify", "id", "title", "body"?, "action"?: { "label", "route" } }` → `result` | `plugin.notify` | no press needed; `route` is `papote:<route>` (made `/w/<workspace>/…`), an in-app route or a `show:` link, else refused `invalid` |
| `{ "t": "watch-turns", "on" }`, no answer; then `{ "t": "turn-ended", "conversation", "outcome" }` | topic `workspace/<slug>`, notification `turn.ended` | the shell relays turn ends only to a view that watches, until `on: false` or the view ends (`shell/src/plugins/turnEnds.ts`) |
| `{ "t": "state-get", "id", "keys"? }` → `{ values }`; `{ "t": "state-set", "id", "key", "value" }` → `result` | `plugin.state.get`, `plugin.state.set` | [[Backend design]]; limits in [[Plugin SDK]] |

Refusals before anything is sent: `invalid`, `no-gesture`, `no-workspace` (`ViewAskErrorCode`), `disposed`; then the core's numeric codes, `-32602` and `-32001`, with its words.

## Text fields: the shell owns the value
Typing never waits on the worker.
1. The shell shows the typed text at once.
2. It sends an `input` event **without waiting**, with a `seq` that rises by one per input of that field.
3. The worker may answer with **suggestions** for a `seq`.
4. The shell shows them in **its own popup** and handles arrows, Enter, Escape itself.
5. **An answer for a `seq` lower than the field's latest is dropped.**
6. The worker can set the value with a `prop` on `value`; a `prop` on `value` with an older `seq` is dropped the same way.

**Other shell-owned values.** A choice in `ui-select`, a box checked, a switch flipped, the tab selected (`current` moves) and an overlay closed (`open` becomes false) are shown at once; the shell writes the prop in the tree, then sends the event. The view may set the prop back; no `seq` on these. A list's `selected` takes a `seq` ([[Remote rendering#Virtual lists]]). The SDK's `setProp` stamps a `selected` or `value` set without a `seq` with the latest `select` or `input` the node has had, so a view's own change is shown unless the person changed the value since.

**Suggestions** (`shell/src/ui/lib/Suggestions.tsx`; toolkit `suggest(node, seq, items)`; `SUGGEST_MAX` and `SUGGEST_TEXT_MAX` in `protocol.ts`):
- **Message:** worker → shell `{ "t": "suggest", "node", "seq", "items": [{ "value", "label"?, "detail"? }] }`, answering a `ui-text-field`'s `input` of that `seq`. Only the latest `seq` is shown. At most **20** items, each text cut at **200** characters; an item without a string `value` is dropped.
- **Popup:** a combobox with a listbox. ↓ and ↑ move the active item and wrap; Enter picks the active item (none active: it submits the field); Escape closes. It also closes on blur, submit, pick or an empty list. A live region announces "N suggestions".
- **The list stays until the view answers again**, so a view that suggests must answer every `input`; an empty list closes the popup.
- **A chosen suggestion** puts its `value` in the field with a new `seq`, then the shell sends the event `pick` `{ value }` with that `seq`. A view that does not listen to `pick` gets an `input` instead.
- A text field inside a shell overlay: the overlay's Escape wins, except that a `search` field with text takes the first Escape (it empties) and open suggestions take it before their overlay does (`OWN_ESCAPE` in `overlay.ts`, `fieldTakesEscape` in `suggestionKeys.ts`).

Code-editor completion is a different path: data from the plugin's backend ([[Plugin runtime]]).

## Virtual lists
A **virtual list** never receives all its rows. It declares a `count`; the shell asks for the rows near the window and the worker inserts them as keyed children. Code: `packages/plugin/src/list.ts` (props and events), `packages/plugin/src/view/rows.ts` (`virtualRows`), `shell/src/ui/lib/{virtual.ts,VirtualList.tsx}` (the drawing), `shell/src/ui/plugins/RemoteList.tsx` (the bridge), `shell/src/plugins/tree.ts` (the selection's seq).

**`ui-list` and `ui-tree`.** There is one component: a short list is a virtual one with a small `count`. A `ui-tree` is a `ui-list` whose rows have a `depth`; the worker keeps the tree and sends the **flattened visible rows**, so a collapsed folder costs nothing. They take only `ui-list-item` children; a `ui-list-item` anywhere else is refused (`bad-node`).

| Prop on the list | Meaning |
|---|---|
| `count` | Rows in the whole list, capped at **500,000** (a taller scroll area breaks in some engines); anything not a whole number is 0 |
| `density` | `compact` (22 px rows, the default) or `regular` (28 px): the shell's own row height; a view sends no pixels |
| `selected` | Array of row keys; the shell shows a click's selection at once and the view may override it with `seq` as text fields do |
| `focusKey` | The row with keyboard focus; written back into the tree as focus moves |
| `scrollTo` | `{ index, align: "start"\|"center"\|"nearest", seq }`, a command by prop |
| `multiselect`, `typeahead` | booleans |
| `menu`, `menuContext`, `keys`, `scope`, `label` | [[Remote rendering#Menus, keys and focus]] |

| Prop on a `ui-list-item` | Meaning |
|---|---|
| `index` | Its position in the list, 0-based; the shell places the row by it, so the worker may send rows in any order |
| `key` | A stable id (the path); selection, focus and events use it |
| `depth`, `expandable`, `expanded` | Tree rows; `expanded` null for a leaf |
| `icon`, `label`, `dim` | `dim` draws an excluded file muted |
| `menuContext` | JSON for the menu this row opens (≤ 1 KB) |
| children | `ui-badge`, `ui-text`, a `ui-text-field` for an inline rename or "new file" row (`autoFocus`), and at most **two** `ui-icon-button`s, drawn at the row's end (a script's Start or Stop); a third is refused (`bad-node`, `most` in `COMPONENTS`) |

**The flow.** The shell draws the rows that exist, each at `index × row height`; **a visible index with no row is a skeleton row**.
1. On mount and on every scroll that moves the range by a row or more, **at most once per frame**, the shell sends the event `range` `{ from, to, seq }`: the rows in view plus one screen on each side; `seq` rises per list. The shell draws the rows in view plus 6 on each side.
2. The worker answers with `insert` records for the rows it lacks and removes the rows it was told are out of range (plus a margin of its own). The worker owns its nodes; the shell never removes them.
3. A change of `count` is a `prop` on the list. The scroll position is kept.

**SDK helper `virtualRows(view, count, row, { margin })`** keeps which child is which row and answers a `range` with the `remove` and `insert` records (`range`, `refresh` after a `count` change, `update` for one row, `held`).

**Events**, from rows:
- **`select`** `{ key, index, via, mods, selected, anchor? }`. `selected` is what the shell shows; with Shift, `anchor` is where the range started, since rows between that the shell does not hold are not in `selected` (the view adds them). `via` is `click` (Ctrl or Shift in `mods`), `key` (arrows, Home/End, Page Up/Down, Space, type-ahead) or `menu` (a right-click on a row not yet selected), so a view can act on a click alone without acting on each row arrowed past. Its `seq` goes with a `selected` the view sets back; one older than the person's latest change is dropped.
- **`activate`** (Enter, double-click), **`toggle`** (`expanded`; the chevron, → and ←).
- **`typeahead { text, from }`**: letters within 700 ms make one search of the held rows after focus (case and accents aside; a repeated letter cycles); a miss is sent, `from` being the row after focus.
- Send `focusKey` and a new `scrollTo` together to bring a row into view.

**Buttons in a row.** A row's `ui-icon-button` sends its own `press`; its click, double-click and Enter never select or activate the row. A mouse press leaves the focus where it was (on the list). The buttons of the **focused row** alone are tab stops: Tab goes from the list to them and Shift+Tab back, so the list stays one stop. Each is sized to the row (2 px short of its height) and needs its `label` naming the row (`Stop dev`), since several rows hold the same icon. Code: `RowContext` in `shell/src/ui/lib/VirtualList.tsx`, `IconButton` in `shell/src/ui/plugins/RemoteControls.tsx`.

**Focus and keys.** Focus stays on the list element (one tab stop, `aria-activedescendant`); its first focus takes the top row in view. ↑ ↓ Home End Page Up/Down move without wrapping; a key to a row not held yet moves focus and selects that row once it comes. In a `multiselect` list, Shift extends from the anchor, Ctrl+arrows move focus alone, Ctrl+click toggles, Space selects. In a tree, → opens a closed folder or goes to its first child, ← closes an open one or climbs to its folder (mirrored right to left). Roles `tree`/`treeitem` (or `listbox`/`option`), `aria-level` from `depth`, `aria-setsize` from `count`, `aria-posinset` from `index`.

**Size.** The list fills a parent of definite height (a pane). A tab whose view holds a splitter, an editor, a list or a tree fills the page (full width and height; only the list and the editor scroll); the list then takes the room left, with a floor of 4.5rem (`--list-min`). Elsewhere the floor is at least `min(count × row height, 24rem)`. Code: `shell/src/ui/plugins/viewLook.ts`, `shell/src/ui/lib/VirtualList.tsx`.

## Components
Custom elements named `ui-…`. The current list of tags, with the status and page of each, is [[Widgets]]; the contract is `COMPONENTS` in `packages/plugin/src/componentSpecs.ts` (props, events, children, and the parent rules `only` and `within`). Size props are `small` and `large`; `emphasis` is `low` or `high`; `gap` is 0 to 6.

| Group | Components |
|---|---|
| Layout | `ui-stack`, `ui-row`, `ui-grid` with `ui-grid-cell`, `ui-scroll`, `ui-divider`, `ui-panel` |
| Text | `ui-text`, `ui-heading`, `ui-code`, `ui-link` |
| Controls | `ui-button`, `ui-icon-button`, `ui-text-field`, `ui-text-area`, `ui-select`, `ui-checkbox`, `ui-switch`, `ui-segmented`, `ui-radio-group`, `ui-listbox`, `ui-path-field` |
| Navigation | `ui-tabs` with `ui-tab`, `ui-rail` with `ui-rail-item`, `ui-splitter` |
| Data display | `ui-list`, `ui-tree`, `ui-list-item`, `ui-table` with `ui-table-row`, `ui-badge`, `ui-chip`, `ui-progress`, `ui-spinner`, `ui-empty`, `ui-avatar` |
| Overlays | `ui-popover`, `ui-menu` with `ui-menu-item`, `ui-tooltip`, `ui-dialog`, `ui-file-dialog` |
| Hosting | `ui-slot`, `ui-frame` ([[Remote rendering#ui-frame, a page of another site]]) |
| Rich widgets | [[Remote rendering#Rich widgets]] |

- **Parents and children:** `ui-tabs` holds only `ui-tab`; `ui-menu` (and a `ui-menu-item` holding items, a submenu) only `ui-menu-item`, `ui-divider` and `ui-menu-heading`, at most `MAX_MENU_DEPTH` (3) levels deep; `ui-rail` only `ui-rail-item` and `ui-divider`; `ui-table` only `ui-table-row`; `ui-card` at most one `ui-card-header`; `ui-grid-cell` only inside a `ui-grid`. Anything else is refused with `bad-node`. The rule is data in `COMPONENTS` (`only`, `within`, `most`, and `nest`: how many of its own tag a node may stand in).
- **Overlays are drawn by the shell**, so focus and Ctrl K keep working above them. They are drawn in a portal above the view (`z-index` above the toasts), opaque, `position: fixed`, placed beside the anchor and turned to the other side when there is no room, then kept 8 px inside the window; they follow scroll and resize. Inside an open modal dialog they are drawn in the dialog (the rest of the page is inert).
- **Icons:** a **Lucide name** (`icon="git-branch"`) from the shell's set (`shell/src/ui/lib/Icon.tsx`); other names draw a placeholder. No SVG markup or colour from the view. The full-colour `logo` is no component's icon; emoji are text. Rules: [[Plugin manifest]].

### Buttons, links, selects, tabs, overlays
Code: `shell/src/ui/plugins/{RemoteControls,RemoteTabs,RemoteOverlays,RemoteDialog}.tsx`, `overlay.ts`, `remoteCtx.ts`, `shell/src/plugins/{keys,placement}.ts`, `shell/src/ui/lib/Button.tsx`.

| Tag | Props | Events |
|---|---|---|
| `ui-icon-button` | `icon`, `label` (the accessible name, required), `tone`, `size`, `disabled` | `press` |
| `ui-link` | `href`, `tone`; children are the text | none: the shell navigates |
| `ui-select` | `value`, `options` `[{ value, label, detail? }]` (at most 500; `detail` is a tooltip), `label`, `placeholder`, `disabled` | `change { value }` |
| `ui-checkbox`, `ui-switch` | `checked`, `indeterminate` (checkbox), `label`, `disabled`; a checkbox also `detail` (a second line) and `badge` (a short mark, `Recommended`) | `change { checked }` |
| `ui-tabs` | `label`, `reorderable`; holds `ui-tab` `{ key, label, icon, dot, lock, preview, closable, current, menu, menuContext, editing?, maxLength?, mark? }` | `select { key }`, `close { key }`, `reorder { key, to }`, `activate { key }`, `rename { key, value }`, `renamecancel { key }`, `contextmenu`, `key` |
| `ui-menu` | `open`, `anchor` (a node id) or `at: { x, y }` (the coordinates of `contextmenu`), `label`; holds `ui-menu-item` `{ label, icon, keys, danger, disabled, checked, open, copyText }`, `ui-divider` and `ui-menu-heading` `{ label }`; a `ui-menu-item` holding the same is a submenu | `select` on the item, `close` on the menu |
| `ui-popover` | `open`, `anchor`, `placement`, `label`, `width` (rem, 10 to 40, never wider than the window less 8 px each side), `compactWidth: "fill"` | `close` |
| `ui-dialog` | `open`, `title` (a long one wraps anywhere instead of widening the dialog, **built 2026-12-05**), `size` (`small`, `regular`); children are the body and the actions | `close` |
| `ui-tooltip` | `for` (node id), `text` | none |

- **`ui-link` `href`:** an in-app route is followed in place; a page of the view's own workspace written `papote:<route>` is followed in place too; an `https://` address opens outside Papote, its tooltip always `title · href`, the real address (`externalTitle`, as for Markdown links); a link of a plugin's scheme (`file:…`) resolves through its owner ([[Core slot handlers]]) and is drawn as a link chip with the view's own words; anything else is drawn as text. Inside a `ui-text` or `ui-heading` a link takes that text's size; alone in a row or stack, the body text's.
- **`papote:<route>` links** (`shell/src/state/workspaceLink.ts`; SDK `workspaceLink(segments, query?)`): a view writes the page without its workspace's slug (it is told the slug in `init.workspace` since 2026-12-10, [[Remote rendering#Lifecycle]], but a `papote:` link needs none) and the shell puts in the slug of the workspace the view is drawn in. `papote:settings/<…>` is `/settings/<…>?ws=<slug>` (a `ws` the link wrote is replaced); `papote:<tab>/<…>[?…][#…]` is `/w/<slug>/<tab>/<…>`; `papote:` alone is `/w/<slug>`. Segments are percent-encoded. **Refused**, drawn as unresolved text: a route starting with `/`, a `\`, an empty segment, a `.` or `..` segment (also as `%2e`), a control character, and any `papote:` link outside a workspace. `papote` is a reserved scheme: the core refuses it as a `shell.link` scheme (`RESERVED_SCHEMES` in `crates/papote-core/src/plugin/slots.rs` holds `conversation`, `show` and `papote`). The contract has no way to open a folder in the system's file manager.
- **Menu headings and submenus** (`shell/src/ui/plugins/RemoteMenu.tsx`, `shell/src/ui/lib/{MenuGroup,MenuEntries}.tsx`, built 2026-12-10): a `ui-menu-heading` names the items after it up to the next heading; it is not an item (the arrows pass over it) and its items are a `role="group"` it labels. A `ui-menu-item` with children is a submenu, marked `›`, `aria-haspopup="menu"`: a click, Enter, Space or → opens it beside its item with the focus on its first item; hovering opens it after 180 ms with the focus left where it was; ← or Escape closes it back to its item; it opens on the side its parent did, flipped when the window has no room. Opening it sends nothing and runs no `open` nor `copyText`; choosing an item in it sends that item's `select`, then `close { reason: "select" }` on the menu. The data-driven menus of the shell use the same panel.
- **Closing overlays:** `close` carries `{ reason: "escape" | "outside" | "select" | "button" | "navigate" }`. Choosing a menu item sends `select` on the item, then `close { reason: "select" }` on the menu. Escape closes only the innermost open overlay. Focus moves into the overlay when it opens (a menu's first item, a popover's first control, a dialog's first control) and goes back to what had it when it closes.
- **A status view's open `ui-popover`s and `ui-menu`s close when the address moves**, whatever moved it: shown closed at once, then `close { reason: "navigate" }`. A `ui-dialog` stays open.
- **`ui-popover`** is `role="dialog"`, non-modal; its anchor gets `aria-haspopup` and `aria-expanded`. Without `width` it sizes to its content from 14rem to 26rem.
- **`ui-dialog`** is a native modal `<dialog>`, with the title as its heading and a close icon button (`reason: "button"`); `outside` is sent only when both the press and the release are on the backdrop, so a drag that starts inside the dialog and ends on the backdrop closes nothing.
- **`ui-tooltip`** shows after 400 ms of hover, at once on keyboard focus, and hides on Escape, leaving or a press. Its text is also the node's `aria-describedby`. While its anchor's `aria-expanded` is `true` it is hidden, and stays hidden after the panel closes until the pointer re-enters the anchor (`shell/src/ui/lib/tipGate.ts`).
- **`disabled` on `ui-button` and `ui-icon-button` keeps focus** (`shell/src/ui/lib/{Button.tsx,heldDisabled.ts}`): a button that becomes disabled while focused is drawn with `aria-disabled="true"` and the disabled look, and ignores clicks, Enter, Space and its `keys` shortcuts. When focus leaves (not when only the window loses focus) it switches to native `disabled` and leaves the Tab order. A button disabled while not focused is natively disabled at once.
- **`ui-tabs` keys:** ← → Home End move focus among tabs without selecting, Enter or Space selects, Delete closes a closable tab, Ctrl+Shift+← → reorders, the Menu key or Shift+F10 sends `contextmenu`; middle-click closes; drag reorders when `reorderable`. The close ✕ is for the mouse only. The strip's `key` event is `{ name, mods, key? }`: `key` is the tab the keys were pressed on (absent when focus is in the strip on no tab). A tab with `menu` opens the shell's menu ([[Remote rendering#Menus, keys and focus]]).

### Choices, pickers, pane rails and splitters
Code: `packages/plugin/src/{components,choices}.ts`, `shell/src/ui/lib/{RadioGroup,Listbox,Rail,Splitter}.tsx`, `shell/src/ui/plugins/RemoteChoices.tsx`. The shell draws its own screens with the same library ([[UI component guidelines]]).
- **`ChoiceOption`** (shared by `ui-radio-group` and `ui-listbox`): `{ value, label, detail?, badge?, badgeTone?, icon?, disabled?, trailing?, group? }`. Unlike a `ui-select` option it is drawn in full: `detail` is a wrapped second line, `badge` a short mark after the label in `badgeTone`, `icon` a Lucide name before it (a list box draws it; a radio does not), `trailing` plain muted text at the row's end in tabular figures, `group` the key of its heading.
- **`ui-radio-group`** `{ value?, options, label, disabled? }`, event `change { value }`. Native radios sharing one name inside `role="radiogroup"`: Tab enters at the chosen one, the arrows move the choice.
- **`ui-listbox`** `{ value?, options, label, disabled?, mono?, check?, groups? }`, event `change { value }`, at most 500 options. `role="listbox"` of `role="option"` items with `aria-selected`, one tab stop. ↑ ↓ Home End and a typed letter move among the items; Enter, Space or a click chooses, at once, then `change` (also when the chosen item is chosen again). Inline, or in a popover as a picker. `mono` draws labels in the code font; `check: "start"` puts the chosen item's ✓ (or else its `icon`) in a leading column, `end` (the default) after the label; `groups` (`ListboxGroup` `{ key, label, trailing? }`, at most 50) draws a heading before each run of options of one group, the run a `role="group"` named by it. The keys move across groups as one list.
- **`ui-chip`** `{ label, icon, tone, size, caret, mono, dashed, maxWidth }`: `caret` ends the chip with ▾ (the trigger of a `ui-menu` or `ui-popover`), `size: "large"` is the body text's size, `label` is the part cut with an ellipsis, `mono` the code font, `dashed` a dashed border, `maxWidth` its widest in rem (4 to 40; else none). Tones `warning`, `danger`, `success` fill it; `neutral` and `primary` keep their look. A pressable chip (a view listens to `press`) takes any children and is 44 px tall at phone width. **Picker pattern:** a `ui-chip` with `caret`, a `ui-popover` whose `anchor` is the chip's id, and a `ui-listbox` inside it; on the list's `change` the view sets the popover's `open` to false and updates the chip's text.
- **`ui-rail`** `{ label, side?: "start" | "end", orientation?: "vertical" | "horizontal" }`, event `select { key }`; holds only `ui-rail-item` and `ui-divider`. A bar of toggle buttons that show or hide panes; `horizontal` draws a bottom bar with the labels shown. Arrows (← → when horizontal), Home and End move among the buttons.
- **`ui-rail-item`** `{ key, label, icon?, detail?, badge?, badgeTone?, pressed?, lent? }`, only inside a `ui-rail`. `key` is its id in `select`; `pressed` (`aria-pressed`) is set by the view (a press sends `select`, nothing changes by itself); `badge` is cut to 4 characters; `lent` marks a pane another plugin lends.
- **`ui-splitter`** `{ label, value?, min?, max?, direction?: "row" | "column" }`, event `change { value }`. Its first two children are the regions (others are not drawn). `value` is the first region's share in percent (50 by default) within `min` and `max` (10 and 90). The bar is `role="separator"`, focusable, with `aria-valuenow/-min/-max`; dragged, or moved by ← → (↑ ↓ when stacked), Shift for 10, Home and End. `change` is sent when a drag ends or a key moves it. The share is kept in the view's tree only.
- **Keys are the shell's:** none of these keys reaches the view, only the event.
- **`ui-path-field`** `{ label, mode: "file" | "folder" | "any", value?, placeholder?, disabled?, extensions?, writable?, start? }`, event `change { path }`: a text field with a **Browse…** button. **`ui-file-dialog`** `{ open?, title, mode, extensions?, writable?, start?, value?, confirm? }`, events `change { path }` and `close`. The shell owns the value as a text field's does; `change` is sent on a pick or on typed text that passes an `fs.stat` check. The dialog lists folders through the server (`fs.list`, `fs.stat`, `shell/src/state/fs.ts`), so no listing crosses the worker boundary; only `value`, `start` and `extensions` cross (a `value` or `start` over 4,096 characters is read as none; bad `extensions` as none, `shell/src/plugins/components.ts`). The shell sends the plugin id and workspace from the view's own context, so the picker lists only the folders that plugin was granted. Spec: [[File selector]]. Code: `shell/src/ui/lib/{FileDialog,PathField}.tsx`, `shell/src/ui/plugins/RemotePath.tsx`.

### The rest of the first component set
Code: `packages/plugin/src/display.ts` (props and limits), `shell/src/plugins/components.ts`, `shell/src/ui/lib/{display.tsx,displayLook.ts}`, `shell/src/ui/plugins/RemoteDisplay.tsx`. None sends an event.
- **`ui-grid`** `{ columns, gap? }`: `columns` equal columns, 1 to 12 (anything else is 1), `gap` on the spacing scale (2 when absent). Each child takes one cell in order, or where a **`ui-grid-cell`** `{ column?, row?, columns?, rows? }` says: a column past the last is the last, a span is cut at the grid's edge, a row is at most 1,000 and spans at most 12. **Under 48rem of its own box (a container query) the grid draws one column**, in reading order, unless `fold: false`. The numbers reach the CSS as variables (`--grid-cols`, `--cell-col`, `--cell-row`), never as a class built from a prop. The editable mode, `move`/`resize` events and handles: [[Grid widget]].
- **`ui-scroll`** `{ label }`: a box whose content scrolls both ways; `label` names it as a focusable region (`role="region"`, `tabindex="0"`). It is at most 24rem tall, unless its tab fills for another reason (then it grows into the room left) or it stands in a `ui-splitter`'s region, which gives it its height and scrolls: there it fills the region, uncapped (`shell/src/ui/lib/Splitter.tsx`). It does not make a tab fill the page.
- **`ui-table`** `{ label, columns: { label, align?: "start" | "end" }[] }` holds only **`ui-table-row`**s. Each child of a row (a text or one node) is one cell, in the columns' order; extra children are not drawn. At most 64 columns. `end` aligns a column in tabular figures. A table wider than its box scrolls sideways. Columns may be `sortable`, rows may be selected (`selectable` with a `key` on each row, events `select` and `activate`), and a long table may be `virtual`; the whole family (sort, tree, total and group rows, `hideBelow`) is in [[UI lib gaps]]. **A table with rows that take focus is a grid** (`role="grid"`, decided by its rows, so a view sets nothing) **with one Tab stop:** the row focused last, else the selected row, else the table itself, which hands the focus to its first row; ↑ and ↓ move among rows. A keyed row takes focus when the table is `selectable` or `reorderable`, has a `menu`, or listens to `rowclick` or `rowcontextmenu` (built 2026-12-10, `shell/src/ui/lib/tableRow.tsx`, `shell/src/ui/plugins/RemoteTable.tsx`):
  - `rowclick { key, via: "mouse" | "key" }`: a click not on a control in the row, or Enter or Space; Enter still sends `activate`, Space still selects a `selectable` row.
  - `rowcontextmenu { key, x, y, via }`: a right-click, the Menu key or Shift+F10, `x`, `y` from the view's top-left corner. With the table's `menu` place the shell opens `shell.menu` with the row's `menuContext` (1 KB at most) instead.
  - A **span row** `{ key?, span: true, detailOf? }` is one cell across every column holding any nodes (a log under its run); never selected, clicked or moved. `detailOf` names the row it details, which gets `aria-controls` on it. A `virtual` table sizes rows by its first, so span rows stay out of one.
  - **`reorderable`**: each movable row (keyed, neither `span` nor of a `kind`) shows a grip (`aria-hidden`), is dragged (pointer events, `rowDrag.ts`) or moved by Alt+↑/↓ (`aria-keyshortcuts`, a hidden hint as its description), and the table sends `reorder { key, from, to, before }`, indexes among the movable rows. **The view owns the order:** the shell moves nothing, not even for a moment; once the view's rows come back with the row at `to`, a live region says "Moved to position n of m" and the row (a new node by then) takes the focus back. A move the view refuses changes nothing and is not said.
- **`ui-list` `reorderable`** (a flat list, not a `ui-tree`; `shell/src/ui/lib/{VirtualList.tsx,listReorder.ts,rowMove.ts}`): a grip on each row, a drag or Alt+↑/↓ on the focused row sends `reorder { key, from, to }`, indexes in the whole list, one row at a time; as for a table the view owns the order, and the focus and the words follow the row once the view holds it at `to`.
- **`ui-toolbar`** `{ label, items, overflowLabel? }`, event `press { key }`: a row of actions that moves what does not fit into a ⋯ menu. It is **one Tab stop**: ← and → (mirrored in a right-to-left page), Home and End move along the entries drawn and the overflow button, past disabled ones.
- **`ui-page-header`** `{ title, icon?, badge?: { label, tone? }, meta?, truncate?: "end" | "middle" }`, no events (built 2026-12-11; `packages/plugin/src/pageHeader.ts`, `shell/src/ui/lib/nav/{PageHeader.tsx,pageHeaderLook.ts,pageHeaderModel.ts}`, bridge in `ui/plugins/RemoteNav.tsx`): the one head of a plugin tab or sub-view, a `<header role="group">` named by its title. The title is a heading (level 2 in a tab, the view's offset added: 4 in a card), one line at `text-md` semibold on a 32 px row; `truncate: "middle"` cuts it in its middle and keeps its end (a path keeps its last step and the separator before it; other text its last third, at most 24 characters), and its tooltip and accessible name keep it whole. `icon` (Lucide) and `badge` (its label cut to 12 characters) stand before it. `meta` is a small quiet line under the title; a **`ui-page-meta`** child (at most one, only in a header, any nodes; its `ui-text`s drawn small) holds richer facts (`Modified +28 −29` in tones), after `meta`. The header's other children stand on the title row after the title: one `ui-page-toolbar`, typically. Fixed padding (`px-3 py-2`) and a divider below; a view sets none.
- **`ui-page-toolbar`** `{ label, items?, overflowLabel? }`, event `press { key }`, children allowed: a header's toolbar. Its children are the view's controls (`ui-segmented`, `ui-select`, `ui-chip`, `ui-picker`, buttons…), at the start; `items` are its actions, `ToolbarItem`s drawn and folded by the same `Toolbar` as `ui-toolbar` (one Tab stop, ⋯ menu; `label` names it), at the end. Every control in it is drawn small and one row high (32 px; 44 px on a phone, the touch floor), and a `ui-select` shows its label inline in its frame (`Whitespace: Ignore all`), its accessible name the label alone. Outside a header it is a wrapping row of its own.
  - **Narrow:** the actions' `auto` entries fold into ⋯ first (the bar shrinks to its least: its `always` entries and ⋯), then the header folds (the controls move to a row of their own under the meta line), then the title is cut. The fold is measured, not a breakpoint: the whole title (a hidden copy) plus each toolbar's controls and least actions, against the row's width (`headerFolds`). Not checked: `dir="rtl"`, and the look in a live browser (the folding was tested as arithmetic and in jsdom only).
- **`ui-progress`** `{ label, value?, max?, tone? }`: `role="progressbar"` named by `label`; `value` out of `max` (100 when absent or not above 0), kept within 0 and `max`; without a `value` the progress is unknown and a bar slides along (still under reduced motion). The label is not shown: a view writes the words beside it.
- **`ui-empty`** `{ title, text?, icon? }`, children: its action (a `ui-button`, two at most). The core's empty state with a Lucide `icon` above; heading level 2 in a tab, 4 in a card.
- **`ui-avatar`** `{ name, label?, shape?: "circle" | "square", size? }`: the core's `NameAvatar` (`shell/src/ui/brand/Avatar.tsx`): the name's initial on a pale tile coloured from `name`; 20, 28 or 40 px. Never Papote's own "o", which only the Assistant wears. Decorative unless `label` is given.
- **`ui-panel`** `{ label?, lent?, missing?, tone? }`, any children, no events: a framed surface (fill, 1 px border, `--radius-md`, clipped), a column that fills the box it is in. No padding: the view pads its head and body. `label` makes it a named region (`<section>`); `lent` adds a band in the plugins' colour along its top; `missing` draws it dashed. `tone` `danger`, `warning`, `success` or `primary` makes it a notice box (filled and bordered in the tone, its `ui-link`s too, `--radius-sm`, its content's height); `missing` is not drawn on a toned one.
- **`ui-badge`** is a `<strong>`, so its word stays in the accessibility tree; `icon` (a Lucide name) and `mark: true` (a dot in its tone, `● Running`) come before the text, both `aria-hidden`.
- **`ui-card`** is a bordered box: `title` is optional, a `ui-card-header` child (one) stands in the head instead of `title` and `subtitle`, `label` names a card without a title (a region); without a title, a header or actions it has no head. **`ui-text-field`** also has `labelHidden` (the label is the accessible name only and the `placeholder` stands in the field), `search` (a search icon at its start, in a box that takes the field's border and focus ring) and `keyHint` (at most 12 characters, a key at its end, `aria-hidden`); **`ui-text-area`** and **`ui-segmented`** are as their props in `COMPONENTS`.

**Built 2026-12-05, `ui-text-field`:** `autoFocus?: boolean` focuses the field and selects its text when it appears, and, inside a `ui-dialog`, each time the dialog opens; outside an open dialog it takes the focus only under the focus rule of [[Remote rendering#Menus, keys and focus]] and is otherwise ignored (`shell/src/ui/lib/autoFocus.ts`, `focusGate.ts`, `fields.tsx` `focusRoot`, `shell/src/ui/plugins/RemoteTextField.tsx`); `maxLength?: number` caps the text, a whole number from 1 to 10,000, and any other value means no limit.

**Built 2026-12-05, renaming a tab in place** (`shell/src/ui/lib/{TabRename.tsx,renameEnd.ts,tabStrings.ts,Tabs.tsx}`, `shell/src/ui/plugins/RemoteTabs.tsx`; contracts in `packages/plugin/src/{components,componentEvents,componentSpecs}.ts`):
- **Events of `ui-tabs`:** `activate { key }` on a double-click (on a tab that is not current it comes after `select`); `rename { key, value }` on Enter or on leaving the field, `value` trimmed; `renamecancel { key }` on Escape, an empty name or an unchanged name.
- **`ui-tab` `editing?: boolean`, `maxLength?: number`** (whole number 1 to 10,000; 256 when absent). While `editing`, the label is a text field, focused with its text selected when the focus rule of [[Remote rendering#Menus, keys and focus]] allows (`TabRename.tsx` `focusRoot`); otherwise the field is drawn without taking the focus. Ordinary keys stay in the field; Ctrl, Alt and Meta shortcuts and F-keys still reach the app. On commit or cancel the shell turns `editing` off at once; the view sets the new `label` itself; focus returns to the tab.
- **`ui-tab` `mark?: { icon?, text?, label }`** (built 2026-12-05; `TabMark` in `packages/plugin/src/components.ts`, `tabMarkOf` in `shell/src/plugins/components.ts`): a second mark drawn after the tab's label as a small pill, `icon` then `text`. `text` is plain text, never markup; it has no length cap in the contract and is cut with an ellipsis past 10rem (the label's cut is 16rem). `label` is required: it joins the tab's accessible name and tooltip after the label (`Windows PowerShell, opened by an agent: Start the dev server`), and the pill itself is hidden from assistive software, so say in `label` what `icon` and `text` show. Values are trimmed; without a non-blank `label` no mark is drawn, and a mark with neither `icon` nor `text` draws no pill but still adds its `label` to the name.
- **The ⋯ button:** a tab with `menu` set has a ⋯ button, shown on hover, on the current tab and when the tab has focus. It opens the `menu` place with the tab's `menuContext` below the button, as a right-click does. Named and titled "More actions for <label>". Mouse only (`tabindex="-1"`, `aria-hidden`): the keyboard uses the Menu key or Shift+F10. The ✕ is named and titled "Close <label>".
- **Long labels** are cut with an ellipsis past 16rem; the tooltip keeps the full text.
- **Not checked:** `dir="rtl"`.

### Layout props: `justify`, inset, `wandSlot`
- **`justify?: "start" | "between" | "end"`** on `ui-row` (`Justify` in `components.ts`): the main-axis placement of the items; `start` is the default and any other value. For some items at the start and the rest at the end, group each side in its own row and give the outer row `between`. `ui-stack` has no `justify`.
- **`pad?`, `padInline?`, `padBlock?`** on `ui-stack` and `ui-row` (`Inset`): a step of the spacing scale as `gap` (`0` to `6`; a number or its text). `pad` insets all four sides; each axis's own prop overrides it. Drawn as logical padding. Any other value (`7`, `2.5`, `"4px"`) is no inset; no CSS length crosses from a view. A tab whose view fills (see Size above) has no page padding around it, so a view that wants an inset gives its own.
- **`wandSlot`** (bool on `ui-stack` and `ui-row`): where the shell draws the wand of the prepared conversations of a `menu` place ([[Prepared conversations]]). A node with `wandSlot` draws, at the end of its children, the wand of the nearest enclosing `menu` node; that node then draws none of its own. Without a slot, a `menu` node's wand goes at the end of its own children. Code: `shell/src/ui/plugins/wandSlots.ts`, `NodeWand.tsx`.
- **The top bar:** a status view with `area` `header` or `workspace` gets its `init.size` measured on the top bar (`header.topbar`), so `compact` means a phone; a status-bar item's stays `compact`. At compact width the bar stays one row (`shell/src/ui/frame/topbarLook.ts`).

### Hosting a lent view, and the editable grid
Code: `packages/plugin/src/{slot,display,components,protocol}.ts`, `view/{view,viewTypes,index}.ts`; `shell/src/plugins/{slotViews,slotConfig,slotContext,runtime,protocol,components}.ts`; `shell/src/ui/lib/{gridGeometry,gridEdit}.ts`; `shell/src/ui/plugins/{RemoteGrid,RemoteHostedSlot,RemoteSlot,RemoteView}.tsx`. What the Dashboard does with it: [[Dashboard plugin]].

**`ui-slot` `{ slot, contribution?, context?, layout?, fallback? }`, events `config`; takes `command`.**
- **`slot="shell.viewer"`** is hosted: `context` `{ name, path?, mime, size?, source, viewer? }` (`name`, `mime` and `source` required, else the `fallback`); `viewer` is the person's choice, `<plugin>.<id>`, which the owner's view passes on. The chosen viewer runs in its own worker inside the slot, with the context minus `viewer`; another choice starts another worker, the same one gets `context`.
- **A slot of the hosting view's own plugin** (`dashboard.panel` in a Dashboard view): `contribution` `<plugin>.<id>` names the lent view to run, the entry of that plugin's `slotViews` with that `slot` and `id` ([[Plugin runtime]]). It runs in its own worker (`init` with that `slot` and the `context` prop, an object, else `{}`), keeps its plugin from the idle stop while shown, gets `context` again when it changes, and another `contribution` starts another worker. Its region is named "Runs, lent by Runner" (the title alone when it is the hosting plugin's own), unless a labelled `ui-panel` of the host frames the slot. The shell judges neither `when` nor a failed plugin; the owner knows those from `slot.list`.
- **Not hosted:** any other slot draws `fallback` (nothing without one) with `data-slot-state="not-hosted"`. `data-slot-state` is `hosted`, `loading`, `empty` (not found), `not-hosted` or `failed`; `data-viewer` is the viewer's key.
- **The `context` cap:** the prop as JSON text in UTF-8, at most **4,096 bytes** (`SLOT_CONTEXT_MAX_BYTES`) in a core slot (`shell.viewer`) and **20,480 bytes** (`OWNED_SLOT_CONTEXT_MAX_BYTES`) in a view slot the hosting view's own plugin owns; anything that is not JSON is over. Over it, the slot runs no view (a running one is stopped) and shows `role="alert"`, `data-slot-state="failed"`, `data-slot-error="context-too-large"`. Back under the cap, the view starts again. The lent view never gets a context cut short. A tab's or card's context is the shell's own and not capped.
- **One `ui-slot` runs one contribution**; a *many* slot is not drawn whole: the owner places one per contributor it wants.
- **The write-back, `config`** (worker → shell): `{ "t": "config", "id": 4, "config": { … } }`, `config` an object (else ignored), `id` counted with `call`'s. Relayed to the hosting view as the `ui-slot`'s event `config { request, config }` (`request` the shell's `c1`, `c2`…), answered by the host with the command `config-result { request, error? }` on that `ui-slot`. The panel gets a `result` of its `id`: `ok` with `value: null`, or an error: `refused` with the host's line (cut to 300 characters), `no-host` (not hosted, the host does not listen to `config`, or the slot went away), `timeout` (15 s), `refused` "Too many settings writes are waiting" past 8 waiting per slot. Toolkit: `saveConfig(config): Promise<void>` ([[Plugin SDK]]).
- **`ui-grid`'s `fold`, `fixedRows`, `maxRows`, `editable`, `move` and `resize`, `ui-grid-cell`'s `key` and `label`, and `ui-grid-handle`:** [[Grid widget]].
- **Region names:** a hosted view of another plugin is "Runs, lent by Runner"; a tab's view is named by the tab's title alone; a pane's view is no region of its own (`shell/src/plugins/viewLabel.ts`). The tab strip's tooltips, the pane rail and the status items' hidden text keep "lent by" to tag the origin of items of several plugins side by side.

### `ui-markdown`, a Markdown document
Code: `packages/plugin/src/markdown.ts` (`MarkdownProps`, `MarkdownLinkPayload`, `MarkdownScroll`, `MarkdownScrollTo`, `MAX_MARKDOWN_TEXT`), `shell/src/state/{markdown,markdownLinks}.ts` (the safe tree and the link rules), `shell/src/ui/lib/{Markdown,MarkdownTree}.tsx` and `markdownLook.ts` (the drawing, shared with the store page's `MarkdownView`), `shell/src/ui/plugins/RemoteMarkdown.tsx` (the bridge).
- **Props `{ text, path?, wikiLinks?, scrollTo? }`, no children; events `link`, `scroll`.** `text` is drawn up to **512 KiB**; past it the rest is cut and the shell says so under the text. `path` (at most 4,096 characters) is the document's own path, which relative links resolve against.
- **One parser, never HTML:** `mdast-util-from-markdown` with GitHub's extensions (`micromark-extension-gfm`, `mdast-util-gfm`). Drawn: headings h1–h6 (shifted by the slot's heading offset, at most h6), paragraphs, emphasis, strong, strikethrough, inline code, fenced and indented code blocks (monospace, focusable, scrolling sideways; the language kept as `data-lang`, no syntax colours), nested lists, task lists (a read-only box), block quotes, tables with their alignment (at most 64 columns), rules, links, bare `https://` autolinks. Footnotes show as `[^n]` text where written. Raw HTML stays visible as text.
- **Links:** an `https:` link opens outside Papote through `openExternal`; its tooltip is always the real address, `title · href` (or `href` alone when there is no title), never the author's title alone (`shell/src/state/external.ts` `externalTitle`; WebView2 shows no status bar). A local link (relative, `/` from the workspace's root, or `#anchor`) never navigates the page: an anchor of a heading of this document (GitHub's anchors) is scrolled to and focused by the shell, and no event is sent; any other is sent as `link { href, path?, anchor? }` with `href` as written, `path` resolved against `path`'s folder (each segment percent-decoded before `..` is read, so `%2e%2e` is a step up; `?query` dropped; absent for an anchor alone, a link climbing above the root, or a segment that decodes to `/` or `\`) and `anchor` decoded. `file:`, `http:`, `mailto:` and any other scheme are drawn as text.
- **`wikiLinks`:** `[[target]]` and `[[target|label]]` outside code become link chips, resolved in one batch through `shell.link`. A target with no scheme takes the first scheme the hosting plugin owns (`[[Runner]]` in the Wiki plugin is `wiki:Runner`). A document is capped at **1000 links**; past that the rest stay text. Inside a GFM table cell, `|` needs `\|`. For a resolved chip the shell opens the target itself, then sends `link` with only `{ href }`.
- **Diagrams:** a fenced block is drawn by the plugin that claims its language through `shell.fence`, in that plugin's sandboxed render frame; the shell cleans the SVG and shows it with zoom, pan and maximise. With no such plugin the block is code ([[Diagrams plugin]]).
- **Images** (`imagePolicy` in `shell/src/state/markdown.ts`, `shell/src/ui/lib/{MarkdownImages,MarkdownFileImage}.tsx`; **built 2026-12-12**, before which none was loaded):
  - **A file of the workspace** (a relative path from `path`'s folder, else from the root; `/x` from the root; `file:x`) is loaded at once, when its placeholder comes within 400 px of the window, through the Files plugin's handler `file.image { path }` (`shell/src/state/workspaceImages.ts`): the path resolved inside the workspace folder again, the type read from the first bytes (PNG, JPEG, GIF, WebP, SVG), over 2.5 MiB refused; drawn as an `<img>` on a `data:` URL, so an SVG's scripts never run. An answer is kept 30 s. Without the Files plugin, or for a missing file or no image, the placeholder stays. A path above the root, another disk or a `file:` address of elsewhere is never loaded.
  - **An `https:` image** is a button with its alt text and host, loaded only when the person clicks it (a remote image tells its host who reads), without a referrer; once clicked, that address shows wherever it is drawn again until the window closes. The window's policy allows it: `img-src 'self' data: https:` (`shell/index.html`, `crates/papote-app/tauri.conf.json`).
  - **Any other** (`http:`, `data:`, `javascript:`, `blob:`…) is a placeholder with an image icon and its alt text, never loaded. So is an image among a link's words, where a click follows the link, and every image past 64 (`MAX_IMAGES`) in one document.
  - The same rules serve an agent's reply ([[Conversations and agents#Images in a reply's text]]); a store page shows only the images its manifest lists in `aboutImages`.
- **Fills a tab:** `.ui-markdown` joins the `fills` variant (`tailwind.css`, `TAB_PAGE`): in a tab's main area the document takes the room left and only it scrolls; elsewhere it is as tall as its text. The text keeps lines of at most 48rem on the start side. A filling tab runs edge to edge (no page padding around a splitter, the code editor, a list, a tree or a Markdown document, `fills:p-0`); the document pads its own text inside the box that scrolls. A content-only view takes the full width of the page, with the page's padding.
- **Keeping its place:** the event **`scroll { block, top, anchor? }`**, at most every 100 ms, sent only to a view that listens and only while the document scrolls itself (in a tab): `block` the index from 0 of the top-level block whose bottom is below the top edge, `top` the whole pixels of it hidden above the edge, `anchor` the anchor of the last heading at or above the edge. The prop **`scrollTo { block?, top?, anchor?, seq }`** is followed once per new `seq`, after the text of the same update is drawn; `block` (clamped) wins; without it, `anchor` puts that heading there (less `top`). For the same text `{ block, top }` comes back to the pixel; after the text changed, `{ anchor }` is the safer way back. Code: `shell/src/ui/lib/markdownScroll.ts` (tested in `shell/test/scrollPlace.test.ts`), `Markdown.tsx`, `RemoteMarkdown.tsx`.
- **Parsing off the main thread** when the text is not small and plain (the parser is quadratic on long runs of `[`, `*` and `_`; [[Frontend performance principles]]). Code: `shell/src/state/{markdownJob,markdownPool,parsedMarkdown}.ts`, `markdown.worker.ts`, `shell/src/ui/lib/{MarkdownPlain.tsx,markdownStrings.ts}`. It serves every Markdown surface (`ui-markdown`, the store page's `MarkdownView`, an agent's reply in `MessageMarkdown`).
  - **Routing:** a text of at most **8 KiB** with at most **256** of the characters `[`, `*` and `_` is parsed on the page, in the same render. Anything else goes to a pool of **two** shared Web Workers, started on first use.
  - **Time budget:** **2 s plus 4 ms per KiB** of text. The clock starts when a worker picks the job up. When it runs out the worker is terminated and replaced, and the surface shows "This text took too long to format, so it is shown as plain text." followed by the text as plain, wrapped text. A worker that fails, or a parse that throws, shows "This text could not be formatted, so it is shown as plain text."
  - **One running, one waiting:** each surface keeps one parse running and one waiting; a newer text replaces the waiting one, and an answer older than what is shown is dropped.
  - **No flash:** a text that grows past the limit keeps its last blocks until the worker answers.

### ui-frame, a page of another site
Built 2026-12-08. Code: `packages/plugin/src/frame.ts` (`FrameProps`, `FRAME_HEIGHT`), `shell/src/plugins/frameOrigin.ts` (the checks), `shell/src/ui/plugins/frameElement.ts` (the iframe), `shell/src/ui/plugins/RemoteFrame.tsx` (the bridge).
- **Props `{ src, title, height?, allow?, sandbox? }`, no children, no events.** `title` is required (a screen reader's name). `height` is in rem, kept within 4 and 80; without it the frame fills its box. `allow` lists permission policy features; only those the manifest's `frames` gives the origin are set. Open to every plugin.
- **The origin must be granted:** `src` is `http:` or `https:`, not the window's own origin nor Papote's frame loader or IPC host, and its origin is in the grant's `embed:` items (exact, or `:*` for any port). Otherwise the node shows "This frame was not shown. <reason>" and the view gets an `error` of code `bad-frame`. Nothing is drawn until the workspace's plugins are known.
- **Sandbox:** a plugin that is not power gets `sandbox="allow-scripts allow-forms allow-popups allow-same-origin"`; a power plugin's frame is sandboxed only with `sandbox: true`. Every frame gets `referrerpolicy="no-referrer"`, `loading="lazy"` and, where the browser has it, `credentialless`.

```ts
el("ui-frame", { src: "https://grafana.example.com/d/build", title: "Build times", height: 24, allow: ["fullscreen"] });
```

The manifest side (`frames`, which features each kind of plugin may name) and a page view's `ctx.frame`: [[Plugin sandbox#ui-frame and frames]].

## Menus, keys and focus
Common to lists, tabs and containers; each is **opt-in by the node's props and `events`**, so no key and no focus event crosses the worker unless asked. Nodes that take them: `ui-stack`, `ui-row`, `ui-button`, `ui-icon-button`, `ui-text-field`, `ui-tabs`, `ui-list`, `ui-tree`.

| Prop or event | Meaning |
|---|---|
| `menu="<place>"` | The shell opens that menu on right-click, the Menu key or Shift+F10, with the facts `menuContext` (an object; anything else counts as `{}`; a list row's over 1 KB of JSON is dropped), the view's plugin as the owner; the view gets no `contextmenu`. A bare place (`pane:explorer/item`) is the view's own plugin's. On `ui-tab`, `ui-stack`, `ui-row` and list rows; the innermost node with `menu` wins. A list row is selected first if it was not. The menu is drawn by the shell ([[Plugin manifest]]) |
| event `contextmenu` | Without `menu`: `{ key?, index?, x, y, via: "mouse"\|"key" }`; `x`, `y` are CSS pixels from the view's top-left corner. The view opens its own `ui-menu` (with `at`) |
| `keys: ["F2", "Delete", "Mod+Enter"]` | Only these keys, when focus is in the node or below, are sent as the event `key` `{ name, mods: { ctrl, shift, alt, meta }, key?, index? }` (`key` and `index`: the focused tab or row). `name` is the entry as the view wrote it. Matching needs the exact modifiers; a letter or digit also matches by its place (`Shift+1`). `Mod+K` and `Mod+,` never reach a node. A matched key is kept from the page and from the nodes around it: the innermost node that asks gets it. A list's keys come before its own |
| `scope="<plugin>.<name>"` | Becomes `data-key-scope` on the node's outer element only when the prefix is the view's own plugin; `shell.command` entries may name it ([[Plugin manifest]]) |
| events `focus`, `blur` | `{}`; sent when focus crosses the node's edge, not on moves inside it |

**The focus rule.** A view may move the focus (a field's `autoFocus`, a tab's `editing`, a terminal's `autoFocus`, the `focus` and `select` commands of the code editor and the terminal) only when the focus is already inside that view's root, or on nothing (`body`), or within **1 s** of a trusted key or pointer press inside the view's root, or when the element is inside an open `<dialog>` (a `ui-dialog` is modal). Otherwise the request is ignored, so a status item or a card cannot take the typing from the Composer mid-word (`shell/src/ui/lib/focusGate.ts`, `GESTURE_MS`). The shell's own fields are not gated.

**Fields inside a node.** A right-click or Menu key made inside an input, textarea or editable region nested in a plugin node no longer reaches the node: neither its `menu` nor its `contextmenu` fires, and the person gets the shell's edit menu. A `ui-text-field` that listens for `contextmenu` itself still receives it (`inInnerField` in `remoteCtx.ts`; `remoteCtx.ts` also sends no key event from an `aria-disabled="true"` element).

## Styling: design props, no CSS
A view **cannot send CSS**. The `<style>` of an SVG it draws (`ui-svg`, a fenced diagram) stays inside that drawing's own shadow root, so it styles only the drawing, not the shell (`shell/src/ui/lib/diagrams/drawingRoot.ts`). Components take `tone` (neutral, primary, success, warning, danger), `size` (`small`, `large`) and `emphasis` (`low`, `high`); spacing is a token scale (`gap`, `pad` from 0 to 6). The shell applies the tokens, so provenance colours and themes hold ([[Design principles]]).

Tailwind CSS v4 is internal to the shell ([[UI component guidelines]]): a plugin passes no CSS and no class. Each design prop maps to a table of Tailwind classes in the library (`shell/src/ui/lib/look.ts`: `TONE_TEXT` and `TONE_FILL` by `tone`, `GAP` by `gap`), so a prop's value is a key of the table and nothing a view sends reaches a class name.

## Rich widgets
Run in the shell, not the worker, which sends data and props and receives events. Plugins fill their extension points as data from backends. Every widget, with its tag and page, is listed in [[Widgets]].

| Widget | Page |
|---|---|
| `ui-code-editor` (CodeMirror 6) | [[Code editor widget]] |
| `ui-diff` | [[Diff widget]] |
| `ui-log` | [[Log widget]] |
| `ui-markdown` | Above, `ui-markdown`, a Markdown document |
| `ui-svg`, fenced diagrams | [[Diagrams plugin]]; a second picture sent to the same `ui-svg` node is drawn (the viewer is keyed on the drawing) |
| `ui-graph` | [[Graph widget]] |
| `ui-grid` (editable) | [[Grid widget]] |
| `ui-capture` | [[Screenshot plugin]] |

**`ui-capture`:** a full-window veil to select an area of Papote's window or, in the desktop app, of the screen, then a sketch modal (Pen, Rectangle, Ellipse, Arrow, Text, four colours, Undo), and a PNG to the clipboard. Props `open`, `source`, `handle`; events `done`, `cancel`, `error`. Code: `shell/src/ui/lib/capture/`, `shell/src/ui/plugins/RemoteCapture.tsx`, `shell/src/capture/`, `packages/plugin/src/capture.ts`. DOM capture uses `modern-screenshot`; the gesture window is 1000 ms; a second capture while one is open fails with `capture-failed`; `handle` is honoured only for the plugin and workspace it was given to, once, within 30 s, and is passed in the same batch as `open`. It needs the grants `capture.window`, `capture.screen`, `clipboard.write` ([[Plugin manifest]]) and a person's gesture just before `open`. *Why a widget and not a canvas in the worker:* the picture is megabytes and a worker message is capped at 1,000,000 bytes, and the veil must cover the whole window, which a view cannot. As with the code editor's text, the image stays in the shell and only props and events cross.

## Watchdog
The shell stops a worker and shows "this plugin failed" with **Reload** in its slot, which keeps its size. The shell checks every message a worker posts before it reads it (`shell/src/plugins/limits.ts`); a message that breaks a limit is never applied. The ping is `shell/src/plugins/watchdog.ts`.

| Trigger | Value |
|---|---|
| No `pong` (`{ "t": "ping" }` every 5 s; every 30 s while hidden) | stopped after 10 s |
| Uncaught error in the worker | stopped at once |
| A message over 1 MB (**1,000,000 bytes** of its JSON text in UTF-8) | stopped at once, `batch-too-large` |
| A hot moment: a message and the 120 before it within one second (any kind), or one `mutations` message over 1,000 records; hot moments lasting 5 s with no gap over 1 s between two of them | stopped, `rate-limited` |
| More than 20,000 nodes in a view, a tree deeper than 64 | the record is refused, `bad-node` |
| Notifications of a topic buffered while its `sub` snapshot loads | 100 `patch` notifications per topic; the oldest are dropped, nothing is stopped ([[Backend design]]) |

- Each of the two hot rules keeps its own run; a gap over 1 s starts a new run.
- The code and a one-line message appear in the failure text and are logged.
- Unlike view events, which are dropped while a worker is not running, the only queue is the per-topic buffer of `patch` notifications.
- **A message's size** is counted as its JSON text would be, plus what a structured clone holds that JSON does not write: a `Blob` or `File` counts its `size`, an `ArrayBuffer` or a view its byte length, a `Map` or `Set` its entries. Any other object that is not a plain object, an array, a Date, a RegExp, an Error or a boxed primitive (an `ImageData`, an `ImageBitmap`) cannot be sized and is refused as over the limit.

## Versioning
- Components and props are added only in a new `api`; a view for `api` 1 sees the same library whatever Papote's version. The build supports `api` `1` only (`VIEW_API`).
- An unknown tag or prop gets an `error`, never a guess.
