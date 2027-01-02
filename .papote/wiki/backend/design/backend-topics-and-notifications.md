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

Ids are prefixed ULIDs (`c_` conversation, `m_` message, `r_` run or turn, `k_` card, `bg_` background activity). Conversation states are `your-turn`, `working`, `needs-you`, `interrupted`, `done` and `ended` ([conversation.rs](file:crates/papote-core/src/conversation.rs)). `interrupted` is a turn a restart or a crash cut off: it is counted and filtered with `needs-you`, and resumed from its card or with `conversation.resume`. A header may also carry `waitingForPlaceSince`, the time its start began to wait for a process slot (`claudeMaxProcesses`), while it waits; the state stays `working`. The engine keeps it in memory and puts it only on what it publishes and on snapshots: it is never saved, `updatedAt` does not change with it, and a restart leaves none ([place_wait.rs](file:crates/papote-core/src/engine/place_wait.rs), [slot_wait.rs](file:crates/papote-core/src/slot_wait.rs)). Times are `Timestamp`, milliseconds since the Unix epoch, set by the core's clock.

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

A notification is not a patch and never moves a topic's `seq`; nothing is stored or replayed except the bell. The set is the `EventSink` trait in [view.rs](file:crates/papote-core/src/view.rs): `plugin_event`, `notice` (a toast that belongs to no conversation), `turn_ended`, `notification` and its read, settled and dismissed changes. The hub sends each to the connections watching the workspace, or to every connection, as the entry says ([hub.rs](file:crates/papote-server/src/hub.rs)).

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

**Removing entries.** The method `notifications.dismiss` deletes entries from the store for good, read or not, so they are gone from every window and after a restart ([dismissed.rs](file:crates/papote-core/src/notification/dismissed.rs)). Unlike a read, it leaves nothing behind: a card that settles afterwards finds no entry to mark.

