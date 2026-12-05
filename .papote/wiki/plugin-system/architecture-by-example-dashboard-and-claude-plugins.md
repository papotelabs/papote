# Architecture by example: Dashboard and Claude plugins

Papote is a SolidJS shell talking over one WebSocket to a Rust server that hosts the plugins. This page follows one feature end to end, the Dashboard page with the Claude plugin's **Status** panel on it, so each piece shows up doing real work. It is for an engineer new to the repository.

The two plugins are good examples because they are opposite in what they ask for: the Dashboard owns a slot (`dashboard.panel`) and a file in the workspace, the Claude plugin owns nothing, reads one network host and the core's `claude.status`, and lends one panel to the Dashboard's slot.

Deeper pages: [[Overview]], [[Plugin anatomy]], [[Plugin manifest]], [[Plugin runtime]], [[Plugin sandbox]], [[Plugin isolation]], [[Remote rendering]], [[Backend design]], [[Dashboard plugin]], [[Claude plugin]].

## The pieces

| Piece | Where | Role |
|---|---|---|
| Shell | `shell/` (SolidJS) | Draws the window. Opens one WebSocket to the server, runs each plugin **view** in a Web Worker and draws its tree. A worker never sees the socket or the token. |
| Core | `crates/papote-core` | The domain, the agent loop and the ports (`Store`, `PluginHost`, `EventSink`…). No IO. |
| Server | `crates/papote-server` | WebSocket JSON-RPC (`hello`, `sub`, `plugin.call`, `plugin.view`…), the topics hub, the adapters that answer the core's ports. Started as a sidecar by the Tauri app. |
| Plugin host | `crates/papote-plugin-host` | Finds plugins (`plugin.json`), starts one process per plugin per workspace on demand, speaks JSON-RPC over its stdio, answers the plugin's own requests (`settings.get`, `slot.list`, `claude.status`…). |
| Runner | `crates/papote-plugin-runner` | The process the host starts for a `backend.kind: "wasm"` plugin. Runs the component and brokers files, network, programs and secrets against the recorded grant. |
| Tauri app | `crates/papote-app` | Starts `papote-server`, hands the shell `{ port, token }` (`shell/src/api/launch.ts`). |
| Plugin | `plugins/<id>/` | `plugin.json` (manifest and permissions), a `backend/` Rust component (`wasm32-wasip2`), `views/` run in workers. |

### What each of the two plugins declares

| | Dashboard (`plugins/dashboard/plugin.json`) | Claude (`plugins/claude/plugin.json`) |
|---|---|---|
| Backend | wasm, `dist/backend/dashboard.wasm` | wasm, `dist/backend/claude.wasm` |
| Permissions | `files.write` on `${workspace}/.papote/dashboard` | `network: ["https://status.claude.com"]` |
| Slot it offers | `offer.panel`, kind `many`, accepts `view`, so the slot is `dashboard.panel` | none |
| Contributes | `shell.tab` `dashboard`, three `shell.command`, `shell.search` `dashboards` | `shell.tab` `claude`, and `dashboard.panel` `status` (`view` `dist/views/panel.js`, width 2, height `fit`) |
| Tools for the Assistant | 13 (`list_dashboards` … `remove_todo`) | none (`tools/list` answers an empty list) |
| Setting | `maxDashboards`, `maxPanels`, `maxConfigKB` | `statusRefreshMinutes` |

Neither plugin contributes a `conversation.card`; cards are not part of this example (see [[Core tools and cards]] and [[Conversations and agents]]).

## How they connect

