# Backend overview

The backend is `papote-server`, one Rust process that serves its client over a WebSocket and hosts the plugins. These are the ideas to know before changing it, most important first; each links to the page with the detail. Start from [[Backend design]] for the full list of pages. Words you do not know are in the [[Glossary]].

**Checked against the code on 2026-12-18.**

1. **A core with ports, and no IO in it.** `papote-core` holds the rules and defines traits (`Store`, `Provider`, `PluginHost`…); adapter crates implement them. `papote-guards` fails the tests if the core pulls in an IO crate, a file passes 500 lines, or a process is spawned elsewhere. [[Backend › Crates and responsibilities]]
2. **Every process spawn goes through `papote-process`.** One place spawns, so the server knows what it started; [process_owners.rs](file:crates/papote-core/src/process_owners.rs) registers each one. [[Backend › Crates and responsibilities#Process owners]]
3. **Two kinds of process.** The server is one process; each plugin runs in its own `papote-plugin-runner`, started from the plugin's recorded grant, not from the manifest on disk. [[Backend › Crates and responsibilities]] [[Plugin isolation]]
4. **One WebSocket, JSON-RPC 2.0, a version handshake.** The first message is `hello { api }`; a different `api` is refused with `-32004`. [[Backend › Transport]]
5. **State is topics, events are notifications.** A view subscribes to a topic, gets a snapshot, then patches numbered by `seq`; a gap means subscribe again. A notification never moves a `seq`. [[Backend › Topics and notifications]]
6. **Requests run concurrently.** After `hello` each request has its own task, so a slow `plugin.call` never holds up `conversation.stop`; bounded queues push back on the socket. [[Backend › Transport]]
7. **Everything between a plugin and anything else goes through the core.** Plugins never call each other; one extends another only through a slot the other offers. [[Calls between agents and plugins]] [[Backend › Calls between the parts]] [[Plugin isolation]]
8. **Permissions are recorded grants.** Network, programs and secrets are checked against the grant stored per workspace in SQLite; a cloned repository cannot grant anything. [[Backend › Storage]] [[Plugin grants]]
9. **Secrets reach a plugin only at call time, never an agent.** The runner resolves a `secret:` header itself, so a wasm plugin never holds the value. [[Backend › Calls between the parts#A plugin backend reaching the network]] [[Plugin grants]] [[Secrets]]
10. **The local API is guarded.** A per-launch token read from stdin, and `Host` and `Origin` checks, run before the socket opens; loopback alone is no protection. [[Backend › Local API security]]
11. **Three stores.** Workspace files, one SQLite database (`papote.db`, with numbered migrations) and the secret store. Newer data is refused, not read. [[Backend › Storage]]
12. **A turn runs in its own task, stops gracefully and survives a restart.** `conversation.stop` ends it whatever it is doing; a turn still running when the server stops becomes a resumable `turn-failed` card with reason `interrupted` ([recover.rs](file:crates/papote-core/src/engine/recover.rs)). [[Backend › A turn and an agent run]]
