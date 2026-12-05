# Browser

Papote's Browser plugin, piece 8 of [[Browser plugin#Build order]]: the agents' twelve browser tools. Each conversation's agent drives **its own headless page** in the core's browser; the person sees nothing unless they look. The Browser tab, the watch view and `browser:` links are later pieces (12 to 14) and are not here.

## What it is made of

| Part | Where |
|---|---|
| Manifest: `permissions.host: ["browser"]` (large), the settings `allowedHosts` and `browser`, the twelve tools; no `confirm` | `plugin.json` |
| Backend: a WebAssembly component in Rust on `papote-plugin-sdk` | `backend/src/` |
| The tools' names, core requests, descriptions and schemas | `backend/src/tools.rs` |
| Argument checks, the requests, the results (the screenshot's image item) | `backend/src/plugin.rs` |
| The component's entry and the `papote:plugin/browser` binding | `backend/src/lib.rs` |
| Unit tests (a stand-in core) | `backend/src/tests.rs` |
| End-to-end test: real host, real runner, real browser | `e2e/tests/tools.rs` |

The engine, the pages, the origin rules, the untrusted markers and the screenshots' files are the core's (`crates/papote-browser`, the `browser.*` family, decision 11). The plugin sends one request per tool call, `"v": 1`, and never names the page: Papote acts on the page of the conversation whose call it serves (decision 14).

## The tools

`status`, `open`, `read`, `logs`, `wait_for`, `resize`, `click`, `type`, `press`, `wheel`, `screenshot`, `audit`: arguments as the core's `browser.*` params (camelCase, `timeoutMs` in milliseconds). A tool refuses an argument its schema does not list, `owner` included, before asking the core. `read` answers a line naming the page and then what was read; `screenshot` answers a text line and an MCP `image` item with `_meta["papote/path"]` (piece 6's shape); the others answer the core's JSON. A refusal of the core (a private address, a browser shortcut, a selector matching two elements) is the tool's error, for the model to read.

## Settings

- `allowedHosts`: a list of strings. The core reads a list or one comma-separated string (piece 4); this plugin declares the list, so **Always allow** on the origin card writes a list too.
- `browser`: the browser program to run, `sensitive`. **The core does not read it yet** (see the wiki page's Piece 8 as built).

## Build and test

```sh
pnpm build          # backend/ -> dist/backend/browser.wasm (needs `rustup target add wasm32-wasip2`)
pnpm test           # cargo test of the backend
pnpm lint           # clippy
pnpm e2e            # builds the runner, then e2e/ against Edge or Chrome on this machine
```

`pnpm e2e` builds into the repository's `target` folder; its `Cargo.lock` is a copy of the repository's.
