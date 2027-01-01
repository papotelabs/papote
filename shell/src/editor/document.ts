// One document of the code editor's store (wiki: Code editor widget, "Who owns what"): the
// CodeMirror state (text, undo history, selection), the disk version it started from (`base`),
// the changes made since, and whether it is dirty. It outlives the widget's node: a tab switch
// unmounts the widget, the document stays until the view sends `doc.close`. No DOM here; the
// widget lends its view's dispatch while it is drawn.
//
// Rebase (E3) maps `sinceBase` over the disk's changes and moves `baseDoc` (merge.ts says how);
// inline proposals live in the state's own field (proposals.ts). Window mode (E2) holds a page of a huge file instead of the text, read-only:
// `page` says which lines, and a page replaced is not an edit (no `rev`, never dirty).

import { history } from "@codemirror/commands";
import { Annotation, ChangeSet, Compartment, EditorState, Text, Transaction, type StateCommand, type TransactionSpec } from "@codemirror/state";
import type { CodeEditorEvents, EditorMode, EditorReadOnlyReason, TextChange } from "@papote/plugin";
import { extensionField } from "./extensionField";
import { diffChanges } from "./merge";
import { pageOffsetField, setPageOffset } from "./page";
import { newlyStale, proposalField, proposalsOf } from "./proposals";
import type { Place } from "./reveal";
import { createStore, type SetStoreFunction } from "solid-js/store";

/** Marks a transaction that brings the disk's text in (the save chain's `transform`): not an edit since `base`. */
export const fromDisk = Annotation.define<boolean>();

/** Marks a transaction that puts another page of a huge file in (window mode). */
export const pageLoad = Annotation.define<boolean>();

/** What the widget adds to a document's state while it shows it (language, keys, theme…). */
export const widgetCompartment = new Compartment();

/** Hears every document's text change and base move (unsaved.ts keeps unsaved buffers by it). */
let changeHook: ((doc: EditorDocument) => void) | null = null;

/** Sets (or, with null, drops) what hears every document's text change and base move. */
export function onDocumentChanged(hook: ((doc: EditorDocument) => void) | null): void {
  changeHook = hook;
}

export type DocPhase =
  | { kind: "loading"; progress: number | null }
  | { kind: "ready" }
  | { kind: "failed"; code: string; message: string }
  /** Not text: the view shows the binary state. */
  | { kind: "binary" };

/** The page window mode holds: file lines `from` to `to` of `lines`. */
export interface PageInfo {
  from: number;
  to: number;
  /** The file's lines. */
  lines: number;
  /** A line of the page is over the long-line length: no wrapping, no syntax colours. */
  long: boolean;
}

/** A page as read from the backend. */
export interface PageText {
  text: string;
  from: number;
  to: number;
  long: boolean;
}

/** What the widget draws from: reactive. */
export interface DocInfo {
  phase: DocPhase;
  dirty: boolean;
  saving: boolean;
  /** The backend said the file is read-only (always so in window mode), or its text came with a cut line. */
  readOnly: boolean;
  /**
   * Why, when there is a reason to tell: `long-line`, the buffer holds (or `open` says it would
   * hold) less than the file, a line being cut to its start (session.ts). Offsets in such a text
   * are not the file's: it is never edited, saved or merged, only loaded again. Set by each load.
   */
  readOnlyReason: EditorReadOnlyReason | null;
  /** `window` once `open` said so (or the node asked for it). */
  mode: EditorMode;
  /** The page shown, in window mode. */
  page: PageInfo | null;
}

/** What `open` said of the file. */
export interface DocFile {
  version: string;
  eol: string;
  encoding: string;
}

/** Calls a handler of the placing plugin's backend. */
export type Call = (handler: string, args: Record<string, unknown>) => Promise<unknown>;
/** Sends an event to the view that shows the document. */
export type Emit = (name: string, payload: unknown) => void;

/** A save in flight: the text sent, the edits made since, the rev it saves. */
interface SaveInFlight {
  doc: Text;
  since: ChangeSet;
  rev: number;
}

