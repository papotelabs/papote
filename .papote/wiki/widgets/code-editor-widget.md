# Code editor widget

**`ui-code-editor` is a rich widget drawn by the app shell on CodeMirror 6; a plugin's view places it and talks to it with props, events and commands.** For the people who build the shell widget and the Files plugin ([[Files plugin]]), and for authors of plugins that fill the editor's extension points. [[Remote rendering]] says only that the editor exists; this page is its reference. The diff view is on [[Diff widget]].

Code: `shell/src/editor/` (the document `document.ts`, the store `session.ts`, the node `CodeEditor.tsx`, the CodeMirror view `EditorSurface.tsx`, and the files named below), `shell/src/styles/editor.css`, the `command` message in `shell/src/plugins/{protocol,runtime}.ts`. The contract: `packages/plugin/src/editor.ts` and `editorExtensions.ts` (`CodeEditorProps`, `CodeEditorEvents`, `CodeEditorCommands`, the handler answers), and `view.command(...)` in the view toolkit. Tests: `shell/test/editor*.test.ts`, `shell/test/scrollPlace.test.ts`, `packages/plugin/test/editor.test.ts`.

## Why the text stays in the shell
- One message a worker posts is at most 1,000,000 bytes, so a file's text cannot travel through the view (`shell/src/plugins/limits.ts`).
- A line on the core ↔ plugin channel is at most 4 MiB (`MAX_LINE`, `crates/papote-core/src/plugin/mcp.rs`), and a handler call times out after 15 s: a big file is read in parts.
- A wasm plugin handles one message at a time (`crates/papote-plugin-runner/src/main.rs`), so scans in the backend are sliced.

So the shell keeps the buffer, the widget calls the plugin's backend itself, and events never carry text.

```mermaid
sequenceDiagram
    participant W as Widget in the shell<br/>(buffer, CodeMirror)
    participant V as Files' view<br/>(worker)
    participant C as Core
    participant B as Files' backend
    V->>W: props: doc, path, source, readOnly
    W->>C: call source.open (the widget calls, not the view)
    C->>B: handler
    B-->>W: version, size, lines, text or parts
    W->>V: event ready
    Note over W: the person types: the buffer changes in the shell
    W->>V: events dirty, selection (no text)
    V->>W: command reveal, find.open, proposal.show
    W->>C: call source.save (changes since base)
    C->>B: handler
    B-->>W: new version
    W->>V: event saved
```

| Thing | Owner |
|---|---|
| The buffer (CodeMirror state, undo history, selection, scroll) | The shell's document store, per `doc` |
| The disk, the encoding, the line ending, the version | The plugin's backend (Files) |
| What to show (which file, read-only, which commands) | The plugin's view (worker) |
| Merged extension data | The widget |

- `source` must be a handler prefix of the placing plugin (`editor`, `files.editor`). The widget calls through the view's own relay, so only that plugin is reached, with the core's permission checks as for any handler. A node without `doc`, `path` or a valid `source` draws an error line.
- Text from a backend is data, never HTML.

