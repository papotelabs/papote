# Plugin system › SDK

What a plugin author gets from the repository: a TypeScript package for the views and two Rust crates for the backend. This page is for a developer who writes or builds a plugin; the protocol they speak is in [[Plugin system › Runtime]] and [[Plugin system › Remote rendering]]. Part of [[Plugin system]].

## Views: `@papote/plugin`

[packages/plugin](file:packages/plugin/package.json) has no dependencies and ships compiled JavaScript and `.d.ts` in `dist/`. Its entry points:

| Import | For | Offers |
|---|---|---|
| `@papote/plugin/view` | A view in a Web Worker ([index.ts](file:packages/plugin/src/view/index.ts)) | The toolkit below; it throws outside a view's worker |
| `@papote/plugin` | Views and the shell | The contract: the worker and shell messages ([protocol.ts](file:packages/plugin/src/protocol.ts)), the `ui-*` props and events, `COMPONENTS` |
| `@papote/plugin/page` | A power plugin's page view | Types only: `PageModule` and `PageContext` ([page.ts](file:packages/plugin/src/page.ts)) |

The toolkit, by job:

| Job | Functions |
|---|---|
| Tree | `el`, `text`, `insert`, `remove`, `setText`, `setProp`, `send` (one batch of records) |
| Backend | `call` (rejects with `CallError`; `onProgress` keeps a long call alive), `ask` (never rejects, answers `{ ok, reason }`), `onViewEvent`, `poller` (never overlaps, stops while hidden) |
| Life and surroundings | `onInit`, `onContext`, `environment`, `onEnvironmentChange`, `visible`, `onVisibilityChange`, `onDispose`, `failView`, `viewWorkspace`, `settingsRoute` |
| Asking the shell | `navigate`, `toast`, `fail` and `started` (below), `announce`, `suggest`, `command` (to `ui-code-editor`, `ui-diff`, `ui-log`), `openExternal` (the Browser tab when the workspace has it, the system browser for the Browser plugin's own views) and `copyText` (both only within about a second of the person's press), `proposeConversation`, `notify`, `onTurnEnd`, `viewState` (a small store kept per plugin and workspace), the automation calls, `watchPaths`, `revealFolder`, `beginBackground` and `trackBackground` (below) |
| Helpers | i18n (`catalogue`, `fill`, `pluralKey`; the rules are in [[UI guidelines › Text and i18n]]), `formats` and `byteUnit`, `debounce`, `richText`, `virtualRows`, `logAppender`, `workspaceLink`, the failure tellers (below) |

### Failures and starts

**Built 2026-12-20.** The plugin authoring guide's rule "Failures and starts go through toasts" ([plugin_authoring.md](file:crates/papote-core/src/plugin_authoring.md), section 3) is that a view never draws a failure as text in its layout. The toasts are in [toasts.ts](file:packages/plugin/src/view/toasts.ts):

