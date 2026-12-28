// Folding as the drawn editor shows it (wiki: Code editor widget, "Extension points"): a fold
// gutter, Ctrl+Shift+[ and ] (fold and unfold at the cursor), Ctrl+K Ctrl+0 and Ctrl+K Ctrl+J (fold
// all, unfold all: chords.ts). The ranges come from the `folding` slot's contributors (extensionField.ts's
// marks, mapped through edits); the language's own syntax folding stays as CodeMirror's fallback, so
// a file nobody answers for still folds where its grammar says. Which lines are folded is in the
// document's state, so it outlives the view and a re-show. A document's editor only (`panels`): a diff
// side's two texts must keep their lines level.

import { foldAll, foldCode, foldGutter, foldService, unfoldAll, unfoldCode } from "@codemirror/language";
import { Prec, type EditorState, type Extension } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { chordKeys } from "./chordKeys";
import { contributionsOf, extensionField, type ExtensionState } from "./extensionField";
import { t } from "./strings";

/** Each contributor's foldable lines of a state: the start of a line → the end of its range, the best contributor's first. */
const indexes = new WeakMap<ExtensionState, Map<number, number>>();

function foldIndex(state: EditorState): Map<number, number> | null {
  const value = state.field(extensionField, false);
  if (!value || value.byKey.size === 0) return null;
  const known = indexes.get(value);
  if (known) return known;
  const index = new Map<number, number>();
  for (const m of contributionsOf(state)) {
    for (const f of m.folds) {
      if (f.from > state.doc.length) continue;
      const start = state.doc.lineAt(f.from).from;
      if (!index.has(start)) index.set(start, Math.min(f.to, state.doc.length));
    }
  }
  indexes.set(value, index);
  return index;
}

/** The range folded from the line `lineStart`..`lineEnd`: what a contributor said, else none (the syntax's answers come after). */
export function contributedFold(state: EditorState, lineStart: number, lineEnd: number): { from: number; to: number } | null {
  const to = foldIndex(state)?.get(lineStart);
  return to !== undefined && to > lineEnd ? { from: lineEnd, to } : null;
}

function markerDOM(open: boolean): HTMLElement {
  const el = document.createElement("span");
  el.className = `cm-fold-marker${open ? " cm-fold-open" : ""}`;
  el.textContent = open ? "⌄" : "›";
  el.title = open ? t("fold.fold") : t("fold.unfold");
  return el;
}

/** The fold gutter, the keys and the chords; with `panels` false (a diff side) nothing. */
export function codeFolding(panels: boolean): Extension {
  if (!panels) return [];
  return [
    foldService.of(contributedFold),
    // After the line numbers: a gutter of the default precedence comes before a low one.
    Prec.low(foldGutter({ markerDOM, foldingChanged: (u) => u.docChanged || u.state.field(extensionField, false) !== u.startState.field(extensionField, false) })),
    Prec.high(keymap.of([
      { key: "Ctrl-Shift-[", mac: "Cmd-Alt-[", run: foldCode },
      { key: "Ctrl-Shift-]", mac: "Cmd-Alt-]", run: unfoldCode },
    ])),
    chordKeys([
      { key: "Mod+0", run: foldAll },
      { key: "Mod+J", run: unfoldAll },
    ]),
    foldLook,
  ];
}

/** The look of the fold gutter and the placeholder of a folded range. */
const foldLook = EditorView.theme({
  ".cm-foldGutter .cm-gutterElement": { display: "flex", alignItems: "center", justifyContent: "center", paddingInline: "2px", cursor: "pointer" },
  ".cm-fold-marker": { color: "var(--muted)", fontSize: "0.85rem", lineHeight: "1", opacity: "0.35" },
  ".cm-fold-marker:not(.cm-fold-open), .cm-foldGutter:hover .cm-fold-marker": { opacity: "1" },
  ".cm-fold-marker:hover": { color: "var(--text)" },
  ".cm-foldPlaceholder": {
    backgroundColor: "var(--surface-2)", color: "var(--muted)", border: "1px solid var(--border)", borderRadius: "var(--radius-sm)",
    paddingInline: "0.35em", margin: "0 0.2em", cursor: "pointer",
  },
});
