# Plugin runtime

How a plugin's code runs: the host, the processes, the protocol, the timeouts, the views, the idle stop, dev copies, Reload and the plugins added per workspace. What a plugin is made of: [[Plugin manifest]] and [[Plugin anatomy]]. The isolation layers: [[Plugin isolation]]. The runner's sandbox in full: [[Plugin sandbox]].

A plugin's backend is a WebAssembly component run by the Papote runner (`backend.kind: "wasm"`, the default), or, in a power plugin only, a native program run as the person (`backend.kind: "native"`). The host starts a `wasm` plugin through the runner (`crates/papote-plugin-host/src/start.rs`); the runner enforces the grant: pre-opens, limits, the check of the component's answers, the network allowlist, programs and secrets. A native backend is its own program, with no broker and only advisory proxy variables.

```mermaid
flowchart LR
    V["View<br/>(Web Worker)"] -->|messages| S[App shell]
    S -->|handler calls| C[Core]
    C -->|"start with the grant;<br/>JSON-RPC over stdio"| R["Runner<br/>(WASI host)"]
    R <-->|"only what the host gives"| B["Plugin backend<br/>(WebAssembly component)"]
    R -->|granted programs| G[Programs]
    R -->|"checked network"| N[Network]
    G -->|"HTTPS_PROXY + credential"| P[Core proxy]
    P --> N
    classDef shell fill:#6496f026,stroke:#6496f0
    classDef slot fill:#f0b43c26,stroke:#f0b43c
    classDef core fill:#5abe7826,stroke:#5abe78
    classDef plugin fill:#c86ec826,stroke:#c86ec8
    class V slot
    class S shell
    class C,P,R core
    class B,G plugin
```

The runner is trusted Papote code (green). Code: `crates/papote-plugin-host/`, `crates/papote-core/src/plugin/`, `crates/papote-plugin-runner/`.

## Everything goes through the core backend
No direct calls, shared state or messages between the frontend and a plugin, or between plugins. The core checks permissions and dependencies, logs calls for Activity, and handles a missing or disabled plugin.

```mermaid
flowchart LR
    V[Plugin A view] --> C[Core backend]
    C --> A[Plugin A backend]
    C --> B[Plugin B backend]
    classDef slot fill:#f0b43c26,stroke:#f0b43c
    classDef core fill:#5abe7826,stroke:#5abe78
    classDef plugin fill:#c86ec826,stroke:#c86ec8
    class V slot
    class C core
    class A,B plugin
```
A plugin works the moment it is added (no restart). The person's side of it: [[Plugin anatomy]], [[Updates and distribution#Plugin updates]].