```mermaid
flowchart LR
  subgraph Shell["Shell (SolidJS, shell/)"]
    CONN["connection.ts<br/>one WebSocket"]
    TAB["PluginTabPage<br/>RemoteView"]
    HOSTED["RemoteHostedSlot<br/>ui-slot"]
    WD["Worker: dashboard.js"]
    WC["Worker: claude panel.js"]
  end
  subgraph Server["papote-server"]
    RPC["JSON-RPC methods<br/>plugin.call, plugin.view, sub"]
    HUB["Hub<br/>topics and plugin.event"]
    CS["ServerClaudeStatus"]
  end
  subgraph Core["papote-core (no IO)"]
    PORTS["Ports: Store, PluginHost,<br/>ClaudeStatusSource"]
  end
  subgraph Host["papote-plugin-host"]
    H["Host<br/>start, route, answer requests"]
  end
  subgraph RD["Runner: dashboard"]
    CD["dashboard.wasm"]
  end
  subgraph RC["Runner: claude"]
    CC["claude.wasm"]
  end
  FILE[(".papote/dashboard/<br/>dashboards.json")]
  NET(["status.claude.com"])

  WD <-->|"postMessage"| TAB
  WC <-->|"postMessage"| HOSTED
  TAB --> CONN
  HOSTED --> CONN
  CONN <-->|"WebSocket, token in subprotocol"| RPC
  HUB -->|"patch, plugin.event"| CONN
  RPC --> PORTS
  PORTS --> H
  H <-->|"stdio JSON-RPC"| CD
  H <-->|"stdio JSON-RPC"| CC
  CD -->|"files.write grant"| FILE
  CC -->|"wasi:http, network grant"| NET
  CD -.->|"slot.list via papote:plugin/slots"| H
  CC -.->|"claude.status via papote:plugin/claude"| H
  H -.-> CS
  CS -.-> PORTS
  H -->|"view.event relayed"| HUB

  classDef front fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
  classDef back fill:#dcfce7,stroke:#16a34a,color:#14532d
  classDef plugin fill:#f3e8ff,stroke:#9333ea,color:#581c87
  classDef ext fill:#f3f4f6,stroke:#6b7280,color:#111827
  class CONN,TAB,HOSTED front
  class RPC,HUB,CS,PORTS,H back
  class WD,WC,CD,CC plugin
  class FILE,NET ext
  style Shell fill:#eff6ff,stroke:#2563eb
  style Server fill:#f0fdf4,stroke:#16a34a
  style Core fill:#f0fdf4,stroke:#16a34a
  style Host fill:#f0fdf4,stroke:#16a34a
  style RD fill:#faf5ff,stroke:#9333ea
  style RC fill:#faf5ff,stroke:#9333ea
```

What each arrow is:

| Arrow | What travels | Where in the code |
|---|---|---|
| Worker ⇄ `PluginTabPage` / `RemoteHostedSlot` | `postMessage`: the shell sends `init`, `result`, `notice`; the worker sends `call`, `mutations`, `config`. A worker has no socket. | `shell/src/plugins/protocol.ts`, `shell/src/plugins/runtime.ts` |
| `PluginTabPage` / `RemoteHostedSlot` → `connection.ts` | The view's `call` becomes `plugin.call` and its source is fetched with `plugin.view`, both through the one connection. | `shell/src/state/plugins.ts` (`plugin.call`, `plugin.view`) |
| `connection.ts` ⇄ JSON-RPC methods | The one WebSocket to `ws://127.0.0.1:<port>`, opened with the subprotocols `papote.v1` and `token.<token>`. | `shell/src/api/connection.ts` |
| Hub → `connection.ts` | Server-to-shell notifications: `patch` for topic snapshots (such as `workspace/<slug>/plugins`) and `plugin.event` for a plugin's views. | `crates/papote-server/src/hub.rs` |
| JSON-RPC methods → Ports → Host | The server hands the call to the core's `PluginHost` port, which the plugin host implements. | `crates/papote-server/src/plugin_methods.rs` |
| Host ⇄ `dashboard.wasm` / `claude.wasm` | JSON-RPC over the runner's stdio, one runner per plugin per workspace. | `crates/papote-plugin-host/src/start.rs` |
| `dashboard.wasm` → file | Reads and writes `dashboards.json` under the recorded `files.write` grant. | `plugins/dashboard/plugin.json` |
| `claude.wasm` → `status.claude.com` | An HTTPS GET over `wasi:http`; the runner checks the host against the `network` grant. | `plugins/claude/backend/src/service_status.rs` |
| `dashboard.wasm` ⇢ Host (`slot.list`) | A request the plugin makes to the host through the WIT `slots` interface, `contributions`. Only a slot's owner may ask. | `plugins/dashboard/backend/src/lib.rs`, `crates/papote-core/src/plugin/slot_list.rs` |
| `claude.wasm` ⇢ Host (`claude.status`) | A request through the WIT `claude` interface, with no gate. | `crates/papote-plugin-host/src/requests.rs` |
| Host ⇢ `ServerClaudeStatus` ⇢ Ports | The host asks its `ClaudeSource`, which is the server's adapter over the core's `ClaudeStatusSource` trait; the answer returns the same way. | `crates/papote-server/src/claude_status.rs`, `crates/papote-core/src/plugin/claude_status.rs` |
| Host → Hub | A `view.event` that a backend sent with `host.notify`, relayed so the hub can send it on as `plugin.event`. | `crates/papote-core/src/plugin/event.rs` |

