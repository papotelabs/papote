# Backend › Topics and notifications

State reaches the client as topics (snapshot, then patches); events that are not state are notifications. Part of [[Backend design]]; the wire rules are in [[Backend › Transport]].

## Topics

`Topic` in [view.rs](file:crates/papote-core/src/view.rs) is the list; a topic is an entity path.

| Topic | Holds |
|---|---|
| `workspaces` | Every workspace, with its plugins |
| `conversations` | The header of every conversation, of every workspace and outside any |
| `workspace/<slug>` | A workspace's settings and its conversations' headers |
| `workspace/<slug>/plugins` | Its plugins: state, status, contributions |
| `workspace/<slug>/activity` | The live window of the plugins' Activity log |
| `workspace/<slug>/agents` | Its agents, loaded or not |
| `conversation/<id>` | A conversation's header, messages, cards and turns |
| `secrets`, `mcpLinks` | Instance-wide: the secret store's state (names, never values); the MCP links |

Ids are prefixed ULIDs (`c_` conversation, `m_` message, `r_` run or turn, `k_` card). Conversation states are `your-turn`, `working`, `needs-you`, `done` and `ended` ([conversation.rs](file:crates/papote-core/src/conversation.rs)). Times are `Timestamp`, milliseconds since the Unix epoch, set by the core's clock.

The Activity topic's array is in slot order, not time order. The log is written to SQLite in batches every 500 ms ([activity_writer.rs](file:crates/papote-server/src/activity_writer.rs)); the core's queue holds at most 10,000 entries ([activity_log.rs](file:crates/papote-core/src/plugin/activity_log.rs)).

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
