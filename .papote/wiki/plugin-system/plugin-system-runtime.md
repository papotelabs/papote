# Plugin system › Runtime

A plugin's backend is one process per plugin per workspace, started when something needs it and stopped when nothing does. This page follows it from the folder on disk to a call and back, for a developer who writes a backend or debugs a start. Part of [[Plugin system]]; the host is [lib.rs](file:crates/papote-plugin-host/src/lib.rs).

## Lifecycle

| Step | What happens |
|---|---|
| Found | The catalogue reads `<dir>/<plugin>/plugin.json` of each plugin folder (in development the repository's `plugins/`) and the installed plugins of `<app data>/plugins/<id>/<version>/`; a plugin of a folder given at start (`--plugins-dir`, the dev loop's `plugins/`) shadows an installed one of the same id. Of a saved local folder's plugin and an installed one of the same id, the one loaded is the one a grant was given to: the folder's only when a grant is its and none is the installed one's; else the installed one, and the folder's is then refused, naming the id ([catalog.rs](file:crates/papote-plugin-host/src/catalog.rs)). A copy that runs under no grant of its own is held back ([[Plugin grants#When a change applies]]). A refused manifest stays in the list as failed, with its reason |
| Installed | A package is unpacked into the app data folder, recorded in `installed.json`; the update policy below can replace it |
| Added | A plugin does nothing in a workspace until it is added there. The grant (version, permissions, backend kind) is kept in the person's store, never in the workspace folder, so a cloned repository cannot add or grant anything. Adding also adds the plugins it `requires` ([added.rs](file:crates/papote-core/src/plugin/added.rs)) |
| Started | On the first tool call, handler call or status item on screen. The host spawns it from a copy of its files, with an empty environment but an allow-list plus `PAPOTE_WORKSPACE` and `PAPOTE_PLUGIN`; a wasm plugin runs as `papote-plugin-runner`, a native one as its own argv ([start.rs](file:crates/papote-plugin-host/src/start.rs)). Compiling the component and starting the plugin each show in the status bar's tray ([[Background activities]]) |
| Idle stop | See below |
| Failed | A plugin that cannot start, or exits on its own, is marked failed with its exit and the end of its stderr; the others run on. It stays failed until `plugin.restart` tries again |

A step's tool list starts every idle plugin in parallel under one start timeout and waits only for those whose tool list is unknown; each list is kept across restarts.

States ([view.rs](file:crates/papote-core/src/plugin/view.rs), `PluginState`): `idle` (not started), `starting`, `running`, `failed`, `stopped-idle` and `no-backend`.

## The idle stop

A process is idle while none of these is under way: a call to it (tool, handler, status refresh, `slot.call`), an open view of it in the shell, a program its runner started that has not ended. After the workspace's delay (`pluginIdleMinutes`, 10 minutes by default, never when 0) it is stopped and shown as `stopped-idle`: not a failure, its tool list is still offered and its status values kept, and the next call starts it again. A step's tool list alone does not. `backend.keepAlive: true` exempts it. What a plugin pushes itself (`status.changed`, `view.event`, `background.*`) is not use, so a backend keeps its state in files, not in memory ([lifecycle.rs](file:crates/papote-plugin-host/src/lifecycle.rs)).

## Protocol

JSON-RPC 2.0, one message per line on stdio, with MCP's `initialize`, `tools/list` and `tools/call`; a wasm backend sees the same messages through `rpc.handle` ([plugin.wit](file:crates/papote-plugin-runner/wit/plugin.wit)). Nothing but messages may go to stdout.

```mermaid
sequenceDiagram
  participant C as Core (plugin host)
  participant P as Plugin process
  C->>P: initialize (workspace, folders, settings)
  P-->>C: protocolVersion, serverInfo
  C->>P: notifications/initialized
  C->>P: tools/list
  P-->>C: tools
  C->>P: tools/call (an agent) or a handler (a view, command, search)
  P-->>C: result
  P->>C: status.changed, view.event, notify
```

| From | Message | Meaning |
|---|---|---|
| Core | `initialize` | `_meta` carries `papote/workspace` (slug, name, folder), `papote/folders` (the plugin's own `data` and `cache`) and `papote/settings` |
| Core | `tools/call` | An agent's call; `_meta` carries the workspace, `papote/workingFolder`, `papote/workspaceFolder` and, for a conversation, `papote/conversation` (to show, never to trust). A tool's own failure is a result with `isError` |
| Core | any other method | A handler: a view's `call`, a command, a menu item, a search, a link, a status refresh. Unknown: answer `-32601` |
| Core | `notifications/cancelled` | The tool call was dropped because the person stopped the turn |
| Core | `papote/settings.changed`, `secret.changed`, `slot.changed` | Something the plugin holds changed |
| Core | view event `conversations.changed` | The workspace's conversation list changed; sent to the plugin's open views (not its backend) when its grant holds `capability:conversations.read`, as a `view.event` with `data: null`, at most about once a second ([plugin_conversations_watch.rs](file:crates/papote-server/src/plugin_conversations_watch.rs)) |
| Plugin | `status.changed` `{ id, value }` | A status item's new value |
| Plugin | `view.event` `{ name, data }` | Tells every open view; relayed as the server's `plugin.event`; data up to 64 KiB, nothing stored |
| Plugin | `notify` `{ title, body? }` | A bell entry for the person |
| Plugin | `background.begin` `{ id, label, detail?, estimate?, progress? }`, `background.update` `{ id, label?, detail?, estimate?, progress? }`, `background.end` `{ id }` | Long work shown in the status bar's tray; see below |
| Plugin | `slot.call`, `slot.list`, `secret.read`, `settings.get` | Requests to the core; a slot only by its owner ([[Calls between agents and plugins]]) |
| Plugin | `browser.check` `{ url, thumbnail?, timeoutMs? }` | Whether a URL answers, from a view of the plugin; see below |
| Plugin | `conversation.list` `{ states?, tag?, since?, limit? }` | The workspace's conversations, never their content; see below |
| Plugin | `provider.detect` `{ provider? }` | Has Papote check again the provider whose id is the plugin's own; see below |

Pushes beyond 60 a second are dropped ([push_rate.rs](file:crates/papote-plugin-host/src/push_rate.rs)); `background.begin` and `background.update` have a bucket of their own, and an end is never dropped. Time limits ([host.rs](file:crates/papote-plugin-host/src/host.rs)): `initialize` plus `tools/list` 20 s; a tool call 120 s; a handler call 15 s, which a view's progress reports restart, up to 10 minutes. How a call crosses the parts is in [[Backend › Calls between the parts]]; how a value reaches a plugin without an agent seeing it, in [[Secrets]].

### View relays

A wasm component serves one message at a time, so a view's call waits behind an agent's tool call in flight (a `wait_for` of a minute, a card). A component may list, in its `initialize` answer's `result._meta["papote/relays"]`, view calls that are only one request to the core: `{ method, request, keys?, required?, with? }`. The runner then answers such a call itself, beside the component ([core_relays.rs](file:crates/papote-plugin-runner/src/core_relays.rs)): it sends `request` with the call's `keys` (`required` ones must be there, any other key is refused `-32602`, `_meta` is ignored) plus the fixed `with` values, under the call's own id, so the host resolves the caller and checks the grant and `actsForPerson` exactly as for the component. Bounds: `request` starts with `browser.`, `method` is no protocol method (`initialize`, `ping`, nothing with `/`), at most 64 relays; past 8 relayed calls at once, or for a call with no number id, the call goes to the component as before. A refusal answers `-32002` with the core's message; past the handler's limit, `timeout`. A runner that does not know relays ignores the list and the component answers the calls itself, so it must still handle them. The SDK writes the list from `Plugin::relays` ([[Plugin system › SDK]]); the Browser plugin relays its tab list, closing, activating and duplicating a tab, sharing and Stop sharing, back, forward and reload, the bar's history and status, and the list of agents' pages ([tabs.rs](file:plugins/browser/backend/src/tabs.rs) `relays`), so they act while an agent's browser call runs; a new tab and an address typed in the bar are not relayed, since the component turns the typed text into a URL first.

### Background activities

A backend tells the person of long work (a fetch, an index, a sync) with three notifications, under an `id` of its own (at most 64 bytes) ([plugin.rs](file:crates/papote-core/src/background/plugin.rs), [background.rs](file:crates/papote-plugin-host/src/background.rs)). A begin with an `id` still running replaces it; `estimate` is `{ "remainingMs": n }` or `{ "endAt": <ms since the epoch> }`, `progress` 0 to 1, and `null` in an update clears a field. No permission is needed. Being notifications, nothing is answered: a begin refused (no label, more than 8 of the plugin at once in the workspace) is written to the plugin's log, and an update or end of an `id` not running is dropped. The host fills the source and the workspace from the process the line came from, and ends that process's activities when it stops however it stops (exit, crash, idle stop, reload, removal). A wasm runner that starts its component again sends `background.reset` itself, which ends them too. The tray and the limits are in [[Background activities]].

### Two requests for dashboards

Both are for the panels a plugin lends to the Dashboard ([[Dashboard plugin]]); both are refused `-32001` without their grant, and `-32602` for bad params.

- **`browser.check`** ([check.rs](file:crates/papote-core/src/plugin/browser/check.rs), answered in [requests_browser_check.rs](file:crates/papote-plugin-host/src/requests_browser_check.rs)). Needs `capability:browser` (large). Unlike the other `browser.*` requests it acts on no one's page: the engine opens a throwaway page of no owner, loads the URL, reads what it needs and closes it. It is answered for any view of the plugin, whether or not the view is marked `actsForPerson` and without `browser.person`; an agent's tool call and a request made while serving nothing (a timer of the backend) are refused. The URL must be `http` or `https` and its host `localhost`, `127.0.0.1`, `[::1]` or in the plugin's `allowedHosts` setting; any other host is refused at once, never held and never a card, since a timer must not raise one. `timeoutMs` is 1 to 15 000 (the default and the most), covering the whole call; one check runs at a time for each plugin in a workspace and a second is refused meanwhile. The answer is `{ url, status, elapsedMs, title, problems, thumbnail? }`: where the URL led after redirects, the document's HTTP status or `null`, the time to `load`, the page's title, what the page logged counted, and with `thumbnail: true` a picture at most 320 px a side, in memory only. Types: `BrowserCheckParams.ts`, `BrowserChecked.ts` and `BrowserThumbnail.ts` in `bindings/`.
- **`conversation.list`** ([conversation_list.rs](file:crates/papote-core/src/plugin/conversation_list.rs), answered in [requests_conversation.rs](file:crates/papote-plugin-host/src/requests_conversation.rs)). Needs `capability:conversations.read` (small), read from the grant at each request; a refusal is logged in Activity, an answer is not. Available to a wasm and a native backend, from any message. `states` (`your-turn`, `working`, `needs-you`, which also keeps the `interrupted` ones, `interrupted`, `done`, `ended`), `tag`, `since` (milliseconds since the epoch) and `limit` (1 to 200, 50 by default) are all optional. It answers `{ conversations, total, caps }` for the plugin's own workspace, last active first. A row holds the header's facts (id, title, state, tags, agent, dates, cost in millionths of a dollar), the turn in progress's counters and, with `since`, the cost of each turn started since; never a message, a prompt, a tool's input or output, or a card's content. After the list changes, every open view of the plugin hears `conversations.changed` and lists again rather than polls.

### Its provider checked again

**Built 2027-01-02.** `provider.detect` ([provider_detect.rs](file:crates/papote-core/src/plugin/provider_detect.rs), answered in [requests_provider.rs](file:crates/papote-plugin-host/src/requests_provider.rs)) is for a plugin whose id is a provider's, such as a local model server's, after it downloaded or deleted a model: Papote checks that provider again, alone, as **Detect** does for it, and every window's model lists follow ([[Providers and models#Following a change]]).

- **Gate.** Needs `capability:provider.detect` (small), read from the grant at each request. The host checks the grant first, then the params, then that the plugin's id is a provider Papote runs; only then is the server asked.
- **Params.** `{ "provider"?: string }`, other keys ignored (a native backend's `serving` among them). `provider`, when given, must be the plugin's own id: a plugin `x` only ever has provider `x` checked.
- **Answer.** `{ provider, pending }` (`ProviderDetected.ts` in `bindings/`): `pending: false` when the check this request started ran and was applied, `true` when its check is still to come (spacing and merging in [[Providers and models#Following a change]]). Never a key, a path or the list.
- **Refusals.** `-32001` without the grant, for a plugin whose id is no provider Papote runs, for another provider's id, or when the check could not be applied; `-32602` for bad params.
- **Where.** From any message of a wasm or a native backend (a view's call, a timer's tick). A wasm backend sends it through the WIT interface `papote:plugin/provider` (`detect`) of [plugin.wit](file:crates/papote-plugin-runner/wit/plugin.wit), in Rust `papote_plugin_sdk::provider::detect()` ([provider.rs](file:crates/papote-plugin-sdk/src/provider.rs)); a native backend on its channel, by the same rules. The host answers it for a runner in `runner_requests` ([start.rs](file:crates/papote-plugin-host/src/start.rs)) and for a native backend in `native_requests` ([requests.rs](file:crates/papote-plugin-host/src/requests.rs)).

## Reload and updates

- **Reload** (`plugin.reload`) reads a local-folder plugin's `plugin.json` again in every workspace that has it: the process is killed and, if it was running, started again from a fresh copy; every window reloads its open views (`plugin.reloaded`). It never widens a grant: what the new manifest asks beyond the grant is listed, and the plugin runs under the recorded grant until the person confirms ([reload.rs](file:crates/papote-core/src/plugin/reload.rs), [[Plugin grants]]). A backend the plugin did not have when it was added never starts under that grant: the plugin is listed as failed until the person removes it and adds it again.
- **New permissions at start.** A `plugin.json` changed while Papote was closed (the dev loop's `plugins/`, a local folder rebuilt) is read at start with no Reload, and the plugin runs under its recorded grant; nothing is granted by a start. `plugin.ungranted` `{ workspace? }`, which a window calls when it connects, lists per plugin and workspace what the manifest asks beyond the grant, in the shape of `plugin.reload`'s answer (`heldBack` always empty: a held-back plugin shows failed instead); it is read only ([gateway_new_asks.rs](file:crates/papote-core/src/plugin/gateway_new_asks.rs), [plugin_reload_methods.rs](file:crates/papote-server/src/plugin_reload_methods.rs)). The window shows the existing new-permissions dialog: confirming calls `plugin.grantNew`, **Not now** calls `plugin.dismissNew` `{ workspace, plugin, permissions }`, which records the items still new as dismissed and grants nothing ([[Plugin grants#Dismissed items]]).
- **`plugin.grantNew`** `{ workspace, plugin, permissions, declined? }` grants what a Reload, an update or `plugin.ungranted` listed, only while it is still exactly what is new, else `-32002` `changed`; `declined` items are dismissed. It never accepts files: for an installed copy whose backend files are not the ones the grant records (changed on disk outside an update, a Reload or an Undo), the grant's version and digest stay as they were and the plugin still does not start ([gateway_component.rs](file:crates/papote-core/src/plugin/gateway_component.rs), `record_confirmed_files`).
- **Updates** are offered per installed plugin from its own source: the highest version above the active one whose `papote` range accepts this Papote, never a yanked or lower one (`plugin.updates`, [updates.rs](file:crates/papote-core/src/plugin/updates.rs)). An install, an update or an **Undo** is refused with the problem `local-copy` while a local folder's copy holds the plugin's id, at the plan and again at the install; the one exception is an update, reinstall or **Undo** of an installed plugin that a folder given at start shadows ([install_local_copy.rs](file:crates/papote-server/src/install_local_copy.rs)).
- **The update policy** (**Patch and security only**, **All compatible**, **Ask**, **Never**) applies an offer by itself only when its plan has no problem, no conflict, no added permission and no added power, and no turn is running in a workspace that has the plugin. Anything else stays an offer; an applied one can be undone with `plugin.undoInstall` ([auto_update.rs](file:crates/papote-core/src/plugin/auto_update.rs)).
