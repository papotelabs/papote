# File selector

A shared component that lets the person pick a file or a folder: a text field with a **Browse…** button, and the dialog it opens. The shell uses it (Settings › This workspace › Folder, the workspace dialogs, plugin settings) and plugin views use it through the component contract, so both look and behave alike.

## Design

- **A server-side browser, Papote's own dialog, not the OS dialog.** It works the same in a browser and in the Tauri desktop app, whose window capability does not allow the dialog plugin's `open`. The server lists directories over its WebSocket JSON-RPC.
- **A plugin's picker is limited to the plugin's granted folders** (typically the workspace folder). Picking grants nothing new. **The shell's own use** may browse the whole machine the server runs on.
- **It lives in the component library:** a `ui-*` component in the plugin contract (`packages/plugin/src/components.ts`, `componentEvents.ts`, `componentSpecs.ts`), drawn in `shell/src/ui/lib/`, bridged to plugin views in `shell/src/ui/plugins/RemotePath.tsx`, and used by the shell and by plugins ([[UI component guidelines]]).

"The machine the server runs on" is, in the desktop app, the person's computer; with a remote backend ([[Deployment]]) it is the work box, as the Folder path field already is (`settings.set` checks the path on the server, `crates/papote-server/src/workspace_folder.rs`).

Uses today:

- Settings › This workspace › **Folder** › **Browse…** (`shell/src/ui/settings/WorkspaceFolder.tsx`), the source add form (`SourceAddForm.tsx`) and the new-workspace dialog (`NewWorkspaceDialog.tsx`), all in the shell's scope.
- A plugin's settings page: **Browse…** on every `"format": "glob"` setting, and `"format": "path"` settings ([below](#the-plugin-settings-page)).
- Plugin views, through `ui-path-field` and `ui-file-dialog`.

## The components

Two contract components, so that a view can have the field or only the dialog. Each has one entry in `ComponentProps`, `ComponentEvents` and the component specs, a drawing in `shell/src/ui/lib/`, a bridge in `shell/src/ui/plugins/`, and a test that holds the specs equal to the prop types (see [[Remote rendering]]).

### `ui-path-field`

A text field showing a path, with a **Browse…** button after it that opens the dialog.

| Prop | Type | Meaning |
|---|---|---|
| `label` | `string` | The field's accessible and visible label. Required. |
| `mode` | `"file" \| "folder" \| "any"` | What is picked. Required. `"any"` lets **Choose** take a highlighted file or folder; the `change` payload is the path only, so a caller that must tell a folder from a file asks `fs.stat`. |
| `value` | `string` | The path shown. The shell owns it, as a text field's: the person's pick or typing shows at once; the view may set it back. |
| `placeholder` | `string` | |
| `disabled` | `boolean` | Both the field and the button. |
| `extensions` | `string[]` | `mode` `file` only: lowercase extensions without the dot (`["json", "toml"]`). Other files are listed dimmed and cannot be chosen. At most 20, each at most 16 characters. |
| `writable` | `boolean` | The pick must lie in a granted folder with write access (a destination). Read-only places are listed but **Choose** is disabled with a reason. |
| `start` | `string` | The folder the dialog opens at when `value` is empty or not in scope. |

| Event | Payload | When |
|---|---|---|
| `change` | `{ path: string }` | A path was committed: **Choose** in the dialog, or Enter or leaving the field with typed text that **checks out** (below). Not sent per keystroke. |

- **Typed text is checked before `change`** with `fs.stat`: it must exist, be of the right `mode`, lie in scope, and for `writable` be writable. While it does not, the field shows the reason under it (`aria-invalid`, `aria-describedby`) and no `change` is sent. A path the dialog chose needs no second check.
- **The view never says whose grants apply.** The bridge fills in the workspace and the plugin id from the view's own context (`Ctx.workspace`, `Ctx.plugin` in `shell/src/ui/plugins/remoteCtx.ts`); there is no prop for it, so a view cannot ask for another plugin's folders.
- **Limits that cross the worker boundary:** `value` and `start` at most 4,096 characters, `extensions` as above, and the usual message caps ([[Remote rendering]]). **No listing ever crosses it**: the entries are drawn by the shell, so the 500 options of a `ui-listbox` do not apply here.
- **ARIA:** the field is a labelled text input; **Browse…** is a button with `aria-haspopup="dialog"`, its name "Browse…" followed by the field's label, so two fields on a page are told apart.

