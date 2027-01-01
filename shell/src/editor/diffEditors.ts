// The CodeMirror side of `ui-diff` (wiki: Diff widget), on
// `@codemirror/merge`: `split` is its `MergeView` (a beside b, unchanged lines aligned), `inline`
// its `unifiedMergeView` on b's text with a's lines shown above each change. Both answer the same
// controller: the hunks, moving to one, and settling one (`Use a` puts a's lines in b, `Use b`
// takes b's into a's copy, so either way the hunk goes). Side a is a copy; side b, in `resolve`,
// is the live buffer: what the person types there goes to the document (one history: Ctrl Z in
// the diff undoes the document), and what changes in the document comes back here. A side that is
// a document in `view` mode follows it too. No Solid here: DiffView.tsx owns the lifetime.

import { defaultKeymap, redo, undo } from "@codemirror/commands";
import { Chunk, getChunks, getOriginalDoc, MergeView, originalDocChangeEffect, unifiedMergeView } from "@codemirror/merge";
import { Annotation, ChangeSet, EditorState, Transaction, type ChangeSpec, type Extension, type StateCommand, type Text } from "@codemirror/state";
import { EditorView, keymap, lineNumbers, type KeyBinding } from "@codemirror/view";
import type { EditorDocument } from "./document";
import type { DiffWhitespace } from "@papote/plugin";
import { codeSurface, navigationEntries, type IdeLayer } from "./codeSurface";
import { chunkEdits, hunkAt, type DiffSideName } from "./diffChunks";
import { addCollapse } from "./diffCollapse";
import { levelSides } from "./diffLevel";
import { diffTheme } from "./diffLook";
import { diffMarks, hunkLines, type DiffMark } from "./diffMap";
import { DIFF_CONFIG, whitespaceOverride } from "./diffWhitespace";
import { editorMenu } from "./editMenu";
import { contextMenu, SEPARATOR, type MenuFacts } from "../ui/lib/contextMenu";
import type { AskedLines } from "./askAbout";
import { askEntries, diffUseEntries, menuPos } from "./editorMenus";
import { contributionsOf, dropMarks, setMarks } from "./extensionField";
import { markRetired } from "./liveView";

/** Marks a transaction that copies the document's change into the diff (not to be sent back). */
const mirrored = Annotation.define<boolean>();

export type { DiffSideName };

export interface DiffSetup {
  host: HTMLElement;
  layout: "split" | "inline";
  a: Text;
  b: Text;
  /** The live documents of each side, when it is one (`b` editable only in `resolve`). */
  aDoc: EditorDocument | null;
  bDoc: EditorDocument | null;
  resolve: boolean;
  /** The language, the same for both sides. */
  language: Extension;
  /**
   * The IDE layer (the code surface's hover, navigation, marks) of the sides that have one: the
   * side showing the working-tree file. A side left out shows its language only. When `b` is
   * a followed document, its marks are copied from the document's as they change.
   */
  ide?: Partial<Record<DiffSideName, IdeLayer>>;
  /** A side's view was made (a place to attach what asks the extension points for it). */
  onView?: (side: DiffSideName, view: EditorView) => void;
  /** Which lines count as equal; `all` (or none): every difference counts. */
  whitespace?: DiffWhitespace;
  /** Long lines wrap (the default); false: each side scrolls sideways. */
  wrap?: boolean;
  /** Keys of the diff itself (next and previous change), in both editors. */
  keys: KeyBinding[];
  /** The labels, for the editors' accessible names. */
  labels: { a: string; b: string };
  /** Something changed the hunks (an edit, a hunk settled). */
  onChange: () => void;
  /** A followed document went out of step (reloaded under the diff): draw it again. */
  onDesync: () => void;
  /** In `resolve`: settles hunk `index` as Use a / Use b do (the right-click menu's items). */
  onUse: (index: number, side: DiffSideName) => void;
  /** The file's path, and what "Ask about these lines" does on a selection of b; null: not offered (b is not the working tree). */
  path: string;
  ask: ((lines: AskedLines) => void) | null;
}

export interface DiffEditors {
  /** The hunks now, in b's order. */
  chunks(): readonly Chunk[];
  /**
   * Puts the cursor on hunk `index` and scrolls it into view; `focus` then focuses the side that
   * holds it (the person's keys and buttons focus it, a view's command only as the focus rule allows).
   */
  show(index: number, focus: (side: EditorView) => void): void;
  /** The change map's marks: one per hunk, by their place in b's text. */
  marks(): DiffMark[];
  /** Settles hunk `index`: false when there is none. */
  use(index: number, side: DiffSideName): boolean;
  /** Settles every hunk with one side's lines. */
  useAll(side: DiffSideName): void;
  /** The hunk the cursor of b is in; -1 when it is in none. */
  cursorHunk(): number;
  /** Side a's text now: its copy, with the hunks settled by Use b. */
  aText(): Text;
  destroy(): void;
}