## Backend half: one process per plugin
- Tools, agents, commands, link handlers, services and migrations run in the plugin's backend, talking only to the core.
- One runner per plugin per workspace. It gives the component the files, hosts, programs and secrets granted and nothing else ([[Plugin sandbox#Host interfaces]]). A native backend is a power plugin only ([[Plugin sandbox#Power plugins]]).
- Any language with a WebAssembly component target ([[Plugin SDK]]). No threads. The runner has no default runtime: a native plugin is any program that speaks the protocol.
- A crash or loop stays in the plugin: the core marks it failed and the rest runs on. A loop inside a component ends the call and the runner stays up (epoch interruption, [[Plugin sandbox#Limits]]).
- Permissions are enforced by the core (every call), the runner (every file, host, program and secret, each use reported), and the work box as outer wall when hosted ([[Deployment]]).
- Declared secrets reach the plugin as `secret:` references the host resolves, or by `papote:secrets.read`; a native backend gets them from the core at call time ([[Secrets]]).

## Protocol
JSON-RPC 2.0, one message per line on stdio; agent tools use MCP (`initialize`, `notifications/initialized`, `tools/list` paged, `tools/call`) on the same channel ([[Agent protocol#Tools in MCP]]). Tools reach the model as `<plugin>__<tool>`. Handlers a view or a status item names are plain methods on the same channel (`initialize` and `ping` are refused as handler names).

With the runner the channel between core and runner is the same one. Inside, the component exports one function that takes and returns a JSON-RPC message and imports one that sends a notification; the runner relays both and checks each answer ([[Plugin sandbox#The protocol inside the component]]).

| Direction | Message | Kind | What |
|---|---|---|---|
| core → plugin | `_meta["papote/settings"]` on `initialize` | params | the resolved settings ([[Plugin manifest#8. Settings]]) |
| core → plugin | `papote/settings.changed` | notification | changed keys and all settings |
| core → plugin | `slot.changed` `{ slot }` | notification | the list of a view slot it owns may have changed |
| core → plugin | `notifications/cancelled` `{ requestId, reason }` | notification | the person stopped a turn during a tool call. Best effort: the plugin may ignore it, the process is not killed ([[Backend design#Stopping a turn]]) |
| runner → component | `papote/timer` `{ id }` | notification | a timer tick (below) |
| plugin → core | `status.changed` `{ id, value }` | notification | a status item's new value; rate-limited (below the table) |
| plugin → core | `view.event` `{ name, data }` | notification | tells running views something changed; rate-limited (below the table) |
| plugin → core | `linksChanged` | notification | links to resolve again (`papote-core/src/plugin/links_changed.rs`); rate-limited (below the table) |
| runner → core | `activity` | notification | each network or program use and refusal; the host fills in plugin and workspace |
| plugin → core | `settings.get` | request | the settings again, for a restarted component |
| plugin → core | `slot.call` | request | call the contributors of a slot the plugin owns |
| plugin → core | `slot.list` | request | list the contributions to a view slot the plugin owns |
| plugin → core | `processes.owners` | request | native (power) plugin's backend only; no params, answers who owns each process Papote started ([[Plugin sandbox#Power plugins]]). A runner is answered `-32601` |
| plugin → core | `secret.read` | request | wasm plugin's runner only ([[Plugin sandbox#Host interfaces]]) |
| plugin → core | `claude.status` | request | wasm plugin's runner only, ungated ([[Claude plugin]]) |
| plugin → core | `browser.*` (`status`, `open`, `read`, `logs`, `wait_for`, `resize`, `click`, `type`, `press`, `wheel`, `screenshot`, `audit`, `history`, `navigate`, `pages`) | request | wasm plugin's runner only, through the `browser` import; refused unless the grant holds `permissions.host: ["browser"]`, checked by the host at each request; the page acted on is the caller's ([[Browser plugin]]). The runner adds the id of the message it serves, so the host knows the caller: an agent's tool call, or the person's view (`actsForPerson`, with `browser.person`) |
| plugin → core | `terminal.*` (`list_profiles`, `list_sessions`, `create`, `close`, `write`, `read`, `resize`, `share`, `hold`, `release`) | request | the same way, through the `terminal` import: refused unless the grant holds `permissions.host: ["terminal"]`, checked per request; a person-acting view also needs `terminal.person` (**built 2026-12-04**). `share`, `hold` and `release` are the person's only ([[Terminal plugin#Built: the terminal requests]]) |

| plugin → core | `run.*` (`start`, `stop`, `list`, `read`, `forget`) | request | wasm plugin's runner only, through the `run` import: refused unless the grant holds `permissions.host: ["run"]`, checked per request; a person-acting view also needs `run.person`. The runs live in the core. A refusal carries a reason code in `error.data.reason` ([[Plugin runtime#Calls that act for the person]]) |
| runner → core | `grant.ask` | request | wasm plugin's runner only: an access the grant does not list, asked of the turn's approval level while the call waits ([[Plugin sandbox#Refusals and the card]]) |

The core answers any other request `-32601`, a wasm plugin's runner included: it answers `secret.read`, `settings.get`, `slot.call`, `slot.list`, `claude.status`, `browser.*`, `terminal.*`, `run.*` and `grant.ask`, and a method of those families it does not know (`run.nothing`) is `-32601` too. A native backend is answered only `settings.get`, `slot.call`, `slot.list` and `processes.owners` (`crates/papote-plugin-host/src/requests.rs`).

**At most 64 requests of one plugin process are being answered at once.** A request past that is answered `-32001` at once, so a plugin cannot make the host start tasks without bound (`MAX_REQUESTS_IN_FLIGHT` in `client_read.rs`). A wasm component is served one message at a time by its runner, so only a native plugin or a runner fault comes near it. The tasks end with the process's reader, which the host aborts when it kills the process.

The three notifications that reach every watcher of the workspace, `status.changed`, `view.event` and `linksChanged`, are rate-limited per kind, plugin and workspace: **60 a second** sustained, bursts of **120**; the excess is dropped and logged once per burst (`crates/papote-plugin-host/src/push_rate.rs`, checked in `status.rs`). A streaming view batches its output well under it (the SDK's `logAppender` sends at most 20 a second); the limit only keeps a looping plugin from flooding the workspace.

- **`view.event`**: `name` is a bare identifier and `data` any JSON, at most **64 KiB**; a bad one is dropped and logged, and so is one over the rate limit above (60 a second, bursts of 120). The core relays it as the server notification `plugin.event` to the connections watching the workspace ([[Backend design#The methods]]); the shell delivers it to every running view of that plugin in that workspace and to no other plugin's ([[Remote rendering#Message kinds]]). Nothing is stored: a view that starts later asks with `call`. Code: `crates/papote-plugin-host/src/status.rs`, `crates/papote-core/src/plugin/event.rs`.
- **Other notifications:** `notifications/message` is echoed to the server's stderr; others are ignored.
- **One message at a time.** The runner hands the component one message at a time, in order (`crates/papote-plugin-runner/src/main.rs`), and a component is single-threaded. A tool call, a handler call, a watcher event and a `slot.call` answer queue behind each other, and the 15 s handler timeout counts from the request. Plugin authors slice long work (a cursor, a few hundred milliseconds a call, [[Code editor widget#Huge files: a window]]).

### Calls that act for the person
A plugin's code never says whose request it is making; the host knows it from the message the plugin is serving.
- **A handler call from a view marked `actsForPerson`** ([[Plugin manifest#Views that act for the person]]) carries `params._meta["papote/actsForPerson"]: true`, put there by the host only. Every `papote/…` key a view wrote into the `_meta` of its `args` is removed first, so a view cannot forge it; a call from another view carries none ([[Agent protocol#Context on every tool call]]).
- **A `run.*` refusal carries `error.data.reason`**, a stable code a plugin branches on instead of the English message (`Refusal` in `requests.rs`, the codes in `requests_run_reason.rs`):

| Reason | The request was refused because |
|---|---|
| `not-granted` | the grant lacks `run` |
| `no-runs` | this Papote holds no tables of runs |
| `no-caller` | no agent's tool call or person's view is being served (a timer's start or stop, a slot call) |
| `not-for-person` | the view served is not marked `actsForPerson`, or the call names no view |
| `not-granted-person` | the view acts for the person but the grant lacks `run.person` |
| `held` | the approval mode holds an agent's start until the person answers |
| `no-call` | an agent's request came outside its tool call, where nobody can be asked |
| `no-folder` | `run.start` in a workspace with no folder |
| `agents-off` | an agent's `run.start` while the person turned `agentsMayStart` off |
| `removed` | the plugin was removed from the workspace while the run started |

  What `papote-runs` could not do keeps its own codes: `limit`, `already-running`, `starting`, `unknown-run`, `live`, else `failed`. A timer's tick is answered for `run.list`, `run.read` and `run.forget` only, which act for no one.
- **Open point: the plugin does not receive the code yet.** The host writes `data.reason` on the error, but the runner reduces the core's error to its `message` (`settle` in `core.rs`) and the WIT `run.request` returns `result<string, string>`, so a plugin gets the sentence only. Passing the code needs a change to the WIT, the runner and the SDK; options are an added import function that returns the message and an optional reason (a component built against 0.1.0 still links), a changed error type (it breaks built components), or the runner encoding the error as JSON (it changes the string for every plugin). Until then `plugins/runner/backend/src/pump.rs` recognises the `no-caller` refusal by its words.

## Process lifecycle
- **One process per plugin per workspace**, started on demand (a tool call, a handler call, a status item on screen) through `papote-process`. With the runner, the process is the runner; for a native backend it is the power plugin's own program ([[Plugin sandbox#The runner]]).
- **Plugins start in parallel, and a step never waits in series.** Before each model call, `tools()` (`crates/papote-plugin-host/src/api.rs`) starts every idle plugin backend in a task of its own and waits, under one 20 s start timeout for all, only for those whose tool list is not known yet. A plugin's tool list is cached in the host once read and kept across restarts for the server's life, so a step offers the tools of plugins that are running or whose list is known. A plugin still starting is offered on the next step. A failed plugin offers nothing until `plugin.restart`. `warm()` starts, in parallel, the plugins that have a status handler when the workspace opens.
- **The workspace folder is optional.** `${workspace}` resolves to it; a `wasm` plugin whose grant names `${workspace}` in a workspace without a folder does not start and says to set the folder ([[Plugin sandbox#The workspace folder and the data folders]]).
- **`${data}` and `${cache}`** are per workspace and plugin: `<app data>/plugin-data/<workspace>/<plugin id>/` and `<app data>/plugin-cache/<workspace>/<plugin id>/`. Plugins in different workspaces never share state. They are not part of the dev copies.
- **One supervision crate, `papote-process`**, built on `process-wrap` (Job objects on Windows, process groups on Unix). It gives timeouts, output caps and tree kill. Every spawn goes through it; CI bans raw `std::process::Command` and `tokio::process::Command` elsewhere ([[Backend design#Crates]]).
- **Environment.** A native backend starts with an empty environment plus an allow-list (`crates/papote-plugin-host/src/native_env.rs`, `environment()` in `start.rs`): on Windows `SystemRoot`, `SystemDrive`, `windir`, `TEMP`, `TMP`, `PATH`, `PATHEXT`, `COMSPEC`; on Unix `PATH`, `HOME`, `TMPDIR`, `LANG`, `LC_*`; plus every `PAPOTE_*` variable by prefix. The host sets `PAPOTE_WORKSPACE`, `PAPOTE_PLUGIN` and, for a native backend, the proxy variables. `USERPROFILE`, `APPDATA` and `LOCALAPPDATA` are not kept. The runner process gets the same list and builds its own clean environment for its component and programs.
- **A bare program in `backend.run`** (`node`) must be declared in `permissions.programs.always`; a native backend finds it on `PATH` at spawn, not from a recorded path. Only a `native` backend has a `run`; a `wasm` backend names a `component`, and `run` without `"kind": "native"` is refused ([[Plugin manifest#3. Backend and views]]).
- **Timeouts:** 20 s to start (`initialize` and `tools/list`), 120 s per tool call, 15 s per handler call. A late or off-protocol answer is error `-32005` (`timeout` or `protocol`). **Stop** cuts the 120 s tool call short: the engine drops it and the host sends `notifications/cancelled`.
- **stderr** is kept capped (last 64 KiB, for the failure message); its first 200 lines are echoed to the server's own stderr. Each line is read through 64 KiB at most: a longer one is cut there and marked `[cut: longer than the line limit]`, and the rest of it is skipped to its newline, so a plugin writing without newlines cannot grow the server's memory. In the echo, control characters are escaped (`\r`, `\u{1b}`; tabs kept), so a plugin cannot move the cursor or recolour the server's console (`crates/papote-plugin-host/src/stderr.rs`).
- **Failure:** a plugin that cannot start or exits stays `failed` until `plugin.restart` (the shell's **Reload**); the others run on. There is no automatic restart.
- **Status items:** the core calls the item's `handler` with `{ workspace, id }` and gets a `StatusValue` (`text` cut to 80 characters, `tooltip` cut to 500, `link` dropped when over 2,048 bytes and drawn as plain text, `icon` a Lucide name or the path of the plugin's own `.svg` of at most 256 bytes, else the value is refused, `tone`; a control character (a tooltip's line breaks and tabs excepted) or a bidi control character in `text`, `tooltip` or `link` refuses the value too: `StatusValue::from_plugin` in `crates/papote-core/src/plugin/view.rs`). The plugin pushes a new value with `status.changed`. Both are published on `workspace/<slug>/plugins`; `plugin.refreshStatus` asks again. A `link` is an in-app route: `/` followed by a character other than `/` or `\`, no control character; anything else is drawn without a link (`shell/src/state/statusLink.ts`, [[URL format#Status item links]]).
- **Plugin cards:** a tool result's `_meta["papote/card"]` `{ kind, data, fallback }` becomes a card record whose body is a plugin variant with `status: null`. `data` at most **256 KiB**, `fallback` required (cut at 1,000 characters); a malformed card is dropped and the result kept ([[Plugin manifest#Cards: a tool result names one]]).
- **Views:** `plugin.view` hands the shell a module the manifest names, never another file, at most 2 MiB.

### The runner and its compile
A `wasm` plugin is started as `papote-plugin-runner`, found beside the server's executable (a clear error names the path when missing), with the start configuration as the first stdin line ([[Plugin sandbox#The runner]]). The component is compiled at add time (`crates/papote-plugin-host/src/compile.rs`): the host runs `papote-plugin-runner --compile <component> <cache>` in the background when a `wasm` plugin is added and when the server loads the added plugins. There is one compile per plugin, shared by all workspaces and reused until the component file's size or modification time changes. A start waits for a compile under way (or starts one) before it spawns the runner, so the 20 s start timeout does not cover a compile. A compile failure is the start error of that plugin and is tried again at the next start; a compile stops after 10 minutes.

### Finding plugins
The catalogue reads each plugin's `plugin.json`; a refused manifest stays in the list as `failed`, with its reason. Where plugins come from, local folders and installed versions: [[Updates and distribution#Installed plugins]] and [[Updates and distribution#Local folders]]. A plugin found does nothing in a workspace until it is added there (below).

The key of a refused manifest is `folder:<name>` (`Entry::key()` in `crates/papote-plugin-host/src/catalog.rs`, `refused_key` in `crates/papote-core/src/plugin/names.rs`). A plugin id is only lowercase letters, digits, `-` and `_` ([[Plugin manifest#2. Identity and compatibility]]), so a key with a `:` never equals one: a broken folder and a valid plugin of the same name do not share a key. The shell reads the keys of the `workspace/<slug>/plugins` topic as opaque strings and shows the folder name for a `folder:` key.

### Dev copies
Code: `crates/papote-plugin-host/src/devcopy.rs`. A plugin is never run from its own folder, so on Windows a rebuild never hits a file the running plugin holds.
- **When:** at every start and Reload, for every plugin, installed ones included (their read-only mark is cleared on the copy).
- **Where:** `<app data>/plugin-dev/<plugin id>/<pid>-<n>/`, `<pid>` being the server's process.
- **What is copied:** `plugin.json`; a `wasm` backend's component (its compiled code is cached by content, so a copy costs no compile); a native backend's program file and each argument naming a file of the plugin; the views, which the shell is then served from the copy.
- **Removed** when its process's output ends; leftovers of a crashed server are swept when a host starts.
- **Limit:** a native backend that loads more of its folder at run time (`node_modules`) will not find it in the copy.

## The idle stop
Code: `crates/papote-plugin-host/src/lifecycle.rs`, `crates/papote-core/src/conversation.rs` (`WorkspaceSettings`), `engine/settings.rs`.
- **The setting:** `WorkspaceSettings.pluginIdleMinutes`, default **10**, from 0 to 1440; **0 means never**. Changed with `settings.set` ([[Backend design#The methods]]); out of range is `-32602`.
- **The rule.** A plugin is idle while none of these is under way: a call to it (a tool call, a handler call, a status refresh, or a `slot.call` contributor call, counted from before its process starts); an open view of it in the shell; a program its runner started that has not ended. Idle time counts from when the last ended, or from the start. Messages the plugin pushes itself (`status.changed`, `view.event`) and its timers' ticks do not count.
- **`keepAlive`:** a plugin whose manifest says `backend.keepAlive: true` ([[Plugin manifest#3. Backend and views]]) is never stopped, nor, with a runner, its programs. `PluginView.keepAlive` carries it to the shell.
- **The state:** `PluginState` `stopped-idle`, distinct from `failed`. The plugin keeps its tool list and still offers it; a tool call, a handler call or a status refresh restarts it (a step's tool list does not by itself). Its status items keep their last value on the Rust side, and the shell dims them with a "not running" hint (`ui/plugins/StatusItems.tsx`).
- **Views:** `plugin.viewOpened` and `plugin.viewClosed` `{ workspace, plugin }` are held per connection. Views are released as soon as the WebSocket closes, and again after the in-flight requests finish (`crates/papote-server/src/connection.rs`; test `tests/view_release_ws.rs`). The two methods go through a lane of their own, one task per connection that answers them in the order sent, as `sub` and `unsub` do, so a close sent right after its open is never lost (test `a_close_sent_right_after_its_open_is_never_lost`).
- **Which views count:** tabs, panes and viewers; a view slot lent by a plugin and on screen (a Dashboard panel, [[Dashboard plugin]]). Status items and cards do not: they are always on screen and would keep every plugin running. A plugin's `requires` and its `slot.call` contributions are not use either.
- **Shell:** Settings › This workspace has the idle field (minutes, 0 = Never; `ui/settings/IdleStop.tsx`); the plugin list shows each plugin's state and a "keeps running" badge for `keepAlive`; the plugin settings page has a process line (`ProcessLine.tsx`). The shell counts views (`state/openViews.ts`, `viewsOpen.ts`): `plugin.viewOpened` when a plugin's first view mounts in a workspace, `plugin.viewClosed` when its last goes; after a reconnect every plugin still showing a view is opened again.

## Timers
A wasm backend runs only inside a call, so it cannot push on its own clock. A timer the runner holds makes its ticks one more message to the component. Code: `crates/papote-plugin-runner/src/timers.rs`, `serve.rs`, the WIT interface `papote:plugin/timers` (`wit/plugin.wit`); the SDK's `Outbox::every`, `Outbox::stop_timer` and `Plugin::timer` ([[Plugin SDK#The Rust crate: papote-plugin-sdk]]).

- **The import:** `timers.set(id, every-ms) -> result<_, string>` starts or changes a repeating timer, the first tick `every-ms` from now; `timers.clear(id)` stops it. Refused: an `id` that breaks the handler-name rule (a letter, then letters, digits, `_` or `.`; at most 64), a period under **50 ms**, a **17th** timer.
- **A tick** is the notification `papote/timer` `{ id }`, handed to `rpc.handle` by the runner's loop, never sent by the core. What the component pushes while handling it (`view.event`, `status.changed`) goes out at once, with the same checks (64 KiB `view.event` data, 4 MiB line, the rate limit of 60 a second with bursts of 120 per kind).
- **One lane kept:** a tick comes between the core's messages, never during a call, and the core's messages go first when both are ready. A tick due while the component is busy is delivered once when it is free; ticks never pile up. A tick is bounded by the handler limit (15 s); past it the component is started again.
- **Rate:** at most 20 ticks a second per timer, 16 timers.
- **Lifetime:** timers belong to the instance. They are cleared when the component is started again (a timeout or a trap) and end with the runner (Reload, `plugin.restart`, the idle stop). A view closing does not clear a timer.
- **The idle stop is unchanged:** a tick is not a use, and the host never sees ticks. A tick is not reported to Activity; what the plugin does during one (network, programs, files) is.
- Native backends need none of this: their process writes a notification when it likes.
- **Tests:** `crates/papote-plugin-runner/src/timers.rs`, `tests/timers.rs`, `tests/host_timers.rs`, `crates/papote-plugin-sdk/src/outbox.rs`.

## Reload
Code: `crates/papote-core/src/plugin/reload.rs`, `gateway_reload.rs`, `crates/papote-plugin-host/src/reload.rs`, `crates/papote-server/src/plugin_reload_methods.rs`.
- **`plugin.reload` `{ plugin }`**, instance-wide. `plugin` is an id, or a refused folder's `folder:<name>` key. The server reads the plugin's `plugin.json` again and replaces its catalogue entry, then, in every workspace it is added to: its process is killed and, when it was running or starting, started again at once from a new dev copy (otherwise it starts on its next call); its settings are read again under the new manifest; its view on `workspace/<slug>/plugins` is set again; and every running owner of a view slot gets `slot.changed`. Open views are carried over, so the idle stop still counts them.
- **Answer** `PluginReloadResult` `{ plugin, version, ungranted: [ { workspace, permissions } ] }`: the id and version the manifest says now, and for each workspace whose grant lacks some of what the manifest asks for, only what is new (`UngrantedPermissions`). Entries are compared as written; programs by name; secrets by id.
- **Refused, the plugin left as it was:** a manifest that no longer reads, or names another id, or an id another folder has: `-32602`. An unknown key: `-32001`. A refused folder whose manifest now reads takes its id.
- **Notification `plugin.reloaded` `{ plugin }`** goes to every connection once the reload is in force: the shell forgets the plugin's cached view sources and images in every workspace (and forgets all view sources and images on each reconnection of the socket, since a reload missed while it was down is not replayed), builds a new runtime for every `RemoteView` of that plugin (a per-plugin counter, `state/reloadCount.ts`), and its store page reads `plugin.details` again. It is not replayed after a dropped socket.
- **New permissions are asked, never assumed.** A reload never widens a grant: the plugin runs under its grant as recorded. `plugin.grantNew` `{ workspace, plugin, permissions }` is the person's confirmation in one workspace, `permissions` being that workspace's `ungranted[].permissions` as shown. Unless it is still exactly what is new, it is refused `-32002` `changed` and nothing is granted; `-32003` while another change of the workspace's plugins runs. Granted, the grant adds those entries and records the manifest's version, the component's hash and where its programs are found; the plugin is restarted so new file roots apply. Answers `{}`.
- **In the shell:** the **Reload** button of a source row, Settings › Marketplace › Advanced › Sources (`ui/settings/MarketplaceAdvanced.tsx`, `sourceReload.ts`), calls `plugin.reload` for every plugin the source lists, one after the other; a refusal does not stop the others, and the row then names "Kept as before" plugins with the server's words. When `ungranted` is not empty, `ui/settings/GrantNewDialog.tsx` draws one **Grant in <workspace>** per workspace, sending `plugin.grantNew` with exactly what is shown; until granted the plugin runs with its old grant. Strings: `state/pluginReloadStrings.ts`, rules `state/pluginReload.ts`. Tests: `shell/test/pluginReload.test.ts`.

## Plugins added per workspace
Code: `crates/papote-core/src/plugin/added.rs` (rules), `refusal.rs`, `gateway.rs` (changes), `crates/papote-plugin-host/src/added.rs` (host), `crates/papote-store-sqlite/src/schema.rs`; in the shell, `ui/cards/AddPluginCard.tsx`, `ui/settings/MarketplaceCard.tsx`, `StorePage.tsx`, `PluginChangeDialog.tsx`.

- **Record:** one `PluginGrant` `{ plugin, version, permissions, programPaths, backend, componentSha256, addedAt }` per plugin added, in the SQLite table `workspace_plugins`, in the order added. `programPaths` (name → path) is filled at add for the `programs.always` names ([[Plugin sandbox#Grants and recorded paths]]); `backend` (`wasm` or `native`) is required; `componentSha256` is set for a `wasm` plugin only, and adding one whose component cannot be read is refused. All of the manifest's `permissions` block is granted and recorded. The record is in the person's database, not the workspace folder, so a cloned repository cannot add a plugin or grant it anything ([[Threat model]]).
- **The grant pins the backend.** At start a manifest whose kind differs from the recorded one is refused ("add it again"), a `wasm` grant without a hash is refused, and a changed component hash is an update that starts under the same grant, the host logging both hashes (`added.rs`, `start.rs`).
- **Adding** grants what the manifest asks for and adds, in the same change, the plugins its `requires` names that are not added yet, requirements first. It is refused when the plugin is already added, a requirement is not found, its version is outside the range or unreadable, or a contribution of a plugin concerned declares `conflicts` with another added or planned.
- **Only a confirmed plan is added.** `PluginGateway::add(ws, plugin, shown: &AddPlan)` is the only way to add: `shown` is what the person confirmed (`plugin.addPlan`'s answer, or an `add-plugin` card's `data.shown_plan()`). The plan is worked out again from the manifests and compared field by field; any difference, an empty plan or another plugin's plan is refused with `changed` and nothing is written. What is granted is always the manifests', never the plan's.
- **Removing** is refused while another added plugin `requires` it (`added::required_by`, also `PluginView.requiredBy`). An added plugin no longer found can always be removed. Removing stops its process in that workspace at once.
- **One change at a time** per workspace: a second one meanwhile is refused (`-32003`), not queued.
- **Order of writes:** the store first, then the host; a crash between the two is mended at the next start, when the server tells the host each workspace's list (`PluginGateway::load`, before serving).
- **In the host:** a plugin not added to a workspace has no slot there. It never starts, offers no tools, takes no `plugin.call` (`-32001`, `data.reason` `not-added`) and draws nothing. Its view on `workspace/<slug>/plugins` keeps its identity, with `added: null` and empty `tabs`, `status` and `cards` ([[Backend design#The methods]]). Each add or remove sets again the view of every plugin whose grant changed and of each plugin those require.
- **New workspace:** no plugin is added, the demo plugin included. There is no always-on set.
- **In the shell:** the `add-plugin` card in a conversation ([[Core tools and cards]]); **Add** and **Remove** on Settings › Marketplace cards and the store page, each through a confirmation dialog showing `plugin.addPlan` with every plugin it would add, requirements first, and its grants (`ui/plugins/GrantList.tsx`). When the plugin of the open tab is removed, the workspace goes to its first tab and keeps the open conversation.
- **The workspace's Plugins page** is Settings › Marketplace with `?show=added`: `/settings/marketplace?ws=<ws>&show=added` lists only the plugins added to `<ws>`, with the same cards, search, chips, sort, store page and **Add**/**Remove**. It reads the same `workspace/<slug>/plugins` snapshot, whose `PluginView.added` says what the workspace has. `/w/<ws>/plugins` and `/w/<ws>/plugins/catalogue` are a `redirect` route (`parseRoute`, `shell/src/state/routes.ts`) the app replaces with the filtered Marketplace. The filter travels with `q` through `marketplaceHref`, `storeHref`, `settingsRouteHref` and `settingsScopeHref`, and is read by `showAddedParam` (`state/router.ts`). The palette's "Show this workspace's plugins" reaches it. Test: `shell/test/workspacePluginsRoute.test.ts`.

## Programs
- `permissions.programs.always` (`"git>=2.40"`; syntax in [[Plugin manifest#7. Permissions]]): the core finds them on the `PATH` when the plugin is added, checks the version, records the path in the grant (`PluginGrant.programPaths`), and shows the list. **Detect again** refreshes the paths; the runner's start configuration reads its program paths from the grant ([[Plugin sandbox#Grants and recorded paths]]).
- **Detected per workspace:** a plugin whose programs depend on the project lists candidates in `permissions.programs.detect`. At add time the core detects which the workspace uses (`package.json` → node, pnpm; `Cargo.toml` → cargo); the add card grants only those. A program needed later asks with a small grant card.
- **Running them:** the runner runs a granted program by name, as the person, on every OS, in a clean environment, and the add card says "can run commands as you". Grants, the environment, the proxy credential and a missing program: [[Plugin sandbox#Programs]].

## Network
No direct network for plugin code. A component has no network of its own; the runner's host serves `wasi:http` and `wasi:sockets` after checking each request against the allowlist below, and reports it to the core, which logs and counts it ([[Plugin sandbox#Host interfaces]]). The proxy inside the core (HTTP and SOCKS5, `papote-proxy`) serves the programs a plugin runs and gives a native backend advisory proxy variables, with a credential issued per plugin start ([[Plugin sandbox#The proxy and its credential]]). Activity and usage counts: [[Plugin sandbox#Usage counts]], [[App shell and workspace#The Activity pane]]. The component's own DNS lookups are not checked.

Allowlist from `permissions.network` ([[Plugin manifest#7. Permissions]]), checked by the runner for plugin code and by the proxy for programs:

| Grant | Allows |
|---|---|
| `https://host` | `host:443`, plain proxy requests and `CONNECT host:443` (so `https://registry.npmjs.org` suffices for `pnpm install`) |
| `tcp://host:port` | Non-HTTP traffic (database, SSH): `wasi:sockets` for plugin code, SOCKS5 through the proxy for programs |

## What the runner enforces
The whole design is [[Plugin sandbox]]; in short:
- **Files:** only the pre-opened directories, exactly the granted roots. No grant may reach Papote's app data or the compiled code, except the plugin's own `${data}` and `${cache}`; a granted folder that is missing, or a root the OS cannot use, fails the start ([[Plugin sandbox#Which file roots are allowed]]).
- **Answers:** the runner checks the component's answer to each request (a JSON object, the request's `id`, exactly one of result and error); otherwise the call ends `-32005` with reason `protocol` and the component is kept.
- **Programs** run as the person, outside any sandbox, through the broker's checks ([[Plugin sandbox#Programs]]).
- **Limits:** memory (256 MiB) and call timeouts in the runner, process count and tree kill from `papote-process` ([[Plugin sandbox#Limits]]).
- **Large permissions** are shown as such ([[Plugin sandbox#Large permissions]]); a native backend exists only in a power plugin, confirmed by the person before it is added ([[Agent–user interaction#Approval]]).

## Views: code in a worker, drawn by the app shell
- A view runs in a **Web Worker**: no page access, no session token, network limited by the shell's security policy. It also loses its network and shared storage altogether: its Blob module first imports the prelude `/view-prelude.js`, served by the app (`shell/public/view-prelude.js`), which removes `fetch`, `XMLHttpRequest`, `WebSocket`, `WebSocketStream`, `EventSource`, `WebTransport`, the Direct Sockets classes (`TCPSocket`, `UDPSocket`, `TCPServerSocket`), `indexedDB`, `caches`, `BroadcastChannel`, `cookieStore`, Chromium's `webkitRequestFileSystem` and `webkitResolveLocalFileSystemURL` families, `navigator.storage`, `.storageBuckets`, `.locks`, `.serviceWorker`, `.usb`, `.hid`, `.serial`, and **every global of the worker or its prototypes whose name matches `/socket|transport/i`**, before the view's code runs, and stops the view from starting if one is left. It is a deny-list, not an allow-list of constructors, because every WebView2 update would then fail every view; the pattern is what catches a connection API added later. A customisation's views run the same way ([[Customisation]]).
- The worker builds a tree of library components and sends it to the shell, which draws it; clicks and input return as messages.
- **The shell draws everything:** popovers stay on top, Ctrl K and focus work, tokens and provenance colours hold.
- **A loop or crash costs only its slot:** the shell stops the worker and shows that the plugin failed, with **Reload** ([[Frontend performance principles]]). So does **a throw while drawing the view's tree** (a prop no reader caught): `RemoteView` wraps the tree in an error boundary, the worker is stopped as for a crash, and the slot shows "The view could not be drawn: …" with the reason and **Reload**.
- Each interaction costs one message round trip: fine for UI, not animation.
- **The message format is Papote's own contract**, versioned with `api`, Remote DOM first; shell in SolidJS; views in React, Solid or plain JS. Details: [[Remote rendering]].

### What a view can draw
- **Library components**, including rich widgets: the code editor and diff, the log view (`ui-log`, [[Log widget]]), Markdown ([[Widgets]], [[Remote rendering#Rich widgets]]). Each declares extension points other plugins fill; a new widget kind arrives with a Papote release, the library being part of the versioned contract ([[Updates and distribution#Papote updates]]).
- **A sandboxed iframe** for pages Papote does not draw. It needs `permissions.embed` origins ([[Plugin manifest#7. Permissions]]); popovers stay inside the frame.

## Slots that plugins offer
- A view can hold a slot (e.g. the popover a gutter marker opens, `files.editor.gutter`) with the context it chooses to pass, such as the open file.
- The shell runs each contributor's view in its own worker and draws it in place; the owner never sees its code or tree. Not inside an iframe: the shell cannot draw into a frame it does not control.
- A `ui-slot` in the owner's view runs one named `contribution` (`<plugin>.<id>`) from that plugin's `slotViews`, and the lent view may write its own settings back to the owner (`saveConfig`, the `config` message); a *many* slot is not drawn whole by one `ui-slot` ([[Remote rendering#Hosting a lent view, and the editable grid]]).
- **Many extensions are data, not views:** a language plugin's backend supplies diagnostics, hover text, completions and "go to definition" and the library's editor displays them ([[Code editor widget#Extension points]]).

## When several plugins fill one slot
The owner declares the kind under `offer` ([[Plugin manifest#5. Offering a slot]]):

| Kind | Behaviour | Examples |
|---|---|---|
| **Many** | All shown, merged, ordered by priority then the order added | Diagnostics, gutter icons, panes, cards |
| **One** | One active, by priority; the `by` field of `args` picks among contributors | Formatter per language, "Open with…" |
| **Chain** | Each runs on the previous output; order from *before / after*, then priority | Transforms on save, filters on tool output |
| **Menu** | Entries merged into a menu | |

- Each contribution (not the plugin) may declare `priority`, `before`, `after`, `conflicts`.
- Run-time overlaps in a *many* slot (two underlines on one word) are merged by the library component: styles stacked, sorted by priority, both messages on hover.

### `slot.call`
An owner such as Files calls its contributors through the core, with one request, never plugin to plugin: the core already checks permissions on every call ([[Plugin isolation]]), and a slot is a narrow, declared channel. Code: `crates/papote-core/src/plugin/{offer,slot_call,slot_plan}.rs` (the rules, pure), `crates/papote-plugin-host/src/{slot_calls,requests}.rs`, `crates/papote-plugin-runner/wit/plugin.wit`. Types in `bindings/`: `SlotCallParams`, `SlotCallAnswer`, `SlotCallResult`, `SlotCallStep`, `SlotCallError`, `OfferEntry`, `SlotKind`, `SlotAccepts`, `ContextType`. The editor widget never calls contributors: it calls the placing plugin (`<source>.extend`), which calls `slot.call` ([[Code editor widget#Extension points]]).

```json
{ "method": "slot.call", "params": { "slot": "files.save.transform", "args": { "path": "a.ts", "text": "…" } } }
```
Answer `SlotCallAnswer` `{ results, steps?, result?, errors }`: `results` are `{ plugin, contribution, priority, result }`, `errors` are `{ plugin, contribution, code, message }`.

- **`offer` is read strictly:** `kind` (`many`, `one`, `chain`, `menu`) required; `accepts` (`view`, `data`) required, except on a `menu`, which refuses it; `context` maps a field to `string`, `bool`, `number`, `integer`, `object` or `array`; `by` only on `one` and `chain`, naming a `string` field of `context`. A slot name is segments of lowercase letters, digits, `-` and `_` joined by `.`, at most 128 characters. An unknown key or value refuses the manifest.
- **The request** `slot.call` `{ slot, args, live? }` comes from a native backend on stdio, or from a wasm component through the WIT interface `papote:plugin/slots`, `call(params: string) -> result<string, string>` (JSON text; the error is the message alone). The package stays `papote:plugin@0.1.0`. The caller is the process's own plugin, fixed at start.
- **Refused whole, nothing called:** a slot whose id does not start with `<caller id>.` or a name the caller does not offer (`-32001`); a `view` or `menu` slot, params other than `slot`, `args`, `live`, `args` over **2 MiB** serialized, or `args` lacking a `context` field or holding one of the wrong type (`-32602`). Extra fields in `args` are passed on.
- **Which contributors:** the plugins added to the workspace, in the order added, with entries under the slot's id in their `contribute`. The owner's own entries are never called (its backend is inside the call and would wait on itself). Entries are read leniently at call time: an entry without a valid `handler`, with a `for` or `when` that cannot be read, or whose plugin has no backend is one of `errors` (`-32602`); the others stand.
  - `live: true` calls only entries that say `"live": true`; without it, every entry.
  - `for`, on a slot with `by`: an entry whose `for` lists values is called only when `args[by]` is one of them; an entry without `for` serves every value.
  - `when` is judged by the core: `setting` against the contributor's resolved settings, `workspaceHas` against the workspace folder. `file` is the shell's fact, so an entry with it is one of `errors`; `context` is refused.
- **Order:** `priority` (integer, 0 when absent), higher first; ties in the order the plugins were added, then the manifest's. `one`: the first of that order serving the `by` value; none, an empty answer. `chain`: `before` and `after` win over priority; a cycle keeps the priority order.
- **`many`:** all called in parallel under the handler timeout; an error or timeout of one is in `errors`, the others stand. **`one`:** only the first contributor serving the `by` value. **`chain`:** one after another; `args` of the first call is the owner's, each next gets the previous `result` as `args`; a step's result must be an object carrying the slot's `context` fields, else the chain stops there. A contributor that errors stops the chain and the answer names it; the answer holds the final `result` (the owner's `args` when none ran) and the `steps` that ran.
- **What a contributor gets:** `{ workspace, slot, args }`, no caller identity beyond the owner id.
- **Error codes:** the contributor's own; `-32005` for a timeout, a failed start or an answer refused; `-32001` for a plugin not found; `-32602` for an entry left out.
- **Limits:** one contributor's result at most **1 MiB** serialized, all of an answer's results at most **3 MiB** (the owner's channel carries 4 MiB); past them that contributor's result is an error.
- **Time:** each contributor's call has the handler timeout (15 s), is started on demand and queued behind its other messages; the whole `slot.call` ends within **10 s** of the request (two thirds of the handler timeout), so the owner, itself inside a 15 s call, can use the answer. A contributor still running then is a `-32005` in `errors`; a chain stops there.
- **Cycle:** a contributor that itself calls a slot whose contributors include the plugin calling it waits on that plugin until the deadline.
- Tests: `crates/papote-core/src/plugin/{offer.rs,slot_call_tests.rs}`, `crates/papote-plugin-host/tests/slot_calls.rs`, the runner's `tests/host_broker.rs`.

### `slot.list` and `slot.changed`
A view slot's owner learns who fills it. The shapes are on [[Dashboard plugin]]. Code: `crates/papote-core/src/plugin/{offer,slot_view,slot_list}.rs`, `crates/papote-plugin-host/src/slot_lists.rs`. Types in `bindings/`: `EntryType`, `SlotViewEntry`, `PluginView`, `SlotListParams`, `SlotListAnswer`, `SlotContribution`, `SlotUnavailable`, `SlotUnavailableReason`, `SlotEntryError`, `SlotChangedParams`, `SlotPlugin`, `SlotWithheld`, `SlotWithheldReason`.

- **`offer.<name>.entry`** (on a `view` slot only): the fields a contribution may carry beyond `id`, `title`, `icon`, `view`, `when`, `priority`, each a type of `context`'s list or a list of them. A name every contribution has (`id`, `title`, `icon`, `view`, `when`, `priority`, `before`, `after`, `conflicts`, `handler`, `for`, `live`), an empty list or a type twice refuses the manifest ([[Plugin manifest#5. Offering a slot]]).
- **A contribution to another plugin's slot** is kept as written, but a `view` in it must be a valid view path (a `.js` or `.mjs` module) and is declared: the catalog checks its file exists and `plugin.view` serves it. An unserved core slot (`shell.widget`) is not checked.
- **Each plugin's view** on `workspace/<slug>/plugins` carries `slotViews`, `[ { slot, id, title?, icon?, view } ]`: its entries to view slots that a plugin found offers; empty when not added.
- **`slot.list` `{ slot }`** is refused as `slot.call` is when the caller does not own or offer the slot (`-32001`); `-32602` for a `data` slot, a menu, or other params. Answer `{ contributions, unavailable, errors, plugins, withheld }`: the entries of the plugins added, read leniently against the offer, `when` judged as for `slot.call` (`file` and `context` are `errors`), by priority then the order added then the manifest's; the owner's own entries are listed (nothing is called); a plugin whose backend has failed is under `unavailable` (`reason: "failed"` and its error); `plugins` is every plugin added `{ id, name }` in the order added, whether it lends to the slot or not; `withheld` the well-formed entries whose `when` is false, `{ plugin, id, reason: "when" }`. No time limit: nothing is called.
- **`slot.changed` `{ slot }`** goes to the owner's running process when a plugin is added or removed, or its order changes (every running owner of a view slot is told), when its grant changes, when it enters or leaves the failed state, when its settings change, or when the workspace's folder changes. A plugin is not told about itself.
- **Wasm:** `papote:plugin/slots` also has `contributions(params: string) -> result<string, string>` (`list` is a WIT keyword). `slot.changed` reaches a component through `rpc.handle`.
- Tests: `slot_list_tests.rs`, `slot_view_tests.rs`, `offer.rs`, `crates/papote-plugin-host/tests/slot_lists.rs`, the runner's `tests/host_broker.rs`.