### `ui-file-dialog`

The dialog alone, for a view whose trigger is not a field (a menu item, or the **Browse…** of a glob list, which has no single path to show).

| Prop | Type | Meaning |
|---|---|---|
| `open` | `boolean` | |
| `title` | `string` | Required. Text from the view, shown as it is. |
| `mode`, `extensions`, `writable`, `start` | | As on `ui-path-field`. `value` is the choice shown when it opens. |
| `confirm` | `string` | The label of the choosing button (**Choose** by default). |

| Event | Payload | When |
|---|---|---|
| `change` | `{ path: string }` | The person chose. |
| `close` | `ClosePayload` | Escape, a press outside it, or **Cancel** (`reason` `escape`, `outside`, `button`), as `ui-dialog`'s. |

The bridge closes the dialog at once on **Choose** and sends `change`, as Escape closes a `ui-dialog`; the view does not set `open` to false itself.

### In the shell's library

Code in `shell/src/ui/lib/`: `FileDialog.tsx`, `PathField.tsx`, `fileBrowse.ts` (paths, order, the Choose rule, breadcrumbs; no DOM) and `fileStrings.ts` (the words). They do not know the connection: they take a **browser** object, `{ list(path, options), stat(path) }`, so the library stays free of the socket. `shell/src/state/fs.ts` makes two over `connection.request`, as `shell/src/state/plugins.ts` does for `plugin.call`:

- `shellBrowser()`: no plugin; the whole machine.
- `pluginBrowser(workspace, plugin)`: what the bridge hands the dialog, from the view's `Ctx`.

A `-32007` answer is read as `BrowseError { reason }`.

The library `PathField` has more than the contract: `onInput` (every keystroke), `verify` (default true; `false` skips the typed-text check), `resolve` (typed text as a whole path, for a relative setting), `accept` (the caller's rule, for typed and chosen picks), `error` (a reason from elsewhere, such as the server's refusal on save), `labelHidden` and `dialogTitle`. `onChange` gets `{ path, kind }` (`kind` null when unchecked). It commits typed text on Enter or when focus leaves, once per text; empty text commits `""` unchecked. Settings › This workspace › Folder uses `onInput` and `verify={false}`: **Choose** sets the field's draft text like typing does and does not save; the existing **Save** and its server-side check (`workspace_folder::check`) stay the one place that records it.

## The dialog

A modal built on the library `Dialog` (`size: "wide"`), so focus stays inside and Escape closes it. It is a list of what is in a folder, not a tree: one folder at a time, like the Files tab's `tree.list`.

```salt
{+
  Choose a folder
  {
    [ ↑ ] | "C:\Users\ben\projects\papote                    "
  }
  { [This computer] > [C:\] > [Users] > [ben] > [projects] }
  {+
    {  "📁 crates              " | "          " | "17 Nov" }
    {  "📁 shell               " | "          " | "18 Nov" }
    {  "📁 .git                " | "          " | "18 Nov" }
    {  "📄 Cargo.toml          " | "1.2 KB    " | "16 Nov" }
  }
  { [X] Show hidden files }
  "4 folders, 12 files"
  { [ Cancel ] | [ Choose ] }
}
```