Colours, here and in every sequence below: **blue** is the shell (front end), **green** the server, core and plugin host (back end), **purple** the plugins' own code (their views, which run in the shell's workers, and their wasm backends), **grey** what is outside Papote.

Two things to read off it:

- **The two plugins never talk to each other.** There is no plugin-to-plugin call in the code. The Dashboard learns what Claude lends from the core (`slot.list`), and the shell is what runs Claude's panel view inside the Dashboard's page (`ui-slot`). The WIT `slots` interface says it plainly: only a slot's owner may call it, "there is no other way to reach another plugin".
- **A view reaches only its own plugin.** Every call a view makes is `plugin.call { workspace, plugin, handler, args }` with the `plugin` fixed when its runtime was built (`viewDeps` in `shell/src/state/plugins.ts`). The Claude panel, drawn inside the Dashboard, calls Claude's backend, not the Dashboard's.

## Sequence 1: start-up and the first call

The server is started by the Tauri app, and the shell connects with the per-launch token. A plugin's process is not started with the server: the host starts it on demand (a handler or tool call, or a status item on screen), then initializes it.

```mermaid
sequenceDiagram
  autonumber
  box rgba(37,99,235,0.15) Front: shell
    participant Sh as Shell
  end
  box rgba(22,163,74,0.15) Back: app, server, core, host
    participant App as papote-app (Tauri)
    participant Srv as papote-server
    participant Host as Plugin host
  end
  box rgba(147,51,234,0.15) Plugin
    participant Run as Runner (wasm)
  end

  App->>Srv: spawn sidecar, token on stdin
  Srv-->>App: ready line, port
  App-->>Sh: launch { port, token }
  Sh->>Srv: open ws://127.0.0.1:port, subprotocols papote.v1 + token.hex
  Sh->>Srv: hello { api }
  Sh->>Srv: sub workspace/slug/plugins
  Srv-->>Sh: snapshot (plugins, tabs, slotViews)
  Note over Sh: the snapshot gives the tabs, so Dashboard and Claude appear in the work area
  Sh->>Srv: plugin.viewOpened { workspace, plugin }
  Note over Host,Run: first call to a plugin starts its process
  Host->>Run: spawn runner, first stdin line is the start config from the recorded grant
  Host->>Run: initialize with _meta papote/settings
  Run-->>Host: protocolVersion, capabilities, serverInfo
  Host->>Run: notifications/initialized
  Host->>Run: tools/list
  Run-->>Host: the 13 tools (Dashboard) or an empty list (Claude)
```

Steps, numbered as in the diagram:

1. The Tauri app starts `papote-server` as a sidecar and writes the per-launch token on its stdin (`crates/papote-app/src/sidecar.rs`). The stdin stays open while the server runs; closing it is the stop signal.
2. The server answers with a ready line carrying the port it listens on.
3. The app hands the shell `{ port, token }` (`shell/src/api/launch.ts`). The shell never has to guess either.
4. The shell opens `ws://127.0.0.1:<port>` with the subprotocols `papote.v1` and `token.<token>`, so the token travels in the handshake (`shell/src/api/connection.ts`).
5. The shell sends `hello { api }` to agree the API version.
6. The shell subscribes to the topic `workspace/<slug>/plugins` (`shell/src/state/plugins.ts`).
7. The server answers with the snapshot of the workspace's plugins: what is added, the tabs, the `slotViews`. The note under it is the result: the tabs of Dashboard and Claude can be drawn.
8. A tab, pane or hosted slot of a plugin mounts and the shell sends `plugin.viewOpened { workspace, plugin }` (`shell/src/state/viewsOpen.ts`). It only counts the view as open, so the plugin is not stopped idle; it does not start the process.
9. The first call to the plugin (in sequence 2, `dashboards.read`) makes the host spawn the runner and write the start configuration, built from the recorded grant, on its first stdin line.
10. The host sends the MCP `initialize`, with the plugin's settings in `_meta` under `papote/settings`.
11. The runner answers with `protocolVersion`, `capabilities` and `serverInfo`.
12. The host sends the `notifications/initialized` notification.
13. The host asks `tools/list`.
14. The runner answers: Dashboard lists its 13 tools, Claude an empty list.

`plugin.viewOpened` keeps the plugin from the idle stop while a tab, pane or hosted slot of it is mounted (`shell/src/state/viewsOpen.ts`). The Tauri side is in `crates/papote-app/src/sidecar.rs`; the connection in `shell/src/api/connection.ts`.

## Sequence 2: the Dashboard tab and the Claude panel

This is the whole feature in one flow: the shell draws the Dashboard tab, the Dashboard asks the core who lends panels, the person puts Claude's **Status** on the page, and the shell runs Claude's view in its own worker inside it.

```mermaid
sequenceDiagram
  autonumber
  box rgba(147,51,234,0.15) Plugin views, in shell workers
    participant WD as Worker: Dashboard view
    participant WC as Worker: Claude panel view
  end
  box rgba(37,99,235,0.15) Front: shell
    participant Sh as Shell
  end
  box rgba(22,163,74,0.15) Back: server, core, host
    participant Srv as papote-server
    participant Host as Plugin host
  end
  box rgba(147,51,234,0.15) Plugin backends
    participant D as dashboard.wasm
    participant C as claude.wasm
  end

  Sh->>Srv: plugin.view { workspace, plugin: dashboard, path: dist/views/dashboard.js }
  Srv-->>Sh: source
  Sh->>WD: spawn Worker from a Blob URL
  Sh->>WD: init { api, slot: shell.tab, context, theme, locale, size }
  WD->>Sh: call { id, handler: dashboards.read }
  Sh->>Srv: plugin.call { workspace, plugin: dashboard, handler: dashboards.read }
  Srv->>Host: call(workspace, dashboard, dashboards.read)
  Host->>D: dashboards.read (JSON-RPC over the runner)
  D-->>Host: { state, version, dashboards, limits }
  Host-->>Srv: value
  Srv-->>Sh: { value }
  Sh-->>WD: result { id, ok, value }
  WD->>Sh: call { handler: contributions.list }
  Sh->>Srv: plugin.call dashboard contributions.list
  Srv->>Host: contributions.list
  Host->>D: contributions.list
  D->>Host: slot.list { slot: dashboard.panel } via papote:plugin/slots contributions
  Host-->>D: { contributions, unavailable, errors, plugins, withheld }
  Note over Host: lists every added plugin that fills dashboard.panel, here claude.status
  D-->>WD: the list (through the same relay)
  WD->>Sh: mutations (the grid, the chooser)
  Note over WD: the person picks Status in the chooser
  WD->>Sh: call { handler: dashboard.save, args: { version, dashboard } }
  Sh->>Srv: plugin.call dashboard dashboard.save
  Srv->>Host: dashboard.save
  Host->>D: dashboard.save
  D->>D: write dashboards.json, refused if version is stale
  D-->>Host: { version } or { conflict }
  D->>Host: notify view.event { name: changed, data: { version } }
  Host->>Srv: view.event relayed
  Srv-->>Sh: plugin.event { workspace, plugin: dashboard, name: changed, data }
  Sh-->>WD: notice { name: changed, data }
  Note over WD: version equals the page's own, so no reload
  WD->>Sh: mutations including ui-slot { slot: dashboard.panel, contribution: claude.status, context }
  Sh->>Sh: RemoteHostedSlot looks up claude.status in the plugins snapshot slotViews
  Sh->>Srv: plugin.view { plugin: claude, path: dist/views/panel.js }
  Srv-->>Sh: source
  Sh->>WC: spawn Worker, init { slot: dashboard.panel, context: instance, dashboard, columns, rows, config }
  WC->>Sh: call { handler: quota.read }
  Sh->>Srv: plugin.call { plugin: claude, handler: quota.read }
  Srv->>Host: quota.read
  Host->>C: quota.read
  C->>Host: claude.status {} via papote:plugin/claude status
  Host->>Srv: ClaudeSource.status(refresh false)
  Srv-->>Host: { cli, plan }
  Host-->>C: JSON
  C-->>WC: { plan }
```

