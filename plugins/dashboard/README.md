# Dashboard

A page of panels for a workspace: notes, todo lists, and small views that other plugins lend.
The design is the wiki's **Dashboard plugin** page; this folder is its piece 3 ("The plugin") and piece 5 ("Dragging in the plugin").

## What it does

- **A tab**, `Dashboard`, at `/w/<workspace>/dashboard[/<dashboard id>]`. Without an id it shows the
  first dashboard.
- **Several dashboards** per workspace (9 by default), each with a name and an icon, in a bar
  above the page: **New dashboard**, and the pencil's menu (rename or change icon, add a panel,
  delete). Reorder by dragging a name, Ctrl+Shift+←/→ on a focused name (the shell's tab strip),
  or Alt+←/→, which moves the focused one and says where it went. Below 48 rem the bar is a picker.
- **A grid** of four columns (one below 48 rem). A panel is 1 to 4 columns wide and fits its
  content or is 1 to 8 rows high. Each empty run of cells is an **Add a panel** button that opens
  the chooser on it. Each panel's pencil (or right-click, or the Menu key) sets its width and
  height, moves it earlier or later, or removes it; the placing functions push the panels in the
  way down (`shared/layout.ts`); each change is said in the
  view's live region (`announce`). On four columns a panel is also
  moved by dragging its title and resized by its corner grip, or by the keyboard (Space or Enter
  on the title or the grip, the arrows, Space or Enter to drop, Escape to cancel): the shell's
  grid sends one `move` or `resize` at the drop, placed and saved by `views/drop.ts`.
- **Built-in panels**, drawn in the tab's own worker: **Note** (Markdown, **Edit text**) and
  **Todos** (each panel its own list).
- **Lent panels**: any plugin's view contributed to `dashboard.panel`, run in its own worker
  inside a `ui-slot`. Its settings are written back with `saveConfig`. Each panel is framed by a
  `ui-panel` (banded when lent, dashed when missing). A saved panel that is not drawn says why,
  from `slot.list`: its plugin is not added, failed, switched it off (a false `when`), lends it
  broken, or no longer offers it.
- **13 tools** for the Assistant: `list_dashboards`, `get_dashboard`, `create_dashboard`,
  `rename_dashboard`, `delete_dashboard`, `add_panel`, `move_panel`, `resize_panel`,
  `remove_panel`, `write_note`, `add_todo`, `check_todo`, `remove_todo`. The manifest's `tools` map
  sizes the three removals `large` and the eight other changes `medium` (the two reads are
  small): the agent's approval level asks about a tool by its size.
  `rename_dashboard`, `delete_dashboard`, `add_panel`, `move_panel`, `resize_panel` and
  `remove_panel` take an optional `version` (the one `list_dashboards` or `get_dashboard`
  answered) and are refused when the file changed since; they answer the new `version`.
- **Ctrl K**: three commands (Add a panel, New dashboard, Rename this dashboard…) and the
  dashboards by name.

## Where it keeps things

One file, `.papote/dashboard/dashboards.json` in the workspace folder, pretty-printed with sorted
keys; the plugin's only grant is `files.write` on that folder. Each write is checked against the
version (a hash of the content) the writer read; a file that changed since is not written over,
and the tab reads it again. A file that cannot be read (conflict markers, not JSON, a newer
format, over 1 MiB) is shown read-only and never rewritten.

Papote's runner creates `.papote/dashboard/` when the plugin starts in a workspace that has a
folder; the file itself is written on the first change.

The backend's refusals (the `Refused::Failed` sentences, which the tools and the handlers answer)
are written in English whatever the shell's language; only the view's own texts are translated.

## Links into the workspace

The view's links are `workspaceLink(...)` of `@papote/plugin/view`, `papote:<route>` in a
`ui-link`'s `href`, which the shell resolves to the workspace the view is drawn in (it does not
know the slug itself): *Switched off* links `papote:settings/plugins/<id>`, *Not added* **Add it…**
`papote:settings/marketplace/<id>`, and an unreadable file offers **Open the file's folder**,
`papote:files/.papote/dashboard`, **which needs the Files plugin added** (the link opens its tab).
There is no way to open a folder in the system's file manager.

## Lending a panel

In your plugin's `plugin.json`:

```json
"contribute": {
  "dashboard.panel": [
    { "id": "runs", "title": "Runs", "icon": "play", "view": "dist/views/runs.js",
      "description": "The latest runs and their state.", "width": 2, "height": 3 }
  ]
}
```

`width` is 1 to 4 columns, `height` `"fit"` or 1 to 8 rows (other values fall back on 2 and
`"fit"`). The view gets `init.context` `{ instance, dashboard, columns, rows, config }` (`rows` is
text: `"fit"` or `"3"`), and the new context through `onContext` when the panel is resized or its
settings change. It draws its content only: the frame is the dashboard's. `saveConfig(config)`
saves its settings (at most 16 KB by default, and refused when the whole context would pass the
20 KB a lent panel is given, `OWNED_SLOT_CONTEXT_MAX_BYTES`); treat `config` as untrusted, since the file may
come from git.

## Build and test

```sh
pnpm build        # views (esbuild) and backend (Rust, wasm32-wasip2) into dist/
pnpm typecheck
pnpm test         # vitest (layout, model, the tab against a fake shell) and cargo test
pnpm lint         # cargo clippy
```

`shared/layout-cases.json` is one table of placing cases run by both `test/layout.test.ts` and
`backend/src/layout/tests.rs`, so the view and the backend place panels alike.

## Layout of this folder

| Path | What |
|---|---|
| `plugin.json` | The manifest |
| `backend/` | The Rust component: `model.rs` (the file's shape), `store.rs` (read, write, version), `ops.rs` (every change), `layout.rs` (placing), `tools.rs` (the 13 tools), `slot_list.rs` (`slot.list`'s answer read), `plugin.rs` (the handlers and tools on `papote-plugin-sdk`, which speaks the protocol) |
| `shared/` | `layout.ts` (placing, for the view), `types.ts` (answers and their checks), `layout-cases.json` |
| `views/` | The tab: `dashboard.ts` (entry), `page.ts`, `bar.ts`, `grid.ts`, `frame.ts`, `note.ts`, `todos.ts`, `chooser.ts`, `dialogs.ts`, `model.ts`, `data.ts`, `strings.ts` |
| `test/` | vitest: `layout`, `model`, `page` (with `fakeShell.ts` and `fakeBackend.ts`) |
