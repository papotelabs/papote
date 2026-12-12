// The code editor's right-click menu: the shell's edit menu (ui/lib/textMenu.ts), run through
// CodeMirror so its own history, selection and read-only state hold (the WebView's editing
// commands do not reach them). Declared on the view's content by EditorSurface.tsx.

import { redo, redoDepth, selectAll, undo, undoDepth } from "@codemirror/commands";
import type { EditorState, StateCommand } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import type { MenuEntry } from "../ui/lib/contextMenu";
import { copyText, editEntries, readClipboard } from "../ui/lib/textMenu";

/** Where Undo and Redo go when the view's history is another's: the diff's side b, the document's. */
export interface MenuHistory {
  state: () => EditorState | null;
  run: (cmd: StateCommand) => boolean;
}

/** `history`: the document's, when the view keeps none of its own. */
export function editorMenu(view: EditorView, history?: MenuHistory): MenuEntry[] {
  const state = view.state;
  const past = history?.state() ?? state;
  const step = (cmd: StateCommand) => {
    view.focus();
    if (history) history.run(cmd);
    else cmd(view);
  };
  const text = state.selection.ranges.map((r) => state.sliceDoc(r.from, r.to)).join(state.lineBreak);
  const replace = (insert: string, userEvent: string) => {
    view.focus();
    if (view.state.readOnly) return;
    view.dispatch(view.state.replaceSelection(insert), { userEvent, scrollIntoView: true });
  };
  return editEntries(
    {
      readOnly: state.readOnly,
      hasSelection: text !== "",
      secret: false,
      empty: state.doc.length === 0,
      canUndo: undoDepth(past) > 0,
      canRedo: redoDepth(past) > 0,
    },
    {
      undo: () => { step(undo); },
      redo: () => { step(redo); },
      copy: () => { void copyText(text); view.focus(); },
      cut: () => { void copyText(text).then((ok) => { if (ok) replace("", "delete.cut"); }); },
      paste: () => { void readClipboard().then((t) => { if (t !== null) replace(t, "input.paste"); }); },
      selectAll: () => { view.focus(); selectAll(view); },
    },
  );
}
