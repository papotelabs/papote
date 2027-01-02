// The code editor widget's contract (wiki: Code editor widget): the props of `ui-code-editor`, the
// events it sends a view, the commands a view sends it, and the handlers it calls on the plugin's
// backend. The widget is drawn by the shell on CodeMirror 6: the document's text never crosses
// the worker; the shell's document store keeps it, by `doc`, until the view sends `doc.close`.
// Built: stage E1 (buffer mode), E2 (window mode and its `.find`) and E3 (`rebase`, `apply`,
// proposals; the diff view's contract is diff.ts) and E4 (extension points: editorExtensions.ts).

import type { FileEdit, SymbolItem } from "./editorExtensions.js";

/* eslint-disable @typescript-eslint/no-generated-empty-object-type -- `Record<never, never>`: a
   command without arguments takes none, which is what `{}` means here. */

/** A place in the text: `line` 1-based, `col` 0-based in UTF-16 code units. */
export interface LineCol {
  line: number;
  col: number;
}

/** Editing options; each left out keeps the widget's default (4, spaces, no wrap, numbers, line). */
export interface EditorOptions {
  tabSize?: number;
  indentWithTabs?: boolean;
  wrap?: boolean;
  lineNumbers?: boolean;
  highlightActiveLine?: boolean;
  /** How long the widget waits after typing before it sends `<source>.live` (Files' `liveDebounceMs`); 300. */
  liveDebounceMs?: number;
  /** A buffer over this many KiB is not sent live (Files' `liveMaxKB`); 1024. */
  liveMaxKB?: number;
  /** Draw the `inlayHints` slot's labels inline (Files' "Inlay hints"); on when left out. Ctrl+Alt held shows them when off. */
  inlayHints?: boolean;
}

/** Lines `from` to `to` (1-based, inclusive). */
export interface LineRange {
  from: number;
  to: number;
}

/** The props of `ui-code-editor`. */
export interface CodeEditorProps {
  /** The document's id, the view's choice (Files: the path), unique in the plugin. Keys the store. */
  doc: string;
  /** Passed to every handler; its extension guesses the language. */
  path: string;
  /**
   * The handler prefix on this plugin's backend: the widget calls `<source>.open`, `.read`,
   * `.save`, `.changes` (on `rebase`) and `.find` (window mode) itself, with `{ path, … }` (see
   * {@link EditorOpenResult}).
   */
  source: string;
  /** `rust`, `typescript`, `javascript`, `json`, `markdown`, `toml` or `text`; overrides the guess. */
  language?: string;
  /** No edits; the lock is the view's to draw. */
  readOnly?: boolean;
  /**
   * `window`: the huge-file mode, read-only, one page of lines at a time with the file's real
   * line numbers, searched by `<source>.find`. Left out, `open`'s answer decides; `window` asks
   * it for any file; `buffer` cannot load a file `open` answers `window` for (it stays a window).
   * Read when the document is first opened.
   */
  mode?: EditorMode;
  options?: EditorOptions;
  /** Lines ringed (outlined) for a few seconds after the document is ready. */
  ring?: LineRange;
  /**
   * The slots the widget asks, by full id (`files.editor.gutter`, `.diagnostics`, `.lens`,
   * `.hover`, `.definition`): it calls `<source>.extend` and `<source>.live`, never the
   * contributors (editorExtensions.ts). Buffer mode only.
   */
  extensions?: string[];
  /**
   * A `shell.menu` place, by its full name as a list's `menu` (`files.editor-selection`): with a
   * selection, right-click, the Menu key or Shift+F10 adds the place's prepared conversations
   * after the editor's own items, and a wand floats under the selection while the place offers one. The shell gives the place its facts itself, from its
   * buffer: `path`, `from`, `to` (file lines), `lines` (`"16-17"`, `"16"`), `link`
   * (`file:<path>#16-17`) and `selection` (the selected text, unsaved edits included). No
   * `menuContext`: the view never has the text.
   */
  menu?: string;
}

/** `buffer`: the whole text, editable. `window`: a page of a huge file at a time, read-only. */
export type EditorMode = "buffer" | "window";

/** The find bar's options. */
export interface FindOptions {
  caseSensitive: boolean;
  wholeWord: boolean;
  /**
   * A regular expression. Only the person turns it on, in the find bar: a view's `find.open`
   * ignores it and sends a query as literal text (`regexp: false`), since the search runs on the
   * window's thread, where a pattern that backtracks would hang it.
   */
  regexp: boolean;
}

