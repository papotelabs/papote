# Backend › Topics and notifications

State reaches the client as topics (snapshot, then patches); events that are not state are notifications. Part of [[Backend design]]; the wire rules are in [[Backend › Transport]].

## Topics

`Topic` in [topic.rs](file:crates/papote-core/src/view/topic.rs) is the list; a topic is an entity path.

| Topic | Holds |
|---|---|
| `workspaces` | Every workspace, with its plugins |
| `conversations` | The header of every conversation, of every workspace and outside any |
| `workspace/<slug>` | A workspace's settings and its conversations' headers |
| `workspace/<slug>/plugins` | Its plugins: state, status, contributions |
| `workspace/<slug>/activity` | The live window of the plugins' Activity log |
| `workspace/<slug>/agents` | Its agents, loaded or not |
| `conversation/<id>` | A conversation's header, messages, cards and turns |
| `secrets`, `mcpLinks`, `accounts` | Instance-wide: the secret store's state (names, never values); the MCP links; the connected accounts |
| `background` | Instance-wide: the background activities running now, of every workspace and of none (below) |

Ids are prefixed ULIDs (`c_` conversation, `m_` message, `r_` run or turn, `k_` card, `bg_` background activity). Conversation states are `your-turn`, `working`, `needs-you`, `done` and `ended` ([conversation.rs](file:crates/papote-core/src/conversation.rs)). A header may also carry `waitingForPlaceSince`, the time its start began to wait for a process slot (`claudeMaxProcesses`), while it waits; the state stays `working`. The engine keeps it in memory and puts it only on what it publishes and on snapshots: it is never saved, `updatedAt` does not change with it, and a restart leaves none ([place_wait.rs](file:crates/papote-core/src/engine/place_wait.rs), [slot_wait.rs](file:crates/papote-core/src/slot_wait.rs)). Times are `Timestamp`, milliseconds since the Unix epoch, set by the core's clock.

The Activity topic's array is in slot order, not time order. The log is written to SQLite in batches every 500 ms ([activity_writer.rs](file:crates/papote-server/src/activity_writer.rs)); the core's queue holds at most 10,000 entries ([activity_log.rs](file:crates/papote-core/src/plugin/activity_log.rs)).

## Background activities

What the status bar's tray shows ([[Background activities]]). Nothing is stored: the registry ([background/](file:crates/papote-core/src/background/mod.rs)) keeps what runs now in memory.

- **The topic** `background` holds `BackgroundSnapshot { slots }`, at most 256 slots in slot order (order by `startedAt`). Each change is `set ["slots", i]`: the activity when it begins (the first free slot, else one more) or changes, `null` when it ends. An activity is `{ id, source, workspace, label, detail?, startedAt, expectedEndAt?, progress? }`; `source` is `{ kind: "papote", part }` (`core`, `server`, `plugin-host`, `shell`, `app`) or `{ kind: "plugin", plugin }`.
- **The methods** let a connection declare its own ([background_methods.rs](file:crates/papote-server/src/background_methods.rs), [wire.rs](file:crates/papote-core/src/background/wire.rs)):

| Method | Params | Answer |
|---|---|---|
| `background.begin` | `label`, `detail?`, `estimate?` (`{ remainingMs }` or `{ endAt }`), `progress?` (0 to 1), `workspace?`, then `part?` (`shell` by default, or `app`) or `plugin` (a view's, needs `workspace`) | `{ id }` |
| `background.update` | `id` and the fields to change; `null` clears `detail`, `estimate` or `progress` | `{}` |
| `background.end` | `id`; one that ended already is no error | `{}` |

An activity belongs to the connection that began it: another connection's update is `-32001`, and what a connection leaves running ends when it closes. A begin with `plugin` for an unknown workspace or a plugin not added there is `-32001` with `data.reason` `unknown-workspace` or `not-added`. Past the caps (8 per plugin, 32 per part of Papote, each per workspace; 256 in all) a begin is `-32002`; an empty label is `-32602`.

## Notifications

A notification is not a patch and never moves a topic's `seq`; nothing is stored or replayed except the bell. The set is the `EventSink` trait in [view.rs](file:crates/papote-core/src/view.rs): `plugin_event`, `notice` (a toast that belongs to no conversation), `turn_ended`, `notification` and its read and settled changes. The hub sends each to the connections watching the workspace, or to every connection, as the entry says ([hub.rs](file:crates/papote-server/src/hub.rs)).

## The bell

An entry is saved before it is sent, unread, then reaches every connection that said `hello`. Code: [notification/](file:crates/papote-core/src/notification/mod.rs), [notifications.rs](file:crates/papote-server/src/notifications.rs) (the `notifications.*` methods), [notifications.rs](file:crates/papote-store-sqlite/src/notifications.rs) (the store).

| Kind | Raised when |
|---|---|
| `notify` | `papote.notify`, or a plugin's notify |
| `needs-you` | A turn suspended on a card that waits |
| `turn-finished` | A turn completed on *Your turn* |
| `plugin-updated` | The auto-update policy applied an update |
| `notice` | Every `notice`; the entry carries what is needed to unlock |

The newest 500 within 30 days are kept (`KEEP_MAX`, `KEEP_DAYS`). A change of read state reaches every connection as `notifications.read`, so the bell is the same in every window. A `needs-you` entry takes a `settled` mark when its card is answered, declined or expired; read state is untouched.