| Part | Behaviour |
|---|---|
| **Path field** | The folder shown, editable. Enter lists the path typed (`fs.list`); a file typed opens its folder with the file highlighted; on error the message appears under it and the list stays. Ctrl+L (⌘ L) focuses it. Enter there never submits a form around the picker. |
| **Breadcrumbs** | `nav` labelled "Location"; each segment is a button that goes to that folder; the last is `aria-current="location"`. The first is **This computer** in the shell's use; in a plugin's, the granted folder's own name. Past 5 segments they collapse into the first, **…** (text, not a button) and the last 3. |
| **Up** | An icon button "Up one folder", also Alt+↑ and Backspace in the list. In a plugin's picker it stops at the granted folder; with several granted folders it goes to the list of them. |
| **List** | The entries of the folder: icon, name, and for a file its size and modified date. Folders first. A virtual list (the shell's `VirtualList`), one tab stop, roving. Sorted by `Intl.Collator` with `numeric` and `sensitivity: "base"` in the default locale; sizes by powers of 1,024 with `Intl.NumberFormat` units (`1.2 kB`); dates `dateStyle: "medium"` ([[UI component guidelines]]). |
| **Show hidden files** | A switch, off by default; asked of the server (`hidden`), which also decides what hidden means. A module-level signal: remembered for the session, for every picker. |
| **Choose** | `mode` `folder`: the folder shown (files are listed dimmed and `aria-disabled`; a highlighted file counts as none). `mode` `file`: the highlighted file (disabled until one is). `mode` `any`: the highlighted entry (disabled until one is). In `file` and `any` mode, Enter or a double click on a file chooses it. Disabled, with its reason in the status line, for a path outside `writable` or one the caller's `accept` refuses (such as "Pick something inside the workspace folder."). |
| **Status line** | `role="status"`: the counts ("4 folders, 12 files", plural forms by `Intl.PluralRules`), or why **Choose** is off. |

**Where it opens:** at `value` (a file's folder, the file highlighted), else `start`, else **the top** (This computer, or the granted folders). `fs.list` cannot ask for the person's home. Settings › Folder passes the typed folder as `value` and the **Current folder** as `start`.

**Keys.** ↑ ↓ Home End PageUp PageDown move; a typed letter jumps to the next name starting with it (over the loaded entries); Enter opens a folder, or in `file` mode chooses a file; a double click is Enter; Space highlights; Escape closes. A keydown inside the dialog stops there (Escape excepted, the dialog's cancel), so none reaches the view or the shell's keymap.

**ARIA.** The list is `role="listbox"` labelled "Folders and files", its rows `role="option"` with `aria-selected`, `aria-setsize` and `aria-posinset` (the list is virtual). A row that cannot be chosen (a dimmed file, a link, a read-only place under `writable`) has `aria-disabled="true"` (`RowInfo.disabled` in `VirtualList`). An error is `role="alert"`.

### Windows drives and the start of the list

- **In the shell's use**, the top of the browser is **This computer**: on Windows the drives (`C:\`, `D:\`, …), on Linux and macOS the single root `/`.
- **A path starting with two separators is refused** before any disk access, with `-32602`: a UNC share (`\\server\share\…`), a verbatim (`\\?\C:\…`) or device form, in `fs.list`, `fs.stat`, `settings.set` (the folder), `workspace.create` and `plugin.installPlan { path }`, by `is_network_path` (`plugin/granted_roots.rs`). The same check refuses a local-folder address in `plugin.sourceAdd` and `plugin.sourceProbe`, as `bad-address` (`-32002`), and skips a saved one at start with a log line. A folder the server lists is still shown without a verbatim prefix. Paths go to the server and come back **in the server's own form** (backslashes on Windows), which is what `settings.set` takes for the Folder setting.
- **In a plugin's use there are no drives:** the top is the list of granted folders (or the one granted folder, opened at once). A plugin's picker learns its roots with one `fs.list` of the top when it opens.

### When a folder cannot be read

Opening a folder that fails shows the error in the list's place, in words (`role="alert"`), and keeps the breadcrumbs, the path field and **Up** working, so the person is never stuck in it:

| `reason` | Shown as |
|---|---|
| `denied` | "Papote cannot open this folder: the system refused." |
| `not-found` | "This folder no longer exists." (It went since the listing above it.) |
| `not-a-folder` | "This is a file, not a folder." |
| `outside-grant` | "This plugin may not look here." (plugin's use) |
| `no-roots` | "This plugin has no folder it may browse." (plugin's use) |
| `unreadable` | The OS's message, as it is. |

The sentences go through the translation function. A folder listed in its parent that turns out unreadable is not marked in advance: finding out costs a read per entry.

## The RPC

Two read-only methods, named `<area>.<verb>` like `plugin.call`, `settings.set` and `activity.list` ([[Backend design]]). Code in `crates/papote-server/src`: `fs_rpc.rs` (params, results and error data, with ts-rs bindings), `fs_methods.rs` (scope and dispatch, reached from `call_simple`'s fall-through before `plugin.settings*`) and `fs_read.rs` (the blocking reads, in `spawn_blocking`). The shell's `Methods` table (`shell/src/api/rpc.ts`) has a row each.

### `fs.list`

| | |
|---|---|
| Params | `{ path?: string, workspace?: string, plugin?: string, hidden?: boolean }` |
| Result | `{ path: string, parent: string \| null, entries: FsEntry[], more: number, access: "read" \| "write" }` |

- `path`: an absolute path, in the server's form (`/` and `\` accepted on Windows). **Omitted or `""`: the top**: in the shell's use *This computer* (the drives on Windows, `/` elsewhere), in a plugin's the granted folders.
- `plugin` and `workspace` go together: the plugin whose grants limit the call. **Both absent: the whole machine.** One without the other is `-32602`.
- `hidden`: include hidden entries (false when absent). Hidden is a name starting with `.`, and on Windows an entry with the hidden or system attribute.
- Result `path` is what was listed, normalised (separators made the OS's own, `.` parts and a trailing separator dropped, `\\?\C:\x` shown as `C:\x`; other verbatim and UNC prefixes kept as written); `parent` is the folder above it, `""` for the top, `null` at the top itself or at the only granted folder; `access` is what the plugin may do there (always `"write"` in the shell's use, which the OS will still check).
- `entries[]` is a `FsEntry`: `{ name: string, kind: "folder" | "file" | "other", link?: true, hidden?: true, size?: number, modified?: number }`. `size` (bytes) only for a file; `modified` is milliseconds since the epoch, as the core's `Timestamp`. At the top, an entry's `name` is the **whole path** of the drive or granted folder.
- **Sorting and the cap.** The server sorts: folders first, then the Unicode lowercase name, then the name itself (so the order is total). It then keeps the first **2,000** (`fs_rpc::MAX_ENTRIES`; the Files tab's `tree.list` keeps 20,000 because its entries are slimmer) and says how many were left out in `more`. Only the kept entries are stat'ed for size, date and a link's target, so a huge folder costs one read of its names. The server's order decides only which entries survive the cap; **the shell re-sorts what it shows** with `Intl.Collator` and keeps folders first. With `more` above 0 the dialog says so and points at the path field.
- A name that is not valid Unicode is shown with replacement characters and cannot be chosen.
- **The top:** on Windows the drives `A:\`…`Z:\` that exist (each letter probed on its own thread, all waited for at most 2 s: a drive that does not answer in time, a disconnected network drive for one, is left out of that listing and is not probed again until its probe ends), elsewhere `/`. In a plugin's use with one root the top **is** that root (`path` the root, `parent` null); with several, the list of them, `access` `read`. Going up from a folder whose parent is outside every root gives `""` with several roots, `null` with one.
- **Links.** In the shell's use a link, a Windows junction or any name-surrogate reparse point is **followed** for `kind` and `size`, and carries `link: true` for its icon (a broken one is `other`, and so is one whose target is a network share or a device, `\\host\share`, `\\?\UNC\…` or `\\.\…`: it is never followed, because following it would have Windows authenticate to that host; a target chain is read up to 8 links, and a folder link in the middle of a target's path is not looked into). In a plugin's use it is listed as `kind: "other"`, `link: true`, and **cannot be entered or chosen** (see [How a plugin's call is limited](#how-a-plugins-call-is-limited-to-its-grants)).

### `fs.stat`

| | |
|---|---|
| Params | `{ path: string, workspace?: string, plugin?: string }` |
| Result | `{ path: string, kind: "folder" \| "file" \| "other", size?: number, modified?: number, access: "read" \| "write" }` |

Checks a typed path: the path normalised, what it is, what the plugin may do there. Same scoping and errors as `fs.list`. It answers about one path and lists nothing.

### Errors

| Code | When | `data` |
|---|---|---|
| `-32602` | `path` not absolute, containing a NUL or a `..` segment (`/` and `\` both separate segments), over 4,096 bytes; `plugin` without `workspace` or the reverse; unknown params | none |
| `-32001` | unknown workspace, unknown plugin, or the plugin is not added to the workspace | `NotFoundData` `{ reason }` (`unknown-workspace`, `unknown-plugin`, `not-added`), as every method |
| `-32007` | the path cannot be listed or checked | `FsErrorData` `{ reason, message? }`, `reason` one of the six above; `message` the OS's text for `unreadable` |

`-32007` ("the file system refused the path", `codes::FS_REFUSED` in `crates/papote-server/src/rpc.rs`, `codes.fsRefused` in `shell/src/api/rpc.ts`) is its own code rather than a reuse of `-32002`, which `ChangeRefusalData` already types for plugin changes, or `-32602`, which the Folder setting's own check uses and which would hide the difference between a bad request and a place that is not there. An IO error maps to `not-found` (also a file in the middle of the path), `denied`, or `unreadable` with the OS's text.

**Outside the grant answers the same whether the path exists or not**: `outside-grant`, so a plugin's picker cannot be used to learn what exists beyond its folders. Tests hold existing, missing and through-link paths to byte-identical errors.

### Where it is served

```mermaid
sequenceDiagram
    box rgba(100,150,240,0.15) App shell
        participant V as Plugin view (worker)
        participant S as Shell
    end
    box rgba(90,190,120,0.15) Server and core
        participant R as papote-server (fs.list)
        participant G as Gateway / host
    end
    V->>S: node ui-path-field, press Browse… (events only, no path crosses)
    S->>R: fs.list { path, workspace, plugin } (the shell adds both from the view's Ctx)
    R->>G: granted_roots(workspace, plugin)
    G-->>R: folders with access, from the recorded grant
    R->>R: check path against the roots, then list (blocking task)
    R-->>S: { path, parent, entries, more, access }
    S->>V: change { path } when the person chooses
```

## How a plugin's call is limited to its grants

A plugin's granted folders are its recorded `PluginGrant.permissions.files` (`read`, `write`, `cache`), stored per workspace in `workspace_plugins`. The runner's pre-opens come from them. The picker offers exactly what the runner would let the plugin reach, so it uses the **same resolution**, not a second one.

1. **The roots, one rule with the runner.** The roots part of `start_config` is factored into `file_preopens` (`crates/papote-core/src/plugin/sandbox.rs`): resolution (`${workspace}`, `${home}`, `${cache}`, `${data}` or a literal path), merging, the cover rule, the absolute-path checks and the app-data/compiled-code refusals. `start_config` calls it with `files.read`, `files.write`, `files.cache` and `${data}`; **`granted_roots`** (`crates/papote-core/src/plugin/granted_roots.rs`) with `files.read` and `files.write` only, so the plugin's own scratch folders are never offered. A grant the runner would refuse gives no roots.
2. **The port.** `PluginHost::granted_roots(workspace, plugin) -> Result<Vec<GrantedRoot>, PluginError>` (`GrantedRoot` `{ path, access }`), implemented in `crates/papote-plugin-host/src/roots.rs` with the same `Sandbox` paths the runner is started with; reached through `PluginGateway::granted_roots`, which checks the workspace first. A grant that cannot be resolved (no workspace folder, a root this OS cannot use, one reaching Papote's data) answers an **empty list**, which the server turns into `no-roots`; a host with no `Sandbox` offers no roots. Native plugins are scoped by their recorded grant like wasm ones. A plugin that is not added is `not-added`.
3. **The lexical check**, `check_requested` and `place` in `granted_roots.rs`: `place` picks the innermost root holding the path (the one the walk starts from) and the largest access of the roots holding it, with `root_paths::within`, which compares folder by folder, `/` and `\` alike and ignoring case on Windows. A path with a `..` segment is refused, never collapsed. Outside every root is `outside-grant` before any IO. It is pure, so it is testable without a disk.
4. **The IO, in the server.** Like `workspace_folder.rs`: `spawn_blocking`, in `fs_read.rs`.

**Links and junctions that escape the root.** The lexical check cannot see a link inside a granted folder that points out of it. For a plugin's call the server walks the requested path **component by component from the root** (`fs_read::walk`) with `symlink_metadata` and refuses (`outside-grant`) a path that passes through a link; it lists such an entry as `kind: "other"`, `link: true`, never enters it. After the walk it also canonicalises the final folder and checks that it is still inside the same root. `walk` answers that canonical path, and the plugin's `fs.list` and `fs.stat` read from it, never from the requested path by name again. A program with write access to the grant could still swap a checked subfolder for a junction between the walk and the read, so `fs.list` resolves the folder once more after `read_dir` has opened it and refuses it (`outside-grant`) if it changed or became a link (`fs_read.rs` `list_within`). The root itself may be a link or junction (the runner opens it as granted).

**Why every link, even one pointing inside the root:** the runner refuses every junction ([[Plugin sandbox]]), so a picker that let the person pick through one would offer a path the plugin then cannot open. "A link" is what Rust's `FileType::is_symlink` reports, which on Windows is every **name-surrogate** reparse point (symbolic links and junctions). Other reparse points (OneDrive cloud files, deduplicated files) are **not** refused: they are ordinary files to the runner, and refusing them would hide every file of a workspace kept in OneDrive.

**What this does not defend against.** A link made between the check and the read (a race) can only leak a listing, never write. The plugin's own access stays what the runner enforces, so the picker's check is about what the dialog *shows and accepts*, not a wall ([[Plugin isolation]] lists the walls). The picker checks nothing about what the plugin does with the path afterwards: it holds a path string, and if that is outside its pre-opens the runner refuses it, which is why picking grants nothing new.

**Who may call.** `fs.list` and `fs.stat` are WebSocket methods, so only a holder of the per-launch token can call them ([[Backend design]]); plugins never have it. A plugin view's picker reaches them **through the shell on the plugin's behalf**: the worker's node only draws a `ui-path-field`; the shell, not the worker, sends `fs.list` with the `plugin` taken from the view's own context. A worker cannot name another plugin, and it cannot ask for the whole machine, because the scope is not a prop.

**The shell's use is not limited.** With no `plugin` the server lists any folder the server process can read. That is the same reach the token-holder already has through the workspace Folder setting and the agent's tools; it exposes directory names and sizes only. For a remote backend it is the work box.

## The plugin settings page

The shell draws a plugin's settings from `plugin.json`'s `settings` ([[Plugin manifest]] for the syntax). Code: `shell/src/ui/settings/{PluginSettings,SettingRow,SettingLists}.tsx` and `shell/src/state/pluginSettings.ts`. The page is at `/settings/plugins/<id>?ws=<ws>` ([[URL format]]), under a **Plugins in <workspace>** group of the Settings list that names **every plugin added** to the workspace (the schema is known only from `plugin.settings`, so the list cannot tell which have settings; a page without any says so). It is reached also from the gear on the plugin's tab and a **Settings** button on its store page.

- The person edits drafts; **Save** sends one `plugin.settings.set` per changed setting; a `-32602` shows on that field, any other refusal stops the save and shows beside Save. **Reset to default** and **Approve** act at once. No new method serves it: `plugin.settings`, `.set`, `.reset` and `.approve` carry the schema (with `pathMode` and `pathExtensions`) and refuse a bad path with `-32602`.
- Below the form: **What it lends**, **What it may touch** (with **Revoke**), **Who uses it** and a link to its log ([[Plugin manifest]]).
- The `secret` field is drawn by `SecretSetting.tsx`: a row with its state (set, unset or locked) and Show / Hide, Set / Replace, Clear and Unlock buttons; the value is typed in a password field and saved to the secret store, and shown only on Show, for 30 s at most ([[Secrets#The shell]]).
- Not drawn: **Switch parts on and off** and **Extension slots** (no backend), and an array of anything but strings (a note names the file to edit).

The settings page is the shell's own code, so it calls the library `PathField` and `FileDialog` directly, not through a worker view. Both kinds of setting below are scoped to **that plugin's granted roots** (`files.read` and `files.write`; for Files, the workspace folder) through `pluginBrowser(workspace, plugin)`, so the **server** still limits the listing by the plugin's grant.

### `"format": "glob"`: Browse… beside the add field

Files declares `exclude` (`plugins/files/plugin.json`): `type: "array"`, `items: { "type": "string" }`, `format: "glob"`, title "Excluded files". The glob list is one pill per entry with a remove button, an add field (Enter adds; it does not save) and **Browse…**, which opens a `FileDialog` with `mode="any"`, `start` the workspace folder. On **Choose**:

- the pick is turned into a path **relative to the workspace folder**, `/`-separated whatever the OS, compared folder by folder as `root_paths::within` does (so ignoring case on Windows); a **folder gets a trailing `/`** (`target/`, `node_modules/`), a file does not (`Cargo.lock`);
- the entry is **added to the list**; a duplicate is not added, its pill is marked and "… is in the list already." is said;
- a pick **outside the workspace folder** (a granted root may be wider) cannot be written relatively: **Choose** is disabled there with the reason "Pick something inside the workspace folder.";
- the pick is a literal path, **not** a pattern: a name containing `*`, `?`, `[` or `{` is added as it is. The person edits the row after adding it to make a glob of it.

The dialog does not ask the server for the relative form: the shell has the workspace folder from the workspace record and does the string work, so `fs.list` stays unchanged.

### `"format": "path"`

A setting that is one path or a list of paths. The core checks it in `crates/papote-core/src/plugin/settings/path_format.rs`, read by `check_schema` and `SettingSchema::check`; [[Plugin manifest]] lists the rules.

- `type` `string`, or `array` with `items` of `type` `string`; any other type is refused when the manifest is read. Other formats are free strings (`SettingSchema.format: Option<String>`, `settings/schema.rs`).
- Drawn as a library `PathField` with **Browse…**, in the plugin's scope; for an array, a list of rows each a `PathField`, with an add button. `mode` comes from the optional keyword `pathMode` (`"file"`, `"folder"` or `"any"`, default `"any"`), `extensions` from `pathExtensions`.
- **The stored value is relative to the workspace folder** (`/`-separated, no `..`), **without** a trailing `/` for a folder (only glob entries get one). The core's `check` refuses an absolute path or a `..` segment, so a settings file brought by a cloned repository cannot point a plugin at a place outside the workspace. The dialog's **Choose** is disabled outside the workspace folder, as for a glob.
- **Except an absolute folder** (`"pathScope": "absolute"`, *built 2026-12-10*): its field (`SettingFolder`, `SettingLists.tsx`) browses the whole machine in the shell's scope, keeps the absolute path, and saving it asks the person for the plugin's grant on that folder ([[Plugin manifest#8. Settings]]).
- Typed text goes through `fs.stat` as on `ui-path-field`, with the relative value resolved against the workspace folder; the reason shows under the field.
- Files declares no `path` setting; the first one will be a plugin's own.

## Types and tests

Bindings in `bindings/`: `FsListParams`, `FsListResult`, `FsEntry`, `FsKind`, `FsAccess`, `FsStatParams`, `FsStatResult`, `FsErrorData`, `FsErrorReason`, `PathMode`; `SettingSchema` has `pathMode?` and `pathExtensions?`. The shell's `Methods` table (`shell/src/api/rpc.ts`) has `fs.list`, `fs.stat` and the four `plugin.settings*` methods.

Tests:

- `crates/papote-core/src/plugin/granted_roots_tests.rs`: same roots as the runner's pre-opens, no cache or data, refusals, `..`, innermost root, case on Windows.
- `crates/papote-server/src/fs_read_tests.rs`: sort, cap, hidden, junction or symlink followed or refused, a root that is a link.
- `crates/papote-server/tests/fs_ws.rs`: both scopes over the socket, `no-roots`, outside, `..`, through a junction, same error whether it exists.
- `shell/test/fileBrowse.test.ts`, `shell/test/pluginSettings.test.ts`, `packages/plugin/test/view.test.ts`.
