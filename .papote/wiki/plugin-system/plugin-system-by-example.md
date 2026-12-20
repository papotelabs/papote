# Plugin system › By example

Two bundled plugins that fit together: Dashboard offers a slot, Claude fills it. Read them with [[Plugin system › Manifest]] open to see each key at work. Both use a wasm backend; the power plugin `json-editor` is the contrast at the end. Part of [[Plugin system]].

**Checked against the code on 2026-12-18.**

## Dashboard

[plugin.json](file:plugins/dashboard/plugin.json): a wasm backend `dist/backend/dashboard.wasm`. Its panels and the panels others lend are on [[Dashboard plugin]].

| Key | What it does here |
|---|---|
| `permissions` | `files.write:${workspace}/.papote/dashboard` (its one file, `dashboards.json`), `capability:automation` (automated notes) and `capability:conversations.read` (the conversation panels, small) |
| `tools` | Thirteen agent tools by bare name, each with a size: reads are `small` by default, edits `medium`, deletes `large` |
| `settings` | Four integer limits (dashboards, panels, saved size, automated output); the backend gets them in `initialize` |
| `offer.panel` | The slot `dashboard.panel`: `kind: many`, accepts a `view`, a `context` the panel is given (`instance`, `dashboard`, `columns`, `rows`, `config`) and `entry` fields a contributor may add (`description`, `width`, `height`) |
| `contribute` | `shell.tab` (`dist/views/dashboard.js`), three `shell.command` entries that send an `event` to the view, and `shell.search` with the handler `search` |

The tab view lays out the grid. For a lent panel it places a `ui-slot` with `slot: "dashboard.panel"` and `contribution: "<plugin>.<id>"` ([frame.ts](file:plugins/dashboard/views/frame.ts)); the shell starts the contributor's view in its own worker and passes the `context`. The view asks its backend for the offered panels with the handler `contributions.list`, which asks the core for `slot.list` and checks a saved panel against the answer ([slot_list.rs](file:plugins/dashboard/backend/src/slot_list.rs)); when the offers change the core sends `slot.changed` and the backend tells the view with an event.

## Claude

[plugin.json](file:plugins/claude/plugin.json): a wasm backend `dist/backend/claude.wasm` and no tools.

| Key | What it does here |
|---|---|
| `permissions` | `network:https://status.claude.com`, nothing else |
| `settings` | `statusRefreshMinutes`, read by the views and pushed as the event `settings` when it changes |
| `contribute` | `shell.tab` (`dist/views/claude.js`) and `dashboard.panel`, Dashboard's slot, with `view: dist/views/panel.js`, `width: 2`, `height: "fit"` |

The backend ([plugin.rs](file:plugins/claude/backend/src/plugin.rs)) answers four handlers, each read by the views on its own so one failure hides nothing: `cli.inspect`, `quota.read`, `status.read` and `settings.read`. The first two ask the core for `claude.status`, a call a wasm plugin may make with no grant item; `status.read` is a GET of the status page through the runner, which checks it against the `network` grant.

## How a call travels

```mermaid
sequenceDiagram
    participant D as Dashboard tab
    participant P as Claude panel (worker)
    participant C as Core
    participant B as Claude backend
    D->>C: plugin.call contributions.list
    C-->>D: offered panels
    D->>P: ui-slot with context
    P->>C: plugin.call status.read
    C->>B: status.read (JSON-RPC)
    B-->>C: status, readAt
    C-->>P: result
```

The first call goes to the Dashboard's backend, the second to Claude's. The panel never reaches the Claude backend or the Dashboard directly: its call goes through the client and the core ([[Backend › Calls between the parts]]). The Dashboard's own tools travel the other way: an agent calls `dashboard__add_panel`, the core asks the approval level about its size, then sends `tools/call` to the backend ([[Calls between agents and plugins]]).

## The power plugin contrast

[json-editor](file:plugins/examples/json-editor/plugin.json) is the example the guide gives an agent ([[Plugin system › Writing a plugin with an agent]]). It has `"power": true`, a native backend `["node", "backend.mjs"]` with `program:node` declared, one tool `summary`, a `shell.tab` and a `dashboard.panel` entry, both `"runtime": "page"`. Its backend tells its views a file changed with `view.event`, as Claude's does with `settings`. Where Dashboard and Claude run in the sandbox, it runs as the person ([[Plugin isolation]]).