Steps, numbered as in the diagram:

**The Dashboard tab draws itself (1 to 12)**

1. The shell asks the server for the view's source, `plugin.view { workspace, plugin: dashboard, path }`.
2. The server answers with the source text.
3. The shell wraps the source in a Blob URL and spawns a Web Worker from it (`shell/src/state/plugins.ts`).
4. The shell sends the worker `init` with the API version, the slot (`shell.tab`), the context, theme, locale and size.
5. The view asks for its data: `call { id, handler: dashboards.read }`. A worker has no socket, so it can only post to the shell.
6. The shell relays it as `plugin.call` with the plugin fixed to `dashboard` (`viewDeps` in `shell/src/state/plugins.ts`).
7. The server passes the call to the plugin host.
8. The host sends the handler to the Dashboard backend through the runner.
9. The backend answers with the file's state, its version, the dashboards and the limits.
10. The host returns the value to the server.
11. The server replies `{ value }`.
12. The shell posts `result { id, ok, value }` to the worker, which draws the page.

**The Dashboard asks who lends panels (13 to 19)**

13. The view calls `contributions.list`.
14. The shell relays it as `plugin.call`.
15. The server passes it to the host.
16. The host calls the backend.
17. The backend asks the host `slot.list { slot: dashboard.panel }` through the WIT `slots` interface (`plugins/dashboard/backend/src/lib.rs`). The host checks that the caller owns the slot.
18. The host answers `{ contributions, unavailable, errors, plugins, withheld }`; the note says it lists every added plugin that fills `dashboard.panel`, here `claude.status`.
19. The backend returns the list, and it travels back to the worker through the same relay as steps 9 to 12.

**The person picks Status (20 to 30)**

20. The view sends `mutations` to the shell: the grid and the chooser are drawn from the list.
21. After the person picks Status, the view calls `dashboard.save { version, dashboard }`.
22. The shell relays it as `plugin.call`.
23. The server passes it to the host.
24. The host calls the backend.
25. The backend writes `dashboards.json` inside its `files.write` grant, and refuses if `version` is stale.
26. The backend answers `{ version }`, or `{ conflict }` if it refused.
27. The backend notifies the host with `view.event { name: changed, data: { version } }`, through `host.notify`.
28. The host relays the event to the server.
29. The server sends `plugin.event` to the shell (`crates/papote-server/src/hub.rs`), to the views of that plugin only.
30. The shell posts `notice` to the worker. The note under it says why nothing reloads: the version is the page's own (`plugins/dashboard/views/dashboard.ts`).

**Claude's panel is drawn in the slot (31 to 44)**

