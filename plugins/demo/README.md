# Demo plugin

An example for people writing a Papote plugin. It lends these, and shows its sandbox:

- an **agent tool**, `demo.roll_dice` (the model sees `demo__roll_dice`), whose result shows in the conversation as a **card**;
- a **status item**, `rolls`, counting the dice rolled in this workspace;
- a **tab**, *Dice*, whose view rolls dice through the plugin's backend and follows every roll, the Assistant's too, through the backend's `rolled` event;
- a second **tab**, *Log*, the first user of the shell's log widget `ui-log`: lines written by the view through `logAppender`, and lines the backend sends straight to the widget with `feed` (below, *A log*);
- **a panel for the Dashboard plugin**, *Dice rolls*: the last roll, a button that rolls, and the dice it rolls, a setting each panel keeps on its dashboard with `saveConfig` (below, *Lending a Dashboard panel*);
- **faces lent by another plugin**: the demo `requires` `dice-faces` and offers it a slot, `demo.face`; dice-faces answers the face of each die (⚀ to ⚅), which the tab, the card and the panel draw (below, *Using a plugin it requires*);
- **a contribution to another plugin**: with Files in the workspace, each line holding `TODO` in Files' editor is underlined and marked in the gutter, in the saved file and as you type (below, *Filling another plugin's slot*);
- **its sandbox at work**: the backend is a WebAssembly component run by Papote's runner. It records each roll in its data folder, may only read the workspace folder, and its tab's *Sandbox* buttons (or the `probe_sandbox` tool) try one allowed read and two writes the sandbox refuses. The runner reports each in the workspace's **Activity** pane.

Its views use [`@papote/plugin`](../../packages/plugin/README.md), the library for TypeScript plugins: `@papote/plugin/view` (the components, `call`, `init`, events, `onViewEvent`). Its backend is **Rust**, built for `wasm32-wasip2` with `wit-bindgen`: the SDK's backend half (`@papote/plugin/backend`) runs only as a Node process today, as the SDK cannot yet build a component nor reach files from one (wiki: *Plugin SDK › Target: a component*). The design behind it is in the wiki: *Plugin manifest*, *Plugin runtime*, *Plugin sandbox*, *Remote rendering*.

## Folder layout

```
plugins/demo/
  plugin.json                 the manifest: identity, backend, what the plugin lends, permissions
  package.json                `build` bundles the views and builds the component; `typecheck`; `test`
  tsconfig.json               typechecks the views and shared/ (esbuild bundles the views)
  scripts/build-backend.mjs   cargo build --target wasm32-wasip2, copied to dist/backend/demo.wasm
  backend/Cargo.toml          the backend crate (its own Cargo workspace, not Papote's)
  backend/src/lib.rs          the component's entry: the `papote:plugin` world, `rpc.handle`, `host.notify`
  backend/src/plugin.rs       the tools and handlers, on papote-plugin-sdk (plugin_tests.rs: its tests)
  backend/src/log.rs          the Log tab's ticker and flood lines, sent as the notice `log.feed` (the ticker from a timer)
  backend/src/dice.rs         the dice
  backend/src/faces.rs        asks dice-faces for the dice's faces through the slot `demo.face`, or says why there are none
  backend/src/journal.rs      the rolls, one JSON line each in /data/rolls.jsonl
  backend/src/probe.rs        the sandbox probes
  backend/src/todos.rs        the TODO marks for Files' editor slots
  shared/types.ts             what the handlers answer and the event carries (Roll, History, Probe, ROLLED)
  views/tab.ts                the Dice tab: the count, the last rolls, the Sandbox buttons
  views/log.ts                the Log tab: a `ui-log` with its toolbar, Generate, the ticker, Send and Clear
  views/logLinks.ts           what a link in the log comes to: a URL opened by the shell, a file the view opens in Files, or neither
  views/logBuild.ts           the fake build Generate writes (ANSI colours, levels, a `\r` progress line, links)
  views/panel.ts              the Dashboard panel: the last roll, Roll, the dice it keeps (saveConfig)
  views/panelConfig.ts        what the panel reads of its context and settings, checked (untrusted)
  views/faces.ts              draws a die with its face, or a plain number and the reason
  views/checks.ts             checks of what the backend sends the views (isHistory)
  views/strings.ts            the views' words by key, with plural forms, and the locale's numbers
  cards/dice.ts               the view drawing "dice" cards in a conversation
  test/                       vitest: the panel and the Log tab against a stand-in shell (fakeShell.ts)
  dist/                       built by `pnpm build`, not committed: views/tab.js, views/log.js, views/panel.js, cards/dice.js, backend/demo.wasm
```

