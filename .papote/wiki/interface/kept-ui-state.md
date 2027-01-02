# Kept UI state

Papote's interface comes back as the person left it after a tab switch, a reload or a restart: filters, folds, sizes, scroll, open dialogs and half-typed text. This page is for whoever adds UI next, a person or an agent: it says where each kind of state goes so new UI keeps its state the same way. Checked against the code on 2027-01-01. Part of [[UI component guidelines]].

## Where each kind of state goes

| What is shown or set | Where it goes | Stored in | Dropped when |
|---|---|---|---|
| What is **shown**: the selected item, the open sub-tab, an open editor or page | The address (`navigate(...)`, a route segment). Each tab's last place is remembered too ([tabPlaces.ts](file:shell/src/state/tabPlaces.ts)) | The address; a tab's last place in a `workspace` kept store (`host.tabPlace`) | The store's bound (`MAX_TAB_PLACES`, 100 tabs); never a place naming a secret conversation, nor one whose query holds a web address |
| A **lasting choice or draft of the shell** (a filter, a sort, a toggle, a fold, a size, typed text) | `keptSignal` (this machine) or `keptStore` (one value per id) of [kept.ts](file:shell/src/state/kept.ts) | This machine's browser storage (`localStorage`) | Set back to its default (the key is removed), `forget`, the store's `max` ids, the conversation or workspace being deleted |
| A **plugin view's values** (its filters, folds, drafts) | `keptState()` of `@papote/plugin/view` ([kept.ts](file:packages/plugin/src/view/kept.ts)) | The server's `viewState`, per plugin and workspace | Default value, `clear()`, a `map`'s `max` items |
| An **element's own state** (a scroll, a zoom, a fold, a dragged size, uncommitted typing) that the owner never reads | The shared `keep` prop of a `ui-*` element | Browser storage, by the `keep` name and the view's place | As the shell's stores above |
| **Unsaved editor text** | The editor's own store ([unsaved.ts](file:shell/src/editor/unsaved.ts)) | IndexedDB, database `papote-editor` | Saved, taken back to the disk's text, closed; older than 30 days; more than 16 buffers |

The shell stores have three scopes, chosen when the store is declared:

| Scope | Tied to | Key | Pruned with |
|---|---|---|---|
| `window` | This machine | `papote.ui.<name>:<id>` (a `keptSignal`: `papote.ui.<name>`) | Only by `max` |
| `workspace` | A workspace, by slug | `<server prefix><name>:<slug>`, then `/<more>` if the id is composite (the prefix is below) | The workspace list (`pruneKeptWorkspaces`, `forgetKeptWorkspace`) |
| `conversation` | A conversation, by id | as `workspace` | The conversations list (`pruneKeptConversations`) |

The server prefix (`serverKeyPrefix("ui")`) is `papote.ui.` for the local server and `papote.@<address>/ui.` for a remote one, so a value never crosses servers. The owner of a composite id is the part before its first `/`. Home, which is no workspace, uses `keptPlaceStore` ([placeKept.ts](file:shell/src/state/placeKept.ts)): a `workspace` store plus a `window` store named `<name>.home`.

## The rules

- Never a secret: no password, token, key, header value or secret environment value.
- Never a consent answer or a type-to-confirm text. A confirmation with nothing typed is transient and not kept either.
- Nothing of a secret conversation. A `conversation` store keeps such a conversation in memory only, and checks again when it writes. The store refuses what is already known as secret; what it wrote before this window knew is dropped when the conversations list first arrives (`pruneKeptConversations`). The tab places do more: a place whose conversation status is not known yet is held in memory too, and is never written. A `window` or `workspace` value that holds a conversation's id or text (a dialog opened from a message, a selection) has no such guard of its own: keep it only while `secretStatus(id) === false`, as [preparedDialog.ts](file:shell/src/state/preparedDialog.ts) does.
- No address with a credential in it: a user part, a query or a fragment. The shell's forms use `keepableAddress` ([formDrafts.ts](file:shell/src/ui/settings/formDrafts.ts)); the Browser plugin uses `keptUrl` and `holdsCredential`.
- No web address taken from the app's own address: a tab's place, or the window's last address, whose query holds one (`?open=<url>`, a link the person clicked, maybe from a secret conversation's message) stays in memory and is never written ([webAddressParams.ts](file:shell/src/state/webAddressParams.ts)); the stored place is left as it was until the view clears the query.
- A restore never acts: no save, no write, no Allow. A restored dialog only reopens with what was typed; `ui-conflict` says `restored: true` on the `change` it sends back, which a view shows and never treats as a press.
- A stale value falls back to the default, silently: the reader (`read`) answers the value or `undefined`, and a file, page or conversation that no longer exists is the caller's to fall back from. No migrations, no versions.
- Every store is bounded: `KEPT_MAX_IDS` (200) ids unless `max` says otherwise, the least recently written dropped first; a `keptState()` value is at most 16 KiB and a `map` drops items past `max` (default 100).
- Closing a dialog is a cancel: drop its draft (`forget`, `clear()`) as you close it.
- Restore before the first draw: a shell store reads storage synchronously the first time; a view awaits `keptState().load()` in `onInit`.
- It never throws: a refused or full storage keeps the value in memory for the session.

