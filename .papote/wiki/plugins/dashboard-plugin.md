# Dashboard plugin

The Dashboard plugin gives a workspace a page of **panels** on a grid: the person's own notes and todos, and small views that other plugins lend (a run list, a branch summary). A workspace may hold several dashboards, each with a name and an icon. It is for the person who wants to see what matters in a workspace on one page, and for plugin authors who want a place for a small view that is not a tab.

The plugin lives in `plugins/dashboard`: a Rust `wasm` backend (`backend/`), the tab's view (`views/`), tests (`test/`, `backend/src/tests.rs`) and one table of placing cases, `shared/layout-cases.json`, run by both the view's and the backend's tests.

## How it fits Papote's plugin model
A plugin never draws its own window: it declares what it lends and the shell places it in a slot ([[Plugin anatomy]]). A dashboard is a place where one plugin hosts views lent by others, the case [[Plugin runtime]] describes as a slot that a plugin offers: the owner places the slot, the shell runs each contributor's view **in its own worker** and draws it in place, and **the owner never sees the contributor's code or tree**.

```mermaid
flowchart LR
    T["Dashboard tab<br/>(view in a worker)"] -->|"ui-slot dashboard.panel<br/>+ contribution + context"| S[App shell]
    S -->|"one worker per panel"| P1["Runs panel<br/>(Runner's view)"]
    S --> P2["Branch panel<br/>(Git's view)"]
    T -->|call| B["Dashboard backend<br/>(wasm)"]
    B -->|".papote/dashboard/ in the workspace"| D[(Workspace folder)]
    C[Core] -->|"slot.list: who offers what"| B
    C -.->|"slot.changed"| B
    classDef shell fill:#6496f026,stroke:#6496f0
    classDef slot fill:#f0b43c26,stroke:#f0b43c
    classDef core fill:#5abe7826,stroke:#5abe78
    classDef plugin fill:#c86ec826,stroke:#c86ec8
    class S shell
    class T,P1,P2 slot
    class C core
    class B,D plugin
```

**The dashboard owns the layout; each panel owns its content.** The dashboard stores where a panel is and how big it is, and the shell draws what the panel's plugin sends. The dashboard cannot read a panel, and a panel cannot read the layout or another panel. A panel gets no more reach than its own plugin has: it calls its own backend and nothing else ([[Plugin isolation]]).

The pieces the core, the shell and the SDK provide for it:

