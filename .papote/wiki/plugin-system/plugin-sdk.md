# Plugin SDK

`@papote/plugin`, in `packages/plugin/`: the TypeScript library for people who write a plugin's **views** and its shared contract. Backends are Rust components: the shared crate for them is [[Plugin SDK#The Rust crate: papote-plugin-sdk]]; there is no TypeScript backend SDK. The package is a private pnpm workspace package (`"private": true`, version 0.1.0), not published; a plugin in `plugins/` depends on it with `"@papote/plugin": "workspace:*"`. For how a plugin is laid out see [[Plugin anatomy]] and [[Plugin manifest]]; for the two worked examples see [[Architecture by example: Dashboard and Claude plugins]].

## Entry points

| Import | For | Offers |
|---|---|---|
| `@papote/plugin/view` | a view run in a Web Worker | `el`, `text`, `insert`, `remove`, `setText`, `setProp`, `send`, `call` (with `CallOptions`), `onInit`, `onViewEvent` (`onNotice`, deprecated alias), `visible`, `onVisibilityChange`, `suggest`, `environment`, `viewWorkspace`, `settingsRoute`, `onEnvironmentChange`, `onContext`, `navigate`, `toast`, `saveConfig` (a view another plugin hosts), `command` (for `ui-code-editor`), `virtualRows`, `announce`, `workspaceLink`, `pluginSettingsRoute`, `richText`, `logAppender`, `onDispose`, `fail` |
| `@papote/plugin` | views and the shell | the **shared contract**: the worker↔shell messages ([[Remote rendering]]) and the `ui-*` component list (`components.ts`: `ComponentProps`, `ComponentEvents`, `COMPONENTS`; see [[Widgets]]), **defined only here** (the shell imports them from this package and draws its own screens with the same library: [[UI component guidelines]]); the backend types (`StatusValue`, `PluginCard`, `Tone`, the manifest's entries, `PluginPermissions`, the `slot.call` types) are **re-exported from the ts-rs `bindings/`, never hand-copied** |

```mermaid
flowchart LR
    R[Rust types] -->|ts-rs| B[bindings/]
    B --> C["@papote/plugin (contract)"]
    C --> VW["/view"]
    C --> SH[Shell]
```

## A backend
A backend is a WebAssembly component for `crates/papote-plugin-runner/wit/plugin.wit`, run by the Papote runner ([[Plugin sandbox]], [[Plugin runtime]]). All the plugins' backends are Rust, built with the `papote-plugin-sdk` crate ([below](#the-rust-crate-papote-plugin-sdk)). The manifest names it with `backend: { "kind": "wasm", "component": "dist/backend/<name>.wasm" }` ([[Plugin manifest]]). It declares no `node`; Rust needs `cargo` at build time.

- **State in memory does not survive a timeout or a trap.** Keep anything that matters in `${data}`.
- **Not possible in a component:** threads and arbitrary native code. A plugin that needs either is a power plugin with a `backend.kind: "native"` backend ([[Plugin sandbox]]).
- A backend calls the contributors of a slot it offers with the import `papote:plugin/slots` `call(params: string) -> result<string, string>` (JSON text in and out; the error is the message alone). The `slot.call` types are re-exported from `bindings/`: `SlotCallParams`, `SlotCallAnswer`, `SlotCallResult`, `SlotCallStep`, `SlotCallError`, `OfferEntry`, `SlotKind`, `SlotAccepts`, `ContextType`, `ContextFact`, `PluginId`. A contributor's handler gets `{ workspace, slot, args }`. `SlotContribution` (`packages/plugin/src/editorExtensions.ts`) is the entry of a contribution to another plugin's `data` slot (`handler`, `id?`, `priority?`, `before?`, `after?`, `conflicts?`, `for?`, `live?`, `when?`); it has no Rust type because the core reads it leniently at call time. The core's side: [[Plugin runtime]].
- **No `slot.list` / `slot.changed` helper in the crate.** The Dashboard's backend sends the request and reads the notification itself (`plugins/dashboard/backend/src/slot_list.rs`).

## A view
- **Views are bundled by their authors** into **one self-contained module** (at most 2 MiB) that the shell runs in a Web Worker; it cannot import siblings. The demo uses esbuild: `esbuild views/tab.ts --bundle --format=esm`.
- `onInit((context, init) => …)` gets the slot's context (tab `{ tab }`, card `{ id, kind, data }`, status `{ id }`). Pings are answered for you. An uncaught error fails the view; the shell shows it with **Reload**.
- **`onViewEvent(name, handler)`** runs `handler(data)` when the plugin's backend sends the event `name` (`Outbox::event` in the Rust crate; the notification `view.event` `{ name, data }`). `name` is a letter, then letters, digits, `_`, `.`; at most 64 characters; not `initialize` or `ping`. `data` is any JSON up to 64 KiB, `null` when left out; the core drops and logs a larger one. Several handlers of one name all run, in the order added; `data` is `unknown`, to be checked; a handler's throw fails the view, as `onInit`'s does; an event before `init` is ignored. The shell delivers it as the `view-event` message (type `ViewEventMessage`; the toolkit also accepts the old tag `"notice"`) to every running view of that plugin in the workspace, whatever its slot; a view of another plugin never gets it, and a view that starts later asks with `call` ([[Remote rendering]]). `onNotice` is a deprecated alias.
- **A removed node is gone for good.** `remove()` drops the handlers of the whole removed subtree, and the shell no longer holds it, so the SDK marks those nodes and **throws** (`insert: ui-tree n32 was removed; a removed node cannot be used or inserted again, build a new one`) when `insert`, `setText`, `setProp`, `command`, `remove` with it as parent, or `el` with it as a child names one; inside a handler, the throw fails the view. To show it again, build a new node. A node built but not yet inserted is not affected.
- **The address.** A tab's context is `TabContext` `{ tab, path, query }`, its part of the address (`/w/dev/files/src/main.rs?line=5` gives `path: ["src", "main.rs"]`, `query: { line: "5" }`); a pane's is `PaneContext` `{ pane, tab, route }`; a viewer's `ViewerContext` `{ name, path?, mime, size?, source }`. **`onContext(fn)`** runs `fn(context)` each time the shell resends it (`context` message: the address moved), not for the first, which `onInit` gets; the latest context is `context()` on the object `createView` returns; the module-level functions do not export it. **`navigate({ path?, query?, route?, replace? })`**: in a tab, `path` and `query` replace its part of the address (the shell keeps its own parameters); `route` goes to any in-app address (a pane may only use this); `replace: true` for hints and scrolling. A view lent to another plugin's slot (a Dashboard panel) takes `route` only and moves the address itself, never through the hosting view: to its own plugin's tab, any other page of the workspace, or a settings page (`navigate(settingsRoute("token") ?? "")`) *(built 2026-12-10, [[Dashboard plugin]])*. `route` also takes a `papote:` address of the view's own workspace, as `workspaceLink` builds it and a `ui-link` follows it (`navigate({ route: workspaceLink(["files", "src", "a.rs"], { line: "12" }) })` opens Files at line 12; `papote:settings/plugins/<id>`, `papote:settings/marketplace/<id>`), and `navigate(route)` takes the route alone as a string (`navigate(to: NavigateOptions | string)`). One the shell refuses moves nothing and is answered with an `error` of the `RefusalCode` `bad-navigate`, which the toolkit logs (`Papote refused a navigate: …`). The rules: [[URL format]].
- **`richText(text, parts)`** turns a translated sentence with `{name}` placeholders into `el` children: a string or number joins the text, a function is called at each use, a node may be used once (a second use throws), a missing placeholder stays as written. A catalogue may wrap it as `rich(key, parts, vars)`, filling values and elements in one pass (Claude's `views/strings.ts`).
- **A repeated `init`** (the shell resends it when the slot's size class, the theme or the locale changes) does not remount the view: the nodes and the state stay, and only the two functions below see it. `api`, `slot` and `context` stay those of the first `init`; `onInit` runs once.

| Function | What |
|---|---|
| `environment()` | `{ size, theme, locale }` as the shell last sent them (`size` is `compact`, `regular` or `wide`; `theme` is `{ mode, tokens }`); `null` before `init` |
| `onEnvironmentChange((environment, changed) => …)` | runs when a later `init` changes one of the three; `changed` lists which (`"size"`, `"theme"`, `"locale"`). Not run for the first `init` (use `onInit`) nor for a repeat that changes nothing. Several handlers all run, in the order added; none after `dispose`. A handler's throw (or rejection) fails the view, as `onInit`'s does |
| `visible()` | `true` unless the shell last said `hidden` |
| `onVisibilityChange((visible) => …)` | runs each time the shell sends `hidden` or `visible` ([[Remote rendering]]). The shell still applies what a hidden view sends: pause your own polling and timers if you like, and send what changed on `visible`. A handler's throw fails the view |
| `suggest(node, seq, items)` | answers a `ui-text-field`'s `input` of `seq` with at most `SUGGEST_MAX` (20) items `{ value, label?, detail? }`, each text cut at `SUGGEST_TEXT_MAX` (200); empty closes the popup. The view must answer every `input`. The chosen value arrives as the field's `pick` event `{ value }` (an `input` if the view does not listen to `pick`) ([[Remote rendering]]) |

The change is compared to the last `init` the view kept: a malformed field of a repeat is ignored. Change what depends on the environment with records. The demo's Dice tab lays its Sandbox buttons out in a column at `compact` and in a wrapping row otherwise, and draws its words again when the locale changes (`plugins/demo/views/tab.ts`):

```ts
onEnvironmentChange(({ size, locale }, changed) => {
  if (changed.includes("locale")) {
    s = strings(locale);
    send(...drawPage());
    if (last) draw(last);
  }
  send(...layout(size));
});
onInit(async (_context, init) => {
  s = strings(init.locale);
  compact = init.size === "compact";
  send(...drawPage());
  await refreshOrSay();
});
```

`layout(size)` returns no records when the size class did not change; otherwise it builds the probe buttons again and returns `[remove(page.root, i), insert(page.root, i, group)]`, a `ui-stack` for `compact` or a `ui-row` otherwise. Switching this way rebuilds the nodes.

- **`saveConfig(config)`**: in a view another plugin hosts (a Dashboard panel), asks the host to save `config` as this view's settings. Resolves once saved, the new settings coming back in the context (`onContext`); rejects with a `CallError`: `refused` with the host's reason to show, `no-host`, `timeout` (15 s), `disposed`. The host hears it as its `ui-slot`'s `config { request, config }` event and answers with `command(slot, "config-result", { request, error? })` ([[Remote rendering]]).
- **`announce(text, { assertive? })`**: says `text` to a screen reader without showing it, polite unless `assertive` (an action failed), for what the view did that the screen does not say by itself ("Runs moved to place 2"). The view sends one line, cut to 300 characters (`ANNOUNCE_TEXT_MAX`), nothing for blank text; the shell reads it in the view's own live region, at most one each 500 ms (`ANNOUNCE_GAP_MS`), a newer one replacing one still waiting. Not for a toast (read already) or an editable grid's gestures (the grid says its own).
- **A tab's second mark:** `ui-tab` `mark?: TabMark`, `{ icon?, text?, label }` (type `TabMark`, exported from `@papote/plugin`): a pill after the tab's label, whose required `label` joins the tab's accessible name and tooltip (the pill itself is not read out). `text` is plain text, cut with an ellipsis past 10rem; no mark is drawn without a non-blank `label`. Details: [[Remote rendering]].
- **For a host view:** `ui-panel` `{ label?, lent?, missing? }`, the framed surface of a dashboard's panel; the focused tab's `key` in a `ui-tabs` `key` event (`TabsKeyPayload`); the slot context caps `SLOT_CONTEXT_MAX_BYTES` (4,096) and `OWNED_SLOT_CONTEXT_MAX_BYTES` (20,480), exported as values from `@papote/plugin` and `@papote/plugin/view`. Details: [[Remote rendering]].
- **`workspaceLink(segments, query?)`** (`packages/plugin/src/links.ts`, exported by `@papote/plugin` and `/view`): a `ui-link` `href` to a page of **the workspace the view is drawn in**, written without its slug (the view is told it since 2026-12-10, [[Plugin SDK#Where the view is]], but a `papote:` link needs none): `workspaceLink(["settings", "plugins", "runner"])` is `papote:settings/plugins/runner`, which the shell opens as `/settings/plugins/runner?ws=<slug>`; `workspaceLink(["files", ".papote", "dashboard"])` opens that folder in Files' tab (`/w/<slug>/files/.papote/dashboard`). Each segment is percent-encoded; `query` is added as `?…`. `WORKSPACE_LINK_SCHEME` is `papote`. A file or folder can also be linked by Files' scheme, `file:.papote/dashboard`, resolved by Files in the view's workspace. No call opens a folder in the system's file manager.
- **Chart gaps:** `ChartSeries.values` is `(number | null)[]` (`packages/plugin/src/chart.ts`). `null` is a missing sample, not a zero: a line or an area breaks there and is never drawn across it (a lone sample between two gaps is a dot), a bar is not drawn, a donut slice counts it as 0, it is left out of the axes' extent, and the tooltip says "no sample". A number that is not finite counts 0, and a series shorter than its `x` is padded with 0. Details: [[Remote rendering]], [[UI lib gaps]].
- **The components a view can use** are the `ComponentProps` of `@papote/plugin` (`packages/plugin/src/components.ts`); the shell refuses an unknown tag or prop. Reference: [[Widgets]] and [[Remote rendering]]; `packages/plugin/README.md` has examples.

Every view and card follows [[UI component guidelines]]: translated text, slots for other plugins, container-based width with the `size` class of `init`, followed through `onEnvironmentChange`.

### Calls
- **`call<T>(handler, args?, options?)`** calls a handler of the view's own plugin's backend. It resolves with the handler's value (typed as asserted) or rejects with a **`CallError`** `{ code, message, data? }` (`packages/plugin/src/view/viewTypes.ts`): `code` is a number or a string (`disposed` for a call still waiting when the view goes away, or made after); `data`, `Readonly<Record<string, unknown>>`, is the handler's own error `data` (a `-32006`) when it is a JSON object, so a view can branch on why (`e.data?.reason === "needs-approval"`). The server forwards only an object of at most 4,096 bytes of JSON (`bounded_plugin_data` in `crates/papote-server/src/error_data.rs`); anything else, and any other error's `data`, is left out ([[Remote rendering#Calls and errors]]). A handler has 15 s.
- **`options: CallOptions`** *(built 2026-12-10)*: `{ onProgress?: (p: CallProgress) => unknown }`, `CallProgress` being `{ progress, total?, message? }` (`packages/plugin/src/protocol.ts`). With `onProgress`, the call asks for the handler's progress reports (the backend sends them with `Outbox::progress`); each runs `onProgress`, in order, all before the promise settles, at most 4 a second, and gives the handler another 15 s from then, 10 minutes at most in all (then `CallError` `-32005`). It is not run once the call settled or the view went away; a throw in it fails the view. Without `onProgress` the call is sent and timed as before. On a shell older than this a call with `onProgress` gets no reports (the view API version was not bumped). The path through the shell and the core: [[Plugin runtime#Long handler calls]].

```ts
const n = await call<number>("index", { root }, {
  // Records that move a progress bar; `total` and `message` may be absent.
  onProgress: ({ progress, total, message }) => { send(...drawProgress(progress, total, message)); },
});
```

### Where the view is
*(Built 2026-12-10.)* Every worker view's `init` carries `workspace?: ViewWorkspace` `{ slug, name }` and `plugin?: string`, its own plugin id, in every slot: a tab, a pane, a status item, a card, a viewer, a lent view such as a Dashboard panel ([[Remote rendering#Lifecycle]]).

| Function | What |
|---|---|
| `viewWorkspace()` (`View.workspace()`) | `{ slug, name }` of the workspace the view is drawn in, as when the view started: a rename later is not resent. `null` before `init`, outside a workspace, or from a shell that does not send it. A route to a page of it is `/w/<slug>/<tab>/<path>`; `workspaceLink` writes one without the slug |
| `settingsRoute(key?)` (`View.settingsRoute`) | the route of the view's own plugin's settings page in its workspace, `/settings/plugins/<plugin>?ws=<slug>`; with `key`, `#setting-<key>`, which Settings scrolls to and rings, opening Advanced when the setting is there ([[URL format]]). For a `ui-link` `href` or a `navigate` route, so an error can say "Check the token in Settings": `el("ui-link", { href: settingsRoute("token") ?? "" }, ["Settings"])`. `null` before `init`, or when the shell sent no `workspace` or no `plugin` (an older shell) |
| `pluginSettingsRoute(workspace, plugin, key?)` | the same route for any plugin in any workspace (`packages/plugin/src/links.ts`, exported by `@papote/plugin` and `/view`); `plugin` and `key` are percent-encoded, the workspace goes in `?ws=`. Any view may open any plugin's settings page: decided 2026-12-10 as harmless, since the person is the one who acts there. `workspaceLink(["settings", "plugins", id])` plus `#setting-<key>` is the same page without the slug |

A page view (a `runtime: "page"` view of a power plugin) has its own context: `ctx.workspace` (the slug) and `ctx.plugin` as before, and `ctx.workspaceName?` *(built 2026-12-10)*, the name as when the view started, absent from an older shell (`packages/plugin/src/page.ts`). Its `ctx.call` takes no progress.

### Leaving the view, asking the person, remembering
*(Built 2026-12-10.)* Functions of `@papote/plugin/view` (`packages/plugin/src/view/`; contracts `hostActs.ts`, `viewAsks.ts`, `viewState.ts`); messages and the shell's checks in [[Remote rendering#Leaving the view: an address, the clipboard]] and [[Remote rendering#Asks of the person, turn ends, view state]]. Each rejects with a `CallError` whose `code` says why; a check the SDK can make is made before anything is sent.

| Function | What | Needs | Refusal codes |
|---|---|---|---|
| `openExternal(url)` | opens an `https:` address in the system's browser | the person's press that reached this view as a trusted event within 1000 ms (`ACT_GESTURE_MS`), one address per press | `not-https`, `no-gesture`, `open-failed`, `disposed` |
| `copyText(text)` | puts text on the clipboard | the grant `capability:clipboard.write`, the same press, at most 999,000 bytes as JSON-escaped UTF-8 (`COPY_TEXT_MAX_BYTES`) | `too-large`, `not-granted`, `no-gesture`, `clipboard-failed`, `disposed` |
| `proposeConversation({ agent, task, title?, workingFolder? })` → `{ conversation }` | a new conversation of the view's workspace, the task unsent in its composer, marked "Proposed by <plugin>"; the shell opens it | the same press, one proposal per press; `task` at most 20,000 characters (`PROPOSE_TASK_MAX`), `title` one line of at most 120, `workingFolder` absolute | `invalid`, `no-gesture`, `no-workspace`, `disposed`, the core's `-32602` / `-32001` |
| `notify({ title, body?, action?: { label, route } })` | a bell entry "<Plugin>: <title>", toast and desktop notification as the person's settings say | no press; `route` a page of the view's workspace (`papote:<route>`, `/w/<workspace>/…`, `show:…`); 5 a minute | `invalid`, `no-workspace`, `disposed`, the core's `-32602` / `-32001` |
| `onTurnEnd(handler)` → remover | `handler({ conversation, outcome })` at the end of each turn of the workspace's conversations, `outcome` `completed`, `closed` or `stopped`; nothing replayed | none; the shell tells only views with a handler | |
| `viewState.get(key)`, `.getAll(keys?)`, `.set(key, value)` (`View.state`) | the view's own store per plugin and workspace, kept across restarts, shared by the plugin's views there; `null` removes a key | key 1–64 of `[A-Za-z0-9._-]`, value ≤ 16 KiB of JSON, ≤ 200 keys, ≤ 256 KiB | `invalid`, `no-workspace`, `disposed`, the core's `-32602` / `-32001` |

Without code: a `ui-menu-item` `open` (an `https:` address) or `copyText` (needs the grant), and a toast action `{ label, run?, open? }`, are done by the shell in the person's press itself; an invalid or ungranted item is drawn disabled with a console warning. Call `openExternal`, `copyText` and `proposeConversation` straight from the event handler, not after awaiting a backend `call` (a slow answer leaves the second), and catch the refusal: a handler's rejected promise fails the view.

### Settings in a backend
In `papote-plugin-sdk`, `Server::handle` asks the core for the plugin's settings (`settings.get`) while it has none **and has not asked yet** (`settings_asked`), so a failed ask is not repeated. A `papote/settings.changed` notice applies new settings. Test: `settings_papote_cannot_give_leave_the_defaults_and_are_asked_once`.

### A log from a view
`ui-log` shows a stream of lines (ANSI colours, following the newest line, a cap). The full spec is [[Log widget]]; the contract is `packages/plugin/src/log.ts`. The lines live in the shell's log store, keyed by the node's `log` id, so a view sends only new text and never holds the log; a page built again finds the lines.

**The node.** Required props: `log` (the id; two nodes with one id show one buffer) and `label` (the accessible name). Optional: `feed`, `timestamps` (`off`, `time`, `elapsed`), `lineNumbers`, `follow`, `ansi`, `detectLevel`, `maxLines`, `density`, `toolbar`, `placeholder`. `maxLines` is clamped between 100 and the person's Settings maximum (never refused); the default is the Settings value, 10,000 unless changed.

**Two ways lines arrive:**

| Way | From | Use it for |
|---|---|---|
| `append` | The view's worker, through `logAppender(node)` or `command(node, "append", …)` | Text the view itself has. It stops when the view's worker does, with the tab hidden |
| `feed` | The backend: the node's `feed` names a view event (`plugin.event`) whose `data` is `append`'s arguments plus `log` (`LogFeedData`, at most 64 KiB); the shell hands it to the log without the worker | Output that must keep arriving while the tab is hidden. View events for a log no node has drawn yet wait for it (32 per log). A backend can send them on its own clock with `Outbox::every` and `Plugin::timer` |

**`logAppender(node, { flushMs })`** (`packages/plugin/src/view/logAppender.ts`) gathers what the view writes and sends a few `append` commands, never one message per line (a view that posts over 120 messages in a second is stopped by the watchdog). It flushes 50 ms after the first text, joins consecutive text of one stream and level, and cuts a long text under the widget's limit.

| Method | What |
|---|---|
| `write(text, { stream?, level?, ts? })` | Raw output as read from a pipe; the widget splits at `\n` and `\r\n` and keeps the last unfinished line open per stream |
| `lines(lines)` | Lines the view built, each `{ text, level?, ts?, stream? }`; `stream` is `stdout`, `stderr` or `system` |
| `close(stream?)` | Finishes the open line (the program ended without a final newline) |
| `flush()` | Sends what waits now; call it before a `command` that must come after the text (`divider`, `clear`) |

**Commands** (`command(node, name, args)`; any other name is refused with `bad-command`): `append` (a chunk `{ text, … }`, `{ lines }` or `{ close: true }`; at most 256 KiB of JSON, else `error { code: "too-large" }` and nothing is added), `clear` (empties the buffer, numbering restarts at 1), `divider` (`{ label, tone? }`, a full-width rule counted as a `system` line), `reveal` (`{ line, align? }`) and `follow` (`{ on }`).

**The cap.** The log holds `maxLines` lines and also a byte budget per log (Settings, per computer); when it drops the oldest, the widget sends `dropped { count, first }`, at most once a second. A line over 20,000 characters is cut with a note.

**Events** (none carries line text): `ready { first, total, held }` (the node is drawn; resume from `total`), `follow { on }`, `scroll { first, last }` (throttled 100 ms), `dropped`, `cleared` and `error { code, message }` (`too-large`, `bad-args`).

The demo's Log tab (`plugins/demo/views/log.ts`), trimmed:

```ts
const log = el("ui-log", {
  log: "demo-build", label: "Build log", feed: "log.feed", timestamps: "time", maxLines: 2_000,
}, [], {
  dropped: ({ count }) => send(setText(note, `${count} oldest lines dropped`)),
  error: ({ code, message }) => send(setText(problem, `${code}: ${message}`)),
});
const appender = logAppender(log);

appender.lines([{ text: "Compiling demo", stream: "stdout", ts: Date.now() }]);
appender.write("\u001b[32mdone\u001b[0m\n", { ts: Date.now() }); // ANSI colours are read
appender.flush();
command(log, "divider", { label: "Restarted 10:42" });
command(log, "clear");
```

## Packaging
The package ships **compiled JavaScript and `.d.ts`** in `dist/`. The shell reads the package's sources directly (an alias in `shell/vite.config.ts`), so it needs no build; plugins use `dist/`: run `pnpm build:plugins` at the root after a change.

## Shared build and test tools: `@papote/plugin-common`
`packages/plugin-common` (private, no build step: the exports point at sources) holds what the plugins share. Every plugin with a Rust backend lists it as `workspace:*`.
- **`@papote/plugin-common/build-backend`** (`src/build-backend.mjs`): each plugin's `scripts/build-backend.mjs` is a thin file that calls it with options (`crate`, `wasm`, `out`, `name`). It lets cargo's stderr through live; it reads the `.wasm` from cargo's JSON `compiler-artifact` message, so `CARGO_TARGET_DIR` and `build.target-dir` work; and it refuses to build when `[package].version` in `backend/Cargo.toml` differs from `plugin.json`'s `version`. "Could not run cargo" means only that spawning failed.
- **`@papote/plugin-common/testing`** (`src/testing/fakeShell.ts`): the `FakeShell` test double. Each plugin's `test/fakeShell.ts` is a thin subclass holding only its extras (Claude's `init` with a locale and `resize`, Screenshot's `opens` and `toasts`, Demo's `commands` and `navigations`).
- **`cargo fmt --check`** runs in `pnpm test` of every plugin with a backend. Each backend has a `rustfmt.toml` with `max_width = 160`; those of browser, docker, git, mockups, rust, security and typescript also set `use_small_heuristics = "Max"`.

## The Rust crate: papote-plugin-sdk
`crates/papote-plugin-sdk`: the protocol plumbing every Rust backend shares, so a plugin writes its tools and handlers and nothing of JSON-RPC or MCP. **Optional**: a plugin may keep its own code and read its messages with the crate's `rpc` module alone. Its only dependency is `serde_json` (plus `wit-bindgen` 0.46 and `wasip2` for `wasm32`, and `sha2` behind the feature `version`), so it adds little to a component. The plugins' backends (`plugins/*/backend`, each its own Cargo workspace) depend on it by path.

A plugin implements the `Plugin` trait and exports it in one line, in `lib.rs` (`plugins/demo/backend/src/lib.rs`):

```rust
#[cfg(target_arch = "wasm32")]
papote_plugin_sdk::export_plugin!(plugin::Demo => plugin::Demo::new(/* … */));
```

The crate runs `wit-bindgen` on `plugin.wit` itself, so the plugin does not depend on `wit-bindgen`. The component is `wasm32` only; natively a test builds a `Server` and sends it JSON text.

| Part | What |
|---|---|
| `Plugin` | consts `NAME`, `VERSION`, optional `SETTINGS`; `tools()` (the MCP tool list), `call_tool(ToolCall, &mut Outbox) -> Result<ToolResult, String>`, `handle(method, params, &mut Outbox) -> Result<Value, RpcError>`, `notification(...)`, `settings(...)` |
| `Server<P>` | answers MCP `initialize` (protocol `2025-06-18`), `ping`, `tools/list` and `tools/call`; applies the settings that come in the `initialize` `_meta` and in `papote/settings.changed`; `handle(&str) -> Option<String>`. A message with an `id` but no `method` answers -32600 "the message names no method"; tool arguments that are not an object read as none |
| `RpcError` | `invalid_params`, `failed` (-32000), `no_method`, `with_data`; converts from a `String` |
| `rpc` | codes, `Message::parse`, `answer`, `error`, `notification`: for a plugin that handles raw messages |
| `ToolResult`, `ToolCall`, `ToolImage` | `text`, `json`, `error`, `with_card` (a card in `_meta["papote/card"]`), `with_image(mime, data, path)` (an MCP `image` item after the text, `data` base64 passed on untouched, `path` as `_meta["papote/path"]` on the item) |
| `component::browser` | the runner's `papote:plugin/browser` import (`request(method, params)`), re-exported like `claude` and `process`: a plugin granted `permissions.host: ["browser"]` calls it and runs no `wit-bindgen` of its own |
| `component::terminal` | the runner's `papote:plugin/terminal` import (`request(method, params)`, `method` starting `terminal.`), next to `component::browser`: a plugin granted `permissions.host: ["terminal"]` calls it; the grant is checked in the host at each request and the caller comes from the message served, never from the params ([[Terminal plugin#The runner's relay]]) |
| `component::run` | the runner's `papote:plugin/run` import (`request(method, params)`, `method` starting `run.`), next to `component::terminal`: a plugin granted `permissions.host: ["run"]` calls it. It returns `Result<String, String>`: the core's answer as JSON text, or the refusal's **message**. The core's error also carries a reason code in `error.data.reason` ([[Plugin runtime#Calls that act for the person]]), but the runner passes on the message alone and the WIT `request` has a plain string for its error, so a plugin cannot read the code through the SDK today (open: an added import function returning the message and an optional reason would keep components built against 0.1.0 linking; it touches the WIT, the runner and this crate) |
| `Outbox` | notifications queued and sent after the answer: `status`, `event` (name and the 64 KiB limit checked, as the core would drop it), `links_changed`, `notify`, `notify_person(title, body, link)` (the `notify` notification: a bell entry for the person, its button `(label, link)` a place of the plugin's workspace, five a minute, *built 2026-12-10*, [[Plugin runtime#Proposed conversations and notifications]]); and timer changes applied after it: `every(id, ms)` (at least 50 ms; id as a handler name), `stop_timer(id)`, read in a test with `timer_changes()` ([[Plugin runtime]]) |
| `Plugin::timer(id, out)` | a tick of a timer `every` set, the plugin's own clock: what it queues in `out` goes out when it returns, so a backend pushes (a log's `feed`) with no call. Default: nothing |
| `Args` | reads and checks parameters: `string`, `opt_string`, `opt_bool`, `flag`, `int` / `opt_int` with a range, `int_u32` / `opt_int_u32`, `opt_int_at_least(key, min)`, `only` and `only_for(known, taker)` (refuse unknown keys; `taker` names what takes them, such as "this tool"), with messages that say what is wrong |
| `ids` | `random_u64` (over `wasi:random`), `new_id(prefix)` (a prefixed ULID), `new_uuid` |
| `version_of`, `Hasher` | a content's short SHA-256 version; feature `version` |
| `http::Get` | feature `http`: `Get::new(url).header(..).timeout(..).max_bytes(..).follow_redirects(hops)`, then `.send() -> Result<Response, String>` (`wasm32` only; natively a backend fakes its fetch). `Response { status, headers, body }`. Defaults: 10 s for connecting, first byte and between bytes, 1 MiB of body, no redirect followed. **`total_timeout(Duration)`** (default none) sets one clock for the whole request, redirects included: each hop's three timeouts are cut to what is left, the body read waits on a timer too, and a spent budget answers "it did not finish within N s". The wait logic is tested natively through `phase_wait`. `follow_redirects` refuses `https` → `http` and drops the headers that carry a credential when the host changes |
| `programs` | always built, plain types that a backend's logic and its tests share: `Request` (`new`, `cwd`, `timeout_ms`), `RunOutput`, `RunError` with `code()`, `reason()`, `is_missing()` and `sentence(program, plugin, cwd)` (the text for the person or the model); `programs::run` calls `process.run` on `wasm32` |

**A plugin depends on it by path**, as its backend is its own Cargo workspace: `papote-plugin-sdk = { path = "../../../crates/papote-plugin-sdk" }` (`plugins/demo/backend/Cargo.toml`). The crate is also a member of Papote's workspace, where it builds and tests natively.

**Kept local by the plugins (the crate does not offer it):** a file helper (git uses `std::fs`); a test seam, a fake for programs and for the core's `claude.status`; a time budget around program runs (files); a `slot.list` helper (dashboard; files keeps `HostSlots`); an after-every-message hook (files flushes `linksChanged` at the end of its own handlers).

## The shared crate for language servers: papote-plugin-common
`crates/papote-plugin-common` is plain Rust over `papote-plugin-sdk` that the plugins driving a language server over LSP share ([[Rust plugin]], [[TypeScript plugin]]); it does no I/O of its own, so it builds natively (tests, against a fake server) and for `wasm32-wasip2`. A plugin implements the small `Server` trait (its name and how its server starts) and gets `Session` (the client's side of LSP with one started server), the six tools and the editor slots. `Backend` starts the server on demand and holds the timer:
- **`Backend::stop(&mut Outbox) -> bool`** stops the running server, if any, and its timer, and says whether one ran: for the idle stop (a running server is a spawned program, which keeps the plugin from its own idle stop) and for a setting the server reads only at its start. The next call starts a new one.
- **`Backend::session_root() -> Option<&str>`** is the workspace folder the running server was started on, as the host names it, `None` while none runs, so a tool given another working folder (a conversation's worktree) can refuse rather than answer about the wrong folder.
- **`diagnostics` lists at most 200 items** (`MAX_DIAGNOSTICS`), errors first, then warnings, then the rest, because a server that checks the whole workspace publishes thousands, past the agent's tokens and the 4 MiB line. The `errors` and `warnings` counts stay the whole list's, and a `truncated` note says "the first 200 of N diagnostics are listed, errors first" and to give a path for one file's whole list. `definition` and `references` are capped the same way, at `MAX_PLACES`; `references` leaves out the places outside the workspace and caps before it reads any file, and an LSP message may be at most 16 MiB.
- **Not built:** an `initialize` that does not block the first call (it would turn `Session`'s start into a state machine), and the test fakes behind a `testing` feature, which today live in the crate's own tests.

## The demo plugin
`plugins/demo` (id `demo`) is the worked example and exercises all three slots, the sandbox, a contribution to another plugin's `data` slot and one to another plugin's view slot:

| Part | What |
|---|---|
| Backend | **A WebAssembly component written in Rust** (`backend/`, its own Cargo workspace), built for `wasm32-wasip2` into `dist/backend/demo.wasm`; the manifest says `backend: { "kind": "wasm", "component": "dist/backend/demo.wasm" }`. It needs no `node`. Tools `roll_dice`, returning a **card** (`kind: "dice"`), and `probe_sandbox`. Each roll is appended to `/data/rolls.jsonl` |
| Permissions | `files.read: ["${workspace}"]`: the workspace folder, read-only, as `/workspace` |
| Status item | `rolls`, a `handler` item (`status`) |
| Tab | **Dice**, a view calling the backend (`history`, `roll`, `probe`) and following every roll through the `rolled` event; its **Sandbox** section has three buttons: an allowed read of the workspace, a refused write in the workspace, a refused write outside the sandbox. Each produces a row in the workspace's Activity pane ([[Plugin sandbox]]) |
| Faces lent by dice-faces | The demo `requires` `dice-faces` and **offers** the slot `demo.face` (`kind: "one"`, `accepts: "data"`, context `{ values, sides }`). dice-faces has a Rust wasm backend (no views) contributing `demo.face: [{ "handler": "face" }]`; it answers `{ faces }` for a d6 and `null` entries for any other die. The demo's backend calls it with `slot.call` after each roll (`backend/src/faces.rs`); a lookup never fails the roll, and what dice-faces answers is bounded before it is saved: a face over 8 characters (`MAX_FACE`) is an unexpected answer, and a reason is cut to 200 (`MAX_WHY`). Each roll carries `faces`, or `facesWhy` when there are none, and the Dice tab, the card and the Dashboard panel draw the faces or plain numbers with a line saying why. `requires` is `>=1.3.0 <2.0.0`, the first dice-faces that fills the slot |
| Log tab | A second tab, `views/log.ts`, holding a `ui-log` (id `demo-build`, `feed: "log.feed"`, `cwd: "plugins/demo"`, every `toolbar` control, `maxLines: 100000`, which the shell clamps to the person's setting) and four buttons. **Generate** plays a fake build (`views/logBuild.ts`) through `logAppender`, the `append` way, with a divider before every build after the first; its lines carry an `https:` link, a loopback `http://localhost:5173/` one, a LAN `http://` address left as text, paths relative to `cwd` (one climbing to `crates/…`), one climbing out of the workspace and a Windows absolute one. The ticker and **Send 100,000 lines** go through `feed`: **Start ticker** calls `log.ticker.start`, and the backend sets a 100 ms timer (`out.every`) whose ticks (`Plugin::timer`) each send one `log.feed` line with no call, so the log keeps filling while the tab is hidden; **Stop** calls `log.ticker.stop`. The ticker's state is the backend's (`{ on, line }`): the view asks `log.ticker.state` when it starts, hears the event `log.ticker`, and says start or stop, never toggle, so a backend started again (its timer gone with its state) shows the ticker off. Send calls `log.flood` for 100,000 lines at once. The view hears `filter` (it says how many lines are shown) and `link`: a path with a `resolved` is opened in Files' tab at its line (`navigate(workspaceLink(["files", …], { line }))`, `views/logLinks.ts`) with a status line saying what was opened; an absolute path, or one above the workspace, is said to open nothing. **Clear** sends the `clear` command. The worked example of [[Plugin SDK#A log from a view]] |
| Files' editor | `contribute` entries `files.editor.diagnostics` and `files.editor.gutter`, each `{ "handler": "todos", "live": true }`: the handler `todos` (`backend/src/todos.rs`) answers each line holding `TODO` as a diagnostic (`info`, the rest of the line as the message, `source` and `code` `demo`, `todo`) or a gutter marker (`square-check`, `primary`). It gets `{ workspace, slot, args }` from Files through the core's `slot.call`: `args.text` when Files passes the unsaved text (`live`), else it reads `args.path` from `/workspace` (refusing a path that leaves it or holds a `\`, and a file over 1 MiB; a file that is gone answers `{ items: [] }`, not `-32602`; one that cannot be read answers `failed`, `-32000`); it answers `{ items, rev }`, echoing `args.rev`. Without Files in the workspace it does nothing more. The worked example of a `data` contribution ([[Files plugin]]) |
| Dashboard panel | `contribute` entry `dashboard.panel` `{ "id": "rolls", "title": "Dice rolls", "icon": "dices", "description": "…", "view": "dist/views/panel.js", "width": 1, "height": "fit" }`, the `entry` fields the Dashboard's offer declares. The view (`views/panel.ts`) runs in a `ui-slot` of the Dashboard's tab, in its own worker, with the context `{ dashboard, rows, config }`: the last roll, the count, **Roll**, and the dice it rolls, a setting kept in `config` (`{ dice }`, read as untrusted in `views/panelConfig.ts`) and written back with `saveConfig`, the button following the `config` the context brings back (`onContext`). Without the Dashboard in the workspace it does nothing. The worked example of a lent view and of `saveConfig` ([[Dashboard plugin]]); its tests (`test/`, vitest) run it against a stand-in shell |

Its views are TypeScript with `@papote/plugin/view`. A workspace that added the demo when its backend was `native` must remove it and add it again: the grant pins the backend kind.

### The JSON editor example
**Built 2026-12-11.** `plugins/examples/json-editor` (id `json-editor`) is the sample **power plugin** agents copy when they write a plugin, for example a workspace's own. It is inlined, file by file, in the guide `papote.guide { plugin: "papote" }` serves ([[Core tools and cards#`papote.guide`]]). Files: `plugin.json`, `backend.mjs`, `views/editor.js`, `views/summary.js`, `README.md`.

| Part | What it does |
|---|---|
| Manifest | `"power": true`, `backend: { "kind": "native", "run": ["node", "backend.mjs"] }`, permissions `program:node` and `files.write:${workspace}/data`, one tool `summary` |
| `shell.tab` `json-editor` | A tab "Items", a `"runtime": "page"` view (`views/editor.js`): edits `data/items.json` in a form |
| `dashboard.panel` `items` | A panel lent to the Dashboard, also `"runtime": "page"` (`views/summary.js`): how many items the file holds and how many are done |
| `backend.mjs` | Node, no dependencies: reads and writes the workspace's `data/items.json` for the tab's and the panel's calls |

Tests, `crates/papote-plugin-host/tests/example_plugins.rs` (Node must be on the `PATH`): the manifest reads with no warning and every view it names exists; the page views claimed are `shell.tab:json-editor` and `dashboard.panel:items`; the native backend, run as Papote runs it, reads and writes `data/items.json`; and the guide `plugin_authoring.md` contains each of `plugin.json`, `backend.mjs`, `views/editor.js` and `views/summary.js` verbatim, so what agents are told to copy is what the tests run. The panel has no `saveConfig` (see [[Roadmap#9. Smaller items]]).

Its `dist/` is built, not committed (`pnpm build` in the plugin: the views with esbuild, the component with `scripts/build-backend.mjs`, a thin file that calls the shared script of `packages/plugin-common`). **The Dice tab follows the Assistant's rolls:** after each roll, the Assistant's or the tab's, the backend sends the notification `view.event` `rolled` with the history, the data being what `history` answers (`{ count, recent }`, `ROLLED` and `Rolled` in `plugins/demo/shared/types.ts`); the tab's `onViewEvent("rolled", …)` redraws its count and list from it without a call, and calls `history` only when the data has another shape ([[Plugin runtime]]).

**How it is written.**
- `roll` and `probe` (tab) and `roll` (panel) write only when the page is still the one that asked; after a probe, the buttons of the page now shown are enabled again. Tests rebuild the page during a held call (a locale change in the tab, a resize in the panel).
- **Errors say whose fault they are.** A handler answers `invalid_params` (`-32602`) when its arguments are wrong, and `failed` (`-32000`, `RpcError::failed`, what `?` on a `Result<_, String>` gives) when it could not do what it was asked. `roll` (and the tool `roll_dice`) refuses a key other than `count` and `sides` (`args.only`), as the Log tab's handlers refuse theirs; a bad `count` or `sides` is `-32602` from the handler and an `isError` result from the tool.
- Words: one `intro` key with `{tool}`; six `probe*` keys by outcome and path, so the backend's English `message` is not shown. Only an `en` catalogue exists. The backend's status text is English: status handlers get no locale.
- `journal.rs` reads only the last 256 KiB (`MAX_TAIL`) and drops the partial first line, so the roll count in the status counts only the rolls in the tail of a longer journal.
- `views/reason.ts` is the one `reason(error)`; `isProbe` is in `checks.ts` and checks `what`, `path`, `allowed`; `tsconfig.worker.json` (`lib: ["ES2022", "WebWorker"]`) typechecks the views, cards and shared code without node types (`typecheck` runs both configs). Tests: `tab.test.ts`, `dice.test.ts`, `strings.test.ts` and others. `backend/rustfmt.toml` has `max_width = 160`.

**UI components and helpers still missing from the lib** (charts, tables, dialogs, pollers, formatters…) are listed in [[UI lib gaps]]; what only the music plugin needs is in [[Music plugin needs]].
