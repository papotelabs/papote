// The facts the code editor gives its `menu` place (wiki: Prepared conversations › New places,
// `files.editor-selection`): the main selection's file lines and its link, and, read only when a
// preset is picked or the menu opens, the selected text from the shell's own buffer (unsaved edits
// included). Nothing of it goes to the plugin. Pure: tested without a view.

import type { EditorState } from "@codemirror/state";
import { fileLine } from "./page";

/** The selection's place facts, all but its text (`selection`). */
export interface SelectionLines {
  path: string;
  /** File line numbers, 1-based, `from` ≤ `to`. */
  from: number;
  to: number;
  /** `"16-17"`, or `"16"` for one line. */
  lines: string;
  /** `file:<path>#16-17`. */
  link: string;
}

/**
 * The main selection's lines, or null when it is empty. A selection that ends at the start of a
 * line (lines picked whole, by a drag to the next line or Shift+↓) does not count that line.
 */
export function selectionLines(state: EditorState, path: string): SelectionLines | null {
  const main = state.selection.main;
  if (main.empty) return null;
  const first = state.doc.lineAt(main.from);
  let last = state.doc.lineAt(main.to);
  if (last.number > first.number && main.to === last.from) last = state.doc.line(last.number - 1);
  const from = fileLine(state, first.number);
  const to = fileLine(state, last.number);
  const lines = from === to ? `${from}` : `${from}-${to}`;
  return { path, from, to, lines, link: `file:${path}#${lines}` };
}

/** The main selection's text, as the buffer holds it now. */
export function selectionText(state: EditorState): string {
  const main = state.selection.main;
  return state.sliceDoc(main.from, main.to);
}

/** All the facts of the place, the text included; null when nothing is selected. */
export function selectionFacts(state: EditorState, path: string): Record<string, unknown> | null {
  const lines = selectionLines(state, path);
  return lines === null ? null : { ...lines, selection: selectionText(state) };
}
