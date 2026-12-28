# Backend design

The backend is `papote-server`, a Rust binary that runs as its own process. It serves its client over one WebSocket (JSON-RPC 2.0) and holds the rules, the stores and the plugin host. This is the general entry; each topic has its own page. Start with [[Backend overview]], the design ideas to know before touching the backend.

**Checked against the code on 2026-12-18.**

## The parts

| Part | Is | Crates |
|---|---|---|
| Client | Whatever connects over the WebSocket (the desktop window) | — |
| Core backend | `papote-server` wiring the core, its adapters and the plugin host | `papote-server`, `papote-core`, adapters |
| Plugin runner | One process per plugin, the WASI host of its component | `papote-plugin-runner` |
| Plugin backend | The plugin's own code, a WebAssembly component or a native process | `plugins/*/backend` |

Colours in the diagrams of these pages: blue client, orange plugin slot, green core backend, purple plugin backend, grey outside.

## Pages

- [[Backend › Crates and responsibilities]]: the crates, the dependency rule and what the backend is responsible for.
- [[Backend › Transport]]: handshake, subscriptions, concurrent requests, errors.
- [[Backend › Topics and notifications]]: the topics, the server notifications and the bell.
- [[Backend › Storage]]: files, SQLite and the secret store; conversations outside a workspace; export.
- [[Backend › Local API security]]: token, Host and Origin checks; the server's start-up lines and graceful stop.
- [[Remote backend]]: running the server on another machine or in a container, and reaching it from the desktop app or a browser.
- [[Backend › A turn and an agent run]]: one turn end to end, the four layers of a run, stopping.
- [[Backend › Calls between the parts]]: plugin calls, core calls, plugin network access and slot claims.
- [[Plugin isolation]]: what keeps a plugin apart from the machine, Papote and other plugins, and where that stops.
- [[Plugin grants]]: Granted and Blocked items, their kinds and sizes, where an item comes from and when a change applies.

The frontend side is in [[UI component guidelines]] and [[Frontend performance principles]].
