# Backend › Storage

Three stores, by who owns the data. Part of [[Backend design]].

| Store | Holds | In git? |
|---|---|---|
| Files in the workspace folder | The workspace definition, agent `.md` files, customisations, non-secret plugin settings | Can be |
| SQLite, `papote.db` in the server's data folder | Conversations, messages, cards and turns (also outside any workspace), usage, the plugins added to each workspace and their grants (`workspace_plugins`), the Activity log (`activity`, `activity_numbers`), MCP links (`mcp_links`, `mcp_link_tools`, `workspace_mcp_links`), view state (`plugin_view_state`), notifications, attachments | No |
| Secret store | Keys and tokens (`papote-secret-store`, [[Secrets]]) | No |

The grants and links are in SQLite on purpose: a cloned repository cannot add a plugin or an MCP link or grant anything. The schema and its numbered migrations are in [schema.rs](file:crates/papote-store-sqlite/src/schema.rs). `general.json` and `experimental.json` sit beside the database ([general.rs](file:crates/papote-server/src/general.rs)). One server per data folder: an OS lock on `papote.lock` ([data_lock.rs](file:crates/papote-server/src/data_lock.rs)).

## Damage and newer data

- A row that no longer decodes does not fail a listing: it is skipped and logged on stderr (`papote-store-sqlite: a row that no longer decodes was skipped`). A read of one record by its key, and the settings tables, still fail, so a skipped row never silently stands for another setting ([lib.rs](file:crates/papote-store-sqlite/src/lib.rs)).
- Data written by a newer Papote is refused, not read; opening an older database for migration first takes a snapshot beside it ([upgrade.rs](file:crates/papote-store-sqlite/src/upgrade.rs), [snapshot.rs](file:crates/papote-store-sqlite/src/snapshot.rs)).
- A step may rewrite data, not only the schema, when a default changes: a workspace's record holds every setting, so a new default never reaches an old workspace by itself. Migration 37 sets a stored `claudeMaxProcesses` of 4 (the old default) to 0 (no limit), once; any other value, and a 4 set later, is kept ([claude_processes_migration.rs](file:crates/papote-store-sqlite/src/claude_processes_migration.rs)).

## Conversations outside a workspace

`Conversation.workspace` is an `Option`; the column is nullable. `conversation.create` without a workspace makes one; `conversation.move` puts it in a workspace, and deleting a workspace moves its conversations out, kept whole ([workspaces.rs](file:crates/papote-core/src/engine/workspaces.rs)). All headers travel on the `conversations` topic. Such a conversation is offered only the core tools that need no workspace (`WORKSPACE_ONLY_TOOLS` in [tools.rs](file:crates/papote-core/src/tools.rs)); see [home.rs](file:crates/papote-core/src/engine/home.rs).

## conversation.export

Read-only; gives `{ document, suggestedFileName }`: one conversation as a JSON document of format `papote-conversation` version 1, turns flat and linked by `parent`. Code: [export/mod.rs](file:crates/papote-core/src/export/mod.rs), [engine/export.rs](file:crates/papote-core/src/engine/export.rs), [export/redact.rs](file:crates/papote-core/src/export/redact.rs).

Redaction is best effort; the person reads the file before sharing it. It removes provider session ids and thinking signatures, blanks values under secret-looking keys, rewrites key-shaped text everywhere, and cuts a tool result over 10,000 characters to its first 8,000 and last 2,000. Images are references only.
