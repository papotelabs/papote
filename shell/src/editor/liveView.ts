// Whether a CodeMirror view is still drawn. A view is destroyed when its widget goes (a tab
// switch), but work it started can still answer later: the ring's timer, a definition the backend
// finds after seconds, a page of a huge file read from disk. CodeMirror lets a destroyed view take
// a transaction (`update` only stores its state), and the editor's dispatcher would then hand
// the document a state built from the dead view's last one, typing made since lost. Each late
// callback asks `isLive` first, and the dispatcher drops what a retired view sends.

import type { EditorView } from "@codemirror/view";

const retired = new WeakSet<EditorView>();

/** Whether `view` has not been retired (destroyed by its widget). */
export function isLive(view: EditorView): boolean {
  return !retired.has(view);
}

/** Marks `view` retired without destroying it (a merge view destroys its two views itself). */
export function markRetired(view: EditorView): void {
  retired.add(view);
}

/** Destroys `view` and marks it retired, so nothing that answers late acts on it. */
export function retireView(view: EditorView): void {
  markRetired(view);
  view.destroy();
}
