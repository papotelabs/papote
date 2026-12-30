// The editor's focus ring (theme.ts's `.cm-focused` outline) on read-only text, drawn for a focus
// the keyboard brought (Tab, F7) and not for a click or a drag to select and copy, as
// `:focus-visible` does for the shell's other controls. The browser's own `:focus-visible` cannot
// tell: it matches every focus of editable content, read-only or not. An editable editor keeps its
// ring however it was focused, as a text field does.

import type { Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";

/** Set on the editor (`.cm-editor`) while its read-only text holds a focus no key brought. */
export const QUIET_FOCUS = "data-quiet-focus";

let byKey = false;

/** Notes whether the person's last press was a key (exported for tests). */
export function noteKeyModality(key: boolean): void {
  byKey = key;
}

if (typeof document !== "undefined") {
  // Capture: seen before a handler of the page stops the event. A modifier held for a shortcut
  // (Ctrl+C) is no move of the focus by keyboard, as `:focus-visible` has it.
  document.addEventListener("keydown", (e) => { if (!e.ctrlKey && !e.metaKey && !e.altKey) noteKeyModality(true); }, true);
  document.addEventListener("pointerdown", () => { noteKeyModality(false); }, true);
}

const quiet = EditorView.domEventHandlers({
  focus(_event, view) {
    view.dom.toggleAttribute(QUIET_FOCUS, view.state.readOnly && !byKey);
    return false;
  },
  blur(_event, view) {
    view.dom.removeAttribute(QUIET_FOCUS);
    return false;
  },
});

const look = EditorView.theme({
  [`&.cm-focused[${QUIET_FOCUS}]`]: { outline: "none" },
});

/** The ring's rule, part of the editor's theme. */
export const focusRing: Extension = [quiet, look];