31. The view sends `mutations` that now hold the node `ui-slot { slot: dashboard.panel, contribution: claude.status, context }`.
32. The shell's `HostedSlot` (`shell/src/ui/plugins/RemoteHostedSlot.tsx`) resolves `claude.status` with `hostedViewOf` (`shell/src/plugins/slotViews.ts`). That function checks that the hosting plugin owns the slot (`dashboard` hosts `dashboard.panel`), splits the contribution at its last dot, checks that the plugin is added in the workspace's plugins snapshot, and finds the `slotViews` entry for that slot and id. If any check fails, the slot's fallback is drawn. It is a local lookup, with no call to the server or to either plugin.
33. Found, the shell asks the server for the lent view's source: `plugin.view { plugin: claude, path: dist/views/panel.js }`.
34. The server answers with the source.
35. The shell spawns a second worker from it and sends `init` with the slot `dashboard.panel`, the instance's context, the dashboard, its columns and rows, and the panel's config.
36. The panel view calls `quota.read`.
37. The shell relays it as `plugin.call`, with the plugin fixed to `claude`: the panel reaches Claude's backend, not the Dashboard's.
38. The server passes it to the host.
39. The host calls the Claude backend.
40. The backend asks the host `claude.status {}` through the WIT `claude` interface.
41. The host asks its `ClaudeSource`, the server's adapter, `status(refresh false)`.
42. The server side answers `{ cli, plan }`.
43. The host returns the JSON to the backend.
44. The backend returns `{ plan }`, which travels back to the worker through the relay.

What to notice:

- The Dashboard's `dashboards.read` and `dashboard.save` carry a **version** (a hash of the file). A save over a changed file is answered `{ conflict: { version } }` and the view reads again; a file that cannot be read is never written over. See [[Dashboard plugin]].
- The `view.event` the backend sends through the WIT `host.notify` is relayed by the server as `plugin.event` to the views of **that plugin only**, outside the patch stream: no `seq`, nothing kept (`crates/papote-server/src/hub.rs`). The page ignores a `changed` carrying the version it already has, which is how a view does not reload for its own save.
- The `ui-slot` is a node in the Dashboard view's tree. The shell, not the Dashboard, finds the lent view: `hostedViewOf` reads `slotViews` of the `workspace/<slug>/plugins` snapshot and only accepts a slot whose name starts with the hosting plugin's id (`dashboard.panel` for `dashboard`). Not found draws the slot's `fallback`.
- A lent view may write its settings back: it posts `config`, the shell relays it to the Dashboard view as the slot's `config` event, the Dashboard saves it with `dashboard.save` and answers with the `config-result` command (`shell/src/plugins/slotConfig.ts`, `plugins/dashboard/views/frame.ts`). The Claude panel keeps no per-panel settings and does not use it.

## Sequence 3: the Claude panel reads its three sources

Each handler is called on its own, so one source failing never hides the others. Only one of them touches the network, and only through the grant.

```mermaid
sequenceDiagram
  autonumber
  box rgba(147,51,234,0.15) Plugin view, in a shell worker
    participant WC as Worker: Claude panel view
  end
  box rgba(37,99,235,0.15) Front: shell
    participant Sh as Shell
  end
  box rgba(22,163,74,0.15) Back: server, core, host
    participant Srv as papote-server
    participant Host as Plugin host
    participant SC as ServerClaudeStatus
  end
  box rgba(147,51,234,0.15) Plugin backend
    participant C as claude.wasm
  end
  box rgba(107,114,128,0.15) Outside
    participant Net as status.claude.com
  end

  WC->>Sh: call cli.inspect { refresh? }
  Sh->>Srv: plugin.call { plugin: claude, handler: cli.inspect }
  Srv->>Host: cli.inspect
  Host->>C: cli.inspect
  C->>Host: claude.status { refresh } via papote:plugin/claude
  alt refresh is true
    Host->>SC: status(true)
    SC->>SC: providers.detect(), about 10 s
  else refresh is false
    Host->>SC: status(false)
  end
  SC-->>Host: { cli, plan } from the provider admin and the stored plan reports
  Host-->>C: JSON text
  C-->>WC: { cli }

  WC->>Sh: call status.read { fresh? }
  Sh->>Srv: plugin.call { plugin: claude, handler: status.read }
  Srv->>Host: status.read
  Host->>C: status.read
  alt read less than 60 s ago and not fresh
    C-->>WC: the shared { status, readAt }
  else
    C->>Net: GET /api/v2/summary.json over wasi:http (12 s budget)
    Note over C,Net: the runner checks the host against the network grant
    Net-->>C: HTTP 200 and the summary
    C-->>WC: { status, readAt }
  end

  Note over WC: every statusRefreshMinutes (default 5) the view reads again
  Note over Host,C: a changed setting arrives as papote/settings.changed
  Host->>C: papote/settings.changed { settings }
  C->>Host: notify view.event { name: settings, data: { refreshMinutes } }
  Host->>Srv: view.event relayed
  Srv-->>Sh: plugin.event { plugin: claude, name: settings }
  Sh-->>WC: notice { name: settings, data }
```