function editorExtensions(s: DiffSetup, side: DiffSideName, editable: boolean, doc: EditorDocument | null): Extension[] {
  const label = side === "a" ? s.labels.a : s.labels.b;
  const out: Extension[] = [
    // A side with no text has no line, not an empty line 1 (a new file's "Nothing"): no number, no mark (diffLook.ts).
    lineNumbers({ formatNumber: (n, state) => (state.doc.length === 0 ? "" : String(n)) }),
    EditorView.editorAttributes.of((view) => (view.state.doc.length === 0 ? { "data-diff-empty": "" } : null)),
    codeSurface({ language: s.language, ide: s.ide?.[side] ?? null }),
    diffTheme,
    s.wrap === false ? [] : EditorView.lineWrapping,
    keymap.of(s.keys),
    // Each side's text is its scroll region's tab stop (a read-only side stays contenteditable, so
    // Tab reaches it); the tabindex says so to checkers that count no contenteditable as focusable.
    EditorView.contentAttributes.of({ "aria-label": label, tabindex: "0" }),
    EditorState.readOnly.of(!editable),
    EditorView.updateListener.of((u) => {
      if (u.docChanged || u.selectionSet || u.transactions.some((tr) => tr.effects.length > 0)) s.onChange();
      if (!editable || !doc) return;
      for (const tr of u.transactions) {
        if (tr.docChanged && tr.annotation(mirrored) !== true) forward(doc, tr);
      }
    }),
  ];
  if (editable && doc) {
    const run = (cmd: typeof undo) => () => doc.runCommand(cmd);
    out.push(keymap.of([{ key: "Mod-z", run: run(undo) }, { key: "Mod-y", run: run(redo) }, { key: "Mod-Shift-z", run: run(redo) }, ...defaultKeymap]));
  }
  return out;
}

/** The marks effects of a document's transaction (what its extension client set or dropped). */
const marksEffectsOf = (tr: Transaction) => tr.effects.filter((e) => e.is(setMarks) || e.is(dropMarks));

/** The documents this module is forwarding to: their own change must not come back. */
const forwarding = new WeakSet<EditorDocument>();

/** An edit typed in the diff's b goes to the document, as one of its transactions. */
function forward(doc: EditorDocument, tr: Transaction): void {
  forwarding.add(doc);
  try {
    doc.apply({ changes: tr.changes, userEvent: tr.annotation(Transaction.userEvent) ?? "input.diff" });
  } finally {
    forwarding.delete(doc);
  }
}