/** The events of `ui-code-editor`; none carries the document's text. */
export interface CodeEditorEvents {
  /**
   * The document is loaded and shown. `readOnly: true` with `readOnlyReason` when it cannot be
   * edited for a reason the view tells the person ({@link EditorReadOnlyReason}): `open` gave
   * the reason, or a `.read` answered a `cut` line. Both left out otherwise (a file `open` says
   * is read-only with no reason, and window mode, send neither).
   */
  ready: { version: string; mode: EditorMode; lines: number; eol: string; encoding: string; readOnly?: boolean; readOnlyReason?: EditorReadOnlyReason };
  /** The buffer started or stopped differing from the last version opened or saved. */
  dirty: { dirty: boolean; rev: number };
  /**
   * Throttled, 250 ms trailing. `rev` rises by one per change of the text. In window mode, sent
   * when another page is loaded (`rev` unchanged, `lines` the file's).
   */
  change: { rev: number; lines: number };
  /** Throttled, 100 ms. An empty selection is the cursor. `chars`: characters selected. */
  selection: { anchor: LineCol; head: LineCol; lines: number; chars: number };
  /** Ctrl S in the editor: answer with the command `save.run` (unheard, the widget saves at once). */
  save: { rev: number };
  /** The save finished: the text of `rev` is on disk as `version`. */
  saved: { version: string; rev: number };
  /** The lines on screen, throttled 100 ms; see {@link EditorScroll}. */
  scroll: EditorScroll;
  /**
   * The find bar changed. `count`: matches in the buffer (left out for an invalid pattern). In
   * window mode: the matches found on disk so far, with `done` true once the scan ended.
   */
  find: { query: string; options: FindOptions; open: boolean; count?: number; done?: boolean };
  /**
   * The disk's changes touch the person's unsaved lines (after `rebase`, or a save that found the
   * disk changed): nothing was applied, the buffer keeps its base. `theirs`: the disk's version.
   * Answer with `conflict.keepMine`, `conflict.takeTheirs`, or a `ui-diff` to compare.
   */
  conflict: { theirs: string };
  /**
   * `rebase` brought the disk's changes into a dirty buffer without asking (they touch none of the
   * unsaved lines): `changes` merged, counted by line (several changes touching one line count
   * once), `lines` the first line of each in the buffer now (at most 100). The base is `version`.
   * `merge.undo` takes them out again (the toast's Undo).
   */
  merged: { version: string; changes: number; lines: number[]; rev: number };
  /** `conflict.keepMine` or `conflict.takeTheirs` was done: the base is now `version`. */
  resolved: { choice: "mine" | "theirs"; version: string; rev: number };
  /**
   * A proposal was settled: the person accepted it (in the buffer, one undo step, not saved) or
   * rejected it, or it went stale (the lines it changes were edited or are gone).
   */
  proposal: { id: string; outcome: "accepted" | "rejected" | "stale" };
  /**
   * A handler failed or the document cannot be shown: `changed`, `unavailable`, `timeout`,
   * `binary` (the view shows the binary state), `bad-answer`, or the handler's own code. A
   * failed `.find` in window mode is said in the find bar, not here.
   */
  error: { code: string; message: string };
  /**
   * Ctrl+click, F12 (definition), Ctrl+F12 (implementation) or the menu's "Go to type definition"
   * found one place (`files.editor.definition`, `.typeDefinition`, `.implementation`), or the
   * person chose one of several in the list: the view opens `path` there (`line` 1-based, `col` 0-based).
   */
  navigate: { path: string; line?: number; col?: number };
  /**
   * The person pressed a gutter marker whose action is a contributor's `handler` (or an entry of a
   * gutter `card` that names one). The shell does not call it: the view, which knows its backend,
   * does what the contributor `plugin` meant by `handler` and `args`. `line` is the marker's
   * (1-based). A lens item's `handler` is not sent yet.
   */
  action: { plugin: string; handler: string; args?: Record<string, unknown>; line: number };
  /**
   * Shift+F12 or the menu's "Find references" asked `files.editor.references` at a place and the
   * answer came, even when empty (the view then says so). `path`, `line` (1-based) and `col`
   * (0-based) are where it was asked, `word` the word there ("" if none). `items`: the places,
   * in priority order and without duplicates; `text` the line's source (200 characters at most);
   * `plugin` the contributor. The view shows them (Files: its References side).
   */
  references: {
    path: string;
    line: number;
    col: number;
    word: string;
    items: { path: string; line: number; col?: number; text?: string; plugin: string }[];
  };
  /**
   * A rename (F2, the menu's "Rename symbol") or a code action (the lightbulb, Ctrl+., the menu's
   * "Quick fix…" and "Refactor…") has edits to **other files** than the one shown. The edits to the
   * shown file are already in its buffer, as one undo step, and are not repeated here. `label` is
   * what was done (the action's title, `Rename to "x"`); `edits` are {@link FileEdit}s against each
   * file's current text (the view knows which are open in an editor: `apply` for those,
   * Files' `editor.applyEdits` for the rest); `partial: true`: the contributor left some changes
   * (such as file renames) out, and `edits` may then be empty. `here: true`: the shown file's
   * buffer changed too (the view counts it among the files changed).
   */
  edits: { label: string; edits: FileEdit[]; partial?: boolean; here?: boolean };
  /**
   * The file's symbols (`files.editor.symbols`: the answer of the highest-priority contributor that
   * answers, not a merge; nested) changed: sent
   * after each answer that differs from the last one, `items: []` when the file has none or the
   * document was replaced. The view draws its Outline from them; `reveal` jumps to one's
   * `selection.from`.
   */
  symbols: { items: SymbolItem[] };
  /**
   * Alt+Left or Alt+Right in the text, or the mouse's back or forward button over it: the person
   * asks to go back or forward through the places visited. Sent only to a view that listens (the
   * editor's own Alt+Left, a cursor move by syntax, gives way to it); the view keeps the history.
   */
  history: { direction: "back" | "forward" };
}