export class EditorDocument {
  readonly info: DocInfo;
  private readonly setInfo: SetStoreFunction<DocInfo>;
  state: EditorState | null = null;
  file: DocFile | null = null;
  /** Rises by one per transaction that changes the text. */
  rev = 0;
  /** Where the widget was scrolled when it last went away, mapped over later edits. */
  scroll: Place | null = null;
  /** The drawn view's dispatch, while a widget shows the document. */
  dispatcher: ((spec: TransactionSpec) => void) | null = null;
  /** The view to tell, while a widget shows the document. */
  emit: Emit | null = null;
  /** Hear every transaction (a `ui-diff` side that follows the buffer). */
  readonly observers = new Set<(tr: Transaction) => void>();
  /** Hear the base move: loaded, saved, merged or resolved (the extension points ask again). */
  readonly baseObservers = new Set<() => void>();
  /** Rises each time the text is loaded anew (a fresh state, `rev` back to 0). */
  generation = 0;
  /** A save asked while one runs: run once more after it. */
  saveAgain = false;
  /** The node asked for window mode (its `mode` prop when the document was opened). */
  wantWindow = false;
  private baseDoc: Text = Text.empty;
  private sinceBase: ChangeSet = ChangeSet.empty(0);
  private saving: SaveInFlight | null = null;
  /** The last merge of disk changes (`merged`): its inverse, and the edits made since, for `merge.undo`. */
  private lastMerge: { inverse: ChangeSet; after: ChangeSet } | null = null;

  constructor(
    readonly key: string,
    public path: string,
    public source: string,
    public call: Call,
  ) {
    const [info, setInfo] = createStore<DocInfo>({
      phase: { kind: "loading", progress: null },
      dirty: false,
      saving: false,
      readOnly: false,
      readOnlyReason: null,
      mode: "buffer",
      page: null,
    });
    this.info = info;
    this.setInfo = setInfo;
  }

  /**
   * The `ready` event of the loaded document (`lines`: the file's, in window mode too); null
   * before. With `readOnly` and its reason when the load found one for the person to be told.
   */
  readyEvent(): CodeEditorEvents["ready"] | null {
    if (this.info.phase.kind !== "ready" || !this.file || !this.state) return null;
    const lines = this.info.page?.lines ?? this.state.doc.lines;
    const ready = { version: this.file.version, mode: this.info.mode, lines, eol: this.file.eol, encoding: this.file.encoding };
    const reason = this.info.readOnlyReason;
    return reason === null ? ready : { ...ready, readOnly: true, readOnlyReason: reason };
  }

  /**
   * Tells the node showing the document `ready`, then `dirty`, once it is loaded: the view lost
   * any `dirty`/`saved` told while no node showed it (a save that ended after a tab switch), so
   * the state is said again, clean or not, after every `ready`. Nothing before it is loaded.
   */
  announceReady(): void {
    const ready = this.readyEvent();
    if (!ready || !this.emit) return;
    this.emit("ready", ready);
    this.emit("dirty", { dirty: this.info.dirty, rev: this.rev });
  }

  /** The disk version the buffer started from; null until loaded. */
  get base(): string | null {
    return this.file?.version ?? null;
  }

  setPhase(phase: DocPhase): void {
    // Replaced whole: a store path set to an object would merge it into the last phase.
    this.setInfo({ phase });
  }

  /**
   * The text is loaded: a fresh state (no undo history), `base` = `file.version`. `reason`: why it
   * is read-only, which makes it so whatever `readOnly` says; each load says both anew.
   */
  loaded(text: string, file: DocFile, readOnly: boolean, reason: EditorReadOnlyReason | null = null): void {
    this.state = EditorState.create({ doc: text, extensions: [history(), proposalField, extensionField, widgetCompartment.of([])] });
    this.generation += 1;
    this.file = file;
    this.baseDoc = this.state.doc;
    this.sinceBase = ChangeSet.empty(this.baseDoc.length);
    this.saving = null;
    this.lastMerge = null;
    this.rev = 0;
    this.setInfo({ phase: { kind: "ready" }, dirty: false, saving: false, readOnly: readOnly || reason !== null, readOnlyReason: reason, mode: "buffer", page: null });
    this.baseMoved();
  }

  /** Window mode: the first page of a huge file is loaded, read-only; `lines` is the file's. */
  loadedWindow(page: PageText, file: DocFile, lines: number): void {
    this.state = EditorState.create({
      doc: page.text,
      extensions: [pageOffsetField.init(() => page.from - 1), widgetCompartment.of([])],
    });
    this.generation += 1;
    this.file = file;
    this.baseDoc = this.state.doc;
    this.sinceBase = ChangeSet.empty(this.baseDoc.length);
    this.saving = null;
    this.rev = 0;
    this.scroll = null;
    this.setInfo({
      phase: { kind: "ready" },
      dirty: false,
      saving: false,
      readOnly: true,
      readOnlyReason: null,
      mode: "window",
      page: { from: page.from, to: page.to, lines, long: page.long },
    });
  }

