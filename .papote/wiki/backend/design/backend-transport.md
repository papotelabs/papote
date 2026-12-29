# Backend › Transport

One **WebSocket** carrying **JSON-RPC 2.0**: requests, field-addressed patches and streamed text. Why per-view subscriptions: see [[Frontend performance principles#Transport]]. Part of [[Backend design]]; the topics and server notifications are in [[Backend › Topics and notifications]].

## Handshake

The first message is `hello { api }`. The server answers `{ api, server, host }`: its API version (`API_VERSION` in [lib.rs](file:crates/papote-core/src/lib.rs), 1), its version, and the machine's host name (`null` if the OS gives none). A different `api` is `-32004`, with the same answer in `data`; any other method before `hello` is `-32004` too.

## Subscribe per view

A view sends `sub { topic }` and gets `{ topic, seq, snapshot }`, then `patch { topic, seq, ops }` notifications with `seq` + 1 each. Ops are `set` (replace a value) and `append` (add streamed text). A gap in `seq` means a lost patch: send `sub` again.

```mermaid
sequenceDiagram
    participant V as View
    participant S as Server
    V->>S: hello { api }
    S-->>V: { api, server, host }
    V->>S: sub conversation/id
    S-->>V: snapshot, seq 7
    S-->>V: patch seq 8
    S-->>V: patch seq 9
    V->>S: unsub conversation/id
```

- A patch that does not apply to the server's own copy is still sent after a skipped `seq`, so every subscriber sees a gap and subscribes again.
- While a snapshot loads, the hub keeps the patches published meanwhile, at most 4096 (`MAX_BUFFERED` in [hub.rs](file:crates/papote-server/src/hub.rs)); past that the load is stale and repeats, at most 3 times (`MAX_LOADS` in [methods.rs](file:crates/papote-server/src/methods.rs)) before the `sub` answers `-32603`.
- Actions are namespaced methods (`conversation.send`, `card.answer`, `settings.set`…). The methods are not listed here: the server dispatches them in [methods.rs](file:crates/papote-server/src/methods.rs) and `core_methods.rs`.
- Types are generated from the Rust types by ts-rs into `bindings/` (`TS_RS_EXPORT_DIR` in [config.toml](file:.cargo/config.toml), written when `cargo test` runs).

## Requests run concurrently

After `hello`, each request runs in its own task ([connection.rs](file:crates/papote-server/src/connection.rs)), so a slow `plugin.call` never holds up a `conversation.stop`. Replies come in any order; ids pair them. `sub` and `unsub` run in order among themselves, and a `sub`'s reply precedes the topic's next patch. A turn runs in its own task and goes on if its connection closes.

Limits work by backpressure: a connection queues at most 1024 requests per lane (`MAX_QUEUED`) and runs at most 1024 at once (`MAX_IN_FLIGHT`); past either, the server stops reading the socket, so every request is still answered. The terminal streams' lanes answer `-32003` once full ([stream_lanes.rs](file:crates/papote-server/src/stream_lanes.rs)).

## conversation.search

The header search's conversations of one workspace, found by title and by message text ([rpc_conversation.rs](file:crates/papote-server/src/rpc_conversation.rs), [conversation_search/mod.rs](file:crates/papote-core/src/conversation_search/mod.rs)). It only reads, runs while turns run, and is meant to be called at every pause in typing. **Built 2026-12-28.**

| | |
|---|---|
| Params | `{ workspace, query, limit }`; any other field is `-32602` |
| `workspace` | Searches what its list shows: ended conversations too, never one pending deletion nor an automation's hidden run. Unknown: `-32001` |
| `query` | Plain text, no operators. Every word must be in the title or in one same message, as a substring, case and accents ignored. Read up to 200 characters (`QUERY_MAX_CHARS`); one with no word answers no hit, never an error |
| `limit` | A whole number from 0 to 4294967295 (`u32`), read as the nearest from 1 to 100 (`LIMIT_MAX`); a negative, fractional or larger number is `-32602` |
| Answer | `{ results, total, partial }`: at most `limit` hits `{ id, title, state, lastActivity, snippet }`; `total`, how many match in all; `partial`, true when a query of short words alone used up its 24 MiB before reading every conversation its title does not match, so that `total` is a lower bound, else false |
| Order | Title matches first, then message-only matches; newest activity first in each |
| `snippet` | `null` when only the title matched; else `{ text, start, end }`: up to 140 characters around the first match of the newest matching message (for a query of short words alone past its 24 MiB, the matching message the scan found), on one line, offsets in UTF-16 units |

What is searched is the person's messages and the agents' prose (a nested run's too), up to 100,000 characters a message; never tool calls, tool results, reasoning or attachments, and a message still streaming only once it ends ([text.rs](file:crates/papote-core/src/conversation_search/text.rs)). The index behind it is in [[Backend › Storage#Search index]].

## Errors

| Code | Meaning |
|---|---|
| `-32001` | Not found (`NotFoundData`) |
| `-32002` | Conflict: the state does not allow it |
| `-32003` | Busy: retry |
| `-32004` | `hello` missing or `api` differs |
| `-32005`, `-32006` | Plugin unavailable; the plugin's handler answered an error |
| `-32007` | The file system refused a path |
| `-32008` | An experimental feature is off |
| `-32602`, `-32603` | Invalid params; internal |

The `data` types are in [error_data.rs](file:crates/papote-server/src/error_data.rs); for instance a `-32602` of `workspace.create` about its name or folder carries `WorkspaceCreateFieldData` (`field`: `name` or `folder`, `name` when both are wrong), so the client says it under that field. A plugin handler's error `data` is kept only if it is an object of at most 4096 bytes.