Papote finds a plugin by its `plugin.json`, one folder deep in a plugins folder. In development the server reads the repository's `plugins/`; `papote-server --plugins-dir <dir>` names others (a release build reads only those). The folders are read once, when the server starts.

A plugin found does nothing until it is **added to a workspace**: until then it does not start, offers no tool to the model, and draws no tab, status item or card there. Every workspace starts with no plugin, the demo included. Add it in **Settings › Marketplace** (the *Settings* gear in the top bar, then *Marketplace* under *Papote*): its card reads "Not added to *workspace*"; press **Add to *workspace*…**, read what the dialog grants, and confirm with **Add Demo**. Adding compiles the component (a few seconds). The page adds to the workspace it was opened from; switch workspace for another. The model can also propose it with an `add-plugin` card in a conversation, which has the same Add. Adding the demo adds `dice-faces` too, which its `requires` names (below, *Using a plugin it requires*). **Remove…** on the same card takes it out of the workspace and stops it there.

## The manifest

```json
{
  "$schema": "https://papote.dev/schema/plugin/1.json",
  "id": "demo", "name": "Demo", "description": "…", "category": "Examples",
  "version": "0.7.0", "api": 1,
  "requires": { "dice-faces": ">=1.0.0 <2.0.0" },
  "offer": { "face": { "kind": "one", "accepts": "data", "context": { "values": "array", "sides": "integer" } } },
  "backend": { "kind": "wasm", "component": "dist/backend/demo.wasm" },
  "permissions": { "files": { "read": ["${workspace}"] } },
  "contribute": {
    "shell.tab": [{ "id": "dice", "title": "Dice", "icon": "dices", "view": "dist/views/tab.js" }],
    "shell.status": [{ "id": "rolls", "title": "Dice rolls", "icon": "dices", "handler": "status", "side": "right" }],
    "conversation.card": [{ "kind": "dice", "view": "dist/cards/dice.js" }],
    "dashboard.panel": [{ "id": "rolls", "title": "Dice rolls", "icon": "dices", "description": "…",
                          "view": "dist/views/panel.js", "width": 1, "height": "fit" }],
    "files.editor.diagnostics": [{ "handler": "todos", "live": true }],
    "files.editor.gutter": [{ "handler": "todos", "live": true }]
  },
  "tools": ["roll_dice", "probe_sandbox"]
}
```

The file is strict JSON: no comments, no trailing commas, and an unknown key is refused, so a typo fails loudly. When Papote refuses a manifest, the plugin shows as failed with the reason.

