# Plugin isolation

Every layer that keeps a plugin inside what the person granted, for a developer changing the plugin host. A plugin reaches only what its recorded grant says ([[Plugin grants]]); the layers below are how that is enforced, and where it is not.

**Checked against the code on 2026-12-18.**

## The layers

```mermaid
flowchart LR
    V["View<br/>(worker)"] -->|ctx.call| C[Core]
    C -->|"start line + JSON-RPC<br/>over stdio"| R["Runner<br/>(one per plugin)"]
    R <-->|"pre-opens, limits,<br/>checked answers"| B["Component<br/>(wasm)"]
    R -->|"granted programs"| G[Programs]
    R -->|"checked requests"| N[Network]
    G -.->|"proxy, advisory"| P[Proxy]
    P --> N
    C -->|"power plugin only"| NB["Native backend<br/>(no sandbox)"]
    classDef core fill:#5abe7826,stroke:#5abe78
    classDef plugin fill:#c86ec826,stroke:#c86ec8
    class C,P,R core
    class V,B,G,NB plugin
```

| Layer | What is kept apart | How |
|---|---|---|
| Process | A plugin's crash, memory and time from the server | Each wasm plugin runs in its own `papote-plugin-runner` process ([start.rs](file:crates/papote-plugin-host/src/start.rs)), started with an empty environment plus an allow-list (OS essentials and `PAPOTE_*`, [native_env.rs](file:crates/papote-plugin-host/src/native_env.rs)). `papote-process` starts it in a kill-on-close Job object (Windows) or its own process group (Unix) so its tree dies with it ([child.rs](file:crates/papote-process/src/child.rs)) |
| Component | The plugin's code from the machine | A WebAssembly component under wasmtime with no system interface except what the runner offers: pre-opened folders only, 256 MiB of memory summed over its memories ([limits.rs](file:crates/papote-plugin-runner/src/limits.rs)), epoch deadlines of 120 s for a tool call and 15 s for a handler ([serve.rs](file:crates/papote-plugin-runner/src/serve.rs)) |
| Files | Folders outside the grant | Folders are opened once at start from the grant, and the component sees only the pre-opens ([preopen.rs](file:crates/papote-plugin-runner/src/preopen.rs)); file items apply at the next start |
| Network | Hosts outside the grant | `wasi:http` goes through the runner's own send handler: every request and redirect hop is checked against the grant, the name is resolved once and an internal address refused unless granted ([network.rs](file:crates/papote-plugin-runner/src/network.rs)). A `secret:` header is resolved by the runner, so the component never holds the value |
| Programs | What a program may start | Only granted names, from paths recorded in the grant, in a clean environment, with a 120 s default timeout that kills the tree and 4 MiB per output ([programs.rs](file:crates/papote-plugin-runner/src/programs.rs)). Their `HTTPS_PROXY` points at `papote-proxy`, with a credential per start ([lib.rs](file:crates/papote-proxy/src/lib.rs)) |
| Views | A view's code from the page and the server | One Web Worker per view; the worker's network and shared storage APIs are removed by [view-prelude.js](file:shell/public/view-prelude.js) before the view runs. A view draws only with the toolkit's components and reaches its backend through `ctx.call` |
| Token | The server's local API | A plugin never gets the server's token ([[Backend › Local API security]]); its only route to the core is the channel the core opened for it |
| Other plugins | One plugin from another | Plugins never call each other. A request goes through the core; one plugin extends another only through a slot the other offers, and what is checked on each call is in [[Calls between agents and plugins]] ([[Backend › Calls between the parts]]) |

## Native and power backends

A backend of kind `native` is any program, run as the person with no sandbox: its `permissions` are recorded and shown on the add card, not enforced. The grant records the kind and `power`; a manifest with another kind than the recorded one, or a backend gained by a plugin added without one, does not start ([added_backend.rs](file:crates/papote-core/src/plugin/added_backend.rs), `allows`). Only the person can turn `power` on ([plugin_authoring.md](file:crates/papote-core/src/plugin_authoring.md)).

A native process gets the same environment allow-list and a proxy credential (advisory), and may ask the core only `settings.get`, `slot.call`, `slot.list`, `secret.read` for its own declared secrets, `conversation.*`, and `processes.owners`; anything else is answered `-32601` ([requests.rs](file:crates/papote-plugin-host/src/requests.rs)). A power plugin's views may run in the client's own window with every web API; `embed` is still enforced for them.

## When a plugin crashes or hangs

- **A call past its limit, or a trap:** the runner answers `-32005` (`timeout` or `unavailable`), drops the component's store and instantiates it again. Its in-memory state is lost, so a plugin keeps what matters in its data folder ([plugin.rs](file:crates/papote-plugin-runner/src/plugin.rs)).
- **Memory over the cap:** the growth fails inside the component; the runner is not restarted.
- **The process exits:** the host withdraws its proxy credential and marks the plugin `Failed` with the reason. It stays failed until `plugin.restart` ([lifecycle.rs](file:crates/papote-plugin-host/src/lifecycle.rs), [start.rs](file:crates/papote-plugin-host/src/start.rs)).

## Where isolation stops

- wasmtime and the runner are trusted code, like the core: a flaw in either breaks the wall.
- Programs run as the person and can read what the person can. `HTTPS_PROXY` is advisory: a program may connect directly.
- A native backend and a power plugin's views have no wall; the person's trust is the control.
- A folder grant reaches everything under that folder.
- A grant is all-or-nothing at add time: a careless **Add** grants all that was shown.
