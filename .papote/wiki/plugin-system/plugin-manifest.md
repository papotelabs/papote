# Plugin manifest

The syntax of `plugin.json`, for people who write a plugin or a customisation. What a plugin looks like to the person: [[Plugin anatomy]]. How its code runs: [[Plugin runtime]]. The reader is `crates/papote-core/src/plugin/manifest.rs` and its neighbours (`contribute.rs`, `permissions.rs`, `names.rs`, `offer.rs`, `when.rs`, `slots.rs`).

## 1. Format
- **Strict JSON** (no comments, no trailing commas), in `plugin.json`. A customisation uses the same file and keys ([[Customisation]]).
- **An unknown key is refused**, so a typo never passes. The store page keys and `mark` are the exception: an invalid one is dropped with a warning.
- Optional first line: `"$schema": "https://papote.dev/schema/plugin/1.json"`. The reader accepts the key and does not fetch it.
- Top-level keys the reader accepts: `$schema`, `id`, `name`, `description`, `category`, `version`, `api`, `papote`, `logo`, `icon`, `mark`, `backend`, `contribute`, `permissions`, `programs` (only `homes`), `tools`, `confirm` (the older form of a tool's size), `settings`, `offer`, `requires`, `agents`, `guide`, `note`, `experimental`, `power`, `ui`, `frames` and the store page keys.

## 2. Identity and compatibility

| Key | Meaning |
|---|---|
| `id` | Stable; other manifests refer to it (`requires`, `before`, `conflicts`, `secret:`). It prefixes the plugin's tools and contribution ids outside it ([Names](#names-bare-inside-prefixed-outside)). Lowercase letters, digits, `-`, `_`; never `__` or `.`; at most 24 characters. `papote`, `shell`, `conversation` and `own` are reserved: the first three for the core, `own` for the person's own presets, so that no plugin takes their source. |
| `name`, `description` | Shown to the person. `name` signs the plugin's notices and cards, so it is one line of at most 64 characters with no control, bidi or zero-width character; a name that breaks this refuses the manifest. A name like "Papote" is allowed: refusing look-alike names is not done. |
| `category` | Catalogue category ([[Plugin anatomy]]). |
| `version` | Semver of the plugin, `major.minor.patch[-pre][+build]`. Pre-release and build identifiers are dot-separated runs of `[0-9A-Za-z-]`, none empty; a numeric pre-release identifier has no leading zero (`beta.01` is refused). A version holding `/`, `..` or any other character refuses the manifest (`papote-core/src/plugin/semver.rs`): it becomes a folder name of the install. The host also refuses to use a version that is not one plain folder name (`papote-plugin-host/src/installed/mod.rs` `version_dir`), whatever reached it. |
| `api` | Integer: version of the plugin contract (protocol, slot ids, component library). Papote refuses a plugin whose `api` it does not support (today `1`). |
| `papote` | Optional range of the Papote versions the plugin runs on, in the syntax of `requires`. Absent: any. A range that cannot be read refuses the manifest. Checked at install (a range that leaves out the running Papote is the blocking problem `incompatible`) and at load (the plugin is shown as not loadable: "it needs Papote <range>, and this is <version>"). |
| `logo` | Optional full-colour square SVG or PNG ([Icons and logo](#9-icons-and-logo)). |
| `mark` | Optional tangram tile the shell draws in Papote's colourings ([The mark](#the-mark)). |
| `icon` | A Lucide name, or a path to a one-colour `.svg` in the plugin. |
| `experimental` | Boolean. The Marketplace lists the plugin only while Settings › Experimental's "Experimental plugins" is on, and marks it. A plugin already added stays added. |
| `requires` | See [6. Dependencies](#6-dependencies). |
| Store page keys | `publisher`, `about`, `screenshots`, `keywords`, `homepage`, `repository`, `support`, `license`, `releaseNotes`: [Store page](#store-page). |

### Store page
Optional top-level keys that fill the plugin's store page ([[Plugin anatomy]]). A manifest without them stays valid.

| Key | Content and limits |
|---|---|
| `publisher` | `{ "name": string, "url"?: https URL }`. Display only: the origin badge comes from the signing key, never from this. `name` at most 64 characters. |
| `about` | The long description, Markdown, at most **20,000** characters. No raw HTML. Images only as relative paths inside the plugin folder. |
| `screenshots` | At most **8** items `{ "path", "caption" }`: `path` a relative PNG, WebP or JPEG path in the plugin folder; `caption` a string of at most 200 characters. |
| `keywords` | At most **10** strings of at most 32 characters. Search matches them too. |
| `homepage`, `repository`, `support` | https URLs only. |
| `license` | An SPDX expression, at most 128 bytes (not checked against the identifier list). |
| `releaseNotes` | Markdown for the current `version` only, at most **5,000** characters. |

- **Absent key:** its part is left out of the page; `description` stands in for `about`.
- **Invalid key** (over a limit, a non-https URL, an absolute or escaping path, a missing image): the plugin still loads, the field is dropped, and a warning appears on the plugin's settings page. Core keys differ: their errors refuse the manifest.
- **Not claimable:** a manifest that sets `signature`, `origin`, `rating`, `installs` or `source` is refused as an unknown key. Origin badge, rating and install counts belong to the catalogue.
- **Granularity:** a bad item in `screenshots` or `keywords` drops only that item; going over a count limit drops the whole key; a bad or missing image in `about` drops the whole `about`.
- **URLs:** lowercase `https://` with an ASCII host, at most 2,048 bytes; no user info, bracketed IPs, spaces, `\`, control or non-ASCII characters. **Text:** no control characters or bidi overrides (U+202A–U+202E, U+2066–U+2069).
- **Image paths:** relative, at most 256 bytes, no `..`, `\`, `:` or leading `/`. At load the file must exist inside the folder (after following links), fit its cap (images 2 MiB, SVG 512 KiB) and have magic bytes matching its extension. A wrong-type or missing `logo` is dropped with a warning; a path escaping the folder refuses the manifest.

## 3. Backend and views
- `backend.kind`: `"wasm"` (the default) or `"native"`.
- `backend.component`: path to the `.wasm` component. A `wasm` backend must name it (a relative path) and may not have an argv. The Papote runner runs it ([[Plugin sandbox]]).
- `backend.run`, with the optional `windows`, `macos`, `linux` overrides: an argv array, for `kind: "native"` only. A native backend runs as the person without a sandbox; it needs `"power": true` ([Power plugin flag](#power-plugin-flag)) and a `run`, and may not have a `component`.
- A `run`, `windows`, `macos` or `linux` without `"kind": "native"` is refused, so no plugin runs unsandboxed by omission (`check_backend`).
- `backend.run`'s program needs a `programs.always` entry only for a native backend.
- The kind is recorded in the grant when the plugin is added; a manifest that says another kind later does not start ([[Plugin runtime]]).
- `backend.keepAlive` (default `false`): stays up past the idle stop; with a runner it keeps the runner and the programs it started. The idle delay is a workspace setting, default 10 minutes, with a "never" value ([[Plugin runtime]]).
- Every `handler` in the manifest needs a `backend`. No `backend` for a plugin with only views and data.
- A **view** is a path to a JS module run in a Web Worker ([[Plugin runtime]]): `"view": "views/wiki-tab.js"`. A view or bundled backend file that is missing refuses the manifest. A power plugin's view may run in Papote's window instead (`"runtime": "page"`, [below](#power-plugins-runtime-shadow-ui-and-frames)).

### Power plugin flag
`"power": true` marks a power plugin ([[Plugin sandbox]]). It is a boolean, default `false`. The reader accepts `kind: "native"` only with `power` (`check_backend`), and the grant records `power`. The store page, the add card and Settings › Marketplace label it **Power plugin**; adding one needs a confirmation ([[Plugin sandbox]]).

```json
{ "power": true, "backend": { "kind": "native", "run": ["./server"] } }
```

### Power plugins: runtime, shadow, ui and frames
Four keys reach Papote's own window (built 2026-12-08). How each works: [[Plugin sandbox#Power plugins]]. The checks are in `crates/papote-core/src/plugin/power_ui.rs`, called from `parse` in `manifest.rs` and from the slot parsers in `contribute_parse.rs`; an error refuses the manifest.

| Key | Where | Value | Who may have it |
|---|---|---|---|
| `runtime` | Every entry that names a `view`: `shell.tab`, `shell.status` (a `view` item), `conversation.card`, `shell.pane`, `shell.viewer`, `shell.widget`, and an entry lent to another plugin's slot | `"worker"` (the default) or `"page"` | `"page"`: a power plugin only. `"worker"`: anyone. |
| `shadow` | The same entries, and `ui.replace` and `ui.inject` entries | Boolean, default `true`; `false` draws the page view into its host element rather than a shadow root | Only beside `"runtime": "page"` on a slot entry. |
| `ui` | Top level | `module`, `replace`, `inject`, `styles`, `hooks` ([[Plugin sandbox#Changing the interface]]) | A power plugin only, even when empty. |
| `frames` | Top level | `{ "<origin>": { "allow": ["fullscreen", …] } }`, the features a `ui-frame` of that origin may get | Anyone, within limits (below). |

Both `runtime` and `shadow` are left out of the serialized entry at their default, so the bindings (`TabEntry`…) have `runtime?: ViewRuntime` and `shadow?: boolean`.

**Refusals**, word for word. A message about a contribution entry starts with `contribute["<slot>"][<i>]: `, the slot and index of the first offending entry; the table writes it in full only for the first row.

| Case | Message |
|---|---|
| `"runtime": "page"` without `"power": true` | `contribute["<slot>"][<i>]: "runtime": "page" runs in Papote's window with every web API, so only a power plugin may have one: add "power": true` |
| `"shadow": false` without `"runtime": "page"` (any plugin) | `"shadow" is for a "runtime": "page" view` |
| `runtime` on a `handler` status item | `` `runtime` needs a `view`, not a `handler` `` |
| A lent entry: `runtime` other than `"worker"` or `"page"`; `shadow` not a boolean; `runtime` without `view` | `` `runtime` must be "worker" or "page" ``; `` `shadow` must be a boolean ``; `"runtime" is for an entry with a "view"` |
| `ui` without `"power": true` | `ui: changes Papote's own interface, so only a power plugin may have it: add "power": true` |
| A `frames` origin not covered by `permissions` `embed:` items, for a plugin that is not power | `frames: "<origin>" is not granted by permissions.embed` |
| A power-only feature for a plugin that is not power | `frames: "<origin>": "<feature>" needs a power plugin` |
| An unknown feature (anyone) | `frames: "<origin>": "<feature>" is not a known feature` |
| A key that is not an origin | `frames: "<key>" must be an origin like https://grafana.example.com` |

`embed:` coverage is the shell's: the same origin, or an entry ending `:*` with the same scheme and host and any port (`embed_covers`). For a power plugin the reader does not check `frames` origins against `embed:`, but the shell still embeds only a granted origin.

Within `ui` (power plugins only): `ui.module` is a view path; `ui.replace` and `ui.inject` have at most 32 entries each (`ui.replace: at most 32 entries`); a replace `target` appears once (`ui.replace: target "…" appears twice`) and is a view id or a component `ui-<name>` (`target "…" is neither a view id (shell.topbar, shell.statusBar, shell.home, shell.settings, workspace.view, workspace.dock, conversation.transcript, conversation.composer) nor a component ui-<name>`); a component may not be wrapped (`component "…" is replaced, never wrapped: drop "mode": "wrap"`); inject ids are bare and unique (`ui.inject: "…" appears twice`); `place` is one of `header.start`, `header.end`, `statusBar.left`, `statusBar.right`, `sidebar.top`, `sidebar.bottom`, `overlay`; `ui.styles` has at most 16 files (`ui.styles: at most 16 files`), each a relative `.css` path (`style "…" must be a .css file`); `hooks` keys are `navigation`, `tabs`, `conversations`, `workspaces`, `theme`, `commands`, with `"read"` or `"write"`. Every struct is strict: an unknown key refuses it.

```json
{
  "id": "board", "name": "Board", "version": "1.0.0", "api": 1, "power": true,
  "permissions": ["embed:https://grafana.example.com"],
  "frames": { "https://grafana.example.com": { "allow": ["fullscreen", "camera"] } },
  "contribute": { "shell.tab": [
    { "id": "board", "title": "Board", "view": "views/board.js", "runtime": "page", "shadow": false }
  ] },
  "ui": {
    "inject": [ { "id": "clock", "place": "header.end", "view": "ui/clock.js" } ],
    "styles": ["ui/theme.css"],
    "hooks": { "navigation": "write" }
  }
}
```

What these claim is listed on the add card and the store page (`UiClaims`), and an update that claims more is left for the person (`PowerChanges.uiAdded`): [[Plugin sandbox#What the add card and an update say]].

## 4. Contributions: one map keyed by slot id
`"contribute": { "<slot id>": [ {…}, … ] }`. A slot id is `<owner id>.<name>`; the core owners are `shell`, `conversation` and `papote` (owns the core's tools). The shell's own slots are offered like a plugin's (section 5). Any other `shell.*` slot is refused with "unknown core slot", naming the core's slots (since 2026-12-11): `contribute: unknown core slot "shell.tabs"; the core's slots are shell.tab, shell.status, shell.pane, shell.command, shell.menu, shell.viewer, shell.search, shell.link, shell.fence, shell.widget, conversation.card, conversation.workingFolder` (`CORE_SLOTS` in `contribute_parse.rs`). The manifest reader keeps an entry for another plugin's slot as written, since it cannot know the owner's offer and the owner may be installed later; it is read when the owner calls it, and checked when the plugin's source is read by an agent ([below](#lent-slots-are-checked-when-a-source-is-read)).

| Slot id | Kind | Entry |
|---|---|---|
| `shell.tab` | many | A page with a header tab |
| `shell.pane` | many | A pane, with `bar`: `tab:<id>` or `right` |
| `shell.status` | many | A small live item |
| `conversation.card` | many | Keyed by the card kind a tool result names |
| `shell.widget` | many | A view other views may place |
| `shell.command` | many | A command in the Ctrl K palette |
| `shell.link` | one per scheme | The owner of a scheme opens its links |
| `conversation.workingFolder` | one | The working-folder slot ([[Conversations and agents]]) |
| `shell.menu` | many | An item in a right-click or `⋯` menu |
| `shell.viewer` | one per type | A view that shows a file type |
| `shell.search` | many | A provider of results for the Ctrl K palette |
| `shell.fence` | one per fence language | Fenced blocks of `langs` in every Markdown document, drawn by the plugin's render frame ([[Diagrams plugin]]) |

What each slot looks like to the person: [[Plugin anatomy]].

### Lent slots are checked when a source is read
**Built 2026-12-11.** `papote.add_plugin_source` and `papote.reload_plugin_source` ([[Core tools and cards#`papote.add_plugin_source` and `papote.reload_plugin_source`]]) judge every slot the plugin lends to against the plugins Papote knows, as the owner would when it lists or calls the slot. A slot of the plugin's own is judged against the manifest as now written. The manifest reader itself still accepts these entries; only the two tools check them (`check_lent_slots`, `crates/papote-core/src/plugin/lent_slots.rs`, using `read_view_entry` for a view slot as `slot.list` does and `slot_plan` for a data slot as `slot.call` does). Messages, word for word, `<slot>` and `<i>` being the slot id and the entry's index:

| Case | Result |
|---|---|
| The owner is known and does not offer the slot | Refused: `contribute["<slot>"]: the plugin <owner> does not offer this slot; it offers <slot>, <slot>`, or `…: the plugin <owner> offers no slot to fill`; when the owner also offers menus, ` (its menus <ids>, filled by `shell.menu` entries placed there)` is added |
| The slot is a menu | Refused: `contribute["<slot>"]: <slot> is a menu, filled by `shell.menu` entries whose `place` is "<slot>", not by `contribute["<slot>"]` ` |
| An entry its owner's offer cannot use (a view slot: an entry its offer's reader refuses, or a `when.file`; a data slot: an entry that does not read, `<plugin> has no backend to answer "<handler>"`, or a `when.file`: ``when.file` is judged by the shell; the core cannot judge it on a slot call``) | Refused: `contribute["<slot>"][<i>]: <reason>` |
| Two entries of a view slot with one `id` | Refused: `contribute["<slot>"][<i>]: "<id>" appears twice` |
| No plugin Papote knows owns the slot | Accepted, with a warning: `contribute["<slot>"]: no plugin Papote knows offers this slot (no plugin "<owner>" is found), so its entries do nothing unless such a plugin is installed later. Slots offered now: <ids, or none>` |

A refusal is wrapped by the tool. On add: `plugin.json lends to a slot wrongly: <fault>. Fix it, then call this again.` On reload: `The source <id> was not read again: plugin.json lends to a slot wrongly: <fault>. Fix it, then call this again; until then the plugin runs as it was.` A warning ends the tool's result as a line `Warning: <text>`. The first fault stops the check. The reason texts of the third row are those of the owner's reader, not listed here. Only these two agent tools run the check (`engine/add_plugin_source.rs`); *unconfirmed:* the Settings › Marketplace add and Reload (`plugin.sourceAdd`, `plugin.sourceReload`) were not read for it.

### Fields of the core slots
Every entry has an `id` (unique within plugin and kind, bare) and may have `title`, `icon` (Lucide name or one-colour SVG path) and `when`; `conversation.card` and `shell.link` are keyed by `kind` and `scheme` instead. Each entry is strict: an unknown key refuses the manifest.

| Slot | Fields |
|---|---|
| `shell.tab` | `id`, `title`, `icon?`, `view`, `actsForPerson`, `when` |
| `shell.pane` | `id`, `title` (required), `icon?`, `bar`, `view`, `actsForPerson`, `when`, `order`, `badge` ([below](#shell-pane)) |
| `shell.status` | **either** `handler` **or** `view`, plus `title?`, `icon?`, `side` (`left`/`right`), `when`, `actsForPerson` (a `view` item only), `area` |
| `conversation.card` | `kind`, `view`, `actsForPerson` is refused |
| `shell.widget` | `id`, `view`, `props` (`{ "<field>": "<type>" }`, passed by the placing view) |
| `shell.command` | `id`, `title`, `icon?`, `keys`, exactly one of `handler`, `link`, `event`; `when`, `scope`, `group`, `global` ([below](#keys-and-focus-scopes)) |
| `shell.menu` | `id`, `place`, `title`, `icon`, exactly one of `command`, `handler`, `submenu`, `prepared`; `group`, `priority`, `danger`, `keys`, `when` ([below](#shell-menu)) |
| `shell.viewer` | `id`, `title` (required), `icon`, `match`, `view`, `actsForPerson`, `priority` ([below](#shell-viewer)) |
| `shell.search` | `id`, `title` (required), `icon`, `handler`, `when` ([below](#shell-search)) |
| `shell.link` | `scheme`, `handler`, `preview?` ([[Core slot handlers]]) |
| `conversation.workingFolder` | `handler` (at most one entry; [[Core slot handlers]]) |
| `shell.fence` | `id`, `title?`, `langs`, `frame`, `priority`; the frame module is at most 8 MiB |

**`places` on `shell.tab` (built 2026-12-10, Papote 0.1.10):** an optional list of `{ anchor, title, description?, path?, query? }`, at most 32 per tab, naming the elements of the tab's view that `papote.find_place` may offer as `show:` links; the view marks each with the `anchor` prop of its components ([[Show links#Plugin tabs]]). Read strictly (`TabPlace`, `crates/papote-core/src/plugin/tab_places.rs`): an unknown key in a place refuses the manifest, as do an anchor outside `[A-Za-z0-9_-]` or over 64 characters, an anchor used twice across the plugin's tabs, `<plugin id>.<anchor>` over 80 characters, an empty or multi-line `title` over 80 characters, a `description` over 200, and a `path` or `query` that `navigate` would refuse. No bundled plugin declares `places` yet.

**`shell.status`:** a `handler` is the cheap default (the backend pushes `{ text, icon, tone, tooltip, link }`, drawn by the shell without a worker); a `view` is a custom drawing in a worker. `area` is `status` (the default), `header` (drawn after the tabs, on every page of the workspace, `side` ignored) or `workspace` (drawn in the top bar right after the workspace switcher, before the tabs, `side` ignored). A `view` item may `navigate` to a `route`, and its open popovers and menus close when the address moves. A top-bar item's view is told the top bar's size class; a status-bar item's is always `compact`.

#### Views that act for the person
`actsForPerson: true` on a `shell.tab`, `shell.pane`, `shell.viewer` or `view` `shell.status` entry says the view acts for the person: what the plugin asks of the core while serving that view's `plugin.call` may act on their behalf. Today that is three things: the person's page in the core's browser (`permissions.host: ["browser", "browser.person"]`), the person's terminals (`["terminal", "terminal.person"]`, **being built**) and the person's runs (`["run", "run.person"]`: the view may start, stop and read any run, an agent's included, with no approval asked; [[Runner plugin]]); each family checks its own capability, and a manifest with such a view and none of `browser.person`, `terminal.person` or `run.person` is refused. A call from any other view of the plugin, or one that names no view, is refused it. Default `false`.
- Refused on a `handler` status item ("`actsForPerson` needs a `view`, not a `handler`") and on `conversation.card`. On an entry lent to another plugin's slot it is not read.
- The shell names the view in `plugin.call`'s `view`, `"<slot>:<id>"` (`shell.tab:browser`; a card's `kind` stands for its id). The host refuses a view the manifest does not declare (`-32602`). See `crates/papote-core/src/plugin/view_ref.rs`.

### The slots Files needs: field lists

#### `shell.menu`
A placement for a tab title, a pane item and a conversation message; a list's owner names its item menu.

| Field | Meaning |
|---|---|
| `id` | Bare, unique in the plugin |
| `place` | Where it appears; the forms below |
| `title`, `icon` | The label and a Lucide name. `title` is required unless `command` is set |
| `command` | The `id` of this plugin's own `shell.command` (title and icon are the default; the command's first key is shown) |
| `handler` | A method called with `{ workspace, place, context, item }`, `context` being what the owner passed for the item the menu opened on |
| `submenu` | `"core:viewers"` (the [`shell.viewer`](#shell-viewer) matches for the item, with "Open as text") or the name of a handler that returns `[ { title, icon?, handler, args? } ]` (at most 50; malformed entries dropped). The item itself then does nothing |
| `prepared` | `{ prompt, choice? }`: an item that starts a new conversation with a setup (`agent`, `provider`, `model`, `effort`) and a prompt template filled from the place's `context`, prefilled in the composer and never sent. Drawn with the wand icon. A preset has one place; `keys` and `danger` are refused on it. Fields and the person's overrides: [[Prepared conversations]] |
| `copy` | `{ fact, absolute? }`: the shell puts the string fact `fact` of the place's `context` on the clipboard, in the person's click, with no backend call. With `absolute: true` the fact is a `/` path relative to the workspace folder, copied joined to the folder in the folder's own separators (`C:\projects\papote\src\a.rs`). Needs `permissions.host` `clipboard.write`, checked when the manifest is read and again by the shell on the served grant. A missing or non-string fact, or `absolute` in a workspace with no folder, copies nothing and says so in a toast. Files' **Copy name** and **Copy path** are such items |
| `group` | Sort key inside this plugin's block of the menu (free text); default: declaration order |
| `priority` | Higher first inside a group; default 0 |
| `danger` | Red label (Delete…); default `false` |
| `keys` | Display only (`"F2"`): a key the owner's view handles itself |
| `when` | The usual keys ([`when`](#when-a-small-structured-object)) plus `context`: the facts the owner's menu passes, e.g. `{ "context": { "dir": false } }` or `{ "context": { "path": "**/*.rs" } }` (a string value is a glob, `true`/`false` a boolean) |

Exactly one of `command`, `handler`, `submenu`, `prepared` and `copy` is set. `command` must be the `id` of a `shell.command` of the same plugin.

**Places** (`place`), checked by form when the manifest is read:

| Form | Menu of | Context passed |
|---|---|---|
| `tab:<tab id>/title` | A header tab's title (right-click, the Menu key or Shift+F10); the plugin's items follow the shell's own (Move left, Move right, Hide tab) | `{ tab }` |
| `pane:<pane id>/title` | A pane's header | `{ pane }` |
| `pane:<pane id>/item` | A row of a pane's list | `{ pane, key, … }` set by the pane's view with the row's `menuContext` |
| `conversation/message` | A message in a conversation | `{ conversation, message, role }` |
| `<owner>.<name>` | An owner-named item menu, declared by the owner with `offer`, `kind: "menu"` | The owner's `context` fields |

`<pane>` is a bare id (the plugin's own pane) or `<plugin>:<id>` (another plugin's, as the address writes it). Whether an owner-named place was really offered with `kind: "menu"` is not checked.

- **An owner-named menu** is how a list's owner names its item menu: `"offer": { "tree-row": { "kind": "menu", "context": { "path": "string", "dir": "bool", "link": "string" } } }` gives the place `files.tree-row`. A context type is written `string`, `bool`, `number`, `integer`, `object` or `array` (`int` is refused). Files also offers `files.editor-tab`. The owner's own items are ordinary `shell.menu` entries with that place.
- **Opening:** a list or tab strip sets the prop `menu="<place>"` and `menuContext` on a row ([[Remote rendering]]); the shell opens the menu on right-click, the Menu key, Shift+F10 or the row's `⋯` button, collects the entries of every plugin that filled that `place` and whose `when` is true, and draws it. One menu at a time; an empty menu says "No actions here".
- **Layout:** one block per plugin headed by its name, the owner's first, then plugin order. Inside a block, groups in the order of their first item's declaration (items without `group` form a group too), items by `priority` then declaration; a line between groups and blocks. A `command` item is hidden when the command's `when` fails. A failed plugin lends no items.
- **Running:** a `command` item calls the command's `handler` through `plugin.runCommand` with `{ workspace, command, context }`, or follows its `link`. A `handler` item goes through `plugin.runMenuItem` with `{ workspace, place, context, item }`. Only the sub-items of a handler submenu use `plugin.call`. A handler may answer a `route` (its `tab` must be one of the plugin's own `shell.tab` ids). Errors show as a toast signed by the plugin. Details: [[Core slot handlers]].
- **`core:viewers`:** the viewers matching the item's `path` (or `name`) and `mime` facts, best first, then **Open as text**. Picking one opens `path` in the tab of the `file:` owner with the one-off hint `?viewer=<plugin>.<id>`, `?viewer=text` for the text editor. Without a `path` fact or a `file:` owner the entries are disabled.
- A contribution of a plugin that is off or absent is inactive, without error ([6. Dependencies](#6-dependencies)).

#### `shell.viewer`
Keyed by mime or glob, one per type, used by Files, attachments and cards.

| Field | Meaning |
|---|---|
| `id`, `title`, `icon` | The viewer's name in "Open with…". `title` is required |
| `match` | `{ "mime": ["image/*"], "glob": ["**/*.csv"] }`: at least one pattern; it matches when either list matches. A mime is lowercase `type/subtype` or `type/*`; a glob is any non-empty `/` pattern |
| `view` | A module path, as any view |
| `priority` | Tie-break between viewers of the same specificity; default 0 |

There is no `when`: a viewer is picked by `match` and the person's choice.

- **Hosting:** the owner places `<ui-slot slot="shell.viewer" context='{…}'>` ([[Remote rendering]]). `context` is `{ name, path?, mime, size?, source }`, `source` being `"file"`, `"attachment"` or `"data"`. The viewer is drawn in place, in its own worker.
- **Which one:** specificity is 3 for a glob, 2 for the exact mime, 1 for a `type/*` mime (mime parameters after `;` ignored, lower case); then `priority` (higher first), then plugin order, then manifest order. The person's choice reaches the slot as its context's `viewer` and wins only when that viewer exists and matches. The text editor is Files' own fallback, not a contribution.
- **A viewer reads the file through its own grants.** The context carries no content; the broker checks every plugin the same way.

#### `shell.search`
Providers for the Ctrl K palette, shown below commands; a provider may return actions as well as targets.

| Field | Meaning |
|---|---|
| `id`, `title`, `icon` | `title` (required) is the default group name of its results |
| `handler` | The method called for each query, through `plugin.search` ([[Core slot handlers]]) |
| `when` | When the provider is asked at all |

#### `shell.pane`
The panes of a tab (Files' Explorer and Search; Git's Changes with `bar: "tab:files"`). `bar: "tab:<tab id>"` names the tab as its address does (`/w/dev/files`: the id of the first plugin that lent it), compared lower case.

| Field | Meaning |
|---|---|
| `order` | Integer, lower first, in the tab's left column; absent last, then the tab owner's first, then plugin order, then manifest order |
| `badge` | `{ "handler": "<name>" }`: called with `{ pane: <bare id> }` when the button appears and when its plugin's state changes (not when the state only moves to stopped for being idle: that would wake the plugin again, so the last badge stays); answers `{ text, tone }`, text cut to 4 characters, none when empty or failed |
| `view` context | `{ pane, tab, route: { tab, path, query } }`; `route` is read only and sent again when the address moves. A pane may `navigate` only with `route` |

- A tab's panes show one at a time in its left column, switched by a rail of icon buttons; a line separates the owner's panes from the others. The open one is in the address as `?pane=<plugin>:<pane id>` (`rpane` for `bar: "right"`, [[URL format]]). Right-bar panes get a button after Activity and an entry in the phone's bottom bar.
- A badge does not depend on `when`; `when` hides the pane and its rail button. A failed plugin's pane stays, showing its failure with Reload.

#### Keys and focus scopes
- **Syntax:** `Mod+K`, `Ctrl+Shift+F`, `Alt+Enter`, `F2`, `Shift+F3`. `keys` is one string or a list. A key is modifiers (`Mod`, `Ctrl`, `Alt`, `Shift`, each once) then one key: a letter, a digit, `F1`–`F24`, punctuation, or a named key (`Enter`, `Esc`, `Tab`, `Space`, `Backspace`, `Delete`, arrows…). `Mod` is Ctrl on Windows and Linux, ⌘ on macOS. A malformed key refuses the manifest. No chords.
- **Scope:** a command may name a `scope` (default `global`): `global`, `palette`, `editor`, `list`, `tab-strip` (the header tabs' strip, whose Move left and Move right commands are the shell's own, not in the palette), or `<plugin>.<name>`. A key fires a command only when focus is inside that scope. A scope is a DOM attribute: an element with `data-key-scope="<scope>"` opens it; `global` is always last. The editor's own CodeMirror keymap is innermost.
- **Resolution:** the focused element gets the key first; what it did not take reaches the keymap, which fires the command of the innermost scope that has one; in one scope the first listed wins (the core's, then plugin order). A text field passes only keys with `Mod`, `Ctrl` or `Alt`. While a modal dialog other than the palette is open, no command fires. A key held down fires once.
- **Reserved:** `Mod+K`, `Esc`, `Mod+,` (and `Ctrl+K`, `Ctrl+,`) are the core's. A plugin that claims one gets it dropped with a warning in the plugin's `warnings`; the rest loads.
- **The person's keymap:** Settings › Keyboard shortcuts (`/settings/keyboard-shortcuts[?ws=<ws>]`) lists every command by owner, with search, conflict chips, Change, Reset and Reset all. Overrides are stored in the person's own SQLite database (table `key_bindings`, keyed by owner and command, canonical keys), for every workspace, not in the workspace folder. An update that changes a default does not move a binding the person set. Methods: `keys.list`, `keys.set`, `keys.reset` (`crates/papote-server/src/keys_methods.rs`). Keys are stored canonical (`Shift+Mod+p` becomes `Mod+Shift+P`); a malformed key, a reserved key, more than 4 keys or more than 200 commands a call refuses the whole change with `-32602`.
- **Context** of a command run by a key is `{ route }`; from the palette, `{ route, args }`.
- **From a view**, a key is not a `shell.command`: a node declares `keys` and the shell sends the event `key` only for those. Node keys are not rebindable.

#### `global` and `event` commands
- **`global: true`:** the command's key also fires while Papote is not in front, in the desktop app (a browser ignores the flag). It needs `permissions.host: ["globalKey"]` and `keys`, each key holding `Mod`, `Ctrl` or `Alt`, else the manifest is refused: a bare key (`Enter`) or `Shift+A` would be taken from every program (`contribute_parse.rs`, `keys.rs` `has_system_modifier`). The desktop app refuses the same for any key it is asked to register, the person's rebinding included (`papote-app/src/global_keys.rs` `parse_binding`). The person's rebinding moves the system-wide key; a key another program holds is reported by a toast and works only while Papote is in front. The desktop app registers only the command's first key, under the id `<plugin>.<command>`, and only while the workspace on screen has the plugin added.
- **`event: "<name>"`**, instead of `handler` or `link`: running the command sends the plugin's running views the view event `<name>` ([[Remote rendering]]) with `{ source: "key" | "palette" | "global", … }`. It is for a plugin with views and no backend. A command run from a menu sends `source: "palette"`. A `global` view event carries `capture: "<handle>"`, which the view hands back to `ui-capture` as its `handle` prop.
- The reader refuses a command with none or more than one of `handler`, `link` and `event`, a `global` command without `keys`, and a `global` command with a key that has none of `Mod`, `Ctrl` or `Alt` (`` `global` key "…" needs Mod, Ctrl or Alt in it ``).

### `when`: a small structured object
Known facts, all ANDed; no expression strings. Anything finer: the view or handler hides itself. The shell evaluates it for every slot (`shell/src/plugins/when.ts`); the core only checks it (`when.rs`).

| Key | True when |
|---|---|
| `file` | The open file matches this glob. The open file is the sub-path of the shown tab when that tab is lent by the owner of `file:` links; any other tab has no open file, so `file` is false. |
| `workspaceHas` | Every listed path exists in the workspace folder (a trailing `/` asks for a folder; all false without a folder). The core answers it: an added plugin's view carries `workspaceHas: { "<path>": true\|false }`, read when the view is built (no watcher). |
| `setting` | Each named setting of this plugin equals the value given (JSON equality); a key without a value is false. |
| `context` | `shell.menu` only: each named fact of the item the menu opened on matches (a glob for a string, `true`/`false` for a boolean). False outside a menu. |

```json
{ "file": "**/*.md", "workspaceHas": [".papote/wiki"], "setting": { "linkLimit": 50 } }
```

- An empty `when`, an empty list or name, a `workspaceHas` path that is absolute or leaves the folder by `..`, `context` outside `shell.menu`, and a `setting` key that `settings` does not declare refuse the manifest.
- **Globs:** `**`, `*`, `?`, `{a,b}` (not nested), `[abc]`, `[!abc]`, on `/` paths. A pattern without `/` matches the last segment (`*.csv` matches `data/a.csv`). A malformed pattern or one over 512 characters matches nothing.
- **Plugin order** means `added.addedAt`, then id.

### Cards: a tool result names one
A tool's MCP result keeps its `content` (text for the model) and adds `_meta["papote/card"] = { "kind", "data", "fallback" }`.

- The plugin's `conversation.card` for that `kind` draws it from `data`, live. `kind` is resolved within the returning plugin, so two plugins may share a kind.
- `data` is saved with the conversation, so the card redraws on reopen, and never changes once shown. The core keeps a record beside it (`status`, `outcome`, always `null` status for a plugin card): [[Core tools and cards]].
- Plugin removed or off: the plain-text `fallback` is shown.
- Core kinds: `question`, `confirmation`, `notification`, `secret`, `agent-call`, `add-plugin`; raised by the core itself: `budget-paused`, `turn-failed`, `permission-refused`, `working-folder-failed`.

Example: a Git `diff` result adds `"papote/card": { "kind": "diff", "data": { "files": [...], "add": 42, "del": 7 }, "fallback": "Diff: 3 files, +42 −7" }`; Git's manifest supplies the view: `"conversation.card": [{ "kind": "diff", "view": "cards/diff.js" }]`.

### A tool's size
A top-level map from a bare tool name to its size (`crates/papote-core/src/plugin/manifest_permissions.rs`; [[Permissions and approval levels]] §2 and §3):

```json
"tools": {
  "push":   { "size": "large" },
  "commit": { "size": "medium" },
  "status": {}
}
```

- **`size`** is `small`, `medium` or `large`, and defaults to small. A plugin can understate a size, so the add card lists every tool with its size, and the person's Risk sizes table overrides it. The tools are listed in the order written; the real list still comes from MCP `tools/list` at run time, and `tools` lets the add card show them early.
- **The approval level decides:** a call is the act `tool:<plugin>.<tool>`, of the size the manifest declares (or the table gives), judged by the conversation's approval level: Allow runs it, Ask shows a `confirmation` card (`source: "gate"`) first, Deny refuses it. The card has `tool: "<plugin>.<tool>"`, `action` `<plugin name>: <bare tool>` (e.g. `Dashboard: remove_todo`), and `details` the arguments as pretty JSON cut at 4,000 characters, or `No arguments.`; its reason is derived from the size: a medium tool is `changes-workspace`, a large one `hard-to-undo` (or the reason an older `confirm` gave). A decline means the tool is not run and its result is an error: `The person declined to run <plugin>.<tool>. Reason: <reason>.` ([[Core tools and cards]]). The first call of a tool the person has not allowed in the workspace also asks, whatever its size ([[Plugin sandbox]]).
- **The older form** (a list of names, `"tools": ["status", "push"]`, with a `confirm` map from a tool to `outside-workspace`, `hard-to-undo`, `grants-reach` or `changes-workspace`) is still read: each `confirm` entry becomes a size (`changes-workspace` → medium, any other reason → large), with a warning on the details page. The bundled plugins use the new form.
- The gate reads the manifest, not MCP annotations: `destructiveHint` and `openWorldHint` do not trigger it.

Other top-level keys:
- **Settings are not a slot** (section 8): Papote draws the form.
- **`agents`:** `"agents": ["agents/*.md"]` ([[Agent protocol]]). The reader keeps and lists them on the details page; outside the plugin an agent is `<plugin>.<name>`. A glob outside the plugin folder (`..`, an absolute path) is kept too, with a warning on the plugin's settings page that it is never read: the manifest still loads.
- **`guide`:** `"guide": "GUIDE.md"`, served on demand by `papote.guide` (at most 256 KiB). A path outside the plugin folder gets the same warning and is never served. **`note`:** a short string, layer 3 of the instructions ([[Agent protocol]]).

### Names: bare inside, prefixed outside
- **Inside** (manifest, MCP server): bare, e.g. `push`, command `id` `new`.
- **Outside** (agent files, `notify`'s `command`, links, settings, other plugins): `<plugin>.<id>`, e.g. `git.push`. The core adds the prefix; a plugin never writes it.
- Ids are unique within plugin and kind: a tool and a command may share a name.
- **On the wire** the model sees `<plugin>__<tool>` (`git__push`): provider APIs accept only `^[a-zA-Z0-9_-]{1,64}$`.
- **Rules** (`names.rs`): lowercase letters, digits, `-`, `_`, never `__` or `.`; plugin id at most 24 characters, tool name at most 38, so the wire name fits in 64.

## 5. Offering a slot
A plugin that lets others extend it declares `offer`. It is read strictly: an unknown key, kind, `accepts` or context type refuses the manifest.

```json
"offer": {
  "<name>": { "kind": "many" | "one" | "chain" | "menu", "accepts": "view" | "data", "context": { "<field>": "<type>" }, "by": "<context field>", "entry": { "<field>": "<type>" | ["<type>", …] } }
}
```

- Full id `<owner id>.<name>`; kinds in [[Plugin runtime]].
- `accepts` (absent for `menu`): a `view` drawn in the contributor's worker, or `data` the owner shows or applies. A `data` contribution names a `handler` called on the contributor's backend; the owner reaches the contributors through the core's `slot.call`, for the slot's owner only.
- `context`: what the owner passes (field names and types).
- **`entry`** (on `view` slots only): what a contribution carries beyond the fields every view contribution has (`id`, `title`, `icon`, `view`, `when`, `priority`); each field has a type of `context`'s list or a list of them; all optional in a contribution. The owner reads a view slot's contributions with `slot.list` and is told by `slot.changed` when the list may have changed; a contribution's `view` is served in its plugin's view as `slotViews` ([[Dashboard plugin]]).
- **`kind: "menu"`:** an owner-named item menu: many `shell.menu` entries, no `accepts`; its place is the full id (`files.tree-row`). See [`shell.menu`](#shell-menu).
- **`by`** (on `one` and `chain`; names a `string` field of `context`): the field the person's choice is made per. Files' formatter is `one` by `language`. A contribution says which values it serves with `for`: `{ "for": { "language": ["rust"] } }`; a contribution may also set `live`. Without `by` there is one choice for the whole slot.
- On each contribution, not the plugin: `priority` (higher first), `before`, `after`, `conflicts` (plugin ids). A declared `conflicts` is found at add and at install, from either side. It is read on contributions to plugins' slots only: an entry of a core slot (`shell.link`…) is typed and refuses keys it does not know, so it cannot carry `conflicts`.

Files offers `editor.gutter` (many, data), `editor.formatter` (one, data) and `save.transform` (chain, data), as `files.<name>` ([[Files plugin]]). A contributor to another's slot, e.g. Prettier on `files.save.transform`: `{ "handler": "format", "priority": 50, "after": ["eslint"], "conflicts": ["biome"] }`.

## 6. Dependencies
- **Soft, implicit:** a contribution to another plugin's slot is inactive while that plugin is absent or off, without error. Each contribution switches off alone, so a plugin cannot count on another's widget.
- **Hard, explicit:** `"requires": { "git": ">=1.2.0 <2.0.0" }` lists only plugins without which this one cannot work; adding it offers to add those too. Ranges understood: `>=`, `>`, `<=`, `<`, `=`, a bare version, `^`, `~`, joined by spaces (all must hold) and `||` (any side), read as npm reads them. An operator may stand apart from its version (`>= 1.2.0`). A version may be partial or hold a wildcard (`x`, `X` or `*`): `>1.2` is `>=1.3.0`, `<=1.2` is `<1.3.0`, `1.2` and `=1.2` are `>=1.2.0 <1.3.0`, `1.x`, `1.2.*` and `^x` are read. A hyphen range (`1.0.0 - 2.0.0`) or `~>` is not understood. An unreadable range loads with a warning. One difference from npm: a pre-release is not left out of a plain range, it is held to the range by precedence alone, so `1.3.0-beta.1` satisfies `>=1.2.0` (npm leaves it out unless a comparator of the same `major.minor.patch` names a pre-release). Taking npm's rule would make a Papote pre-release build fail every `>=0.1.0` range, and a beta-channel plugin fail its dependents' `^1.2.0`.
- Programs are a permission (section 7), not a `requires`.

## 7. Permissions
`permissions` is a **list of the items the plugin requests** ([[Permissions and approval levels]] §1 and §3), values or globs, each a string `kind:target` or an object:

```json
"permissions": [
  "capability:run",
  "files.write:${workspace}/.papote/runner",
  { "item": "program:git", "version": ">=2.40", "why": "Reads and writes your repository" },
  { "item": "program:cargo", "optional": true },
  { "item": "secret:token", "label": "Git token", "why": "Pushes to your remote" }
],
"programs": { "homes": { "cargo": ["RUSTUP_HOME", "CARGO_HOME"] } }
```

What the add card asks, with a checkbox and a size on each item, all ticked but the `optional` ones; what is ticked becomes the plugin's **Granted** list in the workspace. What is unticked stays not listed: when a tool call needs it, the agent's approval level answers. The manifest is never changed by the answers. The reader refuses an unknown kind, a kind a plugin cannot request (`tool`, `agent.call`, `settings.change`, `plugin.add`, `plugin.grant`, `workspace.delete`, `page`), a duplicate, a glob where the kind takes none (`secret`, `capability`), `..` in a file root, a `version`, `optional` or `label` on the wrong kind, a secret of another plugin and `capability:run.person` without `capability:run`.

| Kind | Item | Notes |
|---|---|---|
| `files.read`, `files.write` | `files.write:${workspace}/out` | A file root (below), or a glob over one. |
| `files.cache` | `files.cache:${home}/.cargo` | File roots for caches and config folders of programs the plugin runs. |
| `program` | `program:git`, with `version`: `">=2.40"` | A program the plugin may run. `optional: true` replaces `programs.detect`: offered unticked, or ticked when the workspace already uses it; the core grants a detected one only where it finds it, and a later one asks with a card ([[Plugin runtime]]). |
| `network` | `network:https://host`, `network:tcp://host:port` | `https://host` for HTTP(S) (also covers the proxy's `CONNECT host:443`); `tcp://host:port` for non-HTTP traffic (database, SSH): `wasi:sockets` for plugin code, SOCKS5 through the proxy for programs. The one glob a manifest may request is a wildcard host, `network:https://*.<domain>[:port]` or `network:http://*.<domain>[:port]` ([below](#network-wildcard-hosts)), sized large; `network:*` and every other network glob are refused *(built 2026-12-10)*. |
| `embed` | `embed:http://localhost:*` | Origins allowed in sandboxed iframes. |
| `secret` | `secret:token` (the plugin's own; `secret:<plugin>/token` once read) | With `label` and `why`: the name and the reason shown ([[Secrets]]). The secret id is an ASCII letter, then ASCII letters of either case, digits, `-` or `_`, at most 64 characters (`check_secret_id` in `crates/papote-core/src/plugin/names.rs`; camelCase such as `githubToken` is accepted, so a secret setting's key can be one). Two ids of one plugin that differ only by case are refused ("`permissions.secrets: "token" and "Token" differ only by case; declare one`"), and so is one declared twice or with an empty label. |
| `capability` | `capability:clipboard.write` | What the plugin's views may ask the shell and the desktop app to do for them (the `host` list, below). |

`programs.homes` stays a separate key, `"programs": { "homes": { … } }`: it says how to run a program, not what is allowed. It is the person's own tool folders a program is given, by program name: `{ "cargo": ["RUSTUP_HOME", "CARGO_HOME"] }`. A closed list (`ToolHome`: `RUSTUP_HOME`, `CARGO_HOME`); any other value refuses the manifest, and so does a key that is not a program of `permissions`, or an empty list. See [[Rust plugin]] for how they are resolved and shown.

**The older object** (`"permissions": { "files": { "read": […], "write": […] }, "programs": { "always": […], "detect": […] }, "network": […], "embed": […], "secrets": […], "host": […] }`) is still read and converted into the same items, with a warning on the details page: `programs.always` and `programs.detect` become `program:` items (`detect` ones `optional`), `secrets` become `secret:` items with their label and description, `host` values become `capability:` items. The bundled plugins use the list.

**`capability:` values** (the older `host` list) are what the plugin's views may ask the shell and the desktop app to do for them: `capture.window`, `capture.screen` (desktop; large), `clipboard.write`, `globalKey` (a `global: true` command; large). Some values are for the backend instead: `browser` (the core's `browser.*` requests; large; enforced by the plugin host at every request), `browser.person` (with it, the views marked `actsForPerson` drive the person's own page; large; needs `browser`), `terminal` (the core's `terminal.*` requests; large; same enforcement; [[Terminal plugin]]) and `terminal.person` (the counterpart for terminals; large; needs `terminal`; **being built**), `run` (the core's `run.*` requests: runs of the workspace's scripts, each one process tree; large; enforced at every request; **Built 2026-12-06**; [[Runner plugin]]) and `run.person` (with it, the views marked `actsForPerson` start, stop and read any run as the person; large; needs `run`, else the manifest is refused: `manifest_checks.rs`). The add card's lines, from `HostCapability::label()` in `crates/papote-core/src/plugin/host.rs`: `run` "Runs your project's commands on your computer as you: any program and any file you can reach, with your environment, and your network outside Papote's proxy"; `run.person` "From the Runner tab, starts, stops and reads any run as you". An unknown value, or one listed twice, refuses the manifest (`host.rs`). The view values are enforced by the shell and the app, not the runner; they are recorded in the grant, served in the plugin's view and shown on the add card. A plugin never gets the pixels. See [[Screenshot plugin]] and [[Browser plugin]]. The sizes the add card shows come from the Risk sizes table ([[Permissions and approval levels]] §2): `capability:` is large unless the table says otherwise (`clipboard.write` and `capture.window` ship small).

- **Path variables** (all OSes): `${workspace}` (the workspace's optional folder: a `wasm` plugin whose grant names it does not start in a workspace without one), `${home}`, `${cache}` and `${data}` (the plugin's cache and data folders, per workspace and plugin: `<app data>/plugin-cache/<workspace>/<plugin id>/` and `<app data>/plugin-data/<workspace>/<plugin id>/`).
- **File roots:** a root is a path variable alone or followed by folders (`${home}/.cargo`), or a literal absolute path, `/…` or `<letter>:/…`. A segment may not contain `<` `>` `:` `"` `|` `?` `*` or a control character, nor be a device name (`CON`, `NUL`, `COM1`…), and `..` is refused. **No globs in a root the runner opens** (`${workspace}/**` is refused as a root): a glob item such as `files.write:${workspace}/out/**` is kept in the Granted list and judged by the approval level, but the runner pre-opens only whole folders, so a glob grants nothing the plugin can open at start. A variable root must stay inside its variable's folder. A `/…` root cannot be used on Windows, and `C:/…` cannot be used on macOS or Linux: the plugin is added and its start fails ("the file root /opt/tool cannot be used on Windows"). A grant that contains, equals or lies inside Papote's app data is refused at start, except the plugin's own `${data}` and `${cache}`; `${home}` is refused when the app data is under the home. The add card flags such roots (`unusableHere`, with `reason` `os`, `appData`, `noHome` or `noFolder`). Details: [[Plugin sandbox]].
- **A missing write folder:** a `files.write` root under `${workspace}` that does not exist yet is created when the plugin starts, inside the existing workspace folder only, never through a link or junction. A missing `files.read` root, a `${home}` root or an absolute root still fails the start.
- **Secret reference:** `secret:<plugin id>/<secret id>`, resolved by the runner's host so the plugin never sees the value ([[Secrets]]).
- **What the keys mean to the runner:** the `files.read` roots are pre-opened read-only; `files.write`, `files.cache` and `${data}` read-write; nothing else is reachable. For a `wasm` plugin `network`, `programs` and `secrets` are enforced through the broker (a program outside the grant, or missing from the recorded paths, answers `program-missing`); a native backend gets only advisory proxy variables. Each `programs` name is resolved when the plugin is added and its path recorded ([[Plugin sandbox]], [[Plugin isolation]]).
- **Sizes** replace the large-permission flags: every item the add card lists has a size from the Risk sizes table (a shell, an interpreter or `docker` is large, `network:*` is large, a `capability` is large unless listed small…), so a plugin cannot understate them ([[Permissions and approval levels]] §2, [[Plugin sandbox]]).

### Network wildcard hosts
*(built 2026-12-10)* A plugin whose download redirects to hosts it cannot name in advance (GitHub Actions logs at `<x>.actions.githubusercontent.com`, Azure blobs at `<account>.blob.core.windows.net`) may request a wildcard host. The runner and the proxy check every redirect hop, so an exact entry would refuse such a redirect. The same form is accepted in a `network:` item of the list and in the older object's `network` list. Code: `crates/papote-core/src/plugin/host_pattern.rs` (`check_wildcard_entry`, `check_wildcard_host`, `host_matches`), called by `check_network` in `plugin/permissions.rs`.

**Grammar.** `https://*.<domain>[:port]` or `http://*.<domain>[:port]`:

| Rule | Detail |
|---|---|
| The `*` | Only as the whole first label, `*.`, and nowhere else. |
| The domain | Two labels or more; at most 253 characters. |
| A label | Lower-case ASCII letters, digits and `-`; not starting or ending with `-`; 1 to 63 characters. A `network:` item is lower-cased when read (`network:http://*.Example.co.uk:8080` is read as `http://*.example.co.uk:8080`). |
| Last label | Not all digits, since a name ending in a number is an address. |
| Public suffix | The domain may not be on Papote's built-in list of public suffixes (below). |
| International names | Compared in ASCII: write the punycode form (`*.xn--bcher-kva.example`). |
| Port | Optional, `1`–`65535`; without it, 443 for `https` and 80 for `http`. `:*` is refused. |
| Scheme | `https` or `http` only. `tcp://` takes no wildcard: `wasi:sockets` checks resolved addresses, and an address has no name to match. |

**The public-suffix list** (`PUBLIC_SUFFIXES`, about 150 entries) is hard-coded. It is not the whole Public Suffix List, which Papote does not ship. It holds the two-level suffixes of country codes (`co.uk`, `com.au`, `co.jp`, `com.br`…), where anyone can register a name, and shared-hosting domains that give each account its own subdomain (`github.io`, `gitlab.io`, `herokuapp.com`, `pages.dev`, `vercel.app`, `netlify.app`, `workers.dev`, `azurewebsites.net`, `cloudfront.net`, `ngrok.io`…). One-label suffixes (`com`, `uk`) are already refused by the two-label rule. `githubusercontent.com` is left off the list on purpose: the Public Suffix List names it for cookie isolation, but its subdomains are GitHub's own.

**Matching.** `*.<domain>` matches a host that ends in `.<domain>` with one or more labels before it, at any depth: `*.githubusercontent.com` matches `a.githubusercontent.com` and `x.actions.githubusercontent.com`, because these redirect hosts vary in depth as well as in name. The labels before the domain may hold letters, digits, `-` and `_`. It never matches the domain itself (`githubusercontent.com` needs its own exact entry), an IP address, a sibling (`evilgithubusercontent.com`) or a name that only contains the domain (`githubusercontent.com.evil.net`). Case and a trailing dot are ignored; scheme and port must match exactly. A Blocked `network:` item that a wildcard covers still wins over it ([[Plugin sandbox]], **Wildcard entries**).

**Size.** Large, as every network glob is (the Risk sizes table's `network:*` row, [[Permissions and approval levels]] §2). The large card is the safeguard where the list cannot be: `*.blob.core.windows.net` is accepted, yet anyone can create a storage account under it, so such a grant can reach hosts that whoever wrote the manifest controls.

**Refused.** A bare `*` (`network:*`, refused in a manifest since 2026-12-10; Blocked lists, level rules and the Risk sizes table still take it), `https://*`, `a*.example.com`, `*.*.example.com`, `*.com`, `*.co.uk`, `*.github.io`, a `:*` port and any `tcp://` wildcard. The messages, from `host_pattern.rs`, where `<entry>` is the whole entry and `<host>` the part between the scheme and the port, each quoted. In the `permissions` list they are prefixed `permissions[<i>]: network:<target>: `.

| Fault | Message |
|---|---|
| `tcp://` with a `*` | `permissions.network: "<entry>": tcp:// takes no wildcard: wasi:sockets checks each address, which has no name to match` |
| Another scheme, or `*` alone | `permissions.network: "<entry>": a wildcard entry is https://*.<domain>[:port] or http://*.<domain>[:port]` |
| A bad port, `:*` included | `permissions.network: "<entry>": "<port>" is not a port (a wildcard entry takes one)` |
| `*` misplaced, `https://*` included | ``permissions.network: "<host>": the only wildcard is a whole first label, `*.`, as in *.example.com (not `*` alone, nor `*` inside a name)`` |
| Domain too long | `permissions.network: "<host>": the domain is over 253 characters` |
| A bad label | ``permissions.network: "<host>": "<label>" is not a label: lower-case letters, digits and `-`, not at either end, 63 characters at most`` |
| One label | ``permissions.network: "<host>": the domain after `*.` needs two labels or more (*.example.com)`` |
| Last label a number | `permissions.network: "<host>": a wildcard names the hosts of a domain, not of an address` |
| Public suffix | `permissions.network: "<host>": <domain> is a public suffix, under which anyone can register a name: name a domain under it (*.example.<domain>)` |

**Where it is enforced.** A granted wildcard item is written into the older `permissions.network` block (`permissions_of` in `permission_items/legacy.rs`), which is what reaches the runner and the proxy credential; other network globs are left out of that block and so fail closed.

## 8. Settings
A subset of JSON Schema, read strictly (an unknown keyword refuses the manifest). Papote draws the form on `/settings/plugins/<id>?ws=<ws>` ([[URL format]]) and adds a switch per contribution, which is why settings are not a slot.

| Keyword | Meaning |
|---|---|
| `type` | Required: `boolean`, `integer`, `number`, `string`, `array`, `secret`. |
| `title`, `description` | Shown in the form. |
| `default` | Optional; a setting without one has no value until set. A `default` that fails its schema refuses the manifest. |
| `enum`, `oneOf` | `oneOf` is `[{ const, title }]`: a select. Each choice must satisfy the rest of the schema (type, range, `pattern`, path rules), or the manifest is refused: a choice the form offers is one the core accepts when saved. |
| `minimum`, `maximum` | Numbers. |
| `pattern` | Strings: a regular expression that must match somewhere in the value; at most 512 bytes. |
| `items` | Required for an array: a boolean, number or string schema, without `default`. |
| `format` | A free string, unchecked except `path`. `glob` makes a glob list in the form. |
| `unit` | Text such as `"MB"` shown after the field; not converted: the stored value is in that unit. |
| `advanced` | Goes under the collapsed Advanced section. |
| `sensitive` | A command or a path to run, or a setting that widens what agents or programs reach (an agent share level, a safety guard, an image to run, trusting a project's code): see [Stored values](#stored-values). |
| `pathMode`, `pathExtensions`, `pathScope`, `pathAccess` | With `"format": "path"` only; `pathScope` and `pathAccess`: an absolute folder, below. |

A **key** is a letter then letters, digits or `_`, at most 64, never `disabled` (so never `slot.*`).

`"type": "secret"`: the key is the `id` of an entry of `permissions.secrets`, written the same, case included. Since secret ids accept either case (2026-12-10), a camelCase key such as `githubToken` works; the key must also pass the key rule above, so a secret id with `-` cannot be a setting, only a reference. It takes no `default`, `enum`, `oneOf` or `sensitive`, and never reads or writes the settings file. The value goes through `secrets.set`; `plugin.settings.set` refuses a `secret` setting.

**`"format": "path"`** (`settings/path_format.rs`): allowed on `"type": "string"` and on `"type": "array"` with `items` of `"type": "string"`; any other type refuses the manifest. `pathMode` is `"file"`, `"folder"` or `"any"` (default). `pathExtensions` only with `"pathMode": "file"`: 1 to 20 entries, each lowercase ASCII letters and digits without the dot, at most 16 characters. A **value** (each item of a list; checked on a `default`, on a value read from the file and on `plugin.settings.set`) is relative to the workspace folder, `/`-separated, with no empty, `.` or `..` segment, no leading `./` or `/`, no `\` and no `:`, no control character, not empty, at most 4,096 bytes; a trailing `/` is allowed. With `pathExtensions` it must end in one of them and may not end in `/`. `pathMode` is not checked against the value. The form draws a **Browse…** field ([[File selector]]).

Example: `"cacheDir": { "type": "string", "format": "path", "pathMode": "folder", "title": "Cache folder", "default": ".cache/" }`.

**An absolute folder** *(built 2026-12-10)*: `"pathScope": "absolute"` with `"pathAccess": "read"` or `"write"`, for a plugin that works on a folder outside the workspace (a "repositories folder"). Code: `crates/papote-core/src/plugin/settings/{folder,local,service_folder}.rs`; server `folder_probe.rs` (the disk check), `settings_methods.rs`; shell `state/folderSetting.ts`, `ui/settings/SettingLists.tsx` (`SettingFolder`).

- **Keywords.** `pathScope` (`"workspace"`, the default, or `"absolute"`) and `pathAccess` only with `"format": "path"`; `pathAccess` only with, and required by, `"pathScope": "absolute"`, which also requires one `"type": "string"` (never an array or its items: one folder, one grant) and `"pathMode": "folder"`, and refuses `default`, `enum`, `oneOf`, `pattern`, `pathExtensions` and `sensitive`. Any other mix refuses the manifest.
- **Where the value lives.** In Papote's own store (table `plugin_local_settings`, migration 26), per workspace, plugin and key, **never in the settings file**: a cloned repository cannot point a plugin at a folder. Removed when the plugin leaves the workspace and with the workspace.
- **The checks on save.** Absolute (`C:\…` or `C:/…` on Windows, `/…` elsewhere), at most 4,096 bytes, no control character, no `..` segment, no `*`, not a network or `\\?\` path; then the folder must exist and is **resolved** on disk (links followed); the resolved folder must not be a drive or file system root, the home folder or a folder holding it, nor reach Papote's app data. A failure is `-32602`.
- **The grant.** Saving needs `files.read:<folder>` (`read`) or `files.write:<folder>` (`write`) in the plugin's Granted list; a granted `files.write` root covers `read`, a glob never counts. Without it `plugin.settings.set` is refused `-32002` `{ reason: "needs-grant", item, size }` and nothing is saved; the page shows the item and its size on a card and, accepted, resends the same value with `grant: true`, which adds the item (origin: the person), saves the value and restarts the plugin if it runs (a file root is opened at start). A folder the Blocked list covers is `-32002` `blocked`. `files.write` outside the workspace is large.
- **Only the person sets it**, through the shell; no agent tool writes plugin settings. **Reset to default** clears the value and keeps the grant (revoked on the plugin's page).
- *Open question:* revoking the grant does not clear the value, which then names a folder the plugin cannot reach.

Example: `"reposDir": { "type": "string", "format": "path", "pathMode": "folder", "pathScope": "absolute", "pathAccess": "read", "title": "Repositories folder" }`.

How the form draws each type:

| Schema | Drawn as |
|---|---|
| `"type": "boolean"` | switch |
| `"type": "integer"` or `"number"` | number field (with `minimum`, `maximum`, `unit`) |
| `"type": "string"` | text field; `pattern` validates |
| `enum`, or `oneOf` | select |
| `"type": "array"` of strings with `"format": "glob"` | a glob list: one removable row each, add field |
| `"type": "string"` or array of strings with `"format": "path"` | a path field with Browse… |
| `"type": "secret"` | the secret field |
| `advanced: true` | under the collapsed Advanced |

The form has a **Save** button and a **Reset to default** per field. Other arrays show a note. After the form, an added plugin's page shows **What it lends**, **What it may touch** (the recorded grant, each entry with a **Revoke**), **Who uses it** and a link to its log in the Activity pane (`/w/<ws>?rpane=activity&plugin=<id>`).

Example: Files' `maxOpenMB` is `{ "type": "integer", "default": 10, "minimum": 1, "unit": "MB", "title": "Largest file the editor opens" }`.

### Stored values
A plugin's settings live in a file in the workspace folder, not in the person's database, so a team can share them.

- **Where:** `<workspace folder>/.papote/settings/<plugin id>.json`, one file per plugin: a flat JSON object of overrides. The core writes it only from the page, through a temporary file `.<id>.json.<random>.tmp` and a rename (the name is random and the file is created with `create_new`, which refuses any existing name, a link included; `.papote` and `.papote/settings` must be real folders, so a link a cloned repository planted is never followed, read or written), two-space indented, keys sorted, ending in a newline. It is deleted when no override is left. A file over 1 MiB is ignored whole.
- **Only overrides are stored.** A value equal to the default is removed, so a new default in an update reaches everyone who never changed that setting. Defaults come from `default` in the manifest, never from the file.
- **Reserved keys:** `slot.<slot id>` and `disabled` are kept as written and not checked; the `slot.*` keys reach the plugin among its settings, `disabled` does not.
- **Secrets are never there.** The value stays in the secret store ([[Secrets]]). A secret setting found in the file is not read: it is listed as `unknown` with `value: null` (never echoed to the shell) and a line that says to remove it from the file and set it in the secret store.
- **Limits live there too.** Every limit of a plugin is a setting (`maxOpenMB`, `maxReadKB`, a debounce, a cap), so the team can change it.
- **Resolving:** each setting's default, replaced by the file's value when that passes its schema. A bad value is listed (`invalid`) and its default applies; an undeclared key, or a secret's, is listed (`unknown`) and kept; a file that is not JSON or not an object gives `fileError` ("is not valid JSON (line 4, column 2): …") and the defaults only. Nothing is rewritten while the file is invalid: a save is refused (`-32002`, `file-invalid`).
- **What a cloned repository can do.** It can bring a settings file, so it can change limits, excluded globs, choices of formatter. It cannot widen what the plugin may do: grants stay in the app's store, never in the file. A setting the manifest marks `"sensitive": true` is inert when its value comes from the file: the plugin gets the default until the person approves that value on the plugin's settings page (**Approve** sends `plugin.settings.approve`). The value shown for approval has its control, bidirectional and zero-width characters written as `\u{XXXX}` (`shell/src/state/escapeHidden.ts`), so what is approved reads as it is. The approval is the SHA-256 of the value's canonical JSON, kept in SQLite (table `setting_approvals`: workspace, plugin, key, hash). A value from a `git pull` or a hand edit needs approval again; going back to the approved value does not; a value saved from the form is approved as it is saved, once the write has succeeded (a failed write records no approval and keeps the earlier one).
- **Watcher:** the core polls each read plugin's file every second (size and modification time) and reads again a file that changed, appeared or went. A change of the workspace's folder reads every added plugin's file at once.
- **To the plugin:** the resolved values in `initialize` as `params._meta["papote/settings"]`, beside `papote/workspace` `{ slug, name, folder? }` and `papote/folders` `{ data, cache? }` *(built 2026-12-10, [[Plugin runtime#Protocol]])*; on a change, the notification `papote/settings.changed` `{ changed: { key: value }, settings: { … } }` (a key that lost its value is `null`); and the request `settings.get` `{}`, answered with the same object. A native plugin sends it on stdio; a wasm one calls the WIT import `papote:plugin/settings` (`get: func() -> result<string, string>`, a JSON object as text).
- **To the shell:** each added plugin's view on `workspace/<slug>/plugins` carries `settings` (`PluginSettings`: `file`, `values`, `overridden`, `fileError`, `issues`, `readOnly`; `null` when not added). `when.setting` reads `settings.values`. Methods, each answering a `SettingsPage`: `plugin.settings` `{ workspace, plugin }`; `plugin.settings.set` `{ workspace, plugin, key, value }` (a value equal to the default removes the override); `plugin.settings.reset` `{ workspace, plugin, key }`; `plugin.settings.approve` `{ workspace, plugin, key, value }`. A bad value, or a key that is not a setting, is `-32602`. A refusal is `-32002` with `{ reason }`: `file-invalid`, `no-folder`, `folder-gone`, `changed`. A plugin not added is `-32001`.
- **No folder:** the defaults apply, `readOnly: "noFolder"`, and a save is refused. **Folder gone:** the values last read stay in use, `readOnly: "folderGone"`, and a save is refused.

### Choices on `one` and `chain` slots
The per-workspace choice on a `one` or `chain` slot is meant to live in the owner's settings file under the reserved key `slot.<slot id>`, written by the core. The core does not apply them yet: every contribution is on, and a `one` slot takes the first by priority. For `shell.viewer`, the person's one-off choice is the route hint `?viewer=<plugin>.<id>`.

## 9. Icons and logo
- **Icon set: [Lucide](https://lucide.dev)** (ISC), shipped by the shell, never bundled by plugins; `"icon": "git-branch"`. Neither the core nor the SDK has a list of icon names, only a shape check.
- **Own SVG** (brand marks): `"icon": "icons/pull-request.svg"`, drawn in `currentColor`.
- **`logo`** (top level, full-colour square SVG or PNG): shown only where the plugin is presented (catalogue, add-plugin card, Settings).
- **Emoji** are the person's content only, never an `icon` or `logo`.

### The mark
`mark` is an optional tangram tile the shell draws for the plugin, in Papote's avatar colourings, so it follows the light and dark theme. It is drawn where a plugin is presented: Marketplace cards, the store page head, the install views, the add-plugin card, Settings › Secrets and the plugin chips on Home's workspace cards.

**What the shell draws, in this order** (`tileKindOf`, `shell/src/ui/brand/pluginLook.ts`): the `logo` image once it is read, else the `mark`, else the Lucide `icon`, else the puzzle.

```json
"mark": {
  "colouring": "honey",
  "pieces": [
    { "tone": "accent", "points": [[8, 0], [16, 8], [8, 16], [0, 8]] },
    { "tone": "ink", "points": [[2.5, 2.5], [13.5, 2.5], [13.5, 13.5], [2.5, 13.5]] },
    { "tone": "ground", "points": [[6, 6], [10, 6], [10, 10], [6, 10]] }
  ]
}
```
That is the Rust plugin's (`plugins/rust/plugin.json`): a diamond, a square on it, and a square hole cut in the middle.

| Key | Content and limits (`crates/papote-core/src/plugin/mark.rs`) |
|---|---|
| `colouring` | One of `fig`, `lagoon`, `sage`, `iris`, `honey`, `papote` (`AvatarColouring`). |
| `pieces` | 1 to 12 pieces, drawn in the order given (later ones on top). |
| `pieces[].tone` | `ink`: the colouring's dark pieces. `accent`: its tangerine-like pieces. `ground`: the tile colour, to cut a hole. |
| `pieces[].points` | 3 to 16 points `[x, y]` of a flat polygon, in a 16×16 box: each a finite number from 0 to 16. |

- **Strict keys:** an unknown key inside the mark, a piece or a tone is a fault (`deny_unknown_fields`).
- **A bad mark never refuses the plugin:** it is dropped and the manifest gets the warning `mark: <why>; dropped`. The shell then falls back to the `icon`.
- **Agents.** An agent `<plugin>.<role>` of a plugin that has a mark wears the plugin's colouring in its bubble, its role as a flat tangram glyph, and from 32 px (`BADGE_MIN_SIZE`) the plugin's mark in a round badge at the bottom-right. Glyphs exist for the roles `writer`, `reviewer`, `tester`, `debugger`, `designer`, `investigator` and `engineer`; another role keeps its Lucide role icon.
- **Published:** the mark travels in a plugin's release record and index card ([[Updates and distribution]]).
- **Built-in plugins** that declare one, by colouring: `fig`: security, wiki; `lagoon`: browser, docker, typescript; `sage`: dashboard, files, git; `iris`: diagrams, mockups; `honey`: rust, screenshot; `papote`: claude.

## Complete example: the Wiki plugin
A `wasm` backend, a tab with two panes, a search provider, a link scheme, a card, tools, an agent and a guide (abridged). The Wiki's own manifest is `plugins/wiki/plugin.json`; the plugin is described on [[Wiki plugin]].

```json
{
  "$schema": "https://papote.dev/schema/plugin/1.json",
  "id": "wiki", "name": "Wiki", "category": "Writing", "version": "0.1.0", "api": 1,
  "description": "The workspace's wiki: Markdown pages filed in folders and linked by name, each written from sources you list.",
  "publisher": { "name": "Papote", "url": "https://papote.dev" },
  "keywords": ["docs", "markdown", "wiki"],
  "license": "MIT",
  "backend": { "kind": "wasm", "component": "dist/backend/wiki.wasm" },
  "permissions": ["files.write:${workspace}/.papote"],
  "settings": {
    "folder": { "type": "string", "format": "path", "pathMode": "folder", "default": ".papote/wiki", "title": "Folder" },
    "rewriteLinks": { "type": "boolean", "default": true, "title": "Rewrite links when a page is renamed" },
    "maxPageChars": { "type": "integer", "minimum": 1, "default": 200000, "title": "Largest page", "unit": "characters" }
  },
  "contribute": {
    "shell.tab": [{ "id": "wiki", "title": "Wiki", "icon": "file-text", "view": "dist/views/tab.js" }],
    "shell.pane": [
      { "id": "pages", "title": "Pages", "icon": "folder", "bar": "tab:wiki", "view": "dist/views/pages.js" },
      { "id": "this-page", "title": "This page", "icon": "file-text", "bar": "right", "view": "dist/views/this-page.js" }
    ],
    "shell.search": [{ "id": "pages", "title": "Wiki", "icon": "file-text", "handler": "search" }],
    "shell.link": [{ "scheme": "wiki", "handler": "resolveLink" }],
    "shell.command": [{ "id": "new", "title": "New page", "handler": "newPage" }],
    "conversation.card": [{ "kind": "page", "view": "dist/cards/page.js" }]
  },
  "tools": { "list": {}, "create": { "size": "medium" }, "update": { "size": "medium" }, "delete": { "size": "large" } },
  "agents": ["agents/writer.md"],
  "guide": "GUIDE.md",
  "note": "\"Doc\" or \"wiki page\" means a page of this workspace's Wiki, made with the `wiki.*` tools. Call `guide` for `wiki` before creating or changing a page."
}
```

The grant is `${workspace}/.papote`, not the pages' folder: the index (`.papote/wiki.json`) and the lock sit beside it, and a root is a folder.

## Reader notes
- `shell.link`: a scheme is 1 to 32 characters, a lowercase letter then lowercase letters, digits, `+`, `-`, `.`; `conversation` and `show` are refused. It is unique within the plugin; when two plugins claim one scheme, the first added owns it.
- Typed entries are served in the added plugin's view on `workspace/<slug>/plugins` (`panes`, `commands`, `menus`, `viewers`, `search`, `links`, `slotViews`). Every handler is called through the core (`plugin.runCommand`, `plugin.runMenuItem`, `plugin.search`, `plugin.call`).
- Plugin order, wherever a rule says "the order the plugins were added", is `added.addedAt`, then id.
- The TypeScript entry types are in `bindings/` (`TabEntry`, `StatusEntry`, `CardEntry`, `PaneEntry`, `CommandEntry`, `MenuEntry`, `ViewerEntry`, `SearchEntry`, `LinkEntry`, `When`, `PluginPermissions`, `SettingSchema` and others); there is no generated `Manifest` type.
- The first plugin written against it: `plugins/demo` ([[Plugin SDK]]).
