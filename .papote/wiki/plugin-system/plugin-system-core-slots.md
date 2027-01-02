# Plugin system › Core slots

A core slot is a place the shell or the core owns and a plugin fills through `contribute`. This page lists the twelve, what an entry of each takes and who acts on it, for a developer writing a manifest. Part of [[Plugin system]]; the slots a plugin offers to others are in [[UI guidelines › Slots]].

The list is `CORE_SLOTS` in [contribute_parse.rs](file:crates/papote-core/src/plugin/contribute_parse.rs). Every entry is typed: an unknown field refuses the manifest. Any other key of `contribute` is another plugin's slot, kept as written. The fields of each entry are in the table of [plugin_authoring.md](file:crates/papote-core/src/plugin_authoring.md) §6; this table keeps what an entry is for.

| Slot | An entry gives | Handled by |
|---|---|---|
| `shell.tab` | A page with a tab among the workspace's tabs (the rail beside the page from regular width, the top bar under it), at `/w/<workspace>/<id>`. `id`, `title`, `view` | The shell draws the view. Default order: the stable plugins' tabs, `dashboard`, `files`, `git`, `runner`, `terminal`, `wiki`, `mockups`, `diagrams`, `security`, `monitor` first (`CORE_TAB_PLUGINS`), then the others by id; then the `experimental` plugins' by id. A tab's `after` moves it only within its own group (stable or experimental). A tab whose id is taken by an earlier plugin, or is `conversations`, `plugins`, `customisations` or `settings`, is left out ([slots.ts](file:shell/src/plugins/slots.ts)) |
| `shell.pane` | A pane in the left column of a tab (`bar: "tab:<id>"`) or the right bar. `id`, `title`, `bar`, `view` | The shell |
| `shell.status` | A small live item, in the status bar, the top bar (`area: "header"`) or after the workspace switcher (`area: "workspace"`). A `handler` or a `view` | A handler answers `{ text, icon?, tone?, tooltip?, link? }` when asked; the backend may push a new value with `status.changed` |
| `shell.command` | A Ctrl+K command. `id`, `title` and one of `handler`, `link`, `event` | `plugin.runCommand`: the core calls the handler with `{ workspace, command, context }` |
| `shell.menu` | An item of a right-click menu at a `place`. One of `command`, `handler`, `submenu`, `prepared`, `copy` | The shell builds the menu; a handler runs through `plugin.runMenuItem` ([shellMenu.ts](file:shell/src/state/shellMenu.ts)). `copy` needs the `clipboard.write` capability. Places below |
| `shell.viewer` | A viewer for files of a MIME type or glob. `match`, `view` | The shell hosts the view in a `ui-slot` |
| `shell.search` | A provider of Ctrl+K results, one kind (chip) of the search. `id`, `title`, `handler` | `plugin.search`: the shell asks every provider 120 ms after typing pauses, with `limit` 8 in All and 50 (`MAX_SEARCH_LIMIT`, the most) for the kind narrowed to; up to 8 `secondary` rows come on top. `more` (how many match beyond those listed) adds to the kind's count and its "Show all N". After 1.5 s the kind shows as not answered, and a later answer is still shown. A `detail` not ready may follow in a `search.update` event `{ seq, id, detail }` ([paletteSearch.ts](file:shell/src/keys/paletteSearch.ts), [searchResults.ts](file:shell/src/keys/searchResults.ts), [[Command palette and shortcuts]]) |
| `shell.link` | The owner of a link scheme (`file:`, `wiki:`). `scheme`, `handler`, `preview` | `link.resolve`: the core groups the links of a batch (at most 200) by owner and calls each handler once; it must answer one result per link, `{ route, title, icon?, target? }` or `{ error }` ([links.rs](file:crates/papote-core/src/plugin/links.rs)) |
| `shell.fence` | A renderer for Markdown code blocks of some languages. `id`, `langs`, `frame` | The shell draws them in the plugin's render frame (the Diagrams plugin) |
| `shell.widget` | A view other plugins' views may place. `id`, `view`, `props` | The shell, through `ui-slot` |
| `conversation.card` | The card of a tool result. `kind`, `view` | The shell draws it from the result's `_meta["papote/card"]` (`kind`, `data`, `fallback`) |
| `conversation.workingFolder` | At most one entry: gives a conversation a folder of its own. `handler` is a prefix; `end` lists at most 5 ways to end it; one with `"immediate": true` (default false) runs `.end` with no options as soon as it is picked from a menu or a card, with no dialog, its toast the only account of what it did (an `?end=` address still opens the dialog) ([endNow.ts](file:shell/src/state/endNow.ts)) | The core calls `<handler>.create`, `.resolve`, `.endPlan` and `.end` ([working_folder.rs](file:crates/papote-core/src/plugin/working_folder.rs)) |

