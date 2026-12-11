# Files

The workspace's files for the person and the agent, the backend a WebAssembly component in Rust:
the **Files tab** (browse, edit, save, new file and folder, rename or move, quick open, search),
the slots Files fills (`file:` links, the Ctrl K provider, the row menu, commands) and the
agent's four tools (slice F1 of the wiki's Files plugin page), with the editor's stage E3: a
change on disk merged into unsaved edits or asked about, a compare, and an agent's edit of a dirty
file held as a proposal; and the editor's stage E4: other plugins in the editor and the save
chain (below); and, since 0.12.0, delete to the system trash with Undo (`papote:trash`), from the
Explorer and for the agent. Watching the whole folder waits for `papote:watch`, a core piece listed
on that page ("Before Files can be built").

## Settings

Read from Papote, never compiled in: the resolved values (the workspace's
`.papote/settings/files.json` over the manifest's defaults) come in `initialize` as
`_meta["papote/settings"]`, are followed on each `papote/settings.changed`, and are asked with
`papote:plugin/settings` when a restarted component has not had them (`backend/src/limits.rs`).
A key missing or malformed keeps the value held; before any value has come, the manifest's
defaults apply (a test keeps the two equal). `exclude`, `respectGitignore`, `maxOpenMB`,
`maxReadKB`, `searchMaxMatches`, `searchContext` are used by the tools and the tab alike;
`formatOnSave` by the save, `onDiskChange` by `editor.changes` (and the view, for its words), `liveDebounceMs`, `liveMaxKB`,
`autoSave` and `autoSaveDelayMs` by the view (it asks them with `editor.options`; Files pushes the
notice `options` when one of them changes).

## Other plugins in the editor (stage E4)

`offer` names `tree.decorations`, `editor.gutter`, `.diagnostics`, `.lens`, `.changes`, `.hover`, `.definition` (`many`, data)
and `save.transform` (`chain`, data). The widget calls `editor.extend` (one slot, the saved text)
and `editor.live` (the unsaved text); Files calls the contributors through the core's
`slot.call` (`papote:plugin/slots`) and relays their items (`backend/src/extend.rs`). `.live`
keeps the text per path, passes contributors the whole text (at most 1 MiB), answers `resync`
when it lost it, and starts a new `slot.call` only within 4 s of the request, so its slots fit
the 15 s handler call (each `slot.call` ends within 10 s). `editor.save` runs the save chain
before writing when `formatOnSave` is on; a failing step writes nothing. The view sets
`extensions` and `options`, opens a definition on `navigate`, sends `extend.refresh` on the notice
`contributors`, and notes an error outside a save once per file (`views/editorExtensions.ts`).
The demo plugin is a contributor (`TODO` marks).

`editor.changes` (`many`, data, context `{ path }`) is a fourth pushed slot, asked on open, after
a save, on `extend.refresh` and live while typing, relayed like the others (`slot:
"files.editor.changes"`). Its items are `ChangeItem { kind: "added" | "modified" | "removed"; from;
to; count?; title? }`: 1-based inclusive lines of the buffer; for `removed`, `from === to` is the
line after which lines went (0: before the first). The shell draws a 3 px bar in a gutter beside
the line numbers (green added, blue modified) and a red wedge for removed lines (git's contribution
is `live: true`). `files.tree.decorations` (`many`, data) is the Explorer's: see below.

## The Files tab

`contribute.shell.tab`, id `files`; `views/tab.ts` bundled into `dist/views/tab.js`, with
`views/explorer.ts`, `searchSide.ts`, `filePane.ts`, `paneHead.ts`, `openFiles.ts`, `editorTabs.ts`, `tabList.ts`, `markdown.ts`,
`imagePreview.ts`, `quickOpen.ts`, `dialogs.ts`, `address.ts`;
words in `views/strings.ts` (English only; numbers, sizes, plurals and sorting follow `locale`).

- **Left:** tabs **Explorer** and **Search**. The Explorer is a virtual `ui-tree`, each folder
  listed when first opened, excluded and `.gitignore`d entries dimmed (decision 12), files with
  unsaved edits marked. Other plugins colour rows and add a letter through the slot
  `files.tree.decorations`: the view calls `tree.decorations {}` (`{ items: [{ path, letter (1–2
  characters), tone, title }] }`, at most 20,000, one per path) on mount, after its own create,
  rename, delete and save, and every 5 s while shown; a file's row takes its tone and letter
  (`ui-list-item` `tone`, `decoration`), a folder the most severe tone inside it and a “•”
  (`views/decorations.ts`). An error or no contributor leaves the tree plain. A click on a file or a folder only selects it, as in every list.
  Enter or a double-click (`activate`) opens a file, and opens or closes a folder; a folder's
  chevron opens or closes it on one click. The
  arrows, Home, End, the page keys, type-ahead, a right-click and a Ctrl or Shift click only
  select: they never open a file. **+** and the folder button make a new file or folder where the row
  selected is. Its row menu is the owner-named `shell.menu` place **`files.tree-row`** (decision
  9): Open, New file…, New folder…, Rename or move… (F2 too), with `{ path, dir, link }` as the
  row's context, so other plugins can add items. Search (Ctrl ⇧ F) counts per file first, as the
  agent's search does; opening a file's row lists its lines; a line opens the file there.
- **Editor tabs** (`views/openFiles.ts`, `editorTabs.ts`, `tabList.ts`): a `ui-tabs` strip across the
  file side only, over the file's head row, there while a file is open. **Every file opened** (a
  tree click, Ctrl P, a `file:` link, a search result, a Markdown link) gets a tab of its own,
  added after the current one; a file already open becomes the current tab. No preview tab. A
  tab shows the file's icon (`iconOf`) and name (with its folder, `name — folder`, when two open
  files share a name), a dot with unsaved edits, a lock when read-only, a ✕. The current tab is
  the file in the address: picking a tab navigates (a push), so Back and links work. The tabs
  can be dragged (`reorderable`); the strip scrolls sideways when full (the shell's).
  **Closing** (✕, a middle click, Delete on the tab, Ctrl W): a clean tab goes at once; one with
  unsaved edits is shown first, then **Save changes to <name>?** asks Save (closed once saved; a
  refused save keeps it), Don't save (the buffer is dropped, `doc.close`) or Cancel. Closing
  several asks for each unsaved one in turn; Cancel stops there. Closing the current tab shows
  its right neighbour, else its left; closing the last shows "pick a file" and the address goes
  back to the tab's root (both with `replace`). **Keys** on the file side (node `keys`): Ctrl W
  (Mod+W) closes the current tab, Ctrl Tab and Ctrl Shift Tab go to the next and previous.
  **Tab menu**: the owner-named `shell.menu` place **`files.editor-tab`**, context `{ path,
  dirty, others, right }` (booleans for `when`): Close, Close the others, Close to the right,
  Save (when unsaved), Reveal in the Explorer; other plugins can add items. A rename or move
  carries the tabs along; a file gone from the disk keeps its tab. **Per tab:** an unsaved
  buffer stays in the shell's store, with its scroll, selection and undo; the Text | Rendered
  mode is kept per file. A clean file's document is closed when its tab is left (no stale text
  when an agent changes the file); its place is remembered instead (`views/viewState.ts`, from
  the editor's `scroll { first, top }` and `selection` events) and given back, to the pixel,
  when its new editor is `ready`: `reveal { line: first, align: "start", top, cursor: false }`
  and `select { focus: false, scroll: false }` sent together (the editor queues them; the last
  that scrolls wins), the selection kept even off screen, the focus left where it is; both
  clamped to the file's lines now (past its end, its last line is scrolled into view). A
  `?line=`, a search or a link wins. A rendered Markdown file keeps its own place, apart from
  Text's: its `ui-markdown` `scroll { block, top, anchor }` is remembered with a fingerprint of
  the text (length and FNV-1a hash), and a new document gets `scrollTo` with a new `seq`:
  `{ block, top }` (exact) for the same text, `{ anchor }` (its heading) when the file changed,
  nothing without one. The tabs live as long as the view: a reload of the plugin keeps only the
  file in the address.
- **Right:** the file in `ui-code-editor`. A UTF-8 text file within `maxOpenMB` is **editable**:
  an Unsaved mark and a Save button while it differs from the disk, Ctrl S in the editor. A file in
  another encoding opens read-only. Leaving a file with unsaved edits keeps its buffer in the
  shell's store; a clean one is dropped. The path heads the pane as plain text, not a heading.
- **Insets** (`views/inset.ts`): the shell draws the tab edge to edge, so the head rows (the
  file pane's, the Explorer | Search tabs) pad `HEAD` (`padInline: 3, padBlock: 2`) and the
  toolbars, fields, notes and messages pad `EDGE` (`padInline: 3`); the tree lists, the code
  editor and the Markdown run to the edges.
- **Markdown** (`.md`, `.markdown`, any case; `MARKDOWN_EXTENSIONS` in `views/markdown.ts`): a
  `ui-segmented` **Text | Rendered** at the right end of the head row (`justify: "between"`). It
  opens **Rendered** (`DEFAULT_MODE`), drawn by `ui-markdown`; the mode picked is kept per file for the session (and follows a rename).
  Rendered shows the file **as saved**, read with `editor.open` (and one `editor.read` past
  512 KiB; the component draws 512 KiB and says it cut): the editor's buffer never reaches the
  view, so with unsaved edits the pane says they are not shown. Going to Rendered closes a clean
  document and keeps an unsaved one in the shell's store (the Unsaved mark stays; Save is in Text
  only); Text builds a new editor on it. A link in the document: a workspace file opens in Files
  (another Markdown file with an `#anchor` Rendered, at its top: the SDK cannot scroll to an
  anchor), a folder is revealed in the Explorer, a path that cannot be opened is a toast, a link
  with no workspace path does nothing; `https:` links and the document's own headings are the
  shell's. A binary file or one over `maxOpenMB` has no switch.
- **Images** (`views/imagePreview.ts`, `backend/src/image.rs`): `file.info` marks an image by its
  first bytes, never its name (`image: true`, `mime`, and `version` within `MAX_IMAGE_BYTES`,
  2.5 MiB, the SDK's cap). A PNG, JPEG, GIF or WebP within the cap opens straight as
  `ui-image` (`source: "file.image"`, `args: { path }`, `rev`: the version, `backdrop:
  "checker"`), which the shell feeds itself: the bytes never cross the worker. Above it, a line of
  facts, "PNG image · 1,440 × 900 · 172 kB", the pixels from the image's `load`; on `error` a
  short line says to read the file again. A change on disk (the disk watch, or Refresh) asks
  `file.info` again: the same node gets the new `rev`, so the old image stays until the new one
  comes. An image over the cap keeps the binary sentence and says it is too large to preview.
  An **SVG** is text: it opens in the editor with **Code | Preview**, which works as Markdown's
  switch (Code by default, `SVG_DEFAULT_MODE`; kept per file; `?view=rendered` opens the
  preview), and the preview shows the file as saved, saying so when there are unsaved edits. The
  shell draws an SVG only as an `<img>`, so its scripts never run. A `.md` file stays Markdown
  whatever its bytes. The agent's `read` is unchanged: metadata only (decision 5).
- **Saving (decision 16, decision 2's check before every save):** `editor.save` gets the changes
  since `base`; when the file's content is no longer `base`, nothing is written and the answer
  is `conflict`: the editor then merges the disk's changes as on a change on disk (below) and
  saves again, or asks. Lines left alone keep their own line ending and the BOM stays.
- **Changes on disk (decisions 2, 3; `views/diskSync.ts`, `diskWatch.ts`):** the view watches the
  file shown (`watchPaths`) and asks `editor.version` when Papote says it changed, and every 60 s
  (`SAFETY_MS`) as a net; while the watch is not up, or cannot be, every 2 s (`POLL_MS`); and at
  once when the backend's notice `disk` says Files wrote it for the agent; a version that is
  not the editor's last sends the editor `rebase`. The editor calls `editor.changes`: a clean
  buffer takes the change silently; a dirty one merges what touches none of its lines
  (`merged`: a strip with **Compare**, **Undo the merge** and Dismiss, and a toast whose one
  action is Compare) or asks (`conflict`: a strip with **Compare**, **Keep mine**, **Take
  theirs**, and a toast); `resolved` gives the strip's note. **Compare** is a `ui-diff` above
  the editor, "On disk" (`editor.open`/`.read`) against "Yours" (the editor's document) in
  `resolve` mode, closed by its Close button, when no change is left, or on `resolved`; the
  editor stays, since it is what tells the pane `dirty` and `saved`. **`onDiskChange`**:
  `merge` (the default, decision 3) as above; `ask` makes `editor.changes` answer `reload` for
  every change, so the widget reloads a clean buffer silently and says `conflict` for a dirty one,
  never merging (a save that finds the disk changed asks too).
- **Auto save (`autoSave`; `views/autoSave.ts`):** `off` (the default); `afterDelay`, a save
  `autoSaveDelayMs` (1000 ms) after the editor's last `change`; `onFocusChange`, a save on the
  `blur` of the stack around the editor (focus leaving it: another part of Papote, another
  window). Either is the editor's `save.run`, as Ctrl S (save chain, version check), without the
  Saved toast; it never runs on a file in a clash not yet settled, read-only, clean, or already
  saving (a delayed one then waits another delay). A file left before its delay ends is not
  saved: its buffer stays in the shell's store, as unsaved.
- **Proposals (decision 13):** the view tells the backend each dirty flip (`editor.dirty`). The
  agent's `edit` or `write` of a dirty file is not written: it answers `pending: true` with a
  note, is kept in `/data/proposals.json`, and the view is told (`view.event` `proposal`); the
  view lists `editor.proposals` for the file when its editor is ready and on that notice, and
  sends each as `proposal.show` ("Edit by the agent"). The editor's `proposal` event goes back as
  `editor.proposal`. A stale one gets a strip with Compare: a read-only `ui-diff` of the agent's
  text (`proposal.open`/`.read`) against the buffer.
- **Ctrl P** (`quick-open`): a dialog of the best matching names (`main.rs:12` for a line).
  Enter opens the best match for the text as typed (the file it names when that path is among
  the results, else the first), waiting for those results when they have not come back; with no
  match the dialog stays open.
- **Icons:** by extension, one table in `views/address.ts` (`iconOf`) and its twin in
  `backend/src/links.rs` (`icon_of`): `file-code`, `file-json`, `image`, `file-text`, else `file`.
- **Address:** `/w/<ws>/files/<path>` (decision 25); one-off hints `?line=16-17` (rings the
  lines), `?find=<text>` (opens the find bar), `?search=<text>` (runs the Search side),
  `?do=<command>` (a command run from another tab), `?view=text|rendered` (a Markdown or SVG
  file's mode; `line` and `find` choose Text), each dropped with a `replace` once used. A
  hint on the tab's root (`/w/<ws>/files?do=quick-open`) keeps the file the tab has open: the
  address is replaced by that file's. In a `compact` slot the sides stack.

| Handler | Answers |
|---|---|
| `tree.list { path }` | `{ path, entries: [{ name, dir, size?, excluded? }], more? }`, at most 20,000 entries |
| `tree.decorations {}` | `{ items: [{ path, letter, tone, title }], errors?: [{ plugin, message }] }`: the contributors of `files.tree.decorations` through one `slot.call`, one item per path (the higher priority wins), at most 20,000; items are checked (`backend/src/decorations.rs`: workspace-relative `/` path with no `..`, letter of 1–2 characters, a `Tone`, title up to 200 characters) and a bad one is dropped. A contributor's failure goes to `errors`; the handler never fails |
| `file.info { path }` | `{ path, size, binary, type?, tooLarge, maxOpenMB, image?, mime?, version? }` (`image`, `mime` for an image by its first bytes, an SVG too; `version` while within `MAX_IMAGE_BYTES`); a folder `{ path, dir: true }` |
| `file.image { path }` | `ui-image`'s `source`: `{ path, mime, data, size, version, width?, height? }`, `data` the bytes in padded base64, `version` as `editor.version`'s, the pixel size from a PNG, GIF, WebP or JPEG header when it gives one within its format's limits. A file over `MAX_IMAGE_BYTES` (checked before it is read, and again while read) fails with `data.reason: "too-large"`, one that is no image of the five, a folder, or empty with `"not-image"` (`backend/src/image.rs`) |
| `editor.open`, `editor.read` | the `ui-code-editor` contract (`packages/plugin/src/editor.ts`); `readOnly` unless UTF-8 within `maxOpenMB`; over it `mode: "window"` |
| `editor.find { path, version, query, options, cursor? }` | window mode's find over the whole file on disk (`backend/src/find.rs`): `{ version, matches: [{ line, from, to }], done, cursor?, scanned }`, a slice of at most 500 matches or about 200 ms, lines as `editor.read` numbers them, columns in UTF-16 units. A changed file answers its new version, no matches, `done`; a query Rust cannot compile (look-around, back-references) fails with `bad-query: …`. Regexes are read as JavaScript's (`backend/src/jsregex.rs`) |
| `editor.save { path, base, rev, changes }` or parts `{ part, of, text }` | `{ version }`, `{ conflict: { version } }`, or `{ error: { code: "gone" \| "too-large" \| "binary", message } }`; an earlier part `{ part }` |
| `editor.changes { path, base }` | `{ version, changes }` that turn the text of `base` into the disk's (a line diff, `backend/src/textdiff.rs`, offsets in UTF-16 units), or `{ version, reload: true }` when the base's text is not kept, the file is over `maxOpenMB` or binary, or more than 2,000 lines differ. The texts of the versions `open`, `save` and `changes` answered are kept in `/data/bases` (`backend/src/bases.rs`: 64 texts, 64 MB) |
| `editor.version { path }` | `{ version }` or `{ gone: true }`: the view's look at the disk |
| `editor.dirty { path, dirty }` | `{}`; the set lives in memory |
| `editor.proposals { path }`, `editor.proposal { id, outcome }` | `{ proposals: [{ id, base, changes }] }` pending; `{ known }` (`backend/src/proposals.rs`) |
| `proposal.open { id }`, `proposal.read { id, version, from, to }` | a proposal's text as `editor.open` and `.read` answer, read-only: the `ui-diff` side `{ source: "proposal", args: { id } }` |
| `file.create { path }`, `folder.create { path }` | `{ path }`; never over an entry, folders made as needed |
| `file.rename { from, to }` | `{ from, to, dir }`; never over an entry or into itself |
| `file.copy { from, into }` | `{ path, dir }`: a copy of a file or folder in folder `into`, under its own name when free there, else `name copy.ext`, `name copy 2.ext`…; never over an entry, into itself, `.git` or through a link |
| `files.find { query, limit?, fresh? }` | `{ files: [{ path, line? }], total }` |
| `search.run { query, regex?, caseSensitive? }`, `search.file { path, … }` | the agent's search answers (counts per file; one file's lines) |

## The slots Files fills

| Slot | Entry | Handler |
|---|---|---|
| `shell.link` | scheme `file` | `links.resolve { workspace, links }`: `file:<path>[#<from>[-<to>]]` → `/w/<ws>/files/<path>?line=…` (a Markdown file without lines: `?view=text`), target `{ lines }`, title `name:16-17`, the real letter case; `not-found`, `forbidden` (outside the workspace), `invalid`, `unavailable` (folder missing). One `stat` a link. |
| `shell.search` | `files` | `search.palette`: a "Files" group (each a `file:` link), then a "Search" group: **Find "q" in <open file>** (`?find=`, only with a file open, `Alt+Enter`) and **Search "q" in all files** (`?search=`), both `secondary`. Worded by the request's `locale` (`backend/src/words.rs`: English only; another language falls back to it). |
| `shell.menu` | `files.tree-row`: `open`, `new-file`, `new-folder`, `copy`, `paste`, `rename`, `delete`; `files.editor-tab`: `tab-close`, `tab-close-others`, `tab-close-right`, `tab-save`, `tab-reveal` | `menu.run`: checks the row's or tab's path and sends the view `view.event` `action`. |
| `shell.menu` | `files.tree-row`: `copy-name`, `copy-path` | none: `copy` items, the shell copies the row's `name`, or its `path` as an absolute path, to the clipboard. |
| `shell.command` | `quick-open` (Mod+P), `search-files` (Mod+Shift+F), `new-file`, `new-folder`; scope `global` (the default) | `command.run`: when `context.route` is an address of the Files tab, sends the view `view.event` `action` and answers `{}` (the address and Back stay); from anywhere else answers `{ route: { tab: "files", query: { do: <command> } } }`, which the shell follows. |

After Files creates, renames or moves an entry (or the agent's `write` creates a file), it sends
`linksChanged { schemes: ["file"] }`, at most every 2 s, so link chips resolve again.

## The agent's tools

| Tool (on the wire) | Does |
|---|---|
| `read` (`files__read`) | A file numbered, a line range (`from`, `to`) or an `outline`, always with the file's `version`. A whole file over `maxReadKB` is refused with its size, line count and a hint. A binary file answers `binary: true`, its type, size and version. A range whose first line alone passes `maxReadKB` (a minified file) shows its start and says so; a line is held up to 8 MiB (`LINE_MAX`), past which it is cut. |
| `search` (`files__search`) | `path` naming one file: its matching lines (`maxMatches`, `context`), `total`, `more`, `version`; works on files too large to read; `maxMatches` is taken at most 1000 and `context` at most 50, and the answer stops at `maxReadKB` (the rest counted in `more`). A folder, a glob or no `path`: counts per file first, `lines: true` for the lines. `names: true`: file paths. Skips the `exclude` globs (relative to the workspace, whatever the scope), `.gitignore`d files (the scope's own `.gitignore` included) and binary files, and says what it skipped in one shape, `skipped { excluded, binary, gitignored, note }`: lists and a count when Files walked, `null` when rg searched (rg names nothing it skips). A glob without a `/` (`*.rs`) matches file names at any depth, as rg's `--glob` does. rg has 100 s of a tool call and 10 s of a handler; one that passes it is not followed by Files' own search, which would be slower. |
| `edit` (`files__edit`) | `old` (exact text, found once) or `lines` (`"16-17"`, with `version`) replaced by `new`. Answers the lines replaced and their new place, the counts and the new `version`; never the file. New lines take the ending of the lines they go in (a CRLF file stays CRLF); an edit by `lines` of a last line without a break adds one when `new` ends with it. |
| `write` (`files__write`) | Creates a file and its folder, or replaces one (with `version`). Marked `confirm: hard-to-undo` in the manifest: every call, a create too, raises a confirmation card before it runs. `edit` is not marked. |

**The version rule (decision 16).** A version is the SHA-256 of the file's content, 12 hex
digits. An edit by `lines` and a write over an existing file must send the version of the
agent's last read or search; when the content changed since, nothing is written and the answer
says "changed since your read; nothing was changed: read it again". The tab's save follows the
same rule against the version it opened.

The editor's `open`, `read` and `find` keep each file's version with its line offsets (every
1,024th line) under its size and modification time (`backend/src/index.rs`): while both are
unchanged a `read` seeks to its lines instead of hashing the whole file. A scan is kept only when
the file was last modified more than 2 s before, so a change in the same clock tick is never
missed. The agent's `read` of a range, its refusal of a file over `maxReadKB` and its answer for a
binary file take the version and line count from it too, checking the file's size and time again
after reading its lines; its whole-file read, its search and every write still hash what they read.

**Writes** (the save, `edit`, `write`, and Files' own `/data` files) go to a temporary file
beside the file (`.<name>.<n>.files-tmp`), renamed over it: a write cut off part-way leaves the old
content or the new, never a truncated file. A new file is first taken empty, so one that appeared
meanwhile is never written over. A script (a file starting with `#!`) is written in place instead,
so it stays executable: WASI can neither read nor set a mode, and a renamed temporary file would
lose the bit; that write is not atomic. `edit` and `write` read the file again just before
writing, and write nothing when another writer changed it since. A creating `write` keeps to the
Explorer's names (no Windows device name, no `:`, `?`, `*`, no trailing dot or space).

**Links.** `refuse_git` reads names only, so no change Files makes goes through a symbolic link
(`Workspace::refuse_links`): `edit` and `write` refuse a link anywhere in the path, the last segment
included; create, rename, delete and the tab's Delete refuse a link on the way and move or trash a
link at the end as itself. A link `g -> .git` cannot carry a write into Git's folder. Only the Files
tab's save, which the person makes, still writes through a link in place. **A rename** to a
name differing in letter case only is allowed when the disk takes the two for one file, and
refused when another entry has that spelling (told from the folder's listing, as a component has
no inode or file index to compare).

## Build, test, run

```sh
pnpm build        # esbuild → dist/views/tab.js, then cargo build --target wasm32-wasip2 → dist/backend/files.wasm
pnpm typecheck    # tsc on the views, the shared types and their tests
pnpm test         # vitest (tree, address, search results, words, answer checks, Markdown), then cargo test
pnpm lint         # cargo clippy
pnpm smoke        # the built component in the real papote-plugin-runner (cargo's debug folder, ../papote-target/debug beside the repository)
```

Needs Rust with `rustup target add wasm32-wasip2`. The smoke script compiles the component with
`papote-plugin-runner --compile`, sends a start configuration and the settings as the host does,
and calls each tool and handler: save and its conflict, `editor.changes`, `editor.version` and a
proposal (an edit of a dirty file held, listed, read and settled), a settings change, create and rename with
`linksChanged`, a menu item relayed to the view, quick open, the palette and links. `rg` is
granted with no recorded path, so it checks the fallback search.

In Papote: a debug server finds `plugins/files`; add it to a workspace that has a folder
(Settings › Marketplace). The server reads manifests once at start: after a change to
`plugin.json`, restart it; after a rebuild of the component or the view, **Reload** the plugin.

## Permissions

- `files.write:${workspace}`, seen as `/workspace` in the component.
- `program:rg`, optional: its path is recorded when the plugin is added; when `rg` is not
  installed or not granted, the run is refused and Files uses its own walk (`backend/src/walk.rs`),
  which stops at the call's time (10 s of a handler, 100 s of a tool) and answers `partial: true`.
  An rg run that passes its time, or whose output passes the runner's cap, is not followed by
  that walk: the answer asks to narrow the search.
- `capability:clipboard.write`, for the `ui-copy-button` of the open file's path.

## Temporary (stopgaps of F1)

Each is marked `STOPGAP` in the code; remove it when Papote gives the piece.

| | Stopgap | Until |
|---|---|---|
| b | A tool call carries no conversation or step: a refusal says "changed since your read" without "at step <n>, by <title>"; no "unchanged since step <n>" read (`force` is accepted and ignored). | piece 1 (`_meta`) |
| c | The core drops image blocks from tool results, so a PNG, JPEG, GIF or WebP answers `binary: true`. | piece 2 |
| d | No core result cap: every answer is kept under `maxReadKB` by Files. | piece 2 |

Stopgap (a), compiled-in settings, ended in 0.3.0.

## Not built yet, and what blocks it

- **The undo copy's limits as settings** (10 minutes, 256 MiB): constants in the runner's
  `trash.rs` for now. Delete itself (decisions 8, 28) is built since 0.12.0, through `papote:trash`,
  for the Files tab and the agent's `delete`.
- **Watching the folder** (decision 2): only the file shown is watched (above); a dirty file in
  another tab is looked at when it is shown again.
- **Settling the agent's card for a proposal**: `card.update` and a card `ref` (piece 13), and the
  conversation in `_meta` (piece 1). The agent is told `pending` in the tool's answer only.
- **Replace across files** (Search's Replace all, which would send `apply` into an open dirty
  buffer): not built.
- **Huge files a part at a time, find over the whole file** (decisions 1, 17): E2, piece 14.
- **The formatter slot, completion, the save chain's order and toggles, and a marker's `handler`
  or `popover` action**: not offered or not served by the core yet (wiki: Files plugin, "As built:
  Files 0.8.0").
- **The `file:` link's `base` (a conversation's own folder) and its preview**: not sent or relayed by
  the core yet. **Duplicate, Open with…, Replace** are not built.
- **Copy path** is a `ui-copy-button` beside the open file's path in the pane head (the plugin's
  `clipboard.write` grant); a menu item cannot copy, since the clipboard write needs a press in the
  view, so the tree's and the tabs' menus do not offer it.
- **Editor tabs: Split to the right, Reopen with…** (no split pane, no viewer choice yet). **A link's `#anchor` into another Markdown
  file** opens it Rendered but is not scrolled to yet (`scrollTo { anchor }` could, given an
  anchor hint in the address). **Tabs across a reload of the plugin.**