export function createDiffEditors(s: DiffSetup): DiffEditors {
  const override = whitespaceOverride(s.whitespace);
  const diffConfig = override ? { ...DIFF_CONFIG, override } : DIFF_CONFIG;
  const bEditable = s.resolve && s.bDoc !== null;
  let a: EditorView | null = null;
  let b: EditorView;
  let merge: MergeView | null = null;
  if (s.layout === "split") {
    merge = new MergeView({
      parent: s.host,
      a: { doc: s.a, extensions: editorExtensions(s, "a", false, null) },
      b: { doc: s.b, extensions: editorExtensions(s, "b", bEditable, s.bDoc) },
      gutter: true,
      highlightChanges: true,
      diffConfig,
    });
    a = merge.a;
    b = merge.b;
    // The same text width on both sides (equal lines wrap alike, the fold bars are as high), and
    // the sides levelled again whenever a height changes.
    levelSides(merge);
  } else {
    b = new EditorView({
      parent: s.host,
      doc: s.b,
      extensions: [
        editorExtensions(s, "b", bEditable, s.bDoc),
        unifiedMergeView({ original: s.a, mergeControls: false, gutter: true, highlightChanges: true, diffConfig }),
        // Side a with no text: the library draws its one empty line as removed above b's lines (diffLook.ts hides it).
        EditorView.editorAttributes.of((view) => (getOriginalDoc(view.state).length === 0 ? { "data-diff-a-empty": "" } : null)),
      ],
    });
  }
  // Unchanged runs fold, with buttons to reveal them; `resolve` needs the whole file.
  if (!s.resolve) addCollapse(a, b);

  const aText = (): Text => (a ? a.state.doc : getOriginalDoc(b.state));
  const chunks = (): readonly Chunk[] => getChunks(b.state)?.chunks ?? [];

  // The edit menu on each side; Undo and Redo of side b, the live buffer, are the document's.
  // In `resolve`, Use a | Use b on the change under the pointer.
  const bDoc = bEditable ? s.bDoc : null;
  const useItems = (view: EditorView, side: DiffSideName, facts: MenuFacts) =>
    s.resolve ? diffUseEntries(hunkAt(chunks(), menuPos(view, facts), side), s.labels, s.onUse) : [];
  if (a) {
    const side = a;
    contextMenu(side.contentDOM, (facts) => [...(s.ide?.a ? navigationEntries(side, facts) : []), ...editorMenu(side), SEPARATOR, ...useItems(side, "a", facts)]);
  }
  const bHistory = bDoc ? { state: () => bDoc.state, run: (cmd: StateCommand) => bDoc.runCommand(cmd) } : undefined;
  contextMenu(b.contentDOM, (facts) => [...(s.ide?.b ? navigationEntries(b, facts) : []), ...editorMenu(b, bHistory), SEPARATOR, ...useItems(b, "b", facts), ...askEntries(b, s.path, s.ask)]);
  if (a) s.onView?.("a", a);
  s.onView?.("b", b);

  /** Changes a's copy (never a document). */
  const changeA = (specs: ChangeSpec[]) => {
    if (a) a.dispatch({ changes: specs, userEvent: "diff.use" });
    else b.dispatch({ effects: originalDocChangeEffect(b.state, ChangeSet.of(specs, aText().length)) });
  };
  const settle = (list: readonly Chunk[], side: DiffSideName) => {
    if (list.length === 0) return;
    if (side === "a") b.dispatch({ changes: chunkEdits(list, aText(), b.state.doc, true), userEvent: "input.diff" });
    else changeA(chunkEdits(list, b.state.doc, aText(), false));
  };

  // Documents followed: their changes come into the diff (b's, a's copy in `view` mode).
  const stops: (() => void)[] = [];
  const follow = (doc: EditorDocument, side: DiffSideName) => {
    const target = () => (side === "b" ? b.state.doc : aText());
    // The document's contributor marks, copied into b's view (the document's client asks, b shows).
    const marks = side === "b" && s.ide?.b ? marksEffectsOf : () => [];
    const observe = (tr: Transaction) => {
      const effects = marks(tr);
      if (!tr.docChanged || forwarding.has(doc)) {
        if (effects.length > 0 && !tr.docChanged) b.dispatch({ effects });
        return;
      }
      if (tr.startState.doc.length !== target().length) {
        s.onDesync();
        return;
      }
      if (side === "b") b.dispatch({ changes: tr.changes, effects, annotations: mirrored.of(true) });
      else if (a) a.dispatch({ changes: tr.changes, annotations: mirrored.of(true) });
      else b.dispatch({ effects: originalDocChangeEffect(b.state, tr.changes) });
    };
    doc.observers.add(observe);
    stops.push(() => { doc.observers.delete(observe); });
  };
  if (s.bDoc) follow(s.bDoc, "b");
  // The marks the document already holds.
  if (s.bDoc?.state && s.ide?.b) {
    const held = contributionsOf(s.bDoc.state).map((m) => setMarks.of(m));
    if (held.length > 0) b.dispatch({ effects: held });
  }
  if (s.aDoc && !s.resolve) follow(s.aDoc, "a");

  return {
    chunks,
    marks: () => diffMarks(hunkLines(chunks(), aText(), b.state.doc), b.state.doc.lines),
    show(index, focus) {
      const c = chunks()[index];
      if (!c) return;
      const target = c.fromB === c.endB && a ? a : b;
      const pos = target === b ? c.fromB : c.fromA;
      // A removal is shown on side a, which holds its lines; b's cursor goes to the same hunk, since
      // the hunk at hand is read from it (cursorHunk).
      if (target !== b) b.dispatch({ selection: { anchor: Math.min(c.fromB, b.state.doc.length) } });
      target.dispatch({ selection: { anchor: Math.min(pos, target.state.doc.length) }, effects: EditorView.scrollIntoView(Math.min(pos, target.state.doc.length), { y: "center" }) });
      focus(target);
    },
    use(index, side) {
      const c = chunks()[index];
      if (!c) return false;
      settle([c], side);
      return true;
    },
    useAll(side) {
      settle(chunks(), side);
    },
    cursorHunk() {
      return hunkAt(chunks(), b.state.selection.main.head);
    },
    aText,
    destroy() {
      for (const stop of stops) stop();
      // Late answers of the extension points find the views retired.
      if (a) markRetired(a);
      markRetired(b);
      if (merge) merge.destroy();
      else b.destroy();
    },
  };
}
