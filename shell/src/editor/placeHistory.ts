// Back and Forward through the places visited, as the editor gives them to its view (wiki: Code
// editor widget, "Extension points"): Alt+Left and Alt+Right (CodeMirror's own syntax-aware cursor
// moves on those keys give way) and the mouse's back and forward buttons, over the text, send the
// `history` event. Only a view that listens gets them: for any other, the keys keep CodeMirror's
// meaning and the buttons the window's.

import { Prec, type Extension } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";

type Emit = (name: string, payload: unknown) => void;

/** The mouse's back and forward buttons, by `MouseEvent.button`. */
const BUTTONS = { 3: "back", 4: "forward" } as const;

/** The keys and buttons that go back and forward, while `listens("history")`; `emit` tells the view. */
export function placeHistory(listens: (name: string) => boolean, emit: Emit): Extension {
  const go = (direction: "back" | "forward") => (): boolean => {
    if (!listens("history")) return false;
    emit("history", { direction });
    return true;
  };
  const button = (e: MouseEvent): "back" | "forward" | null => (e.button === 3 || e.button === 4 ? BUTTONS[e.button] : null);
  return [
    Prec.highest(keymap.of([
      { key: "Alt-ArrowLeft", run: go("back") },
      { key: "Alt-ArrowRight", run: go("forward") },
    ])),
    EditorView.domEventHandlers({
      // The window's own navigation fires on the press or the release, by engine: both are held back.
      mousedown: (e) => {
        if (button(e) === null || !listens("history")) return false;
        e.preventDefault();
        return true;
      },
      mouseup: (e) => {
        const direction = button(e);
        if (direction === null || !listens("history")) return false;
        e.preventDefault();
        emit("history", { direction });
        return true;
      },
    }),
  ];
}
