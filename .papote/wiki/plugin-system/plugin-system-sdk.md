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
| Asking the shell | `navigate`, `toast`, `fail` and `started` (below), `announce`, `suggest`, `command` (to `ui-code-editor`, `ui-diff`, `ui-log`), `openExternal` and `copyText` (only within about a second of the person's press), `proposeConversation`, `notify`, `onTurnEnd`, `viewState` (a small store kept per plugin and workspace), the automation calls, `watchPaths`, `revealFolder` |
| Helpers | i18n (`catalogue`, `fill`, `pluralKey`; the rules are in [[UI guidelines › Text and i18n]]), `formats` and `byteUnit`, `debounce`, `richText`, `virtualRows`, `logAppender`, `workspaceLink` |

### Failures and starts

**Committed 2026-12-20 on the branch `papote/no-plugins-should-display-error-directly`; not on dev yet.** The plugin authoring guide's rule "Failures and starts go through toasts" ([plugin_authoring.md](file:crates/papote-core/src/plugin_authoring.md), section 3) is that a view never draws a failure as text in its layout. The toolkit's helpers for that are in [toasts.ts](file:packages/plugin/src/view/toasts.ts):

| Function | What it does |
|---|---|
| `fail(text, { id?, action?, lasting? })` | A toast in the danger tone, signed with the plugin's name; answers its id. The same `id` told again replaces its toast instead of stacking. `action` is its one button, `{ label: "Retry", run }`. `lasting: true` also raises a bell entry through `notify`, once for an id and its text however often it repeats, until a `toast` or `started` with that id says it is over; a text over 120 characters is cut in the entry's title and kept whole in its body; the bell's refusal is dropped. |
| `started(text, { id? })` | A toast in the neutral tone for something the person launched that keeps running ("Scan started"). The toast of its end (a `toast` or `fail` with the same `id`) replaces it. |
| `failView(message)` | Gives up: the shell stops the view and shows `message` with **Reload** ([[Plugin system › Remote rendering#A failed view]]). Until this change this function was called `fail`. |

The place that could not load shows a neutral empty state in the muted colour, naming what is missing ("Pull requests not loaded") with a **Retry** button, never the error. What is the view's subject (a program not installed, signed out, a limit reached) is a state, not a failure, and stays on screen.

The `ui-*` components are described by `ComponentProps`, `ComponentEvents` and `COMPONENTS`; what they look like is [[UI guidelines › Component library]].

## Backends: Rust crates

A backend is a Rust crate built as a WebAssembly component ([[Plugin system › Anatomy]]). The backends are the members of one Cargo workspace ([plugins/Cargo.toml](file:plugins/Cargo.toml), one lockfile; Monitor's native backend stays apart) and each depends on the crates by path, for example [the Git backend](file:plugins/git/backend/Cargo.toml).

| Crate | What it holds |
|---|---|
| [papote-plugin-sdk](file:crates/papote-plugin-sdk/src/lib.rs) | The `Plugin` trait (`NAME`, `VERSION`, `tools`, `call_tool`, `handle` for handlers, `notification`, `timer`, `settings`); `Server` (the JSON-RPC and MCP dispatch, also run natively in tests with `Server::new(plugin).handle(json)`); `export_plugin!`, the component's entry; `Args` (checked parameters); `ToolResult` (`text`, `json`, `error`, `with_card`, `with_image`); `Outbox` (status values, view events up to 64 KiB, bell entries, timers of at least 50 ms); `RpcError`; features `http` (`wasi:http` requests) and `version` (`version_of`, a content's short SHA-256) |
| [papote-plugin-common](file:crates/papote-plugin-common/src/lib.rs) | What plugins that drive a language server over LSP share: framing, a `Session`, the agent's six tools and Files' editor slots over a session, and the `Host` and `Pipe` traits so the logic runs natively against a fake server. The [Rust](file:plugins/rust/backend/Cargo.toml) and [TypeScript](file:plugins/typescript/backend/Cargo.toml) plugins use it |

The SDK runs `wit-bindgen` itself on [plugin.wit](file:crates/papote-plugin-runner/wit/plugin.wit), so a plugin does not depend on it. The `plugin` world imports the host (`notify`), timers, programs, secrets, settings, slot calls, the Claude status, and the core's browser, terminal, run, conversation, confirm and automation requests, the trash and WASI 0.2, and exports `rpc.handle`. Never print to stdout from a backend: `eprintln!` is its log.

## Build and check

| Command | What it does |
|---|---|
| `pnpm build:plugins` | `pnpm run build` in `@papote/plugin` and every `plugins/*` |
| `pnpm check:plugins` | `typecheck`, `lint` and `test` in the same packages, where each defines them |
| `pnpm build` in a plugin | Views, then backend. The views are bundled with esbuild, one ESM file each into `dist/`, named by the manifest's `view`; the backend by `scripts/build-backend.mjs` |

[build-backend.mjs](file:packages/plugin-common/src/build-backend.mjs) of `@papote/plugin-common` builds the crate for `wasm32-wasip2` (`rustup target add wasm32-wasip2`), copies the component to the path `plugin.json` names, and stops when the crate's version differs from the manifest's. A plugin's `test` runs vitest, `cargo fmt --check` and `cargo test` (a plugin with no views or no backend skips that part, as in [git/package.json](file:plugins/git/package.json)); its `lint` runs clippy with warnings denied. View tests use the `FakeShell` of `@papote/plugin-common/testing`. Before a push, `pnpm prepush` runs the checks for what changed.