| Function | What it does |
|---|---|
| `fail(text, { id?, action?, lasting?, cause? })` | A toast in the danger tone, signed with the plugin's name; answers its id. The same `id` told again replaces its toast instead of stacking. `action` is its one button, `{ label: "Retry", run }`. `cause` (the caught error or its message) is what makes the shell offer **Investigate**. Without one, the SDK takes the message of the backend call that just failed in the view ([recentFailures.ts](file:packages/plugin/src/view/recentFailures.ts)): a call of the last 30 s whose message the text holds, else the latest one of the last second; a call the person declined or the view closed is never taken. An explicit `cause` wins, and the same applies to `toast(text, { tone: "danger" })`. A `fail` with neither carries its own text, so every `fail` offers Investigate unless told `cause: null` (a validation). The shell shows at most 600 characters of the text, with an ellipsis when cut. `ui-form-dialog` takes the same `cause` beside its `error`. `lasting: true` also raises a bell entry through `notify`, once for an id and its text however often it repeats, until a `toast` or `started` with that id says it is over; a text over 120 characters is cut in the entry's title and kept whole in its body; the bell's refusal is dropped. |
| `started(text, { id? })` | A toast in the neutral tone for something the person launched that keeps running ("Scan started"). The toast of its end (a `toast` or `fail` with the same `id`) replaces it. |
| `failView(message)` | Gives up: the shell stops the view and shows `message` with **Reload** ([[Plugin system › Remote rendering#A failed view]]). This function used to be called `fail`. |

A toast `id` belongs to the plugin, not the view. When two views of one plugin fail on the same read (a tab and its pane) and use the same `id`, the person sees one toast, and its action is the last view's.

The helpers built on them are in [tellers.ts](file:packages/plugin/src/view/tellers.ts). They take texts that are already worded, plus `RetryAction` (`{ label, run }`):

| Helper | What it does |
|---|---|
| `new ReadTeller(id)` | For a read the view repeats on its own: `end(failure, asked, retry)` tells a failure only when it is new or the person asked; `forget()` when the view moves to something else |
| `tellWrite(id, starting)` | Shows the write's start only once it has run for `SLOW_MS` (1 s); answers `{ done(text), failed(text) }`, whose toast takes the start's place |
| `notLoaded(what, retry)` | A place in a pane or panel that could not load: `what` in the muted colour, and Retry |
| `notLoadedPage(what, retry, { hint?, more? })` | The same for a page or a whole view, as an empty state; `hint` suggests what may help, never the error |

A plugin with its own words by key binds them once with `wordedTellers(retryKey)` of `@papote/plugin-common/failures` ([index.ts](file:packages/plugin-common/src/failures/index.ts)), in its `views/failures.ts`.

What the view is about (a program not installed, signed out, a limit reached) is a state, not a failure, and stays on screen.

The `ui-*` components are described by `ComponentProps`, `ComponentEvents` and `COMPONENTS`; what they look like, and the props of `ui-diff` and `ui-text-field`'s `autoFocus`, are in [[UI guidelines › Component library]].

**Background activities** ([background.ts](file:packages/plugin/src/view/background.ts)). `beginBackground(label, { detail?, estimate?, progress? })` shows work in the status bar's tray and resolves with a task (`shown`, `update`, `end`); `trackBackground(label, work)` shows it while `work` runs and ends it when it settles. Neither breaks the work: a begin the shell refuses gives a task not `shown`, and a failed update or end is dropped. They go over the view's `call` as the handlers `papote:background.begin`, `.update` and `.end`, which the shell answers itself ([viewBackground.ts](file:shell/src/plugins/viewBackground.ts)): it checks the fields again, signs the activity with the view's own plugin and workspace (never what the worker sent), allows 4 at once per view, paces updates, and ends what the view left when it goes. See [[Background activities]].

## Backends: Rust crates

A backend is a Rust crate built as a WebAssembly component ([[Plugin system › Anatomy]]). The backends are the members of one Cargo workspace ([plugins/Cargo.toml](file:plugins/Cargo.toml), one lockfile; Monitor's native backend stays apart) and each depends on the crates by path, for example [the Git backend](file:plugins/git/backend/Cargo.toml).

| Crate | What it holds |
|---|---|
| [papote-plugin-sdk](file:crates/papote-plugin-sdk/src/lib.rs) | The `Plugin` trait (`NAME`, `VERSION`, `tools`, `call_tool`, `handle` for handlers, `notification`, `timer`, `settings`, `relays`: view calls the runner answers beside the component, built with `Relay`, see [[Plugin system › Runtime#View relays]]); `Server` (the JSON-RPC and MCP dispatch, also run natively in tests with `Server::new(plugin).handle(json)`); `export_plugin!`, the component's entry; `Args` (checked parameters); `ToolResult` (`text`, `json`, `error`, `with_card`, `with_image`); `Outbox` (status values, view events up to 64 KiB, bell entries, timers of at least 50 ms); `BackgroundActivity` and `BackgroundBegin` (below); `RpcError`; features `http` (`wasi:http` requests) and `version` (`version_of`, a content's short SHA-256) |
| [papote-plugin-common](file:crates/papote-plugin-common/src/lib.rs) | What plugins that drive a language server over LSP share: framing, a `Session`, the agent's six tools and Files' editor slots over a session, and the `Host` and `Pipe` traits so the logic runs natively against a fake server. The [Rust](file:plugins/rust/backend/Cargo.toml) and [TypeScript](file:plugins/typescript/backend/Cargo.toml) plugins use it |

The SDK runs `wit-bindgen` itself on [plugin.wit](file:crates/papote-plugin-runner/wit/plugin.wit), so a plugin does not depend on it. The `plugin` world imports the host (`notify`), timers, programs, secrets, settings, slot calls, the Claude status, the plugin's own provider (`provider.status`, and `provider.detect`, which needs a grant), and the core's browser, terminal, run, conversation, confirm and automation requests, the trash and WASI 0.2, and exports `rpc.handle`. Never print to stdout from a backend: `eprintln!` is its log.

**Programs** ([programs.rs](file:crates/papote-plugin-sdk/src/programs.rs)). `programs::run(&Request, stdin)` runs a granted program to its end through `process.run`. `programs::state(name)` tells how it stands without running it, through the WIT `process.program-status-of`, as a `ProgramState`: `Ready` (granted, a file at its recorded path), `Missing` (granted, but no usable file: no path recorded, an optional program the last detection never found included, or nothing there any more), `NotGranted` (in neither of the plugin's lists) or `Blocked` (its Blocked list covers it). The older `program-state-of`, which reads a blocked program as `not-granted`, stays for components built before it. Nobody is asked for a grant and nothing is reported to the core, so a view can show a tool's state before any run the person did not ask for.

**Provider** ([provider.rs](file:crates/papote-plugin-sdk/src/provider.rs)). For a plugin whose id is a provider's id. `provider::detect()` has Papote check that provider again, alone, as **Detect** in Settings does, so every window's model lists follow after the plugin changed what it offers (a model downloaded or deleted). It goes through the WIT `provider.detect` and needs the grant `capability:provider.detect` (the manifest's `permissions.host: ["provider.detect"]`, small); it works from any message, a timer's tick included. It answers `Detected { provider, pending }`: `pending` true when the check is still to come, because a check starts at most once per 10 s and a request while one runs, or sooner than that after the last start, is merged into one more check when the gap ends. `Err` says why not: no grant, an id that is no provider Papote runs, a check that could not be applied. Ask once after each change rather than poll. A native backend sends the same `provider.detect` request on its channel.

**Background activities** ([background.rs](file:crates/papote-plugin-sdk/src/background.rs)). `BackgroundBegin::new(label)` with `key`, `detail`, `expected_ms`, `expected_end_at` and `progress`, then `start()`, gives a `BackgroundActivity` (`BackgroundActivity::begin(label)` for short), which sends the `background.*` notifications of [[Plugin system › Runtime#Background activities]]: `set_label`, `set_detail`, `set_progress`, `clear_progress`, `set_expected_ms`, and the end when it is dropped, so work that returns early leaves nothing in the tray. A component sends each change at once through `host.notify`; a native backend calls `background::send_on_stdout()` once when it starts. Natively without a sender (a test), changes are queued and `take_sent()` reads them.

## Build and check

| Command | What it does |
|---|---|
| `pnpm build:plugins` | `pnpm run build` in `@papote/plugin` and every `plugins/*` |
| `pnpm check:plugins` | `typecheck`, `lint` and `test` in the same packages, where each defines them |
| `pnpm build` in a plugin | Views, then backend. The views are bundled with esbuild, one ESM file each into `dist/`, named by the manifest's `view`; the backend by `scripts/build-backend.mjs` |

[build-backend.mjs](file:packages/plugin-common/src/build-backend.mjs) of `@papote/plugin-common` builds the crate for `wasm32-wasip2` (`rustup target add wasm32-wasip2`), copies the component to the path `plugin.json` names, and stops when the crate's version differs from the manifest's. A plugin's `test` runs vitest, `cargo fmt --check` and `cargo test` (a plugin with no views or no backend skips that part, as in [git/package.json](file:plugins/git/package.json)); its `lint` runs clippy with warnings denied. View tests use the `FakeShell` of `@papote/plugin-common/testing`. Before a push, `pnpm prepush` runs the checks for what changed.