## How to add kept state

### In the shell

Declare the store once, at module level, under a name of letters, digits, `.` and `-` (at most 64 characters) that no other store uses; a name declared twice with another scope warns in development. From [ActivityPane.tsx](file:shell/src/ui/frame/ActivityPane.tsx):

```ts
const OUTCOME_KEPT = keptStore<OutcomeFilter>("frame.activity.outcome", "all", keptRead.oneOf(OUTCOME_CHOICES.map((c) => c.value)), { scope: "workspace" });
// in the component
const outcome = () => OUTCOME_KEPT.get(props.slug);
const setOutcome = (value: OutcomeFilter) => { OUTCOME_KEPT.set(props.slug, value); };
```

- `keptRead` has `boolean`, `text(max)`, `oneOf(values)` and `number(min, max)`; write your own for an object.
- Typed text and an open form are a draft: `{ draft: true }` writes 300 ms (`DRAFT_WRITE_MS`) after the last change and at `pagehide`, and a value back at its default is removed at once. Call `forget(id)` on send, save or cancel. A half-filled Settings form is the model: [formDrafts.ts](file:shell/src/ui/settings/formDrafts.ts) keeps only the fields it names, and holds a field with a credential in memory only.
- For something a component owns and its owner never reads (a splitter, a scroll, a fold), do not add a store: name the element with `keep` and use `useKept` or `useKeptScroll` ([useKept.ts](file:shell/src/ui/lib/useKept.ts), [keptScroll.ts](file:shell/src/ui/lib/keptScroll.ts)). Take `keep` as a prop of your own and do not pass it down.
- A screen's `keep` names are kept on this machine unless `KeptScopeContext` gives a scope, so they must be unique in the shell (`"activity.split"`).
- Tests: the Vitest setup (`test/keptSetup.ts`) drops the kept memory and keys before each test. A test that mounts a page calls `resetKept()` of [keptReset.ts](file:shell/test/keptReset.ts) after unmounting. [kept.test.ts](file:shell/test/kept.test.ts) shows the pattern of reloading the modules to simulate a reload.

### In a plugin view

Declare the values at module level with `keptState()`, which answers the same store everywhere in the view, and await one `load()` before the first draw. From [plugins/security/views/kept.ts](file:plugins/security/views/kept.ts):

```ts
const kept = keptState();
export const keptShowSafe = kept.field("findings.showSafe", false, bool);
export const keptNotes = kept.map("notes.open", bool, { max: 100 });
export const keptMark = kept.field<MarkDraft | null>("mark.draft", null, readMark, { typed: true });
// in the tab: onInit(async () => { await keptState().load(); draw(); });
```