Steps, numbered as in the diagram:

1. The panel view calls `cli.inspect`, with `refresh` if the person pressed Detect.
2. The shell relays it as `plugin.call { plugin: claude, handler: cli.inspect }`.
3. The server passes it to the host.
4. The host calls the Claude backend.
5. The backend asks the host `claude.status { refresh }` through the WIT `claude` interface.
6. If `refresh` is true, the host asks the source `status(true)`.
7. The source runs `providers.detect()` again, which takes about 10 s.
8. If `refresh` is false, the host asks `status(false)` and gets the last detection.
9. `ServerClaudeStatus` answers `{ cli, plan }`, from the provider admin and the stored plan reports.
10. The host returns the JSON text to the backend.
11. The backend answers the view with `{ cli }`.
12. The view calls `status.read`, with `fresh` to bypass the shared read.
13. The shell relays it as `plugin.call`.
14. The server passes it to the host.
15. The host calls the backend.
16. If the status was read less than 60 s ago and `fresh` is not set, the backend answers with the shared `{ status, readAt }` and touches no network.
17. Otherwise it sends `GET /api/v2/summary.json` to `status.claude.com` over `wasi:http`, with one 12 s budget for the whole request. The runner checks the host against the network grant.
18. The status page answers HTTP 200 with the summary.
19. The backend answers the view with `{ status, readAt }`.
20. When the person changes the setting, the host sends the backend the notification `papote/settings.changed { settings }`.
21. The backend sends `view.event { name: settings, data: { refreshMinutes } }` through `host.notify`.
22. The host relays it to the server.
23. The server sends `plugin.event` to the shell.
24. The shell posts `notice { name: settings, data }` to the panel's worker, which reads again at the new interval. Before that, the note says the view reads again every `statusRefreshMinutes`, 5 by default.

`claude.status` is answered for any wasm plugin's runner and has no gate: the answer holds no credential (`crates/papote-plugin-host/src/requests.rs`). The core adapter is `ServerClaudeStatus` in `crates/papote-server/src/claude_status.rs`, over the provider admin's last detection and the latest plan report among the stored conversations (headers only, never messages).

## Sequence 4: the list changes, and the Assistant writes

When another plugin is added or removed, or one fails or recovers, the host tells the running owner of a view slot that its list may have changed. And the Assistant reaches the Dashboard through its tools, which is the same file and the same `changed` event as the person's clicks.

```mermaid
sequenceDiagram
  autonumber
  box rgba(147,51,234,0.15) Plugin view, in a shell worker
    participant WD as Worker: Dashboard view
  end
  box rgba(37,99,235,0.15) Front: shell
    participant Sh as Shell
  end
  box rgba(22,163,74,0.15) Back: server, core, host
    participant Srv as papote-server
    participant Eng as Engine (papote-core)
    participant Host as Plugin host
  end
  box rgba(147,51,234,0.15) Plugin backend
    participant D as dashboard.wasm
  end

  Sh->>Srv: plugin.add { workspace, plugin: claude, plan }
  Srv->>Host: add
  Host->>D: slot.changed { slot: dashboard.panel }
  Note over Host,D: sent only to a running owner, a stopped one asks slot.list when it starts
  D->>D: outbox view.event { name: contributions }
  D->>Host: notify view.event
  Host->>Srv: relayed
  Srv-->>Sh: plugin.event { plugin: dashboard, name: contributions }
  Sh-->>WD: notice { name: contributions }
  WD->>Sh: call contributions.list
  Note over WD,D: contributions.list calls slot.list again, as in sequence 2

  Eng->>Host: call tool add_panel { plugin: claude, panel: status }
  Host->>D: tools/call { name: add_panel, arguments }
  D->>Host: slot.list { slot: dashboard.panel } to check the lent panel
  Host-->>D: contributions
  D->>D: change dashboards.json
  D-->>Host: result, isError false
  D->>Host: notify view.event { name: changed }
  Host->>Srv: relayed
  Srv-->>Sh: plugin.event { plugin: dashboard, name: changed }
  Sh-->>WD: notice { name: changed, data: { version } }
  WD->>Sh: call dashboards.read
```

