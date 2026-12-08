# Files plugin

**Files lends the Files tab to the Dev starter: a file tree and an editor for the workspace's folder, quick open and search, `file:` links, and five agent tools (`files.read`, `files.search`, `files.edit`, `files.write`, `files.delete`).** It is a plugin, not the core ([[App shell and workspace]]); for people who build it and for authors of plugins that fill its slots. Drawn in [papote/files#overview](../../../.papote/design/papote/files/overview.html).

Code: `plugins/files`. The backend is a wasm component in Rust (`backend/src/`), the views are TypeScript (`views/`), the types both sides share are in `shared/types.ts`. Its `README.md` has the build and test commands; `pnpm test` runs vitest, then `cargo test`, and `cargo fmt --check`.

| Part | In short | Mockup |
|---|---|---|
| The Files tab | tree, editor tabs, find bar, save | [papote/files#files-tab](../../../.papote/design/papote/files/files-tab.html) |
| Quick open and search | Ctrl P file picker; Ctrl K files and text search; search across files | [papote/files#search](../../../.papote/design/papote/files/search.html) |
| Editor extensions | the slots other plugins fill: gutter, diagnostics, lens, hover, definition, save chain | [papote/files#editor-extensions](../../../.papote/design/papote/files/editor-extensions.html) |
| Open with… | a viewer per file type | [papote/files#open-with](../../../.papote/design/papote/files/open-with.html) |
| The agent on files | the five tools | [papote/files#agent-files](../../../.papote/design/papote/files/agent-files.html) |
| Settings and permissions | the form and the grant | [papote/files#settings](../../../.papote/design/papote/files/settings.html) |
| Edge states | empty or missing folder, huge file, binary file, changed on disk | [papote/files#edge-states](../../../.papote/design/papote/files/edge-states.html) |

Files is one of the Dev starter's three plugins (Files, Git, [[Runner plugin]]). It owns `file:` links ([[URL format]], [[Core slot handlers]]). Agent files are edited in its tab ([[Agent protocol]]).

## The tab
- **Left:** an Explorer and a Search view (an in-view tab, **Explorer | Search**, Ctrl ⇧ F). Git's Changes pane is in the Git tab's rail, not in this tab ([[Git plugin]]).
- **Right:** open files as tabs, the editor ([[Code editor widget]]), and the compare view when a clash needs it ([[Diff widget]]).
- **Address:** `/w/dev/files/server/src/runner/restart.rs?line=15` ([[URL format]]). Hints, each dropped with a `replace` once used: `?line=`, `?find=`, `?search=`, `?view=text|rendered` (Markdown), `?do=<command>` (`quick-open`, `search-files`, `new-file`, `new-folder`). A hint on the tab's root keeps the open file.
- **Commands are global.** On the Files tab `command.run` sends the view a `view.event` `action` and answers `{}`; from elsewhere it answers `route: { tab: "files", query: { do: <command> } }` ([[Core slot handlers]]). A menu item reaches the view only through `view.event`. Menu and command ids are lowercase: the core's parser refuses camelCase.

### The Explorer
- A click only selects, as in every list of Papote. Enter or a double click opens a file and opens or closes a folder; a folder's chevron opens or closes it on one click. Arrow keys, Home, End, page keys, type-ahead, right-click and Ctrl or Shift click only select.
- **Row menu**, the owner-named `shell.menu` place `files.tree-row` (other plugins add items): New file, New folder, Copy, Paste, Copy name, Copy path, Rename or move, Delete. **F2** renames, **Delete** deletes. Each of New and Rename runs through a dialog. The row's facts are `path`, `name`, `dir`, `link` and `paste`.
  - **Copy** (Ctrl C on a row) takes the file or folder for a later **Paste**, in Files' own clipboard, never the system's; the note above the tree says so. **Paste** (Ctrl V; in the menu only once something was copied, the fact `paste`) puts a copy in the row's folder (a file's folder, or the folder itself) through `file.copy { from, into }` → `{ path, dir }`: under its own name when free, else `name copy.ext`, `name copy 2.ext`… (a dotfile and a folder keep their name whole). It copies a folder whole, never over an entry, never `.git`, never a folder into itself, and refuses a link anywhere (one inside a folder refuses the copy, and what was copied is taken back). The copy is revealed and selected. A rename of what was copied follows it; a delete forgets it.
  - **Copy name** and **Copy path** are `copy` menu items ([[Plugin manifest#`shell.menu`]]): the shell copies the row's `name`, or its `path` joined to the workspace folder (the absolute path), to the system clipboard. Files' grant has `clipboard.write`.
- Files never overwrites an entry. It refuses any path with a `.git` segment, Git's own state, which Files never changes (a hook or `.git/config` runs a program outside the sandbox): `refuse_git` in `workspace.rs`, checked by create, rename (both the source and the target), delete, and the agent's `edit`, `write` and `delete`; it matches `.GIT`, `.git.` and `.git ` (a disk that ignores case or trailing dots and spaces) and Windows' short name `GIT~1`, and a `.git` file (a worktree's) as well as a folder. It also refuses the characters Windows forbids (on every OS), a name ending in a space or a dot, the Windows device names (`nul`, `con`, `com1`, `aux`, … with or without an extension, any case; `check_name` in `actions.rs`), moving a folder into itself (also by another spelling of the same entry on a disk that ignores case), and (in the view only) renaming a file that has unsaved edits. `check_name` runs on every new name: New file, New folder, a rename or move, and the agent's `write` when it creates a file or replaces something that is not a regular file.
- **No change goes through a link.** `refuse_git` reads names only, and a link `g -> .git` would carry a write into Git's folder, so `Workspace::refuse_links` (`workspace.rs`) walks every segment of a path with `symlink_metadata`. The agent's `edit` and `write` refuse a link anywhere in the path, the last segment included. New file, New folder, rename or move (both paths), the trash and `files.delete` refuse a link on the way and act on a link at the end as the link itself, never its target. The one exception is the Files tab's own save, which writes through a link in place (refusing it would stop the person editing a linked file in the tab).
- **Refresh** (the ↻ button beside New file and New folder, `Explorer.refreshAll`): every folder listed so far is listed again, outermost first; a folder no longer in its parent's listing, or one that fails to list, is forgotten and closed (listed again when next opened). Then the decorations are asked again.
- **The tree's watch** (`views/treeWatch.ts`): one Papote watch, id `tree`, on the workspace folder (`.`, the first granted folder itself) and the open folders, most recently opened first, up to the server's 16 paths a watch (a folder opened longest ago drops out past that; the button still lists it). Watching again with the same id replaces the paths, so it follows the folders as they open and close. The server looks at each folder's entries (names, sizes, dates, one level) every second, so an entry added, removed or renamed, and a file in it written, are all a change. Changes are gathered for 300 ms (`DEBOUNCE_MS`), then the changed folders are listed again, outermost first; one gone from its parent's listing is forgotten and closed, and the decorations are asked again. When the server refuses `.` (an older Papote) the watch goes on without the workspace folder; when it refuses the watch, the tree has none and the button is the way to list it again.
- Excluded and `.gitignore`d files are shown **dimmed**, not hidden; the children of such a folder are dimmed too.
- **Decorations** from other plugins (`files.tree.decorations`, `views/decorations.ts`): the view asks `tree.decorations` when the Explorer opens and after its own create, rename, delete and save, and again every 30 s (`DECORATIONS_MS`, a net; the first kind asks at once). A file's row takes the tone and the one or two letters of its item; a folder takes the most severe tone inside it and a "•". An answer holds at most 20,000 items; Files and the view both drop an item with a path that is not relative to the workspace, an unknown tone, a title over 200 characters or a blank letter. An error or no contributor leaves the tree plain.
- **Delete** sends a file or folder to the system trash through `papote:trash` ([[Plugin sandbox]]). Open tabs inside the path close first, asking Save / Don't save / Cancel; Cancel deletes nothing. A toast "Moved X to the trash." has **Undo**; with no kept copy it says the item is too large to undo here. The host keeps a copy for 10 minutes, up to 256 MiB (constants), so Undo does not depend on the OS trash. A command that deletes bypasses Files.
  - `file.trash { path }` → `{ path, dir, token }` (`token` is null when no copy was kept). It refuses the workspace folder, anything under `.git` (as the agent's `files.delete` does), and a path that is not there. `file.restore { token }` → `{ path, dir }`; it refuses when the token is unknown or expired ("that delete can no longer be undone") or when the path exists again. `trash.rs` keeps the last 64 tokens.
  - A drive with no trash: nothing is deleted and the toast says why.
- **Writes are atomic:** `write_atomic` (a temporary file beside the target, then a rename) for the save and the agent's `edit` and `write`; `create_atomic` (`create_new`) for New file. A crash leaves the old file, not a truncated one. A file that starts with `#!` is written in place instead, so it keeps its executable bit (a WASI component can neither read nor set a mode): that write is not atomic, and an executable without `#!` still loses the bit on a save. A rename that differs only by letter case compares the folder listing, since a WASI component has no inode.

### Editor tabs
`views/openFiles.ts`, `editorTabs.ts`, `tabList.ts`. A `ui-tabs` strip over the file's head row.
- Every file opened (a tree click, Ctrl P, a search result, a `file:` link, a link in a Markdown file) gets a tab after the current one; a file already open becomes current. There is no preview tab. A tab shows the icon and name (with its folder when two open files share a name), a dot for unsaved edits and a lock when read-only. Tabs can be dragged. The current tab is the file in the address.
- **Closing** (✕, middle click, Ctrl W): a clean tab goes at once; one with unsaved edits asks Save / Don't save / Cancel. Closing the current tab shows its right neighbour, else its left. Ctrl Tab and Ctrl ⇧ Tab go next and previous.
- **Tab menu**, the owner-named place `files.editor-tab`, context `{ path, dirty, others, right }`: Close, Close the others, Close to the right, Save, Reveal in the Explorer.
- A rename or move carries the tabs along. A file gone from disk keeps its tab. Tabs last as long as the view: a reload of the plugin keeps only the file in the address.
- **A tab comes back where it was left** (`views/viewState.ts`). A clean file's document is closed when its tab is left; its scroll and selection (from the editor's `scroll { first, top }` and `selection` events) are given back when the new editor is `ready`, clamped to the file's lines. A `?line=`, a search or a link wins.
- **Markdown** (`views/markdown.ts`): `.md` and `.markdown` open **Rendered** in `ui-markdown` ([[Remote rendering]]), with a **Text | Rendered** switch kept per file for the session. Rendered shows the saved file. A line, a search or a `file:` link opens the file as Text. A link opens a workspace file, reveals a folder, or is a toast when the path cannot be opened.
- **Icons:** `file-json` (json, jsonc, json5), `image` (png, jpg, jpeg, gif, webp, svg, ico, bmp, avif), beside `file-code` and `file-text`.

### Editing and saving
- A UTF-8 text file within `maxOpenMB` is editable; any other opens read-only. **Unsaved** and **Save** show while the buffer differs from disk; Ctrl S saves.
- `editor.save` checks the version the tab opened. A save over a file changed on disk writes nothing and answers `conflict`; the editor then merges the disk's changes and saves again, or asks (Changes on disk, below). The check runs again after the save chain. Refusals: `gone`, `too-large`, `binary`, `transform` (a chain step failed; nothing written).
- Lines left alone keep their own line ending; the BOM is kept; a save in parts is written after the last part.
- Leaving a file keeps its unsaved buffer in the shell's store and marks its row in the tree; a clean one is dropped.
- **Auto save** and **format on save** are settings (below). An auto save is the normal save (the chain and the version check) with no toast. It never runs on a file in a clash, read-only, clean or already saving.
- Unsaved buffers are backed up by the shell's document store ([[Code editor widget]]).

## Slots Files offers
Offered through `offer` in `plugin.json` ([[Plugin manifest]]); contributors are called with the core's `slot.call` ([[Plugin runtime]]), for the slot's owner only.

| Slot | Kind | Accepts | Context | Filled by (Dev) |
|---|---|---|---|---|
| `files.editor.gutter` | many | data (a `view` only for a popover) | `path` | Wiki, Mockups (the Runner's ▶ marks are Later, [[Roadmap#2. The Runner]]) |
| `files.editor.diagnostics`, `.lens`, `.hover`, `.definition` | many | data | `path` | the Rust and TypeScript plugins |
| `files.editor.changes` | many | data | `path` | Git: change bars in the gutter, against HEAD, live as you type |
| `files.tree.decorations` | many | data | none | Git: a tone and a status letter on the Explorer's rows |
| `files.save.transform` | chain | data | `path`, `text`; a step takes and returns `{ path, text }` | ESLint → Prettier → rustfmt → EditorConfig |

- Two underlines on one word (a *many* slot) are merged: both messages in one hover, ordered by priority.
- The save chain runs each step on the previous output; the order comes from `before` / `after`, then the person's. Choices on `one` and `chain` slots are drawn by the core in an "Extension slots" section of the owner's settings page ([[Plugin manifest]]).
- **Core slots Files uses:** `shell.menu`, `shell.viewer`, `shell.search`, `shell.pane`, `shell.command`, `shell.link`.
- **Prepared conversations** ([[Prepared conversations]]): on `files.editor-selection` (facts `path`, `from`, `to`, `lines`, `link`, `selection`): **Explain these lines** (`explain-lines`, `choice: { effort: "medium" }`) and **Write tests for this** (`write-tests`), from a right-click with a selection, the Menu key or Shift+F10, and the wand at the edge of the selection. On `files.editor` (facts `path`, `link`), the open file's header row (`views/headMenu.ts`) has a wand: **Explain this file** (`explain-file`).

### Other plugins in the editor
`backend/src/extend.rs`, `save.rs`, `limits.rs`; `views/editorExtensions.ts`, `filePane.ts`. Files' side of the editor's extension points ([[Code editor widget]]). The demo plugin fills two slots to show the path ([[Plugin SDK]]).
- **`offer`:** `editor.gutter`, `editor.diagnostics`, `editor.lens`, `editor.changes`, `editor.hover`, `editor.definition`, `editor.type-definition`, `editor.implementation`, `editor.references` (`many`, `data`, context `{ path }`; the nine ids are in `shared/ids.ts`, which a test holds equal to `plugin.json`), `tree.decorations` (`many`, `data`, no context) and `save.transform` (`chain`, `data`, context `{ path, text }`). `editor.formatter` is not offered: nothing calls it.
- **`editor.extend { path, version, rev, slot, dirty, position? }`:** `slot` must be one of the nine editor slots. One `slot.call` with `args { path, language, version, rev, position? }`; every contributor answers about the saved text. For `hover` and `definition` in a dirty buffer it asks only the live contributors (`live: true`), with `base` and the `text` Files holds at that `rev`; with no text at that `rev` it asks nothing. Each result becomes `{ slot, plugin, contribution, priority, rev?, items }`; `errors` are logged only. Answer `{ results }`.
- **`editor.live { path, base, rev, slots, since?, changes?, text? }`:** Files keeps the unsaved text per path in memory (8 files at most). It takes `text`, or applies `changes` when `since` is the rev it keeps; otherwise it answers `{ results: [], resync: true }`. For each pushed slot (gutter, diagnostics, lens, changes; the other editor slots are asked at a place) it makes one `slot.call` with `live: true` and `args { path, language, base, rev, text }`: always the whole text, never over 1 MiB (`TEXT_MAX`).
- **Timing.** Files' handler call has 15 s, each `slot.call` ends within 10 s, the backend is serial. `.live` asks its slots one after another and starts another `slot.call` only within 4 s of the request (`START_WITHIN`). A slot left out is asked first by the next `.live`; its marks stay meanwhile, mapped through the edits.
- **Contributors changed:** when the set of plugins that answered a slot changes, Files sends the view `view.event` `contributors`, and the view sends the editor `extend.refresh`.
- **The view:** the editor node gets `extensions` and `options { liveDebounceMs, liveMaxKB }` (asked with `editor.options`, refreshed by the `options` notice). An editor `error` outside a save is logged and said once per file in a toast, never per keystroke.
- **The save chain:** in `editor.save`, after the changes are applied and before anything is written, the text goes through `files.save.transform` (`args { path, language, text }`) when `formatOnSave` is on. The result is written with the file's line endings and BOM and answered as `transform`. A failing step writes nothing: `error { code: "transform", message: "<plugin> failed in the save chain: …; <path> was not saved" }`. A text over 1 MiB is saved without the chain. With no contributor the core returns the text unchanged.
- **Tests:** `backend/src/tests/extend_tests.rs`, `test/editorExtensions.test.ts`, and the runner smoke script (`scripts/runner-smoke.mjs`).

## Quick open and search
- **Ctrl P:** quick open. `main.rs:12` opens at line 12. It leaves out excluded and `.gitignore`d files. Equal scores are ordered by path bytes.
- **Ctrl K** lists files below commands (`shell.search`, [[Core slot handlers]]), then a **Search** group of two rows, never the default: **Find "<query>" in <open file>** (opens the find bar; only when a file is open) and **Search "<query>" in all files** (opens the Search view and runs it). Rows are worded by the request's `locale` from `backend/src/words.rs`: English only, other languages fall back to it.
- **Search across files** (Ctrl ⇧ F): counts per file first, matching lines when a file is opened; the same shape the agent gets from `files.search`. Excluded globs are skipped and the result says so. A click only selects; Enter or a double click opens.
- **Find in one file** (Ctrl F, Ctrl H for replace): the editor's find bar, [[Code editor widget]]. On a huge file it searches the whole file on disk (below).

| Key | Does | Where |
|---|---|---|
| Ctrl F / Ctrl H | Find / replace in the open file | editor |
| Enter / ⇧ Enter | Next / previous match | find bar |
| Esc | Close the bar | find bar |
| Ctrl ⇧ F | Search across files | the Search view |
| Ctrl P | Open a file by name | quick open |
| Ctrl K, then ↓ to a Search row | Find in the open file / search in all files | the palette |

## Open with…
`shell.viewer` picks what shows a file: one per type, the person chooses, the others stay installed. Files ships the default image viewer; Tables shows `*.csv` as a grid; the text editor is the fallback. A viewer's view runs in its plugin's worker and is drawn in place in Files' tab. The **Open with…** row-menu item is not built (see the Roadmap).

## Changes on disk
```mermaid
flowchart TD
  W[Look at the file or check before save] --> D{Buffer has unsaved edits?}
  D -- no --> R[Reload silently]
  D -- yes --> O{Changes overlap the unsaved lines?}
  O -- no --> M[Merge into the buffer, notice with Undo]
  O -- yes --> A[Ask: Compare / Keep mine / Take theirs]
```

- **The watcher.** The view asks Papote to tell it when the file shown changes (`papote:watch`, the SDK's `watchPaths`, in `views/diskWatch.ts`). A notice makes it ask `editor.version { path }` at once, and it sends the editor `rebase` when the version is not the last it knows. A look every 60 s (`SAFETY_MS`) stays under the watch as a net for one it missed. Until the watch is up, and when it cannot be (no grant, too many watches), the view looks every 2 s (`POLL_MS`) instead. Only the file shown is watched, not the whole folder. The server's watch (`fs.watch`) reads the plugin's grant again before each look, so it ends once the folder is revoked, the plugin is removed or the workspace is deleted, and no notice comes after that; a finished watch no longer counts toward the 8 a connection may hold for a plugin. Files' own writes for the agent tell the view at once (`view.event` `disk { path }`). A dirty file in another editor tab is looked at when it is shown again. The view keeps the last version of the 64 files it saw most recently (`KNOWN_MAX`).
- **`editor.changes { path, base }`** answers `{ version, changes }` that turn the text of `base` into the disk's, or `{ version, reload: true }`. The changes come from a line diff (Myers, after the common head and tail; offsets in UTF-16 units). It gives up past 2,000 lines added or removed (`MAX_EDITS`) and answers `reload`, as for a file over `maxOpenMB`, a binary file, or a base whose text is not kept. The texts of recent versions are kept one file per version under `/data/bases`: at most 64 texts and 64 MB, least recently used dropped first.
- **The strips** (worded by `locale`): on a merge, "Merged from disk: n changes that don't touch your unsaved lines …" with **Compare**, **Undo the merge** and Dismiss, plus a toast with Compare. **Undo the merge** replaces that toast (same id) with "Merge undone in {name}." for 3 seconds, as the trash's Undo does. On a clash, a danger strip with **Compare**, **Keep mine**, **Take theirs**, and a toast. After a choice a note says what happened, cleared by a save. **Take theirs** replaces the old Reload from disk and is one undo step.
- **Compare** is a `ui-diff` above the editor ([[Diff widget]]): `a: { label: "On disk", source: "editor", args: { path } }`, `b: { label: "Yours", doc: <path> }`, `mode: "resolve"`. It closes on Close, when no hunks are left, on `resolved`, and when another file is shown. The editor node stays, because it sends the pane `dirty` and `saved`.
- **A command's write** to a file open with unsaved edits is seen as any disk change: the person sees the strip and toast. The card of the conversation is for the person only; the agent learns at its next Files tool call on that file (a read answers the new `version`; the version check refuses a stale `lines` edit or write).
- **Refresh** (the ↻ button at the right end of the file's head row, `FilePane.refresh`): in the editor, a look at the version now (`DiskWatch.check`), brought in as any change on disk (a clean buffer reloads with a toast "Reloaded {name} from disk.", a dirty one merges or asks); no change gives the toast "{name} is the same as on disk.". A rendered Markdown file is read again; a binary, too large or failed file is opened again.
- **Settings:** `onDiskChange` (`merge` or `ask`, below).

### Agent proposals
When the agent edits a file that has unsaved edits in the Files tab, nothing is written (it never writes over unsaved lines).
- The view sends `editor.dirty { path, dirty }` at each flip; the backend keeps the set in memory (a restart forgets it, and an edit is then written; the next look merges it or asks).
- The agent's `edit` or `write` of a file in the set is worked out but not written. The answer has `pending: true`, the file's unchanged `version` and a `note`. The proposal (its changes against the disk's text) is kept in `/data/proposals.json` until settled; the view is told with `view.event` `proposal { path }`, asks `editor.proposals { path }` on that notice and whenever the file's editor is `ready`, and sends each as `proposal.show`. The editor's `proposal` event goes back as `editor.proposal { id, outcome }`.
- A stale proposal gets a strip with **Compare**: a read-only `ui-diff` of the agent's text (`proposal.open`, `proposal.read`) against the buffer.
- The agent's card is not settled; the agent learns only from the `pending` answer.
- A proposal and the dirty mark follow a `file.rename` of the file or its folder. A `file.trash` or `delete` makes the pending ones of that path stale. A pending proposal nobody settled expires after 7 days (`PENDING_KEPT_SECS`; its `at` is kept in `proposals.json`).

## Huge files
A text file over `maxOpenMB` opens in the editor's window mode, read-only with the lock ([[Code editor widget]]). Files' side (`views/filePane.ts`, `backend/src/find.rs`, `index.rs`, `jsregex.rs`):
- **`editor.find { path, version, query, options, cursor? }`** answers `{ version, matches: [{ line, from, to }], done, cursor?, scanned }` in slices of at most 500 matches or about 200 ms (constants), checked between lines. `cursor` is `line:offset:skip`, opaque to the shell. Lines are numbered as `editor.read` numbers them (BOM left out, `\r\n` not part of the line, a non-UTF-8 line read as Latin-1); columns are UTF-16 units.
- **Matching follows CodeMirror's search.** A plain query has `\n`, `\r`, `\t`, `\\` unquoted and is literal; whole word keeps a match whose ends are not inside a word. **Regular expressions are read as JavaScript's** (`jsregex.rs`): `\d`, `\w`, `\b` and their negations become ASCII, `\uXXXX`, `\u{…}`, `\cX`, `\0` become `\x{…}`, `[`, `&`, `~` inside a class are escaped. Look-ahead, look-behind and back-references have no form in Rust's `regex`: refused with `bad-query: no look-ahead or look-behind in a large file` (or `no back-references`). Known gaps: `.` matches a lone `\r` in Rust, not in JavaScript; a pattern spanning lines cannot work in a window.
- **Errors.** The contract's `changed` is answered as a result, `{ version: <now>, matches: [], done: true }`, which the widget treats as a change. A handler error reaches the shell only as a numeric code and a message (`crates/papote-plugin-host/src/client.rs`), so `bad-query` is a message prefix and the bar says "Search failed: bad-query: …". `editor.read` still answers `changed` as an error, as the SDK's editor contract (`packages/plugin/src/editor.ts`) has no result shape for it.
- **The kept index** (`index.rs`). The version is the SHA-256 of the whole content. The first full scan of a file keeps, per path, the version, the line count and the byte offset of every 1,024th line, under the file's size and modification time; while a `stat` gives the same two, `read` and `find` seek to their lines. A scan is kept only when the file was last modified more than 2 s before it (Git's "racily clean" rule), and `read` or `find` re-checks the `stat` after reading. At most 16 files, in memory (lost on restart). The agent's `read` and `search` on one file use it too. Measured on a 20 MB, 220,000-line file: a 2,000-line `read` took about 580 ms without the index and 12 ms with it.
- The edge-states strip (First lines, Last lines, Change the limit) is not built; Ctrl F searches the whole file.

## The agent's tools
Every agent that lists them gets them (`files__read` on the wire, [[Plugin manifest]]). The tools are `files.read`, `files.search`, `files.edit`, `files.write`, `files.delete`, in `backend/src/` (`tools.rs`, `read.rs`, `search.rs`, `edit.rs`, `rg.rs`, `walk.rs`, `ignore.rs`). All take `path`, relative to the workspace folder. A path outside the workspace is outside Files' grant and is refused with a card. The agent reads narrow first: search, outline, range, whole file last. The core caps tool results ([[Token savings]]); that cut is the core's, not Files'.

### `files.read`
| Argument | Type | Meaning |
|---|---|---|
| `path` | string, required | File to read |
| `outline` | bool | Symbols or headings instead of text |
| `from`, `to` | int ≥ 1 | A line range, inclusive; not with `outline` |
| `force` | bool | Read again although unchanged since an earlier read |

Every answer carries the file's `version`: a hash of the whole content (SHA-256, kept by the index above). A range or outline carries the version of the whole file. The agent sends it back on `files.edit` by `lines` and on `files.write` over an existing file.

- **Whole file:** the text with line numbers, only under `maxReadKB`. Over it, an `isError` answer: `{ "path": "logs/server.log", "size": "1.8 GB", "lines": 9412880, "tooLarge": "over maxReadKB 256", "hint": "read a line range, or files.search in it" }`.
- **Range:** the lines asked, numbered, read from the line index. Past the end: `range outside the file: it has <n> lines`. Cut at `maxReadKB` with a note (`cut after line n … read from n+1`). A first line that alone passes `maxReadKB` (a minified file) is cut to it, with a note that only its start is shown and that `files.search` in the file finds the rest. Files reads at most 8 MiB of any one line (`LINE_MAX`) and hashes the rest; the editor's full open of a file under `maxOpenMB` keeps its lines whole.
- **Outline:** symbols (kind, name, `from`–`to`, depth) from a plugin that has them (the Rust plugin), else headings or top-level blocks. A file with no symbols answers its line count, size, and first and last ~5 lines (clipped).
- **Binary** (a NUL byte in the first 8 KB, as Git does): `{ "path": "…", "binary": true, "type": "SQLite 3 database", "size": "48.2 MB" }`; never bytes. Invalid UTF-8 without a NUL is text, decoded with a guessed encoding.
- Errors: `file not found`; `workspace folder missing`; outside the workspace.
- `force` is accepted and ignored today ([[Token savings]]).

### `files.search`
| Argument | Type | Meaning |
|---|---|---|
| `query` | string, required | Text (or a pattern if `regex`) |
| `names` | bool | Search file names, not contents |
| `path` | string | A folder, file or glob |
| `regex`, `caseSensitive` | bool | |
| `lines` | bool | Return matching lines (default: counts only). Implied when `path` names one file |
| `context` | int 0 to 50 | Lines around each match, for a file; default `searchContext` |
| `maxMatches` | int 1 to 1000 | Cap on matches returned for a file; default `searchMaxMatches` |

- **Counts first, for a folder, a glob or no path:** `{ "files": [ { "path": "…", "count": 2 } ], "matches": 9, "skipped": { "excluded": ["target/"], "binary": [], "gitignored": [], "note": null } }`. `skipped` always has the four keys; when `rg` ran, the lists it cannot know are `null`. No line is sent.
- **Lines on request:** with `lines` and a folder or glob, the matching lines of the files found, each file capped by `maxMatches`.
- **Skips** excluded, `.gitignore`d and binary files, and says what it skipped. A `path` that names an excluded file or folder is searched. An empty answer says `0 files`.
- Uses `rg` when it has a recorded path (`programs.detect`); otherwise its own search. `searchedWith` says which and why.
- **A deadline.** The walk, the name search and Ctrl P's listing stop at the handler's budget, and the answer says `partial: true` with a note to narrow it with `path`. Output of `rg` over the runner's cap is not followed by Files' own walk.

**Search in one file.** With a `path` that names one file there is no counts-first step; the answer is the matching lines:

```json
{ "path": "logs/server.log", "version": "a41f0c9e27b3", "total": 212,
  "matches": [ { "line": 1840, "text": "ERROR restart timed out" },
               { "line": 1977, "text": "ERROR restart timed out" } ],
  "more": 210 }
```

`total` is the number of matches in the file, `more` how many were not returned (absent when all are shown). The answer is bounded: `maxMatches` is at most 1000 and `context` at most 50 (`MAX_MATCHES`, `MAX_CONTEXT`, also the manifest's `maximum` and the tool's schema), the collector stops at `maxReadKB` and counts the rest in `more`, and each context line is clipped as it is kept. With `context`, lines around a match are `{ line, text }` and the match is marked `"match": true`; overlapping contexts are merged. It works on a file over `maxReadKB`, reads the disk (not the unsaved buffer), and carries `version`, so a following `lines` edit can send it without a `files.read`. A binary file answers `binary: true`. Excluded files named as `path` are searched.

### `files.edit`
Replaces text in an **existing** file and never echoes the file.

| Argument | Type | Meaning |
|---|---|---|
| `path` | string, required | |
| `old` | string | The exact text to replace, with `new` |
| `new` | string, required | The replacement |
| `lines` | string, e.g. `"16-17"` | A line range to replace instead of `old` |
| `version` | string | The version last read. **Required with `lines`**; not needed with `old` |

Give `old` or `lines`, not both.
- **Answer:** `{ "path": "…", "replaced": "16-17", "now": "16-23", "added": 7, "removed": 2, "version": "a41f0c9e27b3" }`. `version` is the new version, returned for an `old` edit too.
- **Stale version** (`lines` only): nothing is written; `isError` "changed since your read; nothing was changed: read it again". No `version` with `lines` is refused the same way.
- **Text matches twice or more:** nothing changes; "The text to replace appears 2 times (lines 9 and 22). Nothing was changed: give more context, or a line range." No match: `text not found; nothing was changed`.
- **Unsaved edits in the file:** not written; it becomes a proposal, and the answer has `pending: true` (see Agent proposals).
- **Refuses** a file over `maxOpenMB`, a binary file, any path under `.git` ("Git's own folder: Files does not change it", `refuse_git`) and any path through a link, the last segment included. Just before it writes, Files reads the file again and refuses when it changed since its check.

### `files.write`
Creates a file, or replaces its whole content. Meant for new files.

| Argument | Type | Meaning |
|---|---|---|
| `path` | string, required | Its folder is created if needed |
| `content` | string, required | |
| `version` | string | **Required over an existing file**; not sent when creating |

- **Answer:** `{ "path": "…", "created": true, "lines": 9, "version": "7c02d5e1b9a8" }`, or `"replaced": true`. Always the new `version`.
- Over an existing file the `version` must match the content now, else nothing is written ("changed since your read; nothing was changed: read it again"); no `version` is refused the same way. A new file needs none; if it appeared meanwhile, the write is refused as above.
- Refuses a file over `maxOpenMB`, a binary file, any path under `.git` (`refuse_git`), any path through a link (the last segment too), and, when it would create something, a name `check_name` refuses (`nul.txt`, `notes:x`). Just before it writes, Files reads the file again and refuses when it changed since the check. With unsaved edits in a tab for that path, the write is held as a proposal.
- **The approval level decides.** `files.write` is `size: large` in `plugin.json`'s `tools`, creating a new file too, because a size is per tool: Allow runs it, Ask shows the confirmation card, Deny refuses it ([[Plugin manifest]]). `files.edit` is small: the version check covers it and an edit is reversible, and an edit under `.git`, which could plant a hook or a config, is refused outright rather than asked about.

### `files.delete`
Moves **one file** to the system trash, never a folder.

| Argument | Type | Meaning |
|---|---|---|
| `path` | string, required | Relative to the workspace folder |
| `version` | string | Optional: when sent and the file changed since, nothing is deleted |

- **Answer:** `{ "path": "…", "deleted": true, "trash": true, "undo": true, "link": false, "size": "1.2 KB" }`. `undo` is false when the file was over 256 MiB and no copy was kept.
- **Refused, nothing deleted:** a folder; the workspace folder; any path under `.git` (`refuse_git`); a path outside the workspace; a stale `version`; a file with unsaved edits in the Files tab; a drive with no trash.
- **Links:** a path through a link (a symbolic link as a folder on the way) is refused. A link at the end is removed itself, never its target; its `version` is not checked.
- **The approval level decides** (`files.delete` is `size: large`). Git is not asked: an untracked file is deleted too.
- The backend sends the view the event `trashed { path, dir, token }`; the view closes the file's tab without asking (only clean tabs, since unsaved ones are refused) and shows the Undo toast.

### Two agents on one file
Two agents can edit the same file in one folder: conversations without a working folder of their own, or up to 4 concurrent `call_agent` runs sharing a folder. Without a check, a `lines` edit after another agent shifted the lines replaces the wrong ones. The rule is the `version` above.

```mermaid
sequenceDiagram
  participant A as Agent A
  participant F as Files
  participant B as Agent B
  A->>F: files.read → text, version v1
  B->>F: files.read → text, version v1
  B->>F: files.edit lines 16-17, version v1
  F-->>B: written, version v2
  A->>F: files.edit lines 16-17, version v1
  F-->>A: isError: changed since your read; nothing was changed: read it again
  A->>F: files.read → version v2
```

| Call | Needs `version` | If the content changed since |
|---|---|---|
| `files.read` | no | answers the version now |
| `files.edit` by `lines` | yes | refused, nothing written |
| `files.edit` by `old` | no: the exact match is its own check | text not found or twice |
| `files.write`, file exists | yes | refused, nothing written |
| `files.write`, new file | no | refused if the file appeared meanwhile |

- **Why a hash, not the modification time:** a touched but unchanged file does not refuse the agent, and a change within the clock's resolution is not missed.
- Own working folders (worktrees) don't need it: clashes there are Git's, at Finish ([[Conversations and agents]]). The check still runs, harmlessly.
- The error does not name the step or the other conversation: Files does not receive them yet.

### `file:` links
Files resolves them ([[Core slot handlers]]). Its resolver (`links.rs`) reads the path syntax (`\`, `%XX`, `#16-17`, `#L12`), makes one stat per link, finds the file's real letter case, and answers the route `/w/<ws>/files/<path>?line=` that rings the lines; a folder reveals itself in the tree. `file.info` on a folder answers `{ path, dir: true }`. After a create, rename or move, Files sends `linksChanged`, at most every 2 s.

## Settings
The form Papote draws from the manifest's `settings` ([[Plugin manifest]]) at `/settings/plugins/files?ws=dev`. Values are stored as overrides in `.papote/settings/files.json`, shareable with the project. Files reads them from `initialize` `_meta["papote/settings"]`, follows `papote/settings.changed`, and asks `settings.get` after a restart; until a value arrives the manifest's defaults apply (a test keeps the two equal). Every limit of Files is a setting with a default; none is hard-coded except the constants named on this page.

| Setting (key) | Default | Meaning |
|---|---|---|
| Excluded files (`exclude`) | `target/`, `node_modules/`, `*.lock`, `.env*`, `dist/` | Globs |
| Respect `.gitignore` (`respectGitignore`) | on | |
| Largest file the editor opens (`maxOpenMB`) | 10 MB | 1 to 32 MB. A larger file opens read-only, a part at a time |
| Max read size for the agent (`maxReadKB`) | 256 KB | 1 to 3072 KB. A larger whole-file read is refused with a hint |
| Max matches of a one-file search (`searchMaxMatches`) | 50 | 1 to 1000. Cap on lines `files.search` returns for one file |
| Context lines of a one-file search (`searchContext`) | 0 | Default of `context` |
| When a file changes on disk (`onDiskChange`) | `merge` | `merge`: merge what doesn't overlap, with Undo, and ask on a clash. `ask`: any disk change to a file with unsaved edits shows Compare / Keep mine / Take theirs; a clean file still reloads |
| Format on save (`formatOnSave`) | on | Runs the save chain |
| Auto save (`autoSave`) | `off` | `off`, `afterDelay` or `onFocusChange`. A delayed save runs the save chain too |
| Auto save delay (`autoSaveDelayMs`) | 1000 ms | 100 to 60000; with `afterDelay` |
| Live debounce (`liveDebounceMs`) | 300 ms | 0 to 10,000; delay before the buffer goes to contributors |
| Live max size (`liveMaxKB`) | 1024 KB | 1 to 3072 KB |
| Formatter per language, save chain order, viewers per type | | Not manifest keys: the core stores them as `slot.<id>` choices in the same file and draws the "Extension slots" section |

The backend checks the ranges again (`backend/src/limits.rs`), since a settings file a cloned repository brings is not trusted to keep to the manifest's `minimum` and `maximum`: a value outside them, or of the wrong type, is refused and the value held stays.

### Excluded files and .gitignore
The globs and `.gitignore` apply to the person and the agent alike: skipped by search and by `files.search`, dimmed in the tree, readable when named explicitly (opened from the tree, read by `files.read`, a `file:` link).

## Permissions
Granted when Files is added ([[Plugin manifest]], [[Plugin sandbox]]).

| Key | Content |
|---|---|
| `capability:clipboard.write` | what the **Copy path** button in the open file's head row (`ui-copy-button`) needs |
| `files.write` | `${workspace}`, read-write: the workspace's folder, every worktree of its conversations. Only `files.write` is declared; it covers reading |
| `files.cache` | none. The search index is in memory. `${data}` is pre-opened as `/data`, read-write, without a grant; Files keeps its small files there (`bases`, `proposals.json`) |
| `program:rg`, `optional` | used for search when installed. The add card shows "can run commands as you" beside it, as beside every declared program, and it is the one item not ticked by default. A missing or unticked `rg` is not a refusal: the run answers `program-missing` and Files uses its own search. A Files added before `rg` moved to `detect` keeps its old grant: add it again or press **Detect again** |
| `network`, `embed`, `secrets` | none |

A path outside `${workspace}` is refused with a card. The grant is a pre-opened directory in the runner, so the plugin cannot reach more.

## Edge states
- **Empty workspace:** "Nothing here yet", with New file and New folder; `files.search` answers `0 files`.
- **Folder gone:** the core owns this state ([[App shell and workspace]]): it notices, offers **Locate it…** and **Create it again**, and every plugin's tab shows it. Files' tools fail with `workspace folder missing` and change nothing; open tabs stay.
- **Huge file:** read-only, a part at a time (above).
- **Binary file:** the editor does not open it as text; the pane says it is binary or too large (the view asks `file.info`). Files never saves a binary file. Search skips binaries and says which. A PNG read by the agent answers `binary: true`: the core drops image blocks from tool results (`crates/papote-core/src/plugin/mcp.rs`).
- **Changed on disk:** above.

## Roadmap items
What Files lacks is listed in the [[Roadmap]].