/**
 * The lines on screen (not the lines drawn past it): `first` and `last` (1-based, wrapped lines
 * counted once), `top` the pixels of `first` hidden above the editor's top edge. Restore the
 * place with `reveal { line: first, align: "start", top, cursor: false }`. `top` is a few
 * pixels below zero only at the very top, in the editor's padding.
 */
export interface EditorScroll {
  first: number;
  last: number;
  top: number;
}

/** Where `reveal` puts its line: at the top, in the middle, or the least move that shows it. */
export type RevealAlign = "start" | "center" | "nearest";

/**
 * The commands a view sends `ui-code-editor` (`view.command`), with their arguments.
 *
 * Commands that move the view and arrive before the text is drawn wait, then run in the order
 * sent, after the place the document was left at and the `ring` prop: the last one that scrolls
 * decides where the view is. `reveal` always scrolls; `select` unless `scroll: false`; `focus`
 * never does. The same holds for commands sent together while the text is drawn.
 */
export interface CodeEditorCommands {
  /**
   * Scrolls to `line` (and `col`) and puts the cursor there; `ring` outlines `line` to `to` for a
   * few seconds. `align` (default `center`; the older `center: false` means `nearest`): `start`
   * puts the line's top at the editor's top, less `top` pixels (the `scroll` event's), exactly.
   * `cursor: false` scrolls without moving the selection.
   */
  reveal: { line: number; to?: number; col?: number; ring?: boolean; align?: RevealAlign; top?: number; cursor?: boolean; center?: boolean };
  /**
   * Sets the selection; `scroll` (default true) shows it with the least move, `focus` (default
   * false: the SDK sends `focus: false` unless set) focuses the editor, a request honoured as
   * `focus`'s is.
   */
  select: { anchor: LineCol; head?: LineCol; focus?: boolean; scroll?: boolean };
  /**
   * Focuses the editor: honoured only when the focus is already in the view, on nothing, or
   * within about a second of the person's own key or click in the view; otherwise ignored, so a
   * view never takes the person's typing from elsewhere.
   */
  focus: Record<never, never>;
  /** Runs the save (the answer to the `save` event). */
  "save.run": Record<never, never>;
  /**
   * Opens the find bar, filled; `replace` shows the replace field. `query` is literal text: a
   * view's `regexp` is ignored (see {@link FindOptions}).
   */
  "find.open": { query?: string; replace?: boolean; options?: Partial<FindOptions> };
  "find.close": Record<never, never>;
  /** Drops the document from the store, unsaved edits included: confirm first. */
  "doc.close": Record<never, never>;
  /**
   * An edit to the buffer as one undo step (a replace across files): `changes` against the text
   * of `base`, mapped over the edits made since. A `base` that is not the buffer's sends
   * `error { code: "changed" }` and changes nothing; so does a read-only document (`read-only`).
   * `label` is the view's own (a toast's words): the widget does not show it.
   */
  apply: { base: string; changes: TextChange[]; label?: string };
  /**
   * The disk changed (the view's watcher): the widget asks `<source>.changes { path, base }`. Not
   * dirty: the changes go in silently (one `change`). Dirty and no shared line: merged under the
   * person's edits, one undo step, `merged`. A shared line, or `reload: true` on a dirty buffer:
   * nothing is applied, `conflict`. Window mode opens the file again; so does a document that is
   * read-only for a `long-line`, and a clean one whose file now has such a line (`ready` says it).
   */
  rebase: Record<never, never>;
  /** Takes out the last `merged` disk changes again, over what was typed since (one undo step). */
  "merge.undo": Record<never, never>;
  /**
   * After `conflict`: the base becomes the disk's version, the buffer stays (the next save writes
   * it). Refused with `error { code: "long-line" }`, nothing changed, when the disk's file now has
   * a line `.read` cuts: a text that is not whole cannot be the base of the edits.
   */
  "conflict.keepMine": Record<never, never>;
  /**
   * After `conflict`: the buffer becomes the disk's text, one undo step; clean. When the disk's
   * file now has a line `.read` cuts, the file is opened again instead (read-only, no undo step):
   * `ready` with its `readOnlyReason`, then `resolved`.
   */
  "conflict.takeTheirs": Record<never, never>;
  /**
   * Draws an inline proposal (an agent's edit held because the buffer is dirty): `changes`
   * against the text of `base`, mapped over the edits made since; `label` heads it ("Edit by
   * Assistant"). A `base` that is not the buffer's, or an edit made since on its lines, shows it
   * stale. The same `id` again replaces it. Settled by the person: the event `proposal`.
   */
  "proposal.show": { id: string; base: string; changes: TextChange[]; label: string };
  /** Removes a proposal without settling it (no event). */
  "proposal.clear": { id: string };
  /** Asks the extension points again (`.extend`): `slots` (full ids) among `extensions`, else all of them. */
  "extend.refresh": { slots?: string[] };
  /** Formats the document, or with `selection` the selected text (Shift+Alt+F, Ctrl+K Ctrl+F); as the keys do, in an editable text with a `format` slot only. */
  "format.run": { selection?: boolean };
  /** Starts Rename symbol at the cursor (F2): the input over the symbol. */
  "rename.run": Record<never, never>;
  /** Lists the quick fixes and refactorings at the cursor (Ctrl+.); `only` lists one kind. */
  "actions.run": { only?: "quickfix" | "refactor" };
}