## The document store
- Key: workspace + plugin + `doc`. Two views of one plugin naming the same `doc` share one buffer.
- The store outlives the node: switching tabs removes the node, and the buffer, undo history, find query and unsaved edits stay until the view sends `doc.close`. A node shown again gets `ready` again; scroll, selection and undo history are kept. The store is in memory: a page reload loses unsaved text.
- Eviction (`session.ts`): when a plugin is removed in this window, every document it opened is dropped, unsaved edits included. A reload of the plugin or the page keeps them. Besides, at most 32 clean documents that no node shows are kept (`MAX_IDLE_DOCUMENTS`); a dirty or saving document is never evicted. An evicted document is read from disk the next time.
- `rev` rises by one per transaction that changes the text; a selection move does not raise it.
- `dirty` compares the buffer with the base text (CodeMirror's `Text.eq`): undoing back to the saved text makes it clean.

## The node
| Prop | Type | Meaning |
|---|---|---|
| `doc` | string, required | The document id, chosen by the view (Files: the path). Keys the store |
| `path` | string, required | Passed to every handler; with its extension it guesses the language |
| `source` | string, required | Handler prefix: the widget calls `<source>.open`, `.read`, `.changes`, `.save`, `.find`, `.extend`, `.live` |
| `language` | string | `rust`, `typescript`, `javascript`, `json`, `markdown`, `toml`, `text`; overrides the guess; anything else is plain text |
| `readOnly` | bool | No edits; the lock is the view's to draw |
| `mode` | `"buffer"` \| `"window"` | Set from `open`'s answer when absent; read when the document is first opened. `buffer` cannot load a file `open` calls a window |
| `options` | object | `tabSize`, `indentWithTabs`, `wrap`, `lineNumbers`, `highlightActiveLine`, `liveDebounceMs`, `liveMaxKB` |
| `extensions` | string[] | The slot ids the widget asks for, by full id (`files.editor.gutter`…). Buffer mode only |
| `ring` | `{ from, to }` | Lines ringed for 3 s after opening |
| `menu` | string | A `shell.menu` place by its full name (`files.editor-selection`), for [[Prepared conversations]]. With a selection, right-click, the Menu key or Shift+F10 adds the place's presets after the editor's own items, then **Configure…**, and a wand shows at the selection's visible edge. The shell fills the facts from its buffer (`shell/src/editor/selectionFacts.ts`): `path`, `from`, `to` (file lines; a selection ending at a line start excludes that line), `lines`, `link`, `selection` (unsaved edits included). There is no `menuContext`: the view never has the text |

**Height.** CodeMirror needs a bounded scroller. In a plugin tab a view that holds an editor, a splitter or a list *fills* the tab: `TAB_PAGE` (`shell/src/ui/plugins/viewLook.ts`) is a flex column, a CSS `fills` variant (`:has(...)` in `shell/src/styles/tailwind.css`) lifts the width cap, each `ui-stack` on the way grows and may shrink, and the editor takes the room left, down to 12rem. Only the editor scrolls, not the page. Outside a tab the widget fills a parent of definite height.

**Languages.** `.rs`; `.ts`, `.tsx`, `.mts`, `.cts` (JSX only in `.tsx` and `.jsx`); `.js`, `.jsx`, `.mjs`, `.cjs`; `.json`, `.jsonc`; `.md`, `.markdown`; `.toml` and `Cargo.lock`; the rest is plain text. Each pack is a dynamic import (`languages.ts`), loaded when an editor first needs it. Packages are pinned in `shell/package.json`: `@codemirror/state`, `view`, `commands`, `search`, `language`, `merge`, the language packs and `@lezer/highlight`.

**Look.** CodeMirror's theme reads the shell's CSS tokens, so light and dark follow Settings › Appearance; syntax colours reuse the tone tokens (`theme.ts`). The widget's strings are in one catalogue, `strings.ts`.

## The document: open, read, save
The buffer is UTF-8 with `\n` line ends; the backend keeps the file's real encoding and line ending and restores them on save. Offsets are UTF-16 code units.

| Handler | Params | Result |
|---|---|---|
| `<source>.open` | `{ path }` | `{ version, size, lines, eol, encoding, mode, readOnly?, text? }`. `text` only for a file of at most 512 KiB; else the widget reads it in parts. `mode: "window"` for a file over the editor's limit. A binary file answers `{ binary: true }` |
| `<source>.read` | `{ path, version, from, to }` (lines, 1-based, inclusive) | `{ version, from, to, text, cut? }`, at most 1 MiB; `to` may be lower than asked. `cut` is the number of line `from` when that one line alone passed the cap and only its start is in `text` (Files' answer for a minified file; the widget does not read it). `text` is the lines joined by `\n`, without a final one; `lines` counts as CodeMirror does (`"a\n"` is two lines). A `version` that no longer matches fails with `changed` |
| `<source>.changes` | `{ path, base }` | `{ version, changes }` or `{ version, reload: true }` when the backend cannot say |
| `<source>.save` | `{ path, base, rev, changes }` | `{ version, transform? }`, `{ conflict: { version } }` or `{ error }` |

A change is `{ from, to, insert }` against the text of `base`, sorted and not overlapping.

- **Load.** `open`, then `read` in parts until `lines` are loaded, under a progress bar. A part whose `version` differs, or a `changed` error, restarts the whole load, up to 3 tries, then `error`.
- **Binary** gives `error { code: "binary" }` and one line saying so.
- **Save.** Ctrl S sends the view `save { rev }`. The view answers with `save.run`; a view that does not listen to `save` is saved at once. A save asked while one runs runs once after it, if still dirty. The widget calls `.save` with the changes since `base`, never the text; over 1 MiB of changes (their JSON in UTF-8) it sends `{ path, base, rev, part, of, text }`, `text` being the JSON cut in `of` pieces, `part` from 0, and only the last answer counts. The backend runs the save chain ([[Files plugin]]) and writes. If the chain changed the text, `transform` holds those changes against the saved text; the widget applies them as one undo step, mapped over what was typed meanwhile. After a save `base` is the new `version`, `dirty` is false and `saved { version, rev }` is sent.
- **Answers.** A save error is `{ error: string | { code?, message } }` and reaches the view as `error { code: "save-failed" | its code }`. A malformed answer is `error { code: "bad-answer" }`.
- **Version.** `version` is the backend's content hash. The widget stores it as `base` and sends it back; it never computes one.
- **Dirty paths.** A backend that must not write over unsaved lines learns the state from the view, which relays the `dirty` event (Files: `editor.dirty { path, dirty }`).

## Events: widget to view
Sent only for names in the node's `events` list. None carries document text.

| Event | Payload | When |
|---|---|---|
| `ready` | `{ version, mode, lines, eol, encoding }` | After `open` and loading; again for a node shown again |
| `dirty` | `{ dirty, rev }` | When it flips, and right after every `ready` |
| `change` | `{ rev, lines }` | Trailing 250 ms. In window mode, when another page is loaded |
| `selection` | `{ anchor: {line, col}, head: {line, col}, lines, chars }` | Throttled 100 ms; an empty selection is the cursor |
| `save` | `{ rev }` | Ctrl S |
| `saved` | `{ version, rev }` | After a save |
| `scroll` | `{ first, last, top }` | Throttled 100 ms. The lines on screen (a wrapped line counts once) and the whole pixels of `first` hidden above the top edge; `top` is a few pixels below 0 only at the very top |
| `find` | `{ query, options, open, count?, done? }` | The find bar changed; throttled 250 ms |
| `action` | `{ plugin, handler, args?, line }` | A gutter marker's `handler` action was pressed, or an entry of its `card` that has a `handler` |
| `conflict` | `{ theirs }` | A merge found a shared line |
| `merged` | `{ version, changes, lines, rev }` | A rebase merged disk changes into a dirty buffer |
| `resolved` | `{ choice: "mine" \| "theirs", version, rev }` | After `conflict.keepMine` or `.takeTheirs` |
| `proposal` | `{ id, outcome: "accepted" \| "rejected" \| "stale" }` | The person settled it, or it went stale |
| `navigate` | `{ path, line?, col? }` | A definition, type definition or implementation was chosen |
| `references` | `{ path, line, col, word, items }` | Shift+F12 or the menu's Find references got an answer, even an empty one |
| `error` | `{ code, message }` | A handler failed (`changed`, `unavailable`, `timeout`, `binary`, `bad-answer`, or its code) |

## Commands: view to widget
A worker → shell message `{ "t": "command", "node": "n7", "name": "reveal", "args": {…} }`, sent with `view.command`. Fire and forget; effects come back as events. The shell refuses a command to a node that is not a `ui-code-editor`, or with an unknown name, with `bad-command` (a `RefusalCode`). A command sent before the widget is drawn waits (32 per node); `reveal`, `select` and `focus` wait for the text to load (16).

| Command | Args | Does |
|---|---|---|
| `reveal` | `{ line, to?, col?, ring?, align?, top?, cursor?, center? }` | Scrolls to the line and moves the cursor (not with `cursor: false`). `align`: `start`, `center` (default) or `nearest` (`center: false` also means `nearest`; `align` wins). `start` puts the line's top `top` px above the editor's top edge, exact to the pixel (`startScroll` in `reveal.ts`). `ring` outlines the lines for 3 s |
| `select` | `{ anchor, head?, focus?, scroll? }` | Sets the selection; `scroll` defaults to true. The SDK sends `focus: false` unless the view sets it (a raw message without `focus` still means true in the shell); the shell honours `focus` only under the focus rule of [[Remote rendering#Menus, keys and focus]], and sets the selection either way (`shell/src/editor/reveal.ts` `selectForView`) |
| `focus` | | Focuses the editor, only under the focus rule of [[Remote rendering#Menus, keys and focus]]; otherwise ignored |
| `save.run` | | Runs the save |
| `find.open` | `{ query?, replace?, options? }` | Opens the find bar, filled. `options` takes `caseSensitive` and `wholeWord`; a view's `regexp` is ignored and its query is literal (`shell/src/editor/find.ts` `viewFindOptionsOf`) |
| `find.close` | | |
| `doc.close` | | Drops the document, unsaved edits included: the view confirms first |
| `apply` | `{ base, changes, label? }` | An edit as one undo step, mapped over the edits since `base`. A `base` that is not the buffer's: `error { code: "changed" }`; changes that do not fit: `bad-changes`; a read-only document: `read-only`. `label` is not shown |
| `rebase` | | The disk changed: sync (below) |
| `merge.undo` | | Takes the last merge out again, over what was typed since, as one undo step |
| `conflict.keepMine` | | Reads the disk again; the base becomes it, the buffer is untouched |
| `conflict.takeTheirs` | | Reads the disk again; the buffer becomes it as one undo step; shown proposals go |
| `proposal.show` | `{ id, base, changes, label }` | Draws an inline proposal |
| `proposal.clear` | `{ id }` | Removes it, with no event |
| `extend.refresh` | `{ slots? }` | Asks the extension points again |

Queued commands run in the order sent, after the place the document was left at (its first line on screen with `top` and `scrollLeft`, restored through the same exact `start` handler and mapped over edits made while no node showed it) and after the `ring` prop. CodeMirror keeps one scroll target until it measures, so the last command that scrolls wins: `reveal` always scrolls, `select` unless `scroll: false`, `focus` never. To restore a place: `reveal { line: first, align: "start", top, cursor: false }`.

## Changes on disk: rebase
The view notices a disk change (Files: Papote tells it when the file changes, it asks `editor.version` and sends `rebase`; see [[Files plugin#Changes on disk]]). The widget calls `.changes { path, base }`. One rebase runs at a time per document; one asked while another runs, or during a save, runs after it.
- **Buffer clean:** the changes go in silently (`reload: true` reads the file again); `base` becomes the new version.
- **Dirty, no shared line:** the disk changes go in under the person's edits (rebasing, as `@codemirror/collab`), as one undo step; the event `merged` follows, which the view turns into a toast with Undo (`merge.undo`).
- **Dirty, a shared line** (or `reload: true`): nothing is applied; the event `conflict { theirs }`. The view offers Compare, Keep mine and Take theirs.
- Overlap is judged on lines: a disk change and an unsaved edit on one line count as shared.
- A save answered `conflict` runs the same merge and saves again, so with no shared line the person never sees the conflict.
- In window mode `rebase` opens the file again.

## Inline proposals
An agent's edit to a file with unsaved lines is held by the backend; the view sends `proposal.show { id, base, changes, label }`.
- Drawn as a head line above the first changed line with the label, **Accept** and **Reject**; the changed lines are struck through in the bad tone, the lines they become under them on the accent tint. Mod Enter accepts the proposal the cursor is on, Mod Shift Enter rejects it.
- **Accept** puts the changes in the buffer as one undo step, unsaved. Either choice sends `proposal { id, outcome }`.
- **Stale** when its `base` is not the buffer's, when the lines it changes differ from the base now (judged on a diff of base and buffer), or when the person edits one of its lines. It is drawn struck out with "Out of date" and **Dismiss**, and `proposal { outcome: "stale" }` is sent once. The view may place a `ui-diff` to compare (Files does; see [[Diff widget]]).
- They live in the document's state, so they outlive the node, and stack in order. `proposal.show` with a known `id` replaces it. Window mode refuses them (`read-only`).

## Huge files: a window
A file over the editor's limit (Files: `maxOpenMB`, 10 MB) opens read-only, a page at a time. `open` answers `mode: "window"` (or the `mode` prop says so); the document is never dirty, and `ready` gives the file's lines.
- **The page** is 2,000 lines (`WINDOW_LINES` in `session.ts`, a constant), read with `.read` in parts of at most 1 MiB and cut after 2 Mi UTF-16 units of text (`PAGE_UNITS`, 2 × 1024 × 1024; it counts units, not bytes). Line numbers and every line in an event or command are the file's: the state carries the page's offset (`page.ts`).
- **Moving the page.** Within 500 lines of a page edge that is not the file's, the page centred on the screen is read and swapped in one transaction that is not an edit; the first line on screen stays put. A command for a line off the page reads the page around it first. One read at a time; a newer wins. A `changed` answer opens the file again. Each swap sends `change { rev, lines }`.
- **The scroll bar.** CodeMirror's bar is hidden; the widget draws the file's own (`WindowScroll.tsx`, `role="scrollbar"`, "Line n of m"): click or drag goes to the line on release; ↑ ↓ move a screen, Page Up and Page Down a tenth of the file, Home and End to the ends.
- **Long lines:** a page with a line over 10,000 characters gets no wrapping and no syntax colours.
- **`.find`** (`EditorFindResult`): params `{ path, version, query, options, cursor? }`; answer `{ version, matches: [{ line, from, to }], done, cursor?, scanned }`. A match lies within one line, columns in UTF-16 units; `cursor` is opaque and required while not `done`; `scanned` is the lines scanned so far. Errors: `changed` (the widget opens the file again), `bad-query` (the bar says "Invalid regular expression"; one JavaScript rejects is not sent), anything else is said in the bar ("Search failed: …"), not as an `error` event. A backend slices its scan (Files: 500 matches or about 200 ms) so it never blocks other calls.

## The find bar
The bar is the shell's own Solid component (`FindBar.tsx`, `role="search"`, drawn from a `FindEngine` in `find.ts`); CodeMirror's `search()` is installed only for its commands (next, previous, replace).
- **Buffer mode** searches the buffer, unsaved edits included, with no round trip (`bufferFind.ts`). The count follows what is typed at most every 150 ms (`QUERY_SETTLE_MS`), and a count that takes longer than 50 ms (`SCAN_BUDGET_MS`) stops there and shows "n+ found", so a large buffer does not hold the input. It counts up to 10,000 matches ("10,000+ found"), shows "n of m" when the selection is a match and "m found" when not, and marks up to 1,000 matches on the scrollbar. Pre-filled with a one-line selection or the word at the cursor. Replace all is one transaction (one Ctrl Z). Find in selection is not built.
- **Window mode** (`windowFind.ts`) waits 200 ms after typing, then asks `.find` again with `cursor` until `done`, keeping at most 10,000 matches. A new query or option drops the old scan's answers (a scan id in the widget). The bar says "n of m so far", "m found so far" or "Searching…", with a progress line and a strip along the scroll bar. Next jumps to the first match after the selection, loading its page, and waits for the scan when none is found yet; at the end it wraps. Replace is off.
- **Keys:** Enter and ⇧ Enter, F3 and ⇧ F3: next and previous; Esc closes it and returns the focus to the text; Ctrl F opens it; Ctrl H opens it with the replace field.
- **From outside:** the command `find.open` (its query always literal: only the person turns regular expressions on); Files turns a `?find=<query>` hint into it.

## Keys and focus
The widget is `data-key-scope="editor"`. Mod+S, Mod+F, Mod+H, F3, Esc, F12, Mod+F12, Shift+F12, Mod Enter and Mod Shift Enter are CodeMirror key bindings, taken before the window's keymap sees them; Mod+K and Mod+, stay the shell's. CodeMirror's own keymap applies (Ctrl Z / Y, Tab). These keys are not commands of the shell's keymap, so Settings › Keyboard shortcuts does not list them. Scopes: [[Plugin manifest]]. The right-click menu is built in `editorMenus.ts`.

## Extension points
The editor's slots are Files' offers ([[Files plugin]]); the plugins that fill them are on [[Rust plugin]], [[TypeScript plugin]] and [[Git plugin]]. The widget names the slots in `extensions` and never calls another plugin: it calls `<source>.extend` and `<source>.live` on the placing plugin's backend, which collects the contributors through the core's `slot.call` ([[Plugin runtime]]). The widget merges the answers by priority. The SDK side is in [[Plugin SDK]]; the types are in `packages/plugin/src/editorExtensions.ts`.

| Slot | Asked | Item | The widget draws |
|---|---|---|---|
| `files.editor.gutter` | pushed | `{ line, icon, tone?, title, action? }` | One gutter column before the line numbers: per line up to 3 markers side by side, one per contributor mark (its icon, in its `tone`, its own `title` and `action`); the last one drawn also names the marks left out in its title and accessible name ("title; also plugin: title; …"); with none, the worst diagnostic's icon, which does nothing |
| `files.editor.diagnostics` | pushed | `{ from: {line,col}, to, severity, message, source?, code? }` | A wavy underline in the severity's tone (`error`, `warning`, `info`, `hint`); two plugins on one word stack; the worst diagnostic starting on a line is a note at the line's end, "(+n)" when more |
| `files.editor.lens` | pushed | `{ line, items: [ { title, icon?, action? } ] }` | One line above its line, each plugin's items then its name |
| `files.editor.changes` | pushed | `{ kind: "added" | "modified" | "removed", from, to, count?, title? }` | A bar in a gutter beside the line numbers for the lines `from` to `to` (1-based, inclusive) of the buffer, and a wedge where lines were removed (`from === to` is the line after which they went; 0 is before the first). From the same items, the change map along the scroll bar (below). Git fills it against HEAD, live as you type |
| `files.editor.hover` | at a place, after 300 ms | `{ markdown, range? }` | A card with the diagnostics under the pointer, then the sections by priority, Markdown through the shell's renderer (no HTML), each naming its plugin |
| `files.editor.definition` | F12 or Ctrl+click | `{ path, line, col?, title? }` | One result: `navigate`; several (merged by priority, one per place): a list under the place, first item focused, ↑ ↓, Enter, Esc; none: nothing |
| `files.editor.type-definition` | the menu | same as `definition` | As `definition` |
| `files.editor.implementation` | Ctrl+F12 or the menu | same as `definition` | As `definition` |
| `files.editor.references` | Shift+F12 or the menu | `{ path, line, col?, text? }` | The event `references`; the view shows the list |

**The change map.** In buffer mode the widget also draws the `files.editor.changes` marks along its vertical scroll bar, so the place of every change in the whole file shows without scrolling (`changeMap.ts`, `ChangeStrip.tsx`). It is drawn from the same contributions as the gutter's bars, with no other slot or option:
- Each run of `added` or `modified` lines is a mark at line / lines of the track, as tall as its share of the file and at least 2 px, in its bar's colour; `modified` is drawn over `added`. Lines `removed` are a 2 px tick on the edge they went from, in the wedge's colour.
- It is made from each range's two ends, never line by line, and again only when a contributor's change marks or the file's line count change. Runs of one kind that touch are one mark, and at most 1,000 marks are drawn.
- It takes no pointer event: the scroll bar under it is clicked and dragged as before, and a click on a mark does not jump. It is hidden from assistive software, as it repeats the gutter.
- It keeps to the start half of the track; while it is drawn, the find bar's marks keep to the end half, and have the whole track otherwise.
- No change marks, no map: none when Git's `changeBars` is off, and none in window mode.

An action is `{ link }`, `{ handler, args? }`, `{ card }` or `{ popover }`. A `link` (an in-app route or an `https:` address) is followed by the shell. On a gutter marker, a `handler` is sent to the view as the editor's `action` event (`{ plugin, handler, args?, line }`), since the core cannot call one contribution of another plugin; a `card` (`{ title, text?, items? }`, at most 8 entries, each a `link` or a `handler`) opens a popover of data under the marker. A lens item runs only a `link`. A `popover` (a view of the contributor) is drawn but not run, because `ui-slot` hosts only `shell.viewer`. Plugins are named by their id in the notes, the card and the lens. A gutter marker is a button when its action is a link, a handler or a card, and gutter markers are out of the tab order.

**Handlers.**
- `<source>.extend` takes `EditorExtendParams` `{ path, version, rev, slot, dirty, position? }`: one slot about the saved text at `version`. It is asked for the pushed slots (`gutter`, `diagnostics`, `lens`, `changes`) when the document is loaded, whenever its base moves (a save, a merge from disk, Keep mine, Take theirs) and on `extend.refresh`; for the placed slots at a position in the buffer at `rev`. `dirty` tells the backend the buffer differs from `version`, so it may ask only the live contributors.
- `<source>.live` takes `EditorLiveParams` `{ path, base, rev, slots, since?, changes?, text? }`: the unsaved text for the pushed slots. `changes` turn the text at rev `since` into the text at `rev`; without `since`, `text` is the whole text (the first time, after a reload, after a failed call, after `resync`).
- Both answer `EditorExtendResult` `{ results, resync? }`, `results` a list of `EditorSlotResult` `{ slot, plugin, contribution?, priority, rev?, items }`. `resync: true` (live only) asks the widget to send the whole text.
- A contributor is given `EditorSlotArgs` `{ path, language?, version?, base?, rev?, position?, since?, changes?, text? }` and answers `EditorSlotAnswer` `{ items, rev? }`. A contribution that wants the unsaved text sets `"live": true`.

**Versions and stale results.**
- A live result is drawn only if its `rev` is the buffer's now; one without `rev` counts as the rev the request carried. An `.extend` result is drawn only if the base is still the `version` asked, placed on the saved text, then mapped through the edits since. A newer `.extend` of a slot drops an older one's answer.
- Marks are kept per contribution (`slot`, `plugin`, `contribution`) in a field of the document's state (`extensionField.ts`), mapped through every edit, so they follow the text and outlive the node. A newer answer of the same contribution replaces them. An `.extend` answer replaces its slot's marks and takes out a contribution no longer in it; while the buffer is dirty it does not replace a contribution's live marks. A slot taken out of `extensions` loses its marks. A `.live` answer only puts marks in.
- Hover and definition first send the typing not yet sent live and wait for it, then ask at `rev`; an answer for a buffer that moved meanwhile is dropped.

**Live text.**
- Sent after `liveDebounceMs` (default 300) without typing, one call at a time: what is typed meanwhile goes in the next. Not sent in window mode, for a read-only node or document, or for a buffer over `liveMaxKB` (default 1024; counted in UTF-16 units). Both are `options` the view passes.
- A failed call (a missing handler, a timeout) is told the view once as `error`; `.live` is not called again until the base moves or `extend.refresh`. A malformed answer is `error { code: "bad-answer" }`, once.
- Only editor extension points see the unsaved text. Files' own tools and the save chain read the disk.

**What Files does.** Files answers `editor.extend` and `editor.live` through `slot.call`, and its view sets `extensions` and the two `options` from its settings. Details are on [[Files plugin]]. The code is in `extensionItems.ts`, `extensionField.ts`, `extensionClient.ts`, `extensionMarks.ts`, `extensionView.tsx`, `extensionActions.ts`.

## Limits
| Limit | Value | Where |
|---|---|---|
| Largest file opened as an editor | 10 MB | Files, `maxOpenMB` |
| Page of a huge file | 2,000 lines | constant `WINDOW_LINES` |
| Text in one `.read` / `.open` | 1 MiB / 512 KiB | the protocol |
| Changes in one `.save` message | 1 MiB | the protocol |
| Delay before live text is sent | 300 ms | `options.liveDebounceMs` |
| Largest buffer sent live | 1024 KiB | `options.liveMaxKB` |
| Idle clean documents kept | 32 | `MAX_IDLE_DOCUMENTS` |
| Matches counted by the find bar | 10,000; a count stops after 50 ms | the widget |
| Text of a page of a huge file | 2 Mi UTF-16 units | `PAGE_UNITS` |
| Queued commands before the draw | 32 per node (16 for those waiting for text) | the widget |
