# Plugin system › Remote rendering

A plugin view never touches the page. It runs in a Web Worker, describes a tree of `ui-*` components, and the shell draws that tree with its own components; the person's actions come back as events. This page is for a developer who writes a view or debugs one that fails. Part of [[Plugin system]]; the toolkit is in [[Plugin system › SDK]].

```mermaid
sequenceDiagram
  participant S as Shell
  participant W as Worker (view)
  participant C as Core
  S->>W: init (slot, context, theme, locale, size)
  W->>S: mutations (insert, prop, text)
  S->>W: event (press, input, select)
  W->>S: call (handler, args)
  S->>C: plugin.call
  C-->>S: value or error
  S-->>W: result
  S->>W: ping (every 5 s)
  W-->>S: pong
```

## How it runs

- The shell loads the module the manifest's `view` names and starts it in a Worker from a Blob URL. Its first line imports [view-prelude.js](file:shell/public/view-prelude.js), which removes `fetch`, sockets, storage and the like from the worker, and fails the view if one stays ([[Plugin isolation]]). The view's only way out is `call`, which the shell relays; it never sees the socket or the token.
- Each worker message is a `mutations` batch of `insert`, `remove`, `text` and `prop` records, or one of the asks listed in [protocol.ts](file:packages/plugin/src/protocol.ts) (`call`, `toast`, `navigate`, `command`, `announce`, `suggest`, `open-external`, `copy-text`, `propose`, `notify`, state and automation). A record that does not fit is refused with an `error` (`bad-tag`, `bad-prop`, `bad-node`, `bad-record`, `bad-command`, `bad-navigate`, `bad-frame`), and the others of its batch apply.
- A node gets an event only if it listed that event. A text field's `value` and a list's `selected` belong to the shell: it shows the person's change at once and sends `input` or `select` with a `seq`; a `setProp` carrying an older `seq` is dropped. The shell also takes a few keys of a text field itself: in a `search` field, with no suggestions open, ArrowDown moves the focus to the first list after it in its `ui-stack` (else its popover or dialog), a `ui-listbox`, `ui-list`, `ui-tree` or `ui-table`, whose own keys go on from there ([RemoteTextField.tsx](file:shell/src/ui/plugins/RemoteTextField.tsx), [filterList.ts](file:shell/src/ui/lib/filterList.ts)); in a `ui-picker`'s filter, ArrowDown moves to the list and Enter picks the first match ([Picker.tsx](file:shell/src/ui/lib/nav/Picker.tsx)). Lists are virtual: the shell sends `range`, and the view inserts only those rows. A `ui-splitter` with a `narrow` prop is measured by the shell, which sends `narrow { narrow }` once first measured and each time its width crosses 40rem; the view answers by setting `narrow` to the region to show ([componentEvents.ts](file:packages/plugin/src/componentEvents.ts), [[UI guidelines › Component library]]).
- A view of one plugin hears that plugin's backend through `view-event`, to every running view of it; nothing is stored or replayed ([[Plugin system › Runtime]]).

## The `init` environment

`init` carries `api` (`VIEW_API`, 1), `slot`, `context` (a tab's `tab`, `path` and `query`, a card's `data`, and so on), `theme` (`mode` and `tokens`), `locale`, `size`, `workspace` (`slug`, `name`), `plugin` and `worktree`. It is sent again, whole, when the size class, theme, locale or worktree changes, and the view is not remounted: `onEnvironmentChange(environment, changed)` runs, not for the first `init`. A change of context arrives as `context`. A tab's context gets `clickedLink` once, set by the shell alone, in the `init` or `context` of the navigation a web link the person clicked made into the tab (equal to `query.open`, the Browser plugin's case; sent even when that address was already shown); never for an address typed, reloaded or reached by Back, Forward or `navigate` (`TabContext` in [protocol.ts](file:packages/plugin/src/protocol.ts)).

The size class (`compact`, `regular`, `wide`) comes from the slot's own width, told once measured and then after the width holds still for 150 ms; the view never gets pixels ([[UI guidelines › Responsive design]]). A status item is always `compact`, unless its slot names an element to measure. `hidden` and `visible` tell a view that its slot left the screen; it is still applied, and told after a second out of sight.

## Watchdog and limits

| Rule | Value | When broken |
|---|---|---|
| Ping | Every 5 s (every 30 s while hidden) | No `pong` for 10 s: the view fails |
| One message | At most 1,000,000 bytes of JSON | `batch-too-large`: the view fails |
| Message rate | Over 120 a second, or over 1,000 records in a batch, for 5 s running | `rate-limited`: the view fails |
| `navigate` | 10 a second | The others are dropped |
| `announce` | 300 characters, 500 ms apart | Cut, the latest wins |
| `suggest` | 20 items of 200 characters | Cut |
| Dispose | `dispose`, then the worker is stopped after 1 s | |

A message over a limit is never applied. Handler calls have their own time limits ([[Plugin system › Runtime]]).

## Page views

A power plugin's entry with `"runtime": "page"` runs in Papote's window, not in a worker: `mount(root, ctx)` of a `PageModule` draws the DOM itself, into a shadow root (the host element with `"shadow": false`). `ctx` has the `init` fields, `call`, `toast`, `navigate`, `on` (`context`, `environment`, `visible`, `hidden`, `event`), `frame` and, for declared hooks, `papote` ([page.ts](file:packages/plugin/src/page.ts)). An entry of a plugin whose grant lacks `power` runs as a worker view; in safe mode a page entry runs nothing and its place says "Safe mode: the view is off" ([pageEntry.ts](file:shell/src/plugins/pageEntry.ts)).

## A failed view

A view is `loading`, `running` or `failed`. It fails when its module cannot load or start, the worker throws, the watchdog or a limit trips, the view calls `failView(message)`, or drawing its tree throws. The shell stops the worker and shows, in the view's place and keeping its size, "<plugin>'s view failed: <reason>" with **Reload** ([ViewFailed.tsx](file:shell/src/ui/plugins/ViewFailed.tsx)); a status item shows it on one line. In the top bar a failed view is started again once by itself, then shows a warning icon whose menu has **Reload** and **Investigate** ([BarViewFailed.tsx](file:shell/src/ui/plugins/BarViewFailed.tsx), [barFailure.ts](file:shell/src/ui/plugins/barFailure.ts)). Reload forgets the plugin's cached sources and starts a new runtime; a Reload of the plugin does the same for every open view ([[Plugin system › Runtime]]).
