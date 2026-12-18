# Backend › Calls between the parts

Four parts take part: the **client**, a **plugin slot** (the plugin's view in a Web Worker, drawn by the client), the **core backend** and the **plugin backend** (the plugin's own process). Nothing calls across parts directly: every call between a plugin and anything else goes through the core. Part of [[Backend design]].

## Plugin API call

A plugin view calls a handler of its own backend. The client sends `plugin.call { workspace, plugin, handler, args }` over the WebSocket ([[Backend › Transport]]); the server passes it to the core's `PluginGateway`, the host refuses a plugin not added to the workspace, and the handler runs in the plugin's process over JSON-RPC on stdio, started on demand.

```mermaid
sequenceDiagram
    participant V as View (worker)
    participant S as Client
    participant PH as Plugin host
    participant PB as Plugin process
    V->>S: call (handler, args)
    S->>PH: plugin.call
    PH->>PB: handler (JSON-RPC over stdio)
    PB-->>PH: result
    PH-->>S: result
    S-->>V: result
```

The server holds only `Arc<dyn PluginHost>` through [gateway.rs](file:crates/papote-core/src/plugin/gateway.rs), which also holds the add and remove rules and a one-change-at-a-time lock per workspace; `add` takes the plan the person confirmed. `App.plugins` ([methods.rs](file:crates/papote-server/src/methods.rs)) is that gateway; [plugin_methods.rs](file:crates/papote-server/src/plugin_methods.rs) only reads params and maps errors. A plugin backend can tell its views something with `view.event`, which reaches them as the `plugin.event` notification.

## Core feature call

For the core's own features (send a message, answer a card, change a setting) the server calls the rule in `papote-core`, which writes through the `Store` trait (SQLite in production, a fake in tests); the response goes to the caller and a patch to each view subscribed to that topic.

## A plugin backend reaching the network

A plugin's backend is a WebAssembly component inside `papote-plugin-runner`. It reaches the network only through the runner's `wasi:http` host, which checks the request against the plugin's recorded grant, resolves a `secret:` header itself (the value stays in the runner and never reaches the plugin) and reports each call, allowed or refused, to the core's Activity log. A refusal is an error the plugin can read. Programs a plugin runs reach the network through `papote-proxy` with a credential issued per plugin start.

## Plugin slot reservation

A plugin claims slots in its manifest: core slots under `contribute`, other plugins' slots it fills, and the slots it `offer`s ([plugin_authoring.md](file:crates/papote-core/src/plugin_authoring.md)). The claims are checked when it is added or updated; a declared `conflicts` between the plugins concerned refuses the add ([added.rs](file:crates/papote-core/src/plugin/added.rs)). A claim on a slot of an absent or off plugin stays inactive, without error. The slot is filled when drawn: the client asks for the active contributions in priority order and starts one worker per contributor. One plugin extends another only through a slot the other offers; the two never call each other. Routing code: [slot_call.rs](file:crates/papote-core/src/plugin/slot_call.rs), [offer.rs](file:crates/papote-core/src/plugin/offer.rs).