| Field | Rule |
|---|---|
| `id` | Lowercase letters, digits, `-`, `_`; at most 24 characters; never `__` or `.`; not `papote`, `shell` or `conversation`. |
| `version` | Semver, `1.2.3`. |
| `api` | The plugin contract version. Papote refuses a plugin whose `api` it does not support (it supports `1`). |
| `backend.kind` | `wasm` (the default: a WebAssembly component named by `backend.component`, run in Papote's sandbox) or `native` (a program named by `backend.run`, run **without a sandbox**, meant for power plugins only). |
| `backend.component` | The `.wasm` component, relative to the plugin folder. Here it is built, not committed: run `pnpm build` first. |
| `permissions` | `files` (`read`, `write`, `cache`), `programs` (`always`, `detect`), `network`, `embed`, `secrets`. Checked when the plugin is read, shown when it is added, and all granted and recorded then. For a `wasm` plugin the runner enforces them: the component reaches only the folders granted and the hosts and programs declared. |
| `contribute` | Keyed by slot id. Served now: `shell.tab` (`id`, `title`, `icon`, `view`), `shell.status` (`id`, `title`, `icon`, `side`, and **either** `handler` **or** `view`) and `conversation.card` (`kind`, `view`). A plugin's own view slot, such as the Dashboard's `dashboard.panel`, is served to that plugin (below). Other slots are accepted and kept but not served yet. |
| `view` | A path to one self-contained JavaScript module (`.js` or `.mjs`, at most 2 MiB), relative to the plugin folder. It cannot import its siblings: bundle it (here `dist/…`, built from `views/` and `cards/`). |
| `icon` | A [Lucide](https://lucide.dev) name (`dices`) or the path of the plugin's own `.svg`. |
| `tools` | Optional: tool names listed early, for the add card. The real list comes from `tools/list`. |

Names are bare inside the plugin (`roll_dice`, `rolls`) and prefixed outside it (`demo.roll_dice`): Papote adds the prefix.

**The grant pins the kind.** Adding a plugin records its backend kind with its grant, and a manifest whose kind differs later does not start ("add it again"). The demo was `native` before 0.2.0: in a workspace where the old demo was added, **remove it and add it again**.

## The sandbox and the Activity pane

The component sees only the folders it was granted, by fixed names (wiki: *Plugin sandbox › Names inside the component*), and opens them with plain `std::fs`:

| Name inside | Folder | Access | Why the demo has it |
|---|---|---|---|
| `/data` | `${data}`, the plugin's data folder for this workspace | read-write, always | the rolls, `rolls.jsonl`, so the count outlives a restart |
| `/cache` | `${cache}` | read-write, always | unused |
| `/workspace` | `${workspace}`, the workspace's folder | read-only (`files.read`) | the *Read the workspace* probe |

The runner sees each open and each refusal and reports it; the core lists it in the workspace's **Activity** pane. What the demo makes it report:

| What | Row in Activity |
|---|---|
| A roll (the tool, or the tab's **Roll 2d6**) | allowed **write** of `<data>/rolls.jsonl` |
| *Read the workspace* (`probe_sandbox` with `read-workspace`) | allowed **read** of the workspace folder |
| *Write in the workspace* (`write-workspace`) | refused **write**: "/workspace is granted read-only" |
| *Write outside the sandbox* (`leave-sandbox`: `/data/../papote-demo-probe.txt`) | refused **write**: "outside the folders granted to the plugin" |

Uses are folded per 2 s window: the first 8 distinct uses of each outcome are a row each, and the rest of the window (repeats included) one row per granted folder with a count, whose target is the folder. A file that does not exist yet (the first read of `rolls.jsonl`) is not reported.

**A workspace with no folder** cannot start the demo, as it names `${workspace}`: the add card flags it, and the start fails until the workspace has a folder.

## How the backend talks to Papote

One runner per plugin per workspace it is added to, started on demand: the first time the model is offered tools, a view calls a handler, or the status bar needs the item's value. The host starts `papote-plugin-runner` (beside the server's executable) with the start configuration; the runner instantiates the component and calls its export `rpc.handle(message) -> option<string>` once per JSON-RPC message, the answer being `none` for a notification. The component sends notifications with the import `host.notify(message)`. Both are in the world `papote:plugin@0.1.0`, `crates/papote-plugin-runner/wit/plugin.wit`; `backend/src/lib.rs` binds them with `wit-bindgen`. Each message has the shape it would have on a native backend's stdio, below. Never print to stdout: log with `eprintln!`, which the runner keeps.

Limits: a tool call 120 s, a handler 15 s, 256 MiB of memory, one answer at most 4 MiB. Calls are serialised. Memory does not survive a timeout or a trap (the runner starts the component again), which is why the rolls live in `/data`.

What Papote sends:

| Message | When | The plugin answers |
|---|---|---|
| `initialize` (MCP) | first | `{ protocolVersion, capabilities: { tools: {} }, serverInfo }` |
| `notifications/initialized` (MCP) | after `initialize` | nothing (a notification) |
| `tools/list` (MCP) | once, at start | `{ tools: [{ name, description, inputSchema }] }`, bare names |
| `tools/call` (MCP) | the model calls a tool | `{ content: [{ type: "text", text }], isError?, _meta? }` |
| a handler (`status`) | the status item needs a value | `{ text, icon?, tone?, tooltip?, link? }`; params `{ workspace, id }` |
| a handler (`roll`, `history`, `probe`) | a view calls it | any JSON; params are the view's `args` |

What the plugin sends Papote unasked (notifications, no answer):

| Notification | Params | Papote |
|---|---|---|
| `status.changed` | `{ id, value }` | patches the status item `id` with `value` |
| `view.event` | `{ name, data }` | relays it as `plugin.event` to the shell, which sends the `notice` `{ name, data }` to **every running view of this plugin in the workspace** (tab, status item, cards), and to no other plugin's. `name` follows the handler-name rules; `data` is any JSON, at most 64 KiB serialized (a larger one is dropped and logged). Nothing is stored: a view that starts later asks with a call. |

A handler is any method name but the protocol's own (`initialize`, `ping`, names with `/`). A handler that fails answers a JSON-RPC error (here `-32602` for bad arguments); the view gets it.

**A card.** A tool result names a card in `_meta["papote/card"]`:

```json
{ "content": [{ "type": "text", "text": "Rolled 2d6: 3, 5 (total 8)." }],
  "_meta": { "papote/card": { "kind": "dice", "data": { "count": 2, "sides": 6, "rolls": [3, 5], "total": 8 },
                              "fallback": "Dice 2d6: 3, 5 = 8" } } }
```

`content` goes to the model. Papote saves the card with the conversation (`data` never changes once shown) and draws it with the plugin's `conversation.card` view for that `kind`; where it cannot, it shows `fallback`. A malformed card is dropped and the result kept.

**A tool's own failure** (bad arguments) is a result with `isError: true`, so the model can read it and retry. A JSON-RPC error is for protocol faults.

**Pushing a status value.** Send the notification `status.changed` with `{ "id": "rolls", "value": { "text": "3 rolls", … } }` whenever the value changes; Papote patches the status bar.

**Telling the views.** After each roll this backend also sends `{ "jsonrpc": "2.0", "method": "view.event", "params": { "name": "rolled", "data": { "count": 3, "recent": [ … ] } } }`: the history after the roll, what `history` answers. The Dice tab redraws from it, so it follows the Assistant's rolls without asking.


**Filling another plugin's slot.** Files offers its editor's slots (`files.editor.diagnostics`, `files.editor.gutter`, …) as `data` slots. The demo fills two with entries under those ids in `contribute`, each `{ "handler": "todos", "live": true }`. Files calls them through Papote's `slot.call`; Papote calls the handler `todos` with `{ workspace, slot, args }`, `args` being what Files passes: `{ path, language, rev?, version? }` for the saved file, or with `text` (and `base`, `rev`) for the text being typed, which only a `live` entry is given. The handler answers `{ items, rev }`: diagnostics `{ from, to, severity, message, source?, code? }` or gutter markers `{ line, icon, tone?, title }`, and the `rev` it was sent, so the editor drops an answer for text that has moved on. The demo never talks to Files: a plugin reaches another only through a slot the other offers. The add card does not yet say that a `live` entry reads the text being typed.

### Using a plugin it requires

`"requires": { "dice-faces": ">=1.0.0 <2.0.0" }` lists a plugin without which this one cannot work as meant. It does exactly two things: adding the demo **adds dice-faces first** (the add plan shows both), and Papote refuses to remove dice-faces while the demo needs it. It lends nothing and calls nothing: a plugin never reaches another directly, and a plugin that only lists another in `requires` does not use it, it only has it installed. To use it, the demo does what any plugin does with another's work, through a **slot**:

1. The demo **offers** a slot: `"offer": { "face": { "kind": "one", "accepts": "data", "context": { "values": "array", "sides": "integer" } } }`, whose full id is `demo.face`. `data` means the contributor answers with data, from a handler on its backend.
2. dice-faces **contributes** to it in its own manifest: `"contribute": { "demo.face": [{ "handler": "face" }] }`, and its backend (`plugins/dice-faces/backend`) answers the handler `face` with `{ faces: ["⚀", null, …] }` for the `{ values, sides }` it is given (a d6 only has faces).
3. After each roll the demo's backend (`backend/src/faces.rs`) asks the core to call the slot's contributors, `slot.call` with `{ slot: "demo.face", args }`, which only the slot's **owner** may do. It puts the faces it gets on the roll, and the tab, the card and the panel draw them (`views/faces.ts`).

**`requires` is not a guarantee that it works.** dice-faces is added, but it can be switched off, fail to start, time out or answer something else. So the lookup never fails the roll: with no faces the roll carries `facesWhy` instead, and the tab, the card and the panel draw plain numbers and say why ("Plain numbers: dice-faces gave no faces (…)"). Try it: remove the plugin's backend file or switch it off in the workspace's plugins, roll, and read the line under the roll.

**Lending a Dashboard panel.** The Dashboard plugin offers the view slot `dashboard.panel`. The demo's entry there has, beside `id`, `title`, `icon` and `view`, the fields the Dashboard's offer declares: `description` (one sentence in its chooser), `width` (1 to 4 columns) and `height` (`"fit"` or 1 to 8 rows), the size a new panel gets. Papote checks them against the offer when the Dashboard asks who lends panels (`slot.list`). It is a soft dependency: without the Dashboard in the workspace, the entry does nothing. The Dashboard never sees the panel's code or tree: it places a `ui-slot` and the shell runs `views/panel.ts` in its own worker, with `init`'s `slot` `"dashboard.panel"` and the context `{ instance, dashboard, columns, rows, config }`. The panel draws only its content, calls its own backend (`roll`, `history`) as the tab does, and hears `rolled`. Its one setting, the dice, lives in `config`, which the Dashboard keeps with the layout in a file of the workspace that may come from git, so the panel reads it as untrusted (`views/panelConfig.ts`). Choosing other dice calls `saveConfig({ dice })`: the Dashboard saves it and sends the context again (`onContext`), and only then does the button say "Roll 1d20"; a refusal (`refused` with the Dashboard's reason, `no-host`, `timeout`) puts the choice back and says why. Remove the demo from a workspace and its saved panels stay on the dashboard, shown as not lent, with **Add it…**; add it back and they return with their settings.

**Failures.** If the runner cannot start (no runner beside the server, a component that does not compile, a workspace with no folder), the component answers off the protocol, or it traps, Papote marks the plugin failed with the reason and the end of the runner's stderr; the rest of Papote runs on. **Reload** (`plugin.restart`) starts it again. A plugin whose manifest's `kind` is not the one granted fails the same way, until it is removed and added again.

## Views

A view is one JavaScript module the shell runs in a **Web Worker**. It cannot touch the page, the socket or Papote's token: it describes a tree of Papote's `ui-*` components, the shell draws it, and clicks come back as messages. It reaches its backend only by calling a handler by name.

The views here are TypeScript using `@papote/plugin/view` (`el`, `text`, `insert`, `setText`, `setProp`, `send`, `call`, `onInit`, `onViewEvent`; pings are answered for it), bundled by esbuild into one module each:

```sh
pnpm build    # in plugins/demo: views/tab.ts → dist/views/tab.js, cards/dice.ts → dist/cards/dice.js
```

`views/tab.ts` is the one to copy for a tab, `views/panel.ts` for a panel another plugin hosts: buttons with a `press` handler, calls to the backend, a list redrawn in one batch, and a notice (`onViewEvent("rolled", …)`) that redraws it when the backend rolls, checking the data first and calling `history` when it is not the expected shape. `cards/dice.ts` is the smallest view: it draws once from the card's data, checking it first.

**Words.** No view writes a user-visible string itself (wiki: UI component guidelines › 1. Text: i18n): each takes it from `views/strings.ts` by key, `s.t("roll")` or `s.t("totalOf", { total, max })`, numbers in the locale's digits. A count is a plural key with its forms (`rollsSoFar.one`, `rollsSoFar.other`), chosen by `Intl.PluralRules` with `s.plural("rollsSoFar", n)`, never `n === 1 ? … : …`, which is right in English only. The locale is `init.locale`; when the person's language changes, `onEnvironmentChange` says `locale` and the views draw again in the new words. Only English words exist yet: another language falls back to them, with its own numbers and plurals. The status item's text, "1 roll", is the one exception: a status handler gets no locale. The messages below are what the toolkit sends and handles, for a view written without it.

### The messages

Every message is a JSON object with a type `t`. Their types are `WorkerMessage` and `ShellMessage` in `@papote/plugin` (`packages/plugin/src/protocol.ts`), which the shell uses too.

| From | `t` | Fields | Meaning |
|---|---|---|---|
| shell | `init` | `api` (1), `slot`, `context`, `theme`, `locale`, `size` | First message: draw. `slot` is `shell.tab`, `shell.status`, `conversation.card`, or a plugin's view slot (`dashboard.panel`). |
| view | `mutations` | `records` | Changes to the tree, in order (below). Send one batch per update. |
| shell | `event` | `node`, `name`, `payload`, `seq`? | The person acted on a node that listed `name` in its `events`. |
| view | `call` | `id`, `handler`, `args` | Calls a handler of this plugin's backend; `args` is an object. |
| shell | `result` | `id`, `ok`, `value` or `error: { code, message }` | The call's answer. `error` is the handler's own when it threw one. |
| view | `config` | `id`, `config` | In a hosted view (a Dashboard panel): asks the host to save `config`, its settings; answered by `result` with the same `id` (`saveConfig`). |
| shell | `context` | `context` | The slot's context changed (a tab's address, a panel's size or saved `config`): same worker, no new `init` (`onContext`). |
| shell | `notice` | `name`, `data` | The plugin's backend sent `view.event` (any time after `init`). Every running view of the plugin in the workspace gets it; nothing is replayed. |
| shell | `ping` | | Answer `{ "t": "pong" }`. No pong for 10 s and the shell stops the view. |
| shell | `error` | `code`, `node`, `message` | A record was refused (`bad-tag`, `bad-prop`, `bad-node`, `bad-record`); the rest were applied. |
| view | `error` | `code`, `message` | The view gave up: the shell stops it and shows the failure. |
| shell | `dispose` | | The tab or card went away; the worker is stopped 1 s later. |

What `context` holds: in a tab, `{ tab }` (the tab's id); in a card, `{ id, kind, data }`, `data` being what the tool result put in `_meta["papote/card"].data`; in a status item, `{ id }`; in a Dashboard panel, `{ instance, dashboard, columns, rows, config }`.

### Mutation records

The root is `"~"`. A node is `{ id, kind: "text", data }` or `{ id, kind: "element", tag, props, events, children }`; ids are strings the view chooses, unique in the view.

| `op` | Fields | Meaning |
|---|---|---|
| `insert` | `parent`, `index`, `node` | Insert the node and its subtree as child `index` of `parent`. |
| `remove` | `parent`, `index` | Remove child `index` of `parent` and everything under it. |
| `text` | `id`, `data` | Set a text node's text. |
| `prop` | `id`, `name`, `value`, `seq`? | Set one prop; `null` removes it. |

### Components

No CSS crosses: looks come from design props. The props and events are typed per tag in `@papote/plugin` (`ComponentProps`, `ComponentEvents`), so `el` refuses a wrong one before the shell does. `tone` is `neutral`, `primary`, `success`, `warning` or `danger`; `gap` is a step from 0 to 6; `icon` is a [Lucide](https://lucide.dev) name. An unknown tag or prop is refused.

| Tag | Props | Events |
|---|---|---|
| `ui-stack`, `ui-row` | `gap`, `align` (`start`, `center`, `end`); `ui-row`: `wrap` | |
| `ui-divider` | | |
| `ui-text` | `tone`, `size` (`small`, `large`), `emphasis` (`low`, `high`) | |
| `ui-heading` | `level` (1 is a tab's page title), `tone` | |
| `ui-code` | | |
| `ui-badge` | `icon`, `tone` | |
| `ui-button` | `tone`, `size`, `icon`, `disabled`, `label` (its accessible name, for a button with an icon only) | `press` |
| `ui-text-field` | `label`, `placeholder`, `value`, `disabled` | `input` (`{ value }`, with `seq`), `submit` (`{ value }`) |
| `ui-grid`, `ui-grid-cell` | `ui-grid`: `columns`, `gap`; `ui-grid-cell`: `columns` (its width, inside a `ui-grid`) | |
| `ui-table`, `ui-table-row` | `ui-table`: `label`, `columns` (`{ label, align }` each); its children are `ui-table-row`s, one child per column | |
| `ui-scroll` | `label` | |
| `ui-progress` | `label`, `value`, `max`, `tone` | |
| `ui-empty` | `title`, `text`, `icon` | |
| `ui-select`, `ui-segmented` | `label`, `value`, `options` (`{ value, label }` each); `ui-select`: `placeholder` | `change` (`{ value }`) |

**Text fields belong to the shell.** What the person types shows at once; each `input` event carries a `seq` that rises by one per input of that field. To set the value, send a `prop` on `value` with the `seq` of the latest input you saw: a value for an older input is dropped, so a slow view never overwrites typing.

### Failures

A view that throws, posts `error`, misses pongs for 10 s, or cannot be loaded is stopped; its slot shows the failure with **Reload**, keeping its place. A card falls back to its `fallback` text while its view loads and when it fails. If the plugin's backend has failed, the status bar shows it with **Reload** (`plugin.restart`).


## A log: `ui-log`

The *Log* tab (`views/log.ts`) places one `ui-log` and fills it both ways a log takes lines (wiki: *Log widget*, "How lines arrive"). The lines live in the shell's log store, keyed by the node's `log` id: the view never holds them nor sends them twice, and a page built again finds them.

- **From the view, `append`.** *Generate a build* plays `views/logBuild.ts` through `logAppender(node)`, which gathers what the view writes and sends a few `append` commands (one each 50 ms at most), never one message per line: a view posting more than 120 messages a second is stopped. Built lines go with `lines()`, each with its `level` and `ts`; raw output with `write()`, which the widget splits at newlines, keeping an unfinished line open (the progress line is one line rewritten by `\r`).
- **From the backend, `feed`.** The node names the notice `log.feed`; the shell hands that notice's `data` (`append`'s arguments plus `log`) straight to the widget, and the view no longer hears it. The route stays when the view stops, so the log keeps filling while the tab is hidden. *Send 100,000 lines* calls `log.flood` and the backend sends them in notices under the 64 KiB cap (`backend/src/log.rs`).
- **A backend's own clock: the ticker.** *Start ticker* calls `log.ticker.start { log }`; the backend sets a timer, `out.every("log.ticker", 100)`, and each tick (`Plugin::timer`) sends one line as `log.feed`, with no call (wiki: *Plugin runtime*, "As built: timers"). *Stop ticker* calls `log.ticker.stop`, which clears it. Leaving the tab stops the view, not the timer: come back and the log has gone on, and the tab says how many lines the ticker has sent. The ticker's state is the backend's: the view asks `log.ticker.state` when it starts, hears the event `log.ticker` `{ on, line }` when it changes, and says start or stop, never "toggle". Timers go with the instance (a timeout, a trap, **Reload**, the idle stop, 10 minutes by default with no view open), and so does the backend's state, so the two never disagree: after a restart the state says off, and a *Stop* to a ticker already gone does no harm.
- **The cap.** The node asks for `maxLines: 100000`, the most there is; the shell clamps it to the person's *Lines held per log* (Settings › General, 10,000 by default). A flood past it drops the oldest lines: the widget draws a marker row and sends `dropped`, which the tab counts.
- **The toolbar (stage L2).** `toolbar` names every control: find, filter (text and levels), wrap, the time column, follow and copy. They are the widget's own; the view only hears `filter` (it says how many lines are shown) and could restore them with `find.open` and `filter.set`.
- **Links.** The widget finds them in the lines it draws: `https:` URLs, `http:` ones on a loopback host (`http://localhost:5173/`; the build's `http://192.168.1.20:5173/` stays text), and paths with a line and column. A URL the shell opens outside Papote and reports as `link { kind: "url" }`. A path it never opens: it sends `link { kind: "path", path, resolved?, line?, col? }`, `resolved` being the path against the node's `cwd` (`plugins/demo`, where the fake build runs, so `../../crates/papote-core/src/lib.rs:12:5` is `crates/papote-core/src/lib.rs`). The view (`views/logLinks.ts`) opens a resolved path in Files' tab at its line with `navigate(workspaceLink(["files", …], { line }))`, and a status line says what it opened; an absolute path (`C:\projects\…`) and one that climbs above the workspace have no `resolved`, and the view says it opens nothing.
- **Clear is the view's.** The widget has no destructive control: the tab's *Clear* sends `clear`; the widget answers `cleared` and the empty log follows again.

## Build, run and test

Needs Node 22.6 or later, pnpm, and Rust 1.88 with its WebAssembly target, added once:

```sh
rustup target add wasm32-wasip2
```

From the repository root, after cloning and after a change to `packages/plugin`, a view or the backend:

```sh
pnpm install          # the workspace: links @papote/plugin into this plugin
pnpm build:plugins    # builds @papote/plugin, then this plugin: dist/views, dist/cards, dist/backend/demo.wasm
```

In this folder, `pnpm build:views` or `pnpm build:backend` builds one half, `pnpm typecheck` checks the views and the tests, and `pnpm test` runs the views' tests (vitest, `test/`) and the backend's natively (`cargo test` in `backend/`). The component is about 220 KiB.

Papote runs a `wasm` plugin through `papote-plugin-runner`, which must be **beside the server's executable**: `cargo build -p papote-server -p papote-plugin-runner`.

In Papote: start the server with the demo provider (`--provider demo`, no key needed; `pnpm dev` in `shell` does), give the workspace a folder, add the demo to it in Settings › Marketplace (above), and write a message containing "dice" or "roll": the demo provider calls `demo__roll_dice`, the card appears, the status item counts the roll, an open Dice tab shows it, and the Activity pane (in the workspace's right toolbar) shows the write of `rolls.jsonl`. The Dice tab's three *Sandbox* buttons give the read and the two refusals. After a rebuild, **Reload** the plugin: the changed component is compiled again at its next start.
