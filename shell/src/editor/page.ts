// Window mode's page (wiki: Code editor widget, "Huge files: a window"): CodeMirror holds lines
// `from` to `to` of a huge file, and every line number that goes out (the gutter, `scroll`,
// `selection`) or comes in (`reveal`, `select`, `ring`) is the file's, not the page's. The state
// carries the page's offset, so the helpers that convert need only the state. A buffer has none
// (offset 0), and its line numbers are its own.

import { StateEffect, StateField, type EditorState } from "@codemirror/state";

/** Sets the number of file lines above the page (the page's first line less one). */
export const setPageOffset = StateEffect.define<number>();

/** The file lines above the page: 0 in a buffer. */
export const pageOffsetField = StateField.define<number>({
  create: () => 0,
  update(offset, tr) {
    for (const effect of tr.effects) if (effect.is(setPageOffset)) offset = effect.value;
    return offset;
  },
});

/** The file lines above what the state holds: 0 for a buffer. */
export function lineOffset(state: EditorState): number {
  return state.field(pageOffsetField, false) ?? 0;
}

/** The file's line number of the state's line `n` (1-based). */
export function fileLine(state: EditorState, n: number): number {
  return n + lineOffset(state);
}

/** The state's line holding file line `line`, clamped to what the state holds. */
export function stateLine(state: EditorState, line: number): number {
  return Math.min(state.doc.lines, Math.max(1, Math.floor(line) - lineOffset(state)));
}
