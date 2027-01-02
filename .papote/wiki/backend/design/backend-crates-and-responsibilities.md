# Backend › Crates and responsibilities

The backend is a **core with ports**: `papote-core` holds the rules and defines traits; adapter crates implement them with IO. Part of [[Backend design]].

| Crate | Holds |
|---|---|
| `papote-core` | Rules, the agent loop (`Engine`), cards, `PluginGateway`; no IO. Defines the ports (`Store`, `Provider`, `Clock`, `PluginHost`, `McpClient`…), faked in tests |
| `papote-store-sqlite` | The `Store` adapter (SQLite) |
| `papote-provider-anthropic`, `papote-provider-claude-code` | Providers: HTTP/SSE to Anthropic; the `claude` CLI |
| `papote-secret-store` | The local secret store |
| `papote-mcp-client` | The `McpClient` and OAuth sign-in adapters for outside MCP servers |
| `papote-process` | Every process spawn, over `process-wrap` |
| `papote-runs` | The Runner plugin's core: a workspace's runs, one process tree each |
| `papote-terminal`, `papote-browser` | The cores of the Terminal and Browser plugins (terminal sessions and VT emulator; the Chromium service) |
| `papote-plugin-host` | The `PluginHost` adapter: starts each plugin's runner with its recorded grant, compiles `wasm` components when a plugin is added |
| `papote-plugin-runner` | A binary embedding wasmtime: runs one plugin's component as the WASI host and reports each call to the core |
| `papote-proxy` | Loopback proxy (HTTP and SOCKS5) for the programs a plugin runs, with a credential per plugin start |
| `papote-plugin-sdk`, `papote-plugin-common` | Shared code of plugin backends (protocol plumbing; the LSP base for the Rust and TypeScript plugins) |
| `papote-server` | WebSocket and JSON-RPC; builds the adapters and wires them to the core |
| `papote-artifacts` | The release repository and its `papote-publish` tool; not part of the running backend |
| `papote-guards` | No code: the architecture checks, run by `cargo test --workspace` |

## Dependency rule

`papote-core` depends on no other `papote-*` crate; the adapters depend on it. Each Cargo.toml is the reference.

[guards.rs](file:crates/papote-guards/tests/guards.rs) fails the tests when: the core's dependency closure holds an IO crate or its manifest names an OS crate; the core uses `std` IO; a file outside `papote-process` spawns a process; a source file (plugins' backends included) passes 500 lines (`KNOWN_LONG` lists old exceptions that only shrink); a `.rs` file of `crates/` or `plugins/` is in no crate, so cargo would skip it and its tests in silence ([orphans.rs](file:crates/papote-guards/tests/guards/orphans.rs)); a core string literal names a shipped plugin, outside the two tables that hold today's cases ([plugin_names.rs](file:crates/papote-guards/tests/guards/plugin_names.rs); see [[Core without plugin-specific code]]). Why: a core that is a small part of the server cannot be tested alone.

## Process owners

[process_owners.rs](file:crates/papote-core/src/process_owners.rs) is plain data with no IO: a registry of the processes the server spawned (conversation, compaction, plugin, terminal, browser, server child), each row kept by a guard that removes it on drop. Adapters that spawn write it; `papote-server` reads it.

## Responsibilities

- Workspaces, conversations and agents, cards, usage and budget.
- The provider layer: one interface, the model resolved per conversation, agent, workspace, default.
- Notifications and the plugins' Activity log.
- The secret store: a plugin gets only the secrets it declared, at call time; an agent never.
- The plugin host: install, settings, slots, permissions; the only path to and between plugins.
- Links and customisations.

The backend serves two kinds of caller: the client (lists and details, live updates, actions) and plugins (slots, commands, settings, tools, cards).