export type CodeEditorCommand = keyof CodeEditorCommands;

/** The command names the widget takes; any other is refused with `bad-command`. */
export const CODE_EDITOR_COMMANDS = [
  "reveal",
  "select",
  "focus",
  "save.run",
  "find.open",
  "find.close",
  "doc.close",
  "apply",
  "rebase",
  "merge.undo",
  "conflict.keepMine",
  "conflict.takeTheirs",
  "proposal.show",
  "proposal.clear",
  "extend.refresh",
  "format.run",
  "rename.run",
  "actions.run",
] as const satisfies readonly CodeEditorCommand[];

/**
 * A document of the view's own (its workspace and plugin) that holds unsaved edits, as
 * `unsavedDocuments()` lists it: its `doc` id, the file's `path` when known, and whether it is
 * `loaded` in the shell's document store now (false: its buffer was kept over a reload or a restart
 * and comes back, dirty, when an editor opens the `doc` again). Never the text.
 */
export interface UnsavedDocument {
  doc: string;
  path?: string;
  loaded: boolean;
}

/** The most documents `unsavedDocuments()` lists. */
export const UNSAVED_DOCUMENTS_MAX = 128;
/** `unsavedDocuments()` answers an empty list past this wait (a shell older than the ask never answers). */
export const UNSAVED_DOCUMENTS_WAIT_MS = 3000;

/** The view asks which of its documents hold unsaved edits; answered by a `result` of `id` whose value is `{ docs: UnsavedDocument[] }`. */
export interface UnsavedDocumentsMessage {
  t: "unsaved-docs";
  id: number;
}

/**
 * The view drops its document `doc` and its unsaved edits, loaded or kept over a restart, after
 * the person chose not to save them; answered by a `result` of `id` (refused, `shown`, while an
 * editor shows the document: send that node `doc.close`).
 */
export interface UnsavedForgetMessage {
  t: "unsaved-forget";
  id: number;
  doc: string;
}

/** The longest `doc` id `forgetUnsavedDocument` sends. */
export const UNSAVED_DOC_ID_MAX = 4096;