- `field(key, fallback, read, { typed? })` is one value; `map(key, read, { max?, typed? })` is one value per item (per file, per folder). `typed: true` is a draft: written 300 ms after the last change, removed at once by `clear()`.
- A value declared after the first `load()` keeps its default until the next `load()`; await it before drawing what uses it. A key is declared once (a second declaration throws).
- Awaiting before the first draw loses nothing. From the start of an `onInit` handler that awaits to the view's first `send`, what the shell says of the view's surroundings waits (a new size, theme, locale or folder, a new context, hidden, visible, focus), and the view's handlers hear it in order right after that `send`, or when the handler is done, and after 5 s at most ([initHold.ts](file:packages/plugin/src/view/initHold.ts)). So a handler written as `tab?.setSize(size)` drops nothing and one written as `draw()` never draws before the first draw. Build the view from the `init` it was given, and have in place what the handlers reach by the first `send`. Answers to the view's calls and view events never wait.
- The helper writes what is waiting when the view is disposed and when the shell says the window is being hidden (`flush`: [pageHide.ts](file:shell/src/plugins/pageHide.ts)). A reload of a window in front gives no time: at most the last 300 ms of typing can be lost.
- A failed read gives the defaults and writes nothing over what is kept; without a workspace nothing is kept.
- Other real uses: [plugins/git/views/kept.ts](file:plugins/git/views/kept.ts) (maps by folder, drafts, `keepName` for `keep` names) and [plugins/browser/views/keptTabs.ts](file:plugins/browser/views/keptTabs.ts) (bar text, page tabs after a restart, no credentials).
- To keep an element's own state, give it `keep: "<name>"`: 1 to 200 characters, none a control character (`isKeepName`, `KEEP_NAME_MAX`), unique in the view, built from the item shown (`"scroll:" + path`). Without a name nothing is kept. What each element keeps is in [plugin_authoring.md](file:crates/papote-core/src/plugin_authoring.md) (search for `keptState`) and the `keep` comment of [componentShared.ts](file:packages/plugin/src/componentShared.ts): scroll of tables, lists, trees, blame, code blocks, commit lists and Markdown; folds and diagram zoom in Markdown; zoom and pan of images, SVG and graphs; the groups folded in `ui-findings`; the height of a text area; uncommitted text in `ui-tag-input`, `ui-path-field` and `ui-number-field`; the folder of `ui-file-dialog`; a partly resolved `ui-conflict`.
- A view's documents with unsaved edits: `await unsavedDocuments()` lists `{ doc, path?, loaded }` (ids and paths, never text; it never rejects); `await forgetUnsavedDocument(doc)` drops one no editor shows (refused while an editor or a diff shows it: send that node `doc.close`). Ask the person first. See [unsavedAsks.ts](file:packages/plugin/src/view/unsavedAsks.ts).
- Tests: `FakeShell` of `@papote/plugin-common/testing` ([fakeShell.ts](file:packages/plugin-common/src/testing/fakeShell.ts)) answers the store from `shell.kept` (a map of key to value): preload it before `init`, read what the view wrote, and make the read or the writes fail with `keptReadFails` and `keptWriteFails`. `unsavedDocs` and `unsavedForgotten` do the same for the two unsaved asks. See [keptFakeShell.test.ts](file:packages/plugin/test/keptFakeShell.test.ts).

## Unsaved editor text

A dirty buffer of a `ui-code-editor` is written to IndexedDB 1 s after its last change and when the page goes ([unsaved.ts](file:shell/src/editor/unsaved.ts), [unsavedIdb.ts](file:shell/src/editor/unsavedIdb.ts)), with the text it started from and that text's disk version, so the file on disk is never overwritten silently.

- At the document's first load, a kept buffer whose base is the disk's text goes in as one edit. When the disk changed meanwhile, the document loads at the kept base, the edits go on it and a rebase follows: the disk's changes merge in, or the view is told `conflict`.
- Bounds: 2 MiB of characters for base and text together (`UNSAVED_MAX_CHARS`), 16 buffers (`UNSAVED_MAX_DOCS`), 30 days (`UNSAVED_MAX_AGE_MS`). The first load waits 1 s at most for the storage (`UNSAVED_READ_MS`), then opens the file from disk and deletes nothing.
- Never kept: a document a conversation's card shows (the card may be a secret conversation's), a read-only text, a cut text, a huge file's page. The undo history is not kept.
- The buffers of a deleted or gone workspace are deleted with its kept state (`onKeptWorkspacesGone`).

## Limits and what is not kept

- The terminal's screen and scrollback are the server's, not kept by the shell; the shell keeps only its zoom and find bar ([keptTerminal.ts](file:shell/src/terminal/keptTerminal.ts)).
- `viewState` is per plugin and workspace, not per conversation: every view of the plugin in the workspace shares it, at most 200 keys, 16 KiB a value, 256 KiB in all. A view in a conversation's card keeps its `keep` elements under that conversation; it has no unsaved documents.
- Pasted images of the message being written are not kept: a reload drops them ([drafts.ts](file:shell/src/state/drafts.ts)).
- Open menus, hover, focus, toasts and busy flags are transient and never kept.
- A `conversation`-scoped kept value does not outlive its conversation, and a workspace's does not outlive the workspace.
- The undo history of a restored editor buffer is one step.
- A kept value the reader refuses (a shape that changed) is the default again; there is no migration.
