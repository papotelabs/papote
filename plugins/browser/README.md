# Browser

Papote's Browser plugin ([[Browser plugin]]): the agents' twelve browser tools, each conversation's agent driving **its own headless page** in the core's browser; the **Browser tab**, the person's own page with an address bar and the agents' pages watched read-only; and the `browser:` links.

## What it is made of

| Part | Where |
|---|---|
| Manifest: `permissions` `capability:browser` (the agents' pages) and `capability:browser.person` (the person's page, for the tab, which is `actsForPerson`); the settings `allowedHosts` and `browser`; the tab; the `browser:` scheme; the twelve tools, all of the default size | `plugin.json` |
| Backend: a WebAssembly component in Rust on `papote-plugin-sdk` | `backend/src/` |
| The tools' names, core requests, descriptions and schemas | `backend/src/tools.rs` |
| Argument checks, the requests, the results (the screenshot's image item), the tab's `page.*` calls, the address bar's scheme | `backend/src/plugin.rs` |
| The `browser:` links' resolver (`resolveLink`) | `backend/src/links.rs` |
| The component's entry and the `papote:plugin/browser` binding | `backend/src/lib.rs` |
| Unit tests (a stand-in core) | `backend/src/tests.rs` |
| The Browser tab: the bar, the Page picker, the watch view, a link's arrival | `views/tab.ts` |
| The tab's state without the view runtime, and its words in the view's locale | `views/model.ts`, `views/strings.ts` |
| The tab against a stand-in shell and backend, and the model | `test/` (vitest) |
| End-to-end test: real host, real runner, real browser | `e2e/tests/tools.rs` |

The engine, the pages, the origin rules, the untrusted markers and the screenshots' files are the core's (`crates/papote-browser`, the `browser.*` family, decision 11). The plugin sends one request per tool call, `"v": 1`, and never names the page: Papote acts on the page of the conversation whose call it serves (decision 14).

## The tools

`status`, `open`, `read`, `logs`, `wait_for`, `resize`, `click`, `type`, `press`, `wheel`, `screenshot`, `audit`: arguments as the core's `browser.*` params (camelCase, `timeoutMs` in milliseconds). A tool refuses an argument its schema does not list, `owner` included, before asking the core. `read` answers a line naming the page and then what was read; `screenshot` answers a text line and an MCP `image` item with `_meta["papote/path"]` (piece 6's shape); `status` adds `opensWithoutAsking`, the local hosts and the `allowedHosts` entries the core reads as hosts (one with a scheme, a path, a user or a `*` is left out, as the core ignores it); the others answer the core's JSON. A refusal of the core (a private address, a browser shortcut, a selector matching two elements) is the tool's error, for the model to read.

## The tab and links

- The address bar: an address without a scheme gets `http://` for a local host, `https://` for any other; only a scheme at the start counts, so `localhost:3000/login?next=http://x` still gets one.
- While the tab is shown the bar reads the page's history every second and the agents' pages every three; the poller starts with the tab, shown or not, and waits while it is hidden.
- `browser:<address>` puts the whole address in the bar of the person's page and opens it only when the person presses Enter: the link may come from an agent's reply or a cloned page, and the person's page is signed in as them. `browser:agent:<id>` opens the watch view of that conversation's page.

## Settings

- `allowedHosts`: a list of strings. The core reads a list or one comma-separated string (piece 4); this plugin declares the list, so **Always allow** on the origin card writes a list too.
- `browser`: the browser program to run, `sensitive`. The core reads it when it starts the browser ([[Browser plugin]]).

## Build and test

```sh
pnpm build          # views/ -> dist/views/tab.js, backend/ -> dist/backend/browser.wasm (needs `rustup target add wasm32-wasip2`)
pnpm test           # vitest, then cargo fmt --check and cargo test of the backend
pnpm typecheck      # tsc of the views and tests
pnpm lint           # clippy
pnpm e2e            # builds the runner, then e2e/ against Edge or Chrome on this machine
```

`pnpm e2e` runs cargo from the repository's root, so it builds into cargo's shared target folder (`../papote-target`, set in `.cargo/config.toml`), beside the runner; its `Cargo.lock` is a copy of the repository's.