  /**
   * Puts another page in, in one transaction that is not an edit. The selection stays on the
   * same file line and column when the new page holds it, else goes to the page's start.
   */
  replacePage(page: PageText): void {
    const state = this.state;
    const old = this.info.page;
    if (!state || !old) return;
    const head = state.selection.main.head;
    const line = state.doc.lineAt(head);
    const at = { line: line.number + old.from - 1, col: head - line.from };
    const text = Text.of(page.text.split("\n"));
    let cursor = 0;
    if (at.line >= page.from && at.line <= page.to) {
      const kept = text.line(at.line - page.from + 1);
      cursor = kept.from + Math.min(at.col, kept.length);
    }
    this.apply({
      changes: { from: 0, to: state.doc.length, insert: text },
      selection: { anchor: cursor },
      effects: setPageOffset.of(page.from - 1),
      annotations: [pageLoad.of(true)],
    });
    this.setInfo("page", { ...old, from: page.from, to: page.to, long: page.long });
  }

  /** Bookkeeping after every transaction, whether a drawn view or {@link apply} made it. */
  track(tr: Transaction): void {
    this.state = tr.state;
    for (const observe of this.observers) observe(tr);
    for (const id of newlyStale(proposalsOf(tr.startState), proposalsOf(tr.state))) this.emit?.("proposal", { id, outcome: "stale" });
    if (!tr.docChanged) return;
    if (tr.annotation(pageLoad) === true) {
      this.baseDoc = tr.state.doc;
      this.sinceBase = ChangeSet.empty(tr.state.doc.length);
      this.scroll = null;
      return;
    }
    if (this.scroll) this.scroll = { ...this.scroll, pos: tr.changes.mapPos(this.scroll.pos) };
    this.rev += 1;
    if (this.lastMerge) this.lastMerge.after = this.lastMerge.after.compose(tr.changes);
    if (tr.annotation(fromDisk) !== true) {
      this.sinceBase = this.sinceBase.compose(tr.changes);
      if (this.saving) this.saving.since = this.saving.since.compose(tr.changes);
    }
    this.checkDirty();
    changeHook?.(this);
  }

  /** Changes the state: through the drawn view when there is one, so it redraws. */
  apply(spec: TransactionSpec): void {
    if (this.dispatcher) this.dispatcher(spec);
    else if (this.state) this.track(this.state.update(spec));
  }

  /** Runs one of CodeMirror's commands (undo, redo) on the document: a `ui-diff` resolving into it. */
  runCommand(cmd: StateCommand): boolean {
    const state = this.state;
    if (!state) return false;
    return cmd({ state, dispatch: (tr) => { if (this.dispatcher) this.dispatcher(tr); else this.track(tr); } });
  }

  /** The edits since `base`, as `.save` takes them: offsets in the base text. */
  changesSinceBase(): TextChange[] {
    return changesOf(this.sinceBase);
  }

  /** Starts a save: what to send, or null when one already runs or nothing is loaded. */
  beginSave(): { base: string; rev: number; changes: TextChange[] } | null {
    if (!this.state || !this.file || this.saving) return null;
    this.saving = { doc: this.state.doc, since: ChangeSet.empty(this.state.doc.length), rev: this.rev };
    this.setInfo("saving", true);
    return { base: this.file.version, rev: this.rev, changes: this.changesSinceBase() };
  }

  /** The save did not happen (failed, conflict): the buffer is as before, still dirty. */
  saveFailed(): void {
    this.saving = null;
    this.setInfo("saving", false);
  }