| | Shape |
|---|---|
| Params (`NotificationsDismissParams`) | Exactly one of `ids` (these entries; one no longer kept, pruned, purged or dismissed already, is passed over), `conversation` (every entry of that conversation, in any workspace) or `through` (every entry with that id or older; ids sort by time, and that entry need not be kept any more). `through` may be narrowed by `workspace` (that workspace's entries) or `outsideWorkspaces: true` (those outside any workspace), never both. None or several of the three, both narrowings, or a narrowing without `through` is `-32602` |
| Result (`NotificationsDismissedParams`) | `{ ids, unread, needsYou }`: the ids removed, oldest first (empty when none was), and the counts left, of every workspace and outside any |
| Notification `notifications.dismissed` | The same object, sent to every connection that said `hello` once the rows are deleted, only when `ids` is not empty |

The store removes them in one transaction (`dismiss_notifications` in [store.rs](file:crates/papote-core/src/notification/store.rs)); `Notifications::dismiss` in [service.rs](file:crates/papote-core/src/notification/service.rs) reads the counts after it and tells the sink. Clearing the bell names the newest entry the person saw (`through`) rather than "all", for two reasons: a call that names nothing can never clear the bell, and an entry raised after the person looked is newer, so it stays. The client calls it when the person opens an entry or presses its x, for a whole conversation once it is on screen, and with `through` for Delete all ([[Notifications and the bell#Removing entries]]).

## Web Push

A remote backend also pushes new bell entries to the browsers that asked, so a phone with Papote closed or locked hears of them. When push is on, the VAPID key, the SSRF rules and how long a subscription lives are in [[Remote backend#Web Push]]. Every entry passes the bell's sink, `PushTap` ([tap.rs](file:crates/papote-server/src/push/tap.rs)), whichever kind raised it: the hub hears of it first, then it is offered to the push sender and never waited on. A `notifications.read`, `notifications.settled` or `notifications.dismissed` tells the sender not to push those entries if it has not yet. Checked against the code on 2026-12-28.

**Methods** ([methods.rs](file:crates/papote-server/src/push/methods.rs); types in [wire.rs](file:crates/papote-server/src/push/wire.rs), generated into `bindings/`). Each waits up to 10 s for push to finish starting.

| Method | Params | Answer |
|---|---|---|
| `push.status` | `{}` | `{ available, reason?, publicKey? }`: the VAPID public key (base64url) when available |
| `push.subscribe` | `endpoint`, `p256dh` (65 bytes, a P-256 point), `auth` (16 bytes), both base64url; `prefs`; `previous?` (the id this browser had) | `{ id }`, a new `ps_` id each time; the same endpoint replaces its row, `previous` is removed |
| `push.updatePrefs` | `id`, `prefs` | `{ known }`: `false`, the shell subscribes again |
| `push.unsubscribe` | `id` | `{ removed }` |
| `push.test` | `id` | `{ outcome }`: `delivered`, `gone`, `refused`, `unreachable` or `too-soon` (one test per subscription per 10 s) |
| `push.front` | `id`, `front` | `{}` |

`prefs` (`PushPrefs`, [push/mod.rs](file:crates/papote-core/src/push/mod.rs)) is `{ kinds, showText, workspaces, dndUntil, nightly, timeZone }`: the kinds whose System switch is on, Show the text, each workspace's level (`needs-me` or `bell-only`, at most 256), Do not disturb until a time, the nightly hours and the browser's IANA time zone. A kind listed twice, a `dndUntil` before 1970 or a zone the server does not know is `-32602`. Errors: `-32002` with `data.reason` when push is unavailable (every method but `push.status`, which says it in its answer: `not-remote`, `no-https-origin`, `secret-store-locked`, `secret-store-unavailable`, `store-unavailable`), or `session-ended` when the session signed out during a subscribe; `-32602` with `data.reason` `unknown-push-service` (and `data.host`), `bad-endpoint` or `bad-keys`.

**The payload** (`PushPayload`, version `v: 1`, [payload.rs](file:crates/papote-server/src/push/payload.rs)) is JSON, encrypted for the browser alone and padded to 512, 1024, 2048 or 3072 bytes, so its length says little: `id`, `kind`, `workspace`, `workspaceName` (64 characters), `conversation`, and with Show the text on `title` and `body` (each cut to 140 characters on one line) and `link` (a `notify`'s button link, only for a `notify` of a workspace about no conversation, at most 512 bytes). **With Show the text off, `title`, `body` and `link` are not in the bytes at all**; the workspace, its name, the kind and the ids still are. What does not fit the largest size is left out, link first, then body, title and workspace name. A test push is `{"v":1,"test":true}`. The service worker makes the words and the place from it with the shell's own `desktopText` and `entryHref`, never the server.

**The front device.** A device with Papote in front shows the entry itself, so it is not pushed to. The shell sends `push.front` `true` when Papote comes in front and again every 30 s while it stays ([pushFront.ts](file:shell/src/state/pushFront.ts)); the server holds it as a lease per connection that lapses after 75 s (`FRONT_LEASE`, a phone can freeze with its socket half open), and ends it on `front: false` or when the connection closes ([devices.rs](file:crates/papote-server/src/push/devices.rs)). Only that subscription is held back.

**The rules** ([rules.rs](file:crates/papote-server/src/push/rules.rs)) mirror the System outcome (`desktop`) of `reactionTo` in [notificationRules.ts](file:shell/src/state/notificationRules.ts) for a device not in front: nothing for an entry already read; a `bell-only` workspace stops everything, `needs-me` lets only `needs-you` through; the kind must be in `kinds`; Do not disturb stops it, `needs-you` included (as for a system notification, "Let needs you through" lets only the toast and the sound through), until `dndUntil` or from 22:00 to 08:00 in the browser's time zone when `nightly`.

**The sender** ([sender.rs](file:crates/papote-server/src/push/sender.rs)) runs in the background:

- A bounded queue of 256 entries; when it is full an alert is dropped with one throttled log line, and the bell entry is untouched.
- At most 8 pushes on their way at once. Each try is a `POST` with `TTL` 6 h, `Urgency: high` for `needs-you` (else `normal`), a VAPID JWT valid just under 12 h; 10 s to connect, 20 s for a whole try, the signing key's read included.
- Before every try, retries included, it checks again that the subscription is still kept, the entry neither read nor settled, the device not in front, and its preferences still letting it through; and the endpoint passes the rules again.
- 2xx is delivered (its `last_used` noted). 404 or 410: gone, and the row is removed only while it still has the endpoint that was sent to, so a resubscribe meanwhile survives. 429 waits its `Retry-After` in seconds, at most 60 s. 5xx or no answer waits 2 s, then 4 s. Three tries in all, then given up (the row is kept). Any other answer, a redirect included, is a refusal.
- A store that cannot be read sends nothing and removes nothing. Log lines name the push service's host and the subscription's id, never the endpoint.

The server stops the sender and the pushes on their way at shutdown.