/** The `docs` of an `unsaved-docs` answer, each checked; anything else is left out. */
export function readUnsavedDocuments(value: unknown): UnsavedDocument[] {
  const docs = typeof value === "object" && value !== null ? (value as { docs?: unknown }).docs : undefined;
  if (!Array.isArray(docs)) return [];
  const out: UnsavedDocument[] = [];
  for (const item of (docs as unknown[]).slice(0, UNSAVED_DOCUMENTS_MAX)) {
    if (typeof item !== "object" || item === null) continue;
    const { doc, path, loaded } = item as Record<string, unknown>;
    if (typeof doc !== "string" || doc === "" || typeof loaded !== "boolean") continue;
    out.push(typeof path === "string" && path !== "" ? { doc, path, loaded } : { doc, loaded });
  }
  return out;
}

/** A change against the text of `base`: offsets in UTF-16 code units; sorted, not overlapping. */
export interface TextChange {
  from: number;
  to: number;
  insert: string;
}

/**
 * Why a document cannot be edited, when there is a reason to tell the person. `long-line`: a line
 * of the file is over what one `<source>.read` carries (1 MiB), so the widget holds only its
 * start (see {@link EditorReadResult}'s `cut`): the text shown is less than the file, and is
 * never saved.
 */
export type EditorReadOnlyReason = "long-line";

/**
 * `<source>.open { path }`. `text` only for a file of at most 512 KiB; else the widget reads it
 * with `<source>.read` in parts. `lines` counts as the editor does: `"a\n"` is two lines.
 * `readOnlyReason`, sent with `readOnly: true`: why the file cannot be edited
 * ({@link EditorReadOnlyReason}); the widget passes it on in `ready`.
 */
export type EditorOpenResult =
  | { binary: true }
  | {
      version: string;
      size: number;
      lines: number;
      eol: string;
      encoding: string;
      mode: EditorMode;
      readOnly?: boolean;
      readOnlyReason?: EditorReadOnlyReason;
      text?: string;
    };

/**
 * `<source>.read { path, version, from, to }` (lines, 1-based, inclusive): at most 1 MiB of text,
 * the lines joined by `\n`, without a final one. `to` may be lower than asked. A `version` that
 * no longer matches fails with the code `changed`. `cut`: the line, among `from` to `to`, that
 * alone passes 1 MiB and of which `text` holds only the start. A document read with a `cut` line
 * is read-only (`ready`'s `readOnlyReason: "long-line"`), whatever `open` said: offsets in its
 * text are not offsets in the file.
 */
export interface EditorReadResult {
  version: string;
  from: number;
  to: number;
  text: string;
  cut?: number;
}

/**
 * `<source>.save { path, base, rev, changes }`: the {@link TextChange}s since `base`. When their
 * JSON is over 1 MiB they come in parts: `{ path, base, rev, part, of, text }`, `text` being
 * that JSON cut in `of` pieces (`part` from 0); only the last part's answer counts.
 * `transform`: what the save chain changed, against the saved text.
 */
export type EditorSaveResult =
  | { version: string; transform?: TextChange[] }
  | { conflict: { version: string } }
  | { error: string | { code?: string; message: string } };

/**
 * `<source>.changes { path, base }`: what turns the text of `base` into the disk's text now (the
 * {@link TextChange}s against `base`), or `reload: true` when the backend cannot say (base
 * unknown, too big); the widget then reads the file again with `.open` and `.read`.
 */
export type EditorChangesResult = { version: string; changes: TextChange[] } | { version: string; reload: true };

/** A match of `.find`: on `line` (1-based), columns `from` to `to` (0-based, UTF-16, `to` excluded). */
export interface EditorFindMatch {
  line: number;
  from: number;
  to: number;
}

/**
 * `<source>.find { path, version, query, options, cursor? }`: window mode's find, over the file on
 * disk (*proposed* shape; wiki: Code editor widget, "The find bar"). One answer is a slice of the
 * scan, at most 500 matches or about 200 ms of it, in file order, each match within one line.
 * `cursor`, the backend's own and opaque, continues the scan; `done` once it reached the end.
 * `scanned`: the lines scanned so far, from line 1 (the bar's progress). A `version` that no
 * longer matches fails with the code `changed`, a query the backend cannot compile with
 * `bad-query`. The widget asks again with `cursor` until `done`, and stops asking when the query
 * changes or the bar closes.
 */
export interface EditorFindResult {
  version: string;
  matches: EditorFindMatch[];
  done: boolean;
  cursor?: string;
  scanned: number;
}
