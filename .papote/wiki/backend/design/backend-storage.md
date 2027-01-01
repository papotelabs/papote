# Backend › Storage

Three stores, by who owns the data. Part of [[Backend design]].

| Store | Holds | In git? |
|---|---|---|
| Files in the workspace folder | The workspace definition, agent `.md` files, customisations, non-secret plugin settings | Can be |
| SQLite, `papote.db` in the server's data folder | Conversations, messages, cards and turns (also outside any workspace), usage, the plugins added to each workspace and their grants (`workspace_plugins`), the Activity log (`activity`, `activity_numbers`), MCP links (`mcp_links`, `mcp_link_tools`, `workspace_mcp_links`), view state (`plugin_view_state`), notifications, attachments, the conversation search index (`search_*`) | No |
| Secret store | Keys and tokens (`papote-secret-store`, [[Secrets]]) | No |

The grants and links are in SQLite on purpose: a cloned repository cannot add a plugin or an MCP link or grant anything. The schema and its numbered migrations are in [schema.rs](file:crates/papote-store-sqlite/src/schema.rs). `general.json` and `experimental.json` sit beside the database ([general.rs](file:crates/papote-server/src/general.rs)). One server per data folder: an OS lock on `papote.lock` ([data_lock.rs](file:crates/papote-server/src/data_lock.rs)).

## Damage and newer data

- A row that no longer decodes does not fail a listing: it is skipped and logged on stderr (`papote-store-sqlite: a row that no longer decodes was skipped`). A read of one record by its key, and the settings tables, still fail, so a skipped row never silently stands for another setting ([lib.rs](file:crates/papote-store-sqlite/src/lib.rs)).
- Data written by a newer Papote is refused, not read; opening an older database for migration first takes a snapshot beside it ([upgrade.rs](file:crates/papote-store-sqlite/src/upgrade.rs), [snapshot.rs](file:crates/papote-store-sqlite/src/snapshot.rs)).
- A step may rewrite data, not only the schema, when a default changes: a workspace's record holds every setting, so a new default never reaches an old workspace by itself. Migration 37 sets a stored `claudeMaxProcesses` of 4 (the old default) to 0 (no limit), once; any other value, and a 4 set later, is kept ([claude_processes_migration.rs](file:crates/papote-store-sqlite/src/claude_processes_migration.rs)).

## Search index

`conversation.search` ([[Backend › Transport#conversation.search]]) reads an index rather than the message bodies, which are JSON holding tool calls and results beside the prose ([search/mod.rs](file:crates/papote-store-sqlite/src/search/mod.rs)). **Built 2026-12-28.**

- **Tables (migration 39).** `search_fts`, an FTS5 table under the trigram tokenizer, holds each message's searchable text already folded (case and accents removed), so a word of three characters or more is found as a substring in any script. `search_conversations` numbers conversations, `search_messages` ties a message to its row, `search_state` keeps the backfill's place and the folding version. A conversation's workspace, title and pending deletion are read from `conversations` at search time, never copied.
- **Kept right** in the transaction that writes or removes a message, and in a conversation's purge ([search/index.rs](file:crates/papote-store-sqlite/src/search/index.rs)).
- **Background fill.** The migration only creates the tables. After the start, the server fills them from the older messages in a task of its own: batches of at most 400 messages or 2 MiB of bodies, oldest first, 10 ms apart, the place kept in `search_state` so a stop goes on from there next time ([search/backfill.rs](file:crates/papote-store-sqlite/src/search/backfill.rs)). On a change of `FOLD_VERSION`, opening the store sets the old rows aside (a rename, whatever their size) before it accepts a write; the first batch drops them and the fill reads every message again. Meanwhile a search finds every title, the messages read so far and every message written since the start.
- **Retries.** A failed fill (a database held by another program, a full disk) is tried again after 1 s, 5 s, 30 s and 2 min, each try going on where the last stopped; after the fifth failure it waits for the next start. Each step is written to the server's stderr ([search_index.rs](file:crates/papote-server/src/search_index.rs)).
- **Read-only connection.** With a database file, searches read on a second connection opened read only, which waits at most 200 ms on a lock (the next keystroke asks again), so in WAL mode a search waits on no write and holds none up. If it cannot be opened, searches share the store's connection; in memory there is none.
- **Short words.** A query whose words are all under three characters cannot use the trigrams: each conversation's rows are read, newest first, until a match, at most 24 MiB of text for the whole search, the excerpts' reads included; past that, conversations are matched by title only, and a hit already found shows the message its scan found ([search/find.rs](file:crates/papote-store-sqlite/src/search/find.rs)).

## Plugin files of a workspace

A sandboxed plugin keeps files per workspace, in `<app data>/plugin-data/<slug>/` and `<app data>/plugin-cache/<slug>/` ([workspace_files.rs](file:crates/papote-plugin-host/src/workspace_files.rs)). Deleting a workspace removes both for good once its plugins are stopped; a failure is only logged. Creating a workspace removes what a deletion left under the same slug first, and is refused, the workspace not kept, when that fails ([workspaces.rs](file:crates/papote-core/src/engine/workspaces.rs)). Neither touches the conversations nor the workspace's own folder.

## Conversations outside a workspace

`Conversation.workspace` is an `Option`; the column is nullable. `conversation.create` without a workspace makes one; `conversation.move` puts it in a workspace, and deleting a workspace moves its conversations out, kept whole ([workspaces.rs](file:crates/papote-core/src/engine/workspaces.rs)). All headers travel on the `conversations` topic. Such a conversation is offered only the core tools that need no workspace (`WORKSPACE_ONLY_TOOLS` in [tools.rs](file:crates/papote-core/src/tools.rs)); see [home.rs](file:crates/papote-core/src/engine/home.rs).

## conversation.export

Read-only; gives `{ document, suggestedFileName }`: one conversation as a JSON document of format `papote-conversation` version 1, turns flat and linked by `parent`. Code: [export/mod.rs](file:crates/papote-core/src/export/mod.rs), [engine/export.rs](file:crates/papote-core/src/engine/export.rs), [export/redact.rs](file:crates/papote-core/src/export/redact.rs).

Redaction is best effort; the person reads the file before sharing it. It removes provider session ids and thinking signatures, blanks values under secret-looking keys, rewrites key-shaped text everywhere, and cuts a tool result over 10,000 characters to its first 8,000 and last 2,000. Images are references only.