## Rules every entry shares

- A `view` entry may also say `runtime` (`worker`, or `page` for a power plugin) and `shadow`.
- `when` hides an entry unless its conditions hold: the open file, a path the workspace has, a setting's value.
- A `handler` is a method of the plugin's backend and needs one; a handler call has 15 s ([[Plugin system › Runtime]]).
- A command or menu handler may answer `route: { tab, path?, query?, pane? }` to open one of the plugin's own tabs; the core checks it against the plugin's `shell.tab` ids ([slot_route.rs](file:crates/papote-core/src/plugin/slot_route.rs)). `pane` is the bare id of one of the plugin's own panes whose `bar` is `tab:<that tab>`; the core writes it first in the address as `pane=<plugin>:<id>`, and refuses a pane of another tab, of the right bar or of another plugin. A plain `query` key `pane` stays refused. Following the route, the shell keeps its own parameters of the current address except those the route sets, and drops the worktree (`wt`) when the route leads to another workspace ([pluginAddress.ts](file:shell/src/state/pluginAddress.ts)).
- A link or search answer is data: the core checks its shape and size before the shell uses it.

## Menu places

A `shell.menu` entry's `place` is one of these ([slot_checks.rs](file:crates/papote-core/src/plugin/slot_checks.rs)); every place also has the facts `workspace` and `plugin` ([prepared.rs](file:crates/papote-core/src/plugin/prepared.rs)). A `prepared` item may set `places` instead, one to 8 of these, and its `prompt` is a MiniJinja template when `syntax` is `"jinja"`, the old `{fact}` syntax otherwise ([[Prepared conversations]]).

| Place | Menu | Takes | Facts |
|---|---|---|---|
| `tab:<tab>/title`, `pane:<pane>/title` | A tab's or a pane's title | Any item | `tab` (a tab's), `pane` (a pane's) |
| `pane:<pane>/item` | A row of a pane | Any item | The row's `menuContext`, set by the pane's view |
| `conversation/message` | A message's right-click, after its copy items | Any item but a handler's `submenu`, which this menu does not show yet ([messageLends.ts](file:shell/src/ui/dock/messageLends.ts)) | `conversation` (its id), `message` (its text, its text blocks joined; left out when it has none), `role` |
| `conversation/item` | A conversation's own menu: right-click on its row, its `⋯` menu, the open conversation's header | `handler`, `command` and `copy` only; a `submenu` or `prepared` item refuses the manifest, and a person's preset cannot name it | `conversation`, `title`, `workPlace`, `folder` |
| `start` | The New-conversation form's wand | `prepared` only | None of its own |
| `new-menu` | The ▾ part of the conversation list's **＋ New** | `prepared` only | None of its own |
| `<plugin>.<menu>` | A menu a plugin offers (`files.tree-row`) | Any item | Declared by the owner |

`workPlace` is `own` (a folder of its own), `shared` (a folder made for another conversation), `own-pending` (its own, not made yet) or `workspace` (the workspace folder); `folder`, the working folder's path relative to the workspace folder, is given only for `own` and `shared`. The shell draws `conversation/item` items from the plugins of the conversation's own workspace, none for a conversation outside any workspace or when several conversations are selected ([conversationPluginItems.ts](file:shell/src/state/conversationPluginItems.ts)). **Built 2026-12-26.**

## Not core slots

- The `ui` section of a power plugin names targets of Papote's own interface (`shell.topbar`, `shell.statusBar`, `conversation.composer`…), not `contribute` slots ([power_ui.rs](file:crates/papote-core/src/plugin/power_ui.rs)).
- A plugin's own slot is called by its owner with `slot.call` or listed with `slot.list`, and only by the owner ([[Calls between agents and plugins]]).