Steps, numbered as in the diagram:

1. The person adds Claude to the workspace: the shell sends `plugin.add { workspace, plugin: claude, plan }`.
2. The server passes it to the host.
3. The host tells the running owner of a view slot that its list may have changed: `slot.changed { slot: dashboard.panel }` to the Dashboard backend (`crates/papote-plugin-host/src/slot_lists.rs`). A stopped owner is not sent it.
4. The backend queues a `view.event { name: contributions }` in its outbox.
5. The backend sends it to the host with `host.notify`.
6. The host relays it to the server.
7. The server sends `plugin.event` to the shell.
8. The shell posts `notice { name: contributions }` to the Dashboard's worker.
9. The view calls `contributions.list` again, which calls `slot.list` as in sequence 2.
10. The Assistant's tool call reaches the host from the engine: `add_panel { plugin: claude, panel: status }`.
11. The host sends the backend `tools/call { name: add_panel, arguments }`.
12. The backend asks `slot.list { slot: dashboard.panel }` to check the panel is really lent.
13. The host answers with the contributions.
14. The backend changes `dashboards.json`.
15. The backend answers the tool call with a result, `isError` false.
16. The backend notifies `view.event { name: changed }`.
17. The host relays it to the server.
18. The server sends `plugin.event` to the shell.
19. The shell posts `notice { name: changed, data: { version } }` to the worker, whose version now differs from the page's.
20. The view calls `dashboards.read` and draws the Assistant's change.

The manifest's `confirm` marks the three removals `hard-to-undo` and the other changes `changes-workspace`, so the Assistant's calls pass a confirmation (see [[Agent–user interaction]]). The tool path is `tools/call { name, arguments }` from `crates/papote-plugin-host/src/api.rs`.

## What is the same for every plugin

Reading the two plugins side by side gives the rules the architecture rests on:

1. **A manifest and a grant decide everything.** The runner is started from the grant recorded when the plugin was added, never from the manifest on disk ([[Plugin sandbox]]). The Dashboard can write one folder; Claude can reach one host. Neither can read the other's.
2. **One WIT world, one export.** The component exports `papote:plugin/rpc` `handle(message) -> option<string>` and imports `host`, `process`, `secrets`, `settings`, `slots` and `claude` (`crates/papote-plugin-runner/wit/plugin.wit`). Dashboard uses `host.notify`, `settings.get` and `slots.contributions`; Claude uses `host.notify`, `settings.get` and `claude.status`, plus `wasi:http`.
3. **Backend and view speak one protocol.** The backend answers MCP `initialize`, `tools/list`, `tools/call` and plain handler methods named by the views. The view side is a Web Worker with a fixed message set (`init`, `context`, `event`, `notice`, `result`, `ping`, `toast-action`, `error`, `dispose` from the shell; `mutations`, `call`, `toast`, `navigate`, `config`, `announce`, `command`, `pong`, `error` from the worker, in `shell/src/plugins/protocol.ts`). The watchdog stops a worker that does not answer a `ping` within 10 s. See [[Remote rendering]].
4. **The core stays free of IO.** `papote-core` defines the ports (`ClaudeStatusSource`, `Store`, `PluginHost`); `papote-server` and `papote-plugin-host` implement them. That is why `claude.status` is a trait in core and an adapter in the server.

Plugins have no plugin-to-plugin call: the Dashboard only uses the *view* slot path (`slot.list`). See [[Plugin isolation]].