  /**
   * The save wrote `version`. The saved text is the new base; what was typed meanwhile stays an
   * edit. `transform` (the save chain's changes, against the saved text) is applied as one undo
   * step, mapped over what was typed meanwhile. Answers the rev saved (null with no save running)
   * and whether `transform` did not fit the saved text (then it is left out).
   */
  saved(version: string, transform: readonly TextChange[] = []): { rev: number; badTransform: boolean } | null {
    const saving = this.saving;
    if (!saving || !this.file) return null;
    this.saving = null;
    this.file = { ...this.file, version };
    let disk: ChangeSet | null = null;
    if (transform.length > 0) {
      try {
        disk = ChangeSet.of(transform.map((c) => ({ from: c.from, to: c.to, insert: c.insert })), saving.doc.length);
      } catch {
        disk = null;
      }
    }
    if (disk) {
      this.baseDoc = disk.apply(saving.doc);
      // The disk's changes come first in the base; what was typed meanwhile follows them.
      this.sinceBase = saving.since.map(disk, true);
      this.apply({ changes: disk.map(saving.since), annotations: [fromDisk.of(true)], userEvent: "input.save" });
    } else {
      this.baseDoc = saving.doc;
      this.sinceBase = saving.since;
    }
    this.setInfo("saving", false);
    this.checkDirty();
    this.baseMoved();
    return { rev: saving.rev, badTransform: transform.length > 0 && disk === null };
  }

  /** The text of the base (the disk at `base`), and the edits made since it. */
  get baseText(): Text {
    return this.baseDoc;
  }

  get mine(): ChangeSet {
    return this.sinceBase;
  }

  /** Whether a save is running (a rebase waits for it). */
  get isSaving(): boolean {
    return this.saving !== null;
  }

  /**
   * The disk is now `version`: `disk` (against the base text) goes in under the person's edits,
   * `mine` being those edits mapped over it (merge.ts's plan). `undoable`: one undo step, which
   * `merge.undo` can also take out later (a merge into a dirty buffer); else out of the history
   * (a clean buffer following the disk). Answers the changes applied to the buffer.
   */
  diskChanged(version: string, disk: ChangeSet, onBuffer: ChangeSet, mine: ChangeSet, undoable: boolean): ChangeSet {
    if (!this.state || !this.file) return ChangeSet.empty(0);
    const before = this.state.doc;
    this.baseDoc = disk.apply(this.baseDoc);
    this.sinceBase = mine;
    this.file = { ...this.file, version };
    this.lastMerge = null;
    this.apply({
      changes: onBuffer,
      annotations: [fromDisk.of(true), Transaction.addToHistory.of(undoable)],
      userEvent: undoable ? "input.merge" : "input.disk",
    });
    if (undoable && !onBuffer.empty) this.lastMerge = { inverse: onBuffer.invert(before), after: ChangeSet.empty(this.state.doc.length) };
    this.checkDirty();
    this.baseMoved();
    return onBuffer;
  }

  /**
   * The base becomes `text` at `version`. `theirs`: the buffer becomes it too (one undo step,
   * clean; out of the history for a clean buffer read again). `mine`: the buffer stays, its
   * edits are now whatever differs from `text` (the next save writes them over the disk).
   */
  rebaseOnto(version: string, text: Text, keep: "mine" | "theirs", undoable = true): void {
    if (!this.state || !this.file) return;
    this.file = { ...this.file, version };
    this.lastMerge = null;
    this.baseDoc = text;
    if (keep === "mine") {
      this.sinceBase = diffChanges(text, this.state.doc);
    } else {
      this.sinceBase = ChangeSet.empty(text.length);
      this.apply({
        changes: diffChanges(this.state.doc, text),
        annotations: [fromDisk.of(true), Transaction.addToHistory.of(undoable)],
        userEvent: "input.theirs",
      });
    }
    this.checkDirty();
    this.baseMoved();
  }

  /** Takes the last merge out again, over what was typed since: an edit (the buffer differs from the disk). */
  undoMerge(): boolean {
    const merge = this.lastMerge;
    if (!merge || !this.state) return false;
    this.lastMerge = null;
    this.apply({ changes: merge.inverse.map(merge.after), userEvent: "undo.merge" });
    return true;
  }

  private baseMoved(): void {
    for (const hear of this.baseObservers) hear();
    changeHook?.(this);
  }

  /** Whether the buffer differs from the base text; tells the view when it flips. */
  private checkDirty(): void {
    const dirty = this.state ? !this.state.doc.eq(this.baseDoc) : false;
    if (dirty === this.info.dirty) return;
    this.setInfo("dirty", dirty);
    this.emit?.("dirty", { dirty, rev: this.rev });
  }
}

/** A change set as `{ from, to, insert }`s against its starting text, in order. */
export function changesOf(set: ChangeSet): TextChange[] {
  const out: TextChange[] = [];
  set.iterChanges((from, to, _fromB, _toB, inserted) => {
    out.push({ from, to, insert: inserted.toString() });
  });
  return out;
}