| Piece | What it is |
|---|---|
| `offer.<name>.entry` | The fields a contribution to a `view` slot may carry beyond the common ones ([The slot](#the-slot)) |
| `slot.list`, `slot.changed` | How the owner learns who contributes ([How the dashboard learns the list](#how-the-dashboard-learns-the-list)) |
| `ui-slot` with `contribution` | Hosts one contributor's view inside a view of the slot's owner ([How a panel is drawn](#how-a-panel-is-drawn)) |
| `ui-grid` `editable`, `ui-grid-cell`, `ui-grid-handle` | The grid and its dragging, see [[Grid widget]] |
| `saveConfig` | A hosted view writes its settings back to the host ([The slot](#the-slot)) |
| `tools` sizes | `medium` for the tools that change dashboards, `large` for the removals; the approval level decides whether a call asks first ([[Plugin manifest]]) |
| `announce`, `workspaceLink`, `ui-panel`, `ui-tabs` `key`, a wrapping `ui-listbox` `detail` | View toolkit and widgets the plugin uses ([[Plugin SDK]], [[Widgets]]) |

## Lending a panel
### The slot
The dashboard offers one **many** slot with view contributions, `dashboard.panel`:

```json
"offer": {
  "panel": {
    "kind": "many",
    "accepts": "view",
    "context": { "instance": "string", "dashboard": "string", "columns": "number", "rows": "string", "config": "object" },
    "entry": { "description": "string", "width": "integer", "height": ["integer", "string"] }
  }
}
```

`entry` lists the fields a contribution may carry beyond the ones every view contribution has, each with a type or a list of types (`height` is `"fit"` or a number of rows). Every `entry` field is optional in a contribution; one of the wrong type leaves that contribution out of `slot.list`, named in its `errors`. The core checks only the type: the ranges (1 to 4 columns, 1 to 8 rows) are the dashboard's to check.

`context` is what the dashboard passes to the panel's view:

| Field | Meaning |
|---|---|
| `instance` | The panel's own id on this dashboard (`p_…`). The same plugin may be on a dashboard many times, each with its own `instance` |
| `dashboard` | The id of the dashboard |
| `columns`, `rows` | The size the panel was given: 1 to 4 columns, `fit` or 1 to 8 rows. The panel redraws when they change (a `context` message, [[Remote rendering]]) |
| `config` | The panel's own saved settings, a JSON object the dashboard keeps with the layout, at most 16 KiB (a setting). It lives in a file that may come from git, so a contributor treats it as **untrusted input** |

**Writing `config` back.** The panel calls `saveConfig(config)` (view toolkit), which posts `{ t: "config", id, config }`. The shell relays it to the dashboard's view, the only view that holds the layout, as the hosting `ui-slot`'s event **`config { request, config }`**. The dashboard checks the size, saves it as any layout change ([Storage](#storage)) and answers with the slot's command **`config-result { request, error? }`**: no `error` once saved (the new config then reaches the panel in `context`), else one line the panel can show ("Too large: at most 16 KB."). The panel's promise settles with it: resolved, or a `CallError` `refused` with that line; `no-host` when the hosting view does not listen to `config` (or the view is not hosted); `timeout` after 15 s without an answer. At most 8 wait per slot. The shell refuses a hosted view whose whole `context` (config plus `instance`, `dashboard`, `columns`, `rows`) passes 20,480 bytes (`OWNED_SLOT_CONTEXT_MAX_BYTES`), so the dashboard refuses a save that would pass it before sending it; with the default 16 KB a config is refused by the plugin first.

The panel is **a view in a worker like any other**: `init` carries `slot: "dashboard.panel"`, the `context` above, `theme`, `locale` and `size` (the class of the panel's own box). A panel draws **only its content**: no frame, no heading at the frame's level, no padding around it, so every panel sits in the same frame.

**Where the panel is** *(built 2026-12-10)*. The workspace is not in `context`: like every worker view's, the panel's `init` carries `workspace` `{ slug, name }` (the hosting tab's workspace, the name as when the panel started) and `plugin`, the **lending** plugin's id (`runner`), not the dashboard's. The panel reads them with `viewWorkspace()` and builds its settings link with `settingsRoute(key?)` ([[Plugin SDK#Where the view is]]).

**Leaving the panel** *(built 2026-12-10)*. A panel's `navigate { route }` moves the address itself, straight to the router, never through the dashboard's view: to its own plugin's tab (`/w/dev/runner/runs/r1`, or `papote:runner/runs/r1` without the slug), to any other page of the workspace (`/w/dev/files/src/main.rs`), or to a settings page (`papote:settings/plugins/runner#setting-token`, `/settings/plugins/runner?ws=dev#setting-token`). Its `path` and `query` are ignored (they are a tab's own part of the address), and a route out of the app is answered with `bad-navigate`. A `ui-link` in the panel follows the same routes. Test: `shell/test/panelNavigate.test.ts`.

### What a contributor writes
In its own `plugin.json`, one entry per panel. The contributor's manifest reader checks only `view` (a `.js` or `.mjs` module inside the plugin, whose file must exist); the rest is read against the dashboard's offer when the list is asked:

```json
"contribute": {
  "dashboard.panel": [
    { "id": "runs", "title": "Runs", "icon": "play",
      "description": "The latest runs and their state.",
      "view": "panels/runs.js", "width": 2, "height": 3 }
  ]
}
```

| Field | Meaning |
|---|---|
| `id` | Required. Bare, unique in the plugin's list for the slot; a second entry with the same id is left out. Outside the plugin the panel is `<plugin>.<id>`: `runner.runs` |
| `title`, `icon` | Optional. The panel's name in the chooser and its frame title (the dashboard falls back on the id); a Lucide name or the plugin's `.svg` |
| `description` | One sentence in the chooser (`string`) |
| `view` | Required. A module path, as any view |
| `width`, `height` | The size it gets when added: 1 to 4 columns; `"fit"` or 1 to 8 rows |
| `when` | The usual structured conditions ([[Plugin manifest]]), judged by the core: `setting` and `workspaceHas`; a panel whose `when` is false is not offered. `file` and `context` leave the entry out, named in `errors` |
| `priority` | An integer, 0 when absent: order in the chooser, higher first; the person's order wins. `before` and `after` order a chain only and are not read here |

- **A soft dependency.** The contribution is inactive while the dashboard plugin is absent or off, without error. The contributor needs nothing else of the dashboard.
- **No handler.** A panel reaches its own backend the way any view does, with `call`; the dashboard never calls the panel's plugin.
- **Switching a panel off** is done with the toggle every contribution has, in the contributor plugin's settings. The Dashboard's own settings do not switch lent panels.
- **Examples:** the Runner plugin's last runs ([[Runner plugin#The Dashboard panel]]), Git's **Branch** panel, and the **Claude** panel (service status and plan quota), described on [[Claude plugin]]. The demo plugin lends **`demo.rolls`**, *Dice rolls* (`plugins/demo/views/panel.ts`): its dice setting is kept in `config` as `{ dice }`, read as untrusted, written with `saveConfig`.

### How the dashboard learns the list
A wasm backend calls the WIT import **`papote:plugin/slots`.`contributions`** (`list` is a WIT keyword), `contributions(params: string) -> result<string, string>`, the params and the answer as JSON text. It is answered for the slot's **owner only** (as `slot.call` is):

```json
{ "method": "slot.list", "params": { "slot": "dashboard.panel" } }
```

Answer (`SlotListAnswer` in `bindings/`):

```json
{ "contributions": [ { "plugin": "runner", "id": "runs", "title": "Runs", "icon": "play",
    "view": "panels/runs.js", "priority": 0,
    "entry": { "description": "…", "width": 2, "height": 3 } } ],
  "unavailable": [ { "plugin": "git", "reason": "failed", "message": "…" } ],
  "errors": [ { "plugin": "runner", "contribution": "old", "message": "\"width\" must be integer" } ],
  "plugins": [ { "id": "dashboard", "name": "Dashboard" }, { "id": "runner", "name": "Runner" },
    { "id": "git", "name": "Git" } ],
  "withheld": [ { "plugin": "runner", "id": "svn", "reason": "when" } ],
  "notAdded": [ { "id": "demo", "name": "Demo" } ] }
```

- **`contributions`**: of the plugins **added in this workspace** that have not failed, the entries whose `when` holds, ordered by `priority` (higher first), then the order the plugins were added, then their manifests'. The offer's `entry` fields are **nested under `entry`** (an absent one is not there; one the offer does not declare is dropped). `title` and `icon` are absent when the contributor gave none. The dashboard's own entries are listed too, if it has any.
- **`unavailable`**: an added plugin that contributes to the slot and whose backend has failed, `reason: "failed"` with its error. A plugin that contributes nothing to the slot is not named.
- **`plugins`**: **every plugin added in this workspace**, the dashboard included, `{ id, name }` in the order added, whether it lends to the slot or not. It gives the display name for a chooser group, a frame and a state, and says which plugins are added at all, so a saved panel of a plugin absent from it is **Not added**.
- **`notAdded`**: the plugins the core knows (found in its plugin folders, with a manifest that reads) that are **not added** here. It only names a saved panel of a plugin since removed ("The Demo plugin is not added") instead of its bare id; being in it never means added. A plugin the core does not know is in neither list, and the panel shows its id.
- **`withheld`**: a well-formed entry of an added plugin that has not failed, not offered now, with why: `reason: "when"` (its `when` is false). The contribution toggles are not built yet, so there is no `"off"` reason.
- **`errors`**: an entry the core cannot use (no `id` or `view`, an id twice, an `entry` field of the wrong type, an empty `title`, a `when` with `file` or `context`), named by its id or `#<index>`.
- **Refused whole** (a JSON-RPC error): a slot not starting with `<caller id>.` or not offered by the caller (`-32001`); a `data` slot or a menu (`-32602`: a data slot is called with `slot.call`); params other than `{ slot }` (`-32602`).

The fields `plugins`, `withheld` and `notAdded` read as `[]` when absent.

**A saved panel `<plugin>.<id>` reads its state off one answer**, in this order: `plugin` not in `plugins`, **Not added**; in `unavailable`, **Plugin failed**; in `contributions`, drawn; in `withheld`, **Switched off**; in `errors`, drawn as *No longer offered* with the core's reason; else **No longer offered**. The backend reads the same answer (`backend/src/slot_list.rs`): `add_panel` refuses a lent panel saying which of these it is.

**One answer covers every plugin**, so the chooser has a single loading state for the whole list. The core sends the notification **`slot.changed` `{ slot }`** to the owner's **running** process, once per view slot of its that the changed plugin fills, when a plugin is added, removed or reordered (every running owner is told, since `plugins` changed), fails or leaves the failed state, is reloaded, its settings change (`when.setting`), or the workspace's folder changes (`when.workspaceHas`). An owner not running is not told: it asks when it starts. A wasm owner receives it through `rpc.handle` like any notification. The dashboard's backend relays the list to its view with `call` and a `view.event` (at most 64 KiB, [[Plugin runtime]]).

Code: `crates/papote-core/src/plugin/{offer,slot_view,slot_list}.rs`, `crates/papote-plugin-host/src/slot_lists.rs`.

### How a panel is drawn
The dashboard's view places a frame (drawn with `ui-panel`, `ui-stack`, `ui-row`, `ui-menu`) and, inside it, `<ui-slot slot="dashboard.panel" contribution="runner.runs" context='{"instance":"p_…","columns":2,"rows":"3","dashboard":"d_…","config":{}}'>`. `contribution` names the one contributor to run in the slot. The shell finds the module through **`slotViews`**, `[ { slot, id, title?, icon?, view } ]` (`SlotViewEntry` in `bindings/`), carried by each added plugin's view on `workspace/<slug>/plugins`: `runner.runs` is the entry of `runner`'s `slotViews` with `slot: "dashboard.panel"` and `id: "runs"`, and its `view` loads through `plugin.view` like any declared view.

- The shell runs the panel only inside a view of the slot's owner (the slot id's prefix is the hosting plugin's id). A `ui-slot` naming a slot of another plugin draws `fallback` (`data-slot-state="not-hosted"`).
- A different `contribution` starts another worker; a changed `context` is sent to the same one. The panel's plugin is kept from the idle stop while the panel is shown, as for a tab.
- When the contributor is not added or lends no such view, the slot draws `fallback` (`data-slot-state="empty"`; `loading` while the plugins are read).
- The shell does not judge `when` or a failed plugin: the dashboard knows them from `slot.list`.
- The shell deep-copies `context` and event payloads before posting them to a worker (`plainCopy` in `shell/src/plugins/runtime.ts`), since a nested object of a Solid store cannot be cloned.

The whole contract is on [[Remote rendering]]. Code: `packages/plugin/src/{slot,display,components,protocol}.ts`, `shell/src/plugins/{slotViews,slotConfig,runtime,protocol,components}.ts`, `shell/src/ui/plugins/{RemoteHostedSlot,RemoteSlot,RemoteView,RemoteGrid}.tsx`.

## Dashboards
- **A dashboard** has an `id` (`d_…`), a `name`, an `icon` and its panels. A workspace has at least one. **All are equal:** the first in the order is what the tab's root address shows; any may be renamed, reordered or deleted while another remains.
- **The bar** above the page lists the dashboards (`ui-tabs`, icon and name) with **New dashboard**; the current one is marked. Below 48 rem it is a picker. **Reorder by the keyboard:** **Alt+←** moves the **focused** name earlier and **Alt+→** later (from the `ui-tabs` `key` event), and says where it went ("Dashboard 2 moved to place 1."). The shell's own Ctrl+Shift+←/→ and dragging a name move the focused one too (`reorder`); the plugin does not announce those. Moving the first dashboard while the address names none writes its id into the address, so it stays shown.
- **Details dialog** (*Rename or change icon*): name and icon. The icon list holds 19 names the shell draws, `layout-dashboard` first. **Delete** asks, says how many panels go with it and how many todo items ("Delete Dashboard 2? Its 5 panels and 12 todo items are deleted too."), and cannot remove the last one ("This is the workspace's only dashboard: it cannot be deleted."). A panel's todo list lives in its `config`, so it goes with the panel.
- **Ids:** `d_` for a dashboard and `p_` for a panel, then a ULID; a todo's is `t_…`. A name is never an id: a rename does not break a link.
- **Limit:** the most dashboards is a setting, default **9**.
- **The first dashboard** of a workspace is named **"Dashboard"**; without the file the backend reads one dashboard, `d_first`, and writes it on the first change. **A new dashboard** is empty, named "Dashboard 2", "Dashboard 3"… by the next number no other has taken.

## Layout
- **A panel** is placed by `column` (1 to 4) and `row` (1 to 1000), with `width` 1 to 4 and `height` `"fit"` or 1 to 8. A `fit` panel is one row high and grows with its content; a fixed-height panel scrolls inside its box, as a focusable, labelled group ("Runs, scrollable").
- **The placing algorithm** is pure functions (`placed`, `placePanel`, `resizePanel`, `removePanel`, `movePanel`, `emptySlots`) in `views/layout.ts`, also written in the backend (`backend/src/layout.rs`), since a tool can run with no dashboard open. One table of cases, `shared/layout-cases.json`, tests both. The panel being placed stays where it is put, every other goes down until it is clear; a panel is kept inside the grid; empty cells are merged into runs, joined across rows when they line up, with one full row after the last. A move or resize that would put a panel below row 1000 is refused and changes nothing: in the backend (`layout.rs`) and in the view alike (`settle` in `shared/layout.ts` throws `NoRoom`), where the page shows and announces "Could not save the layout: There is no room: a panel would go below the grid's last row." (assertive) and sends nothing. The pencil menu and a drop both go through it. There is no operation that removes a slot's rows.
- **Where the code runs.** The view computes the layout and passes it to the shell's `ui-grid` as child positions (`column`, `row`, `columns`, `rows`), so the shell needs no knowledge of dashboards. The grid is drawn with `fixedRows`; every panel is a keyed `ui-grid-cell` with its `label`, its title is the cell's `ui-grid-handle`.
- **Columns:** **one column below 48 rem, four columns from 48 rem up** (the line between *compact* and *regular*, [[App shell and workspace]]). In the one-column layout panels are in reading order, every width is ignored, there is one empty slot after the last panel, and **dragging is not offered** (the menu moves a panel).
- **Empty slots:** free runs of cells are drawn as one big **Add a panel** button each, which opens the chooser on that slot, and the chooser sizes a new panel to the slot.
- **The frame's pencil is the size-and-place menu.** It opens **Width** (Quarter, Half, Three quarters, Full), **Height** (Fits its content, 1 row … 8 rows), **Move earlier**, **Move later**, **Remove**; right-click and the Menu key open the same. It is the same on every panel; a Note's own text is edited with **Edit text** ([Note](#note)).
- **Announced:** each change of the pencil menu once saved ("Todos: width Half.", "Runs moved to place 2.", "Todos removed.") and Alt+←/→ on the bar are said through `announce`; a change not saved says the page's error, `assertive`. A grid drop is said by the shell's grid, not by the plugin.
- **Look:** each panel is a `ui-panel` in its `ui-grid-cell`, labelled by its title ("Runs, lent by Runner" when lent, "Runs, from Runner" when missing), `lent` for a drawn panel of another plugin, `missing` (dashed, no band) for one not drawn. Its head is a row with the title, the plugin's badge and the buttons, then a `ui-divider`, then the body (in a `ui-scroll` when the height is fixed).
- **A change is saved as it is made**, with the failure shown in the page ("Could not save the layout: … The dashboard shows the last saved layout.").

### Dragging
The editable grid (pointer, touch, keyboard pick-up, the outline, the `move` and `resize` events) is described on [[Grid widget]]. The plugin is `editable` when the file is writable and the page is not compact, with `maxRows` 8. A `move { key, column, row }` runs `placePanel` with the panel's own width (not `movePanel`, which is the menu's swap); a `resize { key, columns, rows }` runs `resizePanel`. Both payloads are read as untrusted (`views/drop.ts`): the column is clamped to 1–4 and the row to 1–1000, the width to 1–4 and the height to `"fit"` or 1–8, anything else is ignored. A panel not on the dashboard, or a drop whose placed layout equals the saved one, saves nothing; otherwise the whole dashboard is saved through the page's `commit`.

A redraw keeps the panel just moved (by a drop or by Move earlier/later) in the tree even when its place in the reading order changes, so its title keeps the keyboard focus and a lent panel's worker is not restarted (`keptInOrder` in `views/grid.ts`). Other panels whose place in the reading order changes are drawn again (their worker restarted); a resize or a move that keeps the order updates the cell in place. A panel going between `fit` and a fixed height keeps its cell and head; only its body is built again.

## Storage
The dashboards are **a file in the workspace folder**, written by the dashboard's backend: **`<workspace folder>/.papote/dashboard/dashboards.json`**, one file for layouts, notes and todo lists alike (each panel's text or list is in its `config`). The folder is named by the plugin's id and sits beside `.papote/settings/`, `.papote/agents/` and `.papote/work/` ([[Plugin manifest]]). It is not `.papote/settings/dashboard.json`: that file is the core's, a flat object of scalars and string lists, and a layout is nested.

```json
{
  "version": 1,
  "dashboards": [
    { "id": "d_01JD…", "name": "Dashboard", "icon": "layout-dashboard",
      "panels": [
        { "id": "p_01JD…", "plugin": "runner", "panel": "runs", "title": "Runs",
          "width": 2, "height": 3, "column": 1, "row": 1, "config": {} },
        { "id": "p_01JE…", "plugin": "dashboard", "panel": "note", "title": "Notes",
          "width": 2, "height": "fit", "column": 3, "row": 1, "config": { "text": "…" } }
      ] }
  ]
}
```

- **A saved panel refers to a contribution** by `plugin` and `panel`, and is the person's data, not the plugin's. `title` is the last title shown, which names a panel whose plugin is gone ([Panel states](#panel-states)); a plugin's relabel is not written into the person's file until the person edits the panel.
- **The permission** is **`files.write:${workspace}/.papote/dashboard`** (the list form of `permissions`): one folder, not `${workspace}` ([[Plugin manifest]]; a `files.write` root is pre-opened read-write, so it also reads). It is not a *large* permission (that list is of programs). The add card shows the root `${workspace}/.papote/dashboard`, read and write. The runner creates the granted folder when the plugin starts; the file is written on the first change. Nothing is kept in `${data}`.
- **No workspace folder.** A `wasm` plugin whose grant names `${workspace}` does not start in a workspace with no folder, and the add card flags the root (`unusableHere`, `noFolder`). So **no folder, no dashboards**: the tab shows the core's own text that the plugin needs the folder and where to set it (**Settings › This workspace › Folder**). While the folder is **gone** the plugin does not start either: the core's "folder gone" state shows in the tab, with **Locate it…** and **Create it again** ([[App shell and workspace]]).
- **Reading** treats the file as untrusted: an unknown key, a wrong type or range makes it unreadable; so does a file over 1 MiB. **Writing uses the same size check** (`store::too_large`): a change is serialised once and a text over 1 MiB is refused before anything is written ("nothing is saved"), so the plugin cannot write a file its own reader then refuses.
- **Writes** go through the backend, one at a time (a component takes one message at a time), by a temporary file and a rename (`save` removes stale `.dashboards.json.*.tmp` files), pretty-printed with sorted keys, so a diff in git is small. The view sends the **whole dashboard** it changed with the **version** it read: **the first 12 hex digits of the SHA-256 of the file's content** (`""` while the file is missing), not a counter kept in the file, which would change on every save and clash on every merge. A write over a file whose content has changed is answered `{ conflict: { version } }` ("changed since you read it") and the view reloads. A todo change is a small backend operation instead ([Todos](#todos)).
- **`Dashboard::change`** is the one path of every change. It compares the caller's version with the file's hash before applying (an empty version matches a missing file) for `dashboard.save`, `.create`, `.delete`, `dashboards.order` and the six layout tools **given a `version`**. A layout tool called without a version is not checked, and todo operations take none, by design. It re-parses what it is about to write and refuses ("…would make the dashboards file unreadable… nothing is saved") if its own reader would refuse it, so the file cannot be written unreadable.
- **Backend handlers:** `dashboards.read`, `dashboard.save { version, dashboard }`, `dashboard.create`, `dashboard.delete`, `dashboards.order { version, ids }`, `todo.add`/`set`/`remove`/`clear-done { instance, … }`, `contributions.list` (relays `slot.list`), `search` (the `shell.search` provider). Events to the view: `changed { version }` after each write, `contributions` on `slot.changed`, `limits` on a settings change.
- **Following another window and outside changes.** After a good write the backend sends `view.event` `changed` `{ version }` to every running view of the plugin in that workspace, so a second window follows. A change made **outside the plugin** (a `git pull`, the person's editor, the Files plugin's tools) is seen in two ways: the version check refuses the next write over it, and the view reads the file again **when the tab is shown**. An edit in progress (a Note being typed, a drag) is kept when a `changed` event arrives, and the view reads again after it.
- **Team sharing.** Whether `.papote/dashboard/` is committed is the team's decision: a team that commits it shares dashboards, notes and todos; one that does not adds the folder to `.gitignore`.
- **Conflicts and merges.** The file is plain JSON with a stable key order, so two people adding different panels merge in git without a conflict, and two who changed one panel conflict as on any file. A file left with **conflict markers is not JSON**: it is **unreadable**, never repaired or rewritten.
- **A file that cannot be read** (not JSON, conflict markers, a newer `version`, over 1 MiB) is **not rewritten**: the page says so, shows an empty dashboard read-only and offers **Try again** and **Open the file's folder** (`papote:files/.papote/dashboard`, which needs the Files plugin).
- **What a cloned repository can bring.** The file may arrive with the repository, so it is untrusted until read:

  | From the file | Effect |
  |---|---|
  | Dashboards, layouts, notes, todos | Apply at once: data the person sees, and nothing runs |
  | A panel naming a plugin that is not added | Shows **Not added**, with **Add it…**; it installs nothing, and the grant never comes from the file |
  | A lent panel's `config` | Goes to that panel's view, which runs with its own plugin's grants; it widens nothing, and the contributor treats it as untrusted input |

- **No secrets.** The plugin stores none; a note or a todo is plain text in a file that may be committed.

## Built-in panels
The plugin ships two panel kinds, drawn **inside the dashboard's own view worker** as plain components, not as contributions: they are the plugin's own trusted code, and a worker each would cost many workers on a full page. They are in the chooser under the plugin's own name, "Dashboard".

### Note
Markdown the person writes, shown rendered with `ui-markdown` (which sends links to the shell; an image of the workspace shows at once, an `https:` one after a click, [[Remote rendering#`ui-markdown`, a Markdown document]]). The text is edited with an **Edit text** button inside the panel, not with the frame's pencil. **Edit text** swaps the panel to a title and a text area (`ui-text-area`; **Save**, **Cancel**, Escape cancels); a new Note opens on its text; "Nothing written yet." when empty. The text is in the panel's `config`; a note over `ui-markdown`'s 512 KiB cut, and a save that makes `config` bigger than its 16 KiB limit, is refused with the limit named (a note already over a lowered limit can still shrink).

### Todos
A list: a box to add, a checkbox, a delete button per item, **Clear done**, "3 of 5 done" or "Nothing to do." Items are `{ id, text, done }`. **Each Todos panel has its own list**; two Todos panels hold two lists, and there is no workspace list.

- **Stored in the panel's `config`**, in `dashboards.json`: `"config": { "items": [ { "id": "t_…", "text": "…", "done": false } ] }`. The list moves, is copied and is deleted with its panel in one atomic write; deleting a dashboard deletes its lists with it. The cost: the list shares `config`'s **16 KiB** limit (about 150 items of 100 characters; an add over the limit is refused, "Not added: …", with the limit named), and every todo write rewrites the whole file. The file is pretty-printed with sorted keys, so an item takes several lines in a stable order, and two people adding items in different places merge; two adding at the end of the same list conflict as on any file.
- **A todo change is a small backend operation** (`todo.add`, `todo.set`, `todo.remove`, `todo.clear-done`, each with the panel's `instance`), applied by the backend to the file's current content, not a whole dashboard sent with a version. The backend takes one message at a time, so two windows ticking different items do not refuse each other. `todo.add` answers `{ item: { id, text, done }, version }`; `todo.set` answers `{ id, done, version }`. The same operations serve the Assistant's todo tools.
- **The limit is checked only when a list grows.** Only `todo.add` checks it. A list already over the limit (the person lowered `maxConfigKB`, or the file came with more) can still be ticked, shrunk, cleared of done items and have items removed; so can a Note's text or a panel's `config` that gets smaller. A change that makes the config bigger is the one refused. A tick the backend refuses puts the checkbox back to the saved state.
- **Remove** on a Todos panel that has items asks first ("Remove Todos? Its 5 items are deleted too."); an empty list is removed at once. A Note with text gets the same question.
- The core's deferred todo tool ([[Agent protocol]]) is not this list; it is for an agent's own plan inside a conversation. An agent that must change a person's todos uses the Dashboard's tools.

A save that fails shows "Could not save the todos: …" and keeps the list as it was.

## Panel states
A saved panel always has a frame with its saved title; what is inside says what it is. **A state never deletes a panel**; only **Remove** does, and the panel comes back with its place, size, title and `config` when the cause goes away. A state is written in words and a mark (a badge with an icon), never by colour alone. The plugin is named by its display name from `plugins` (its id when neither `plugins` nor `notAdded` names it). A missing panel's frame is dashed and offers **Remove** only.

| State | Cause | Words, and the way out | Edit |
|---|---|---|---|
| **Loading** | The panel's worker is starting | "Loading Runs…" | all |
| **Failed** | The view threw, stopped answering for 10 s, or broke a limit (`rate-limited`, `batch-too-large`) | The shell's own failure text for the slot with its code, and **Reload** only. Only this panel stops; the others run ([[Plugin runtime]], [[Remote rendering]]) | all |
| **Plugin failed** | The contributor's backend failed to start | "The Runner plugin did not load: <reason>" | all |
| **Not added** | The contributor is not added in this workspace | "This panel comes from the Runner plugin, which this workspace does not use." **Add it…** opens its store page for this workspace (`papote:settings/marketplace/<plugin>`) | remove only |
| **No longer offered** | The plugin is added but no longer lends this panel, or its entry is in `errors` | "The Runner plugin no longer offers this panel." | remove only |
| **Switched off** | The contribution's `when` is false | "This panel is switched off in the Runner plugin's settings." with **Open its settings** (`workspaceLink(["settings", "plugins", id])`, `papote:settings/plugins/<id>`) | remove only |
| **Layout unreadable** | `dashboards.json` cannot be read | "Could not read this workspace's dashboards: …", **Try again** and **Open the file's folder**; an empty dashboard is shown meanwhile, never saved over | none |
| **No folder / folder gone** | The workspace has no folder, or it is gone; the plugin does not start | The core's text for the state ([Storage](#storage)) | none |
| **No such dashboard** | An address names a dashboard that was deleted | "This workspace has no such dashboard; it may have been removed. Open the first one." | none |

## Chooser: Add a panel
Opened by an empty slot's button, by the command **Add a panel**, or by the bar's menu (on the last empty slot). It is a popover on the slot with **one `ui-listbox` per plugin group**, labelled by the plugin's name, the dashboard's own group first, then the others in the order the plugins were added. Each option shows the panel's icon and name, with its sentence and size ("Half · 3 rows") as `detail` on a second line. Choosing an option (Enter, Space, a click) adds the panel at the size the contribution asks for, with a new `instance`; the arrows only move among options. A plugin that is added and has failed shows its group with the reason and no options (`unavailable`). While the list loads the chooser shows **one loading state for the whole list**, "Loading the workspace's plugins…". The chooser cannot preview a panel, since the dashboard never sees a contributor's tree.

## Where it is and how it is addressed
- **A tab**, `shell.tab` with the id `dashboard`, address `/w/<workspace>/dashboard` ([[URL format]]).
- **A dashboard** is the tab's **plugin path**, opaque to the shell: `/w/dev/dashboard/d_01JD3X9A2K`. With no path the tab shows the first dashboard. The view reports a change of dashboard with `navigate`, which pushes a history entry, so Back works; the shell remembers the last dashboard of the tab for the session.
- **Three commands** in Ctrl K, prefixed by the plugin: **Add a panel**, **New dashboard**, **Rename this dashboard…**. They are `event` commands, so they reach the tab's view only while it runs: from Ctrl K with the tab closed they do nothing. No default keys.
- **Dashboards in Ctrl K:** a `shell.search` provider (the backend's `search` handler) lists the dashboards by name.

## Tools for the Assistant
The backend serves 13 MCP tools ([[Agent protocol]]); outside the plugin they are `dashboard.<name>`. Every result is text for the model (JSON). Ids are the ones of [Dashboards](#dashboards): `d_…`, `p_…` and a todo's `t_…`.

| Tool | Changes data | Input | Output |
|---|---|---|---|
| `list_dashboards` | no | none | `{ version, dashboards: [ { id, name, icon, panelCount } ] }` |
| `get_dashboard` | no | `dashboard` | `{ version, id, name, icon, panels: [ { id, plugin, panel, title, column, row, width, height, config } ] }`; a Todos panel's items and a Note's text are in `config` |
| `create_dashboard` | yes | `name`, `icon?` (no `version`: it adds, it changes nothing a stale read could overwrite) | `{ id, version }`; refused at the most-dashboards limit |
| `rename_dashboard` | yes | `dashboard`, `name?`, `icon?`, `version?` | `{ id, name, icon, version }` |
| `delete_dashboard` | yes | `dashboard`, `version?` | `{ deletedPanels, deletedTodoItems, version }`; refused for the last one |
| `add_panel` | yes | `dashboard`, `plugin`, `panel`, `column?`, `row?`, `width?`, `height?`, `version?` | `{ id, column, row, width, height, version }`; the contribution's defaults and the first empty slot when omitted; refused for a contribution not offered (`slot.list`) and at the most-panels limit |
| `move_panel` | yes | `panel`, `column`, `row`, `version?` | `{ result: [ { id, column, row, width, height } ], version }`: one entry per panel whose column, row, width or height changed, the moved panel included; `height` is `"fit"` or 1 to 8. A move that would push a panel below row 1000 is an error ("There is no room: a panel would go below row 1000.") and changes nothing |
| `resize_panel` | yes | `panel`, `width`, `height`, `version?` | as `move_panel`, including the refusal past row 1000 |
| `remove_panel` | yes | `panel`, `version?` | `{ removed: id, deletedTodoItems, version }` |
| `write_note` | yes | `panel` (a Note), `text` | `{ id, bytes, version }`; refused when the text makes the note or `config` bigger than the limits allow, with the limit named |
| `add_todo` | yes | `panel` (a Todos panel), `text` | `{ id, text, done: false, version }` |
| `check_todo` | yes | `panel`, `todo`, `done` (default true) | `{ id, done, version }` |
| `remove_todo` | yes | `panel`, `todo` | `{ removed: id, version }` |

- **Read-only: `list_dashboards` and `get_dashboard`.** They have no size (small); an agent reads freely. An unknown tool name is refused before the file is read (`tools::writes` lists the 11 write tools, `reads` the 2 read ones).
- **Every tool that changes something has a size in the manifest, and the conversation's approval level decides** ([[Plugin manifest]], [[Core tools and cards]]): at Ask a call is held on a `confirmation` card (`action` `Dashboard: <tool>`, the arguments as details) before the tool runs, and a decline means the tool is not run. The three **removals** (`delete_dashboard`, `remove_panel`, `remove_todo`) are `large` (the card's reason is `hard-to-undo`); **the other eight edits** are `medium` (`changes-workspace`): a reversible change inside the workspace.
- **Every write tool answers with the file's new `version`.** An object result carries it as a `version` field; a result that is a list (`move_panel`, `resize_panel`) is wrapped as `{ result: [ … ], version }`. It is the `version` the next layout edit sends.
- **Layout tools take an optional `version`** (the one `get_dashboard` or the last write returned): `rename_dashboard`, `delete_dashboard`, `add_panel`, `move_panel`, `resize_panel` and `remove_panel`; `create_dashboard` takes none, and the note and todo tools apply to the current content. If given and the file has changed since, the tool is refused ("changed since you read it") and the agent reads again; if left out, it applies to the current content.
- **A tool changes the same file the view shows.** The backend applies it (it is the only writer) and then sends the `changed` `{ version }` event to every running view, which reads the file again; an open dashboard shows the change without a reload.
- **The Files plugin's tools can reach the file too**, as an ordinary file in the workspace. They do not go through these tools' sizes or the approval level's card and the Dashboard does not see them: their effect is an outside change ([Storage](#storage)). A hand-written or agent-written file is untrusted input: invalid content makes the file unreadable and is never repaired. The Dashboard's tools are the way that keeps the validation, the limits and the live update.
- **Todo tools use the todo operations** of [Todos](#todos), so ticking an item by tool and by hand in another window do not refuse each other.
- **Proposed when a workspace is created, and set up by the Assistant** (decided 2026-12-06, being built). When the Assistant creates a workspace from Home (`papote.create_workspace`, [[Core tools and cards#`papote.create_workspace`]]) it proposes this plugin with `papote.propose_plugin` even if the request did not mention one, once; a decline is final. After the person adds it, the Assistant uses the tools above (`create_dashboard`, `add_panel`, `write_note`, `add_todo`) to make a first dashboard whose panels fit what the workspace is for. Each write still goes by the approval level, as above.

## Manifest
`plugins/dashboard/plugin.json` (abridged). It names the built files, the view `dist/views/dashboard.js` and the component `dist/backend/dashboard.wasm` (`"kind": "wasm"`), and it also carries store-page keys and the commands' icons:

```json
{
  "$schema": "https://papote.dev/schema/plugin/1.json",
  "id": "dashboard", "name": "Dashboard", "category": "Tools", "version": "0.1.4", "api": 1,
  "description": "A page of panels for the workspace: notes, todos and views other plugins lend.",
  "keywords": ["dashboard", "overview", "notes", "todos"],
  "backend": { "kind": "wasm", "component": "dist/backend/dashboard.wasm" },
  "permissions": ["files.write:${workspace}/.papote/dashboard"],
  "tools": {
    "list_dashboards": {}, "get_dashboard": {},
    "create_dashboard": { "size": "medium" }, "rename_dashboard": { "size": "medium" },
    "delete_dashboard": { "size": "large" },
    "add_panel": { "size": "medium" }, "move_panel": { "size": "medium" }, "resize_panel": { "size": "medium" },
    "remove_panel": { "size": "large" },
    "write_note": { "size": "medium" }, "add_todo": { "size": "medium" }, "check_todo": { "size": "medium" },
    "remove_todo": { "size": "large" }
  },
  "settings": {
    "maxDashboards": { "type": "integer", "default": 9, "minimum": 1, "maximum": 100, "title": "Most dashboards in a workspace" },
    "maxPanels": { "type": "integer", "default": 12, "minimum": 1, "maximum": 100, "title": "Most panels on a dashboard" },
    "maxConfigKB": { "type": "integer", "default": 16, "minimum": 1, "maximum": 1024, "unit": "KB", "title": "Largest saved setting of one panel" }
  },
  "contribute": {
    "shell.tab": [{ "id": "dashboard", "title": "Dashboard", "icon": "layout-dashboard", "view": "dist/views/dashboard.js" }],
    "shell.command": [
      { "id": "add-panel", "title": "Add a panel", "event": "add-panel" },
      { "id": "new", "title": "New dashboard", "event": "new-dashboard" },
      { "id": "rename", "title": "Rename this dashboard…", "event": "rename-dashboard" }
    ],
    "shell.search": [{ "id": "dashboards", "title": "Dashboards", "handler": "search" }]
  },
  "offer": {
    "panel": { "kind": "many", "accepts": "view", "context": { "instance": "string", "dashboard": "string", "columns": "number", "rows": "string", "config": "object" },
               "entry": { "description": "string", "width": "integer", "height": ["integer", "string"] } }
  }
}
```

The category `Tools` is the one the Screenshot plugin introduced. `tools` lists the bare names with a `size` each, so the add card shows them early and the approval level can judge them: `medium` for the edits, `large` for the three removals, nothing (small) for the two read tools. The icon `layout-dashboard` is the one for the tab, the search provider, the first dashboard and a new one; a dashboard saved earlier with `kanban` keeps it.

## Permissions
| What | Needs | Add card says |
|---|---|---|
| Storing dashboards, notes, todos | `files.write` on `${workspace}/.papote/dashboard` | The folder; not *large*. Flagged `noFolder` in a workspace with no folder |
| Showing a contributor's panel | Nothing from the dashboard; the panel runs with **its own plugin's** grants | The contributor's own card |
| Listing who offers panels | `slot.list`, for the slot's owner only | Nothing |
| The Assistant's tools | The 13 tools above: they write the same file, so **no further grant**. Two are read-only; the other eleven have a size | The sized tools: eleven that change dashboards, eight `medium`, three removals `large` |
| Network, programs, secrets, host capabilities | none | none |

A panel never gets the dashboard's data; the dashboard never gets a panel's content. A contributor that wants to know the layout, or another panel's data, has no way to.

## Limits
Every limit is a setting with a default and a maximum (`maxDashboards` 9, at most 100; `maxPanels` 12, at most 100; `maxConfigKB` 16, at most 1024). The backend holds a value to its maximum, whatever the settings file says, and counts bytes without overflowing.
- **Dashboards per workspace** 9; **panels per dashboard** 12; **a panel's saved `config`** 16 KiB (a Note's text or a Todos panel's whole list); the file as a whole is read up to 1 MiB, and a bigger file is unreadable.
- **A lent panel's title** comes from another plugin, so the backend and the view clean it when they read `slot.list`: control characters become spaces, the text is trimmed and cut to 200 characters (`fit_title`, `fitTitle`). A title passed to a tool is refused over 200 characters, never cut.
- **Why 12 panels.** Each contributed panel is a worker, and each worker is a message loop, a watchdog (`ping` every 5 s) and memory the shell cannot yet cap ([[Remote rendering]]). The two built-in kinds share the dashboard's own worker. The cap protects a phone.
- **Only the shown dashboard's panels run**: a dashboard not on screen runs none.
- **Row** 1 to 1000, **columns** 1 to 4, **rows high** `fit` or 1 to 8.

## Other behaviours
- The backend's `Refused::Failed` sentences are English whatever the shell's language.
- `search` in a workspace without the file falls back to the first dashboard, as `read` does.
- A menu action (width, height, move, remove, confirm remove, add, the details dialog's save) reads the current dashboard when the person acts, not the one captured when the menu opened, and closes the overlay if the dashboard or panel is gone.
- A lent panel's config over the limit has its own message (`configTooLarge`).
- Opening the file's folder in the system's file manager is not offered; **Open the file's folder** opens the Files tab.
- `rustfmt.toml` sets `max_width = 160`, and `cargo fmt --check` runs in `pnpm test`.
