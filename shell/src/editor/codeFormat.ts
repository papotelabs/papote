// Format document and Format selection as the drawn editor shows them (wiki: Code editor widget,
// "Extension points"): Shift+Alt+F formats the text, Ctrl+K Ctrl+F (chords.ts) or the menu's "Format
// selection" the selected lines. The `format` slot is asked with how the file is indented; its edits
// go in as one undo step, only when the text is still the one asked about. A short note says when
// there is nothing to format or no formatter answers. Not in a read-only text.

import { indentUnit } from "@codemirror/language";
import { Prec, type Extension } from "@codemirror/state";
import { EditorView, ViewPlugin, keymap } from "@codemirror/view";
import { isolateHistory } from "@codemirror/commands";
import type { FormatOptions } from "@papote/plugin";
import { keyLabel, onMac } from "../plugins/keys";
import type { MenuEntry } from "../ui/lib/contextMenu";
import { chordKeys } from "./chordKeys";
import { note } from "./codeRefactor";
import type { PlaceClient } from "./extensionClient";
import { isLive } from "./liveView";
import { t } from "./strings";

type Emit = (name: string, payload: unknown) => void;

/** What the keys and the menu run: each answers false when the node has no `format` slot or the text is read-only. */
export interface FormatActions {
  offers: () => boolean;
  /** Format the document, or (`selection`) the selected text. */
  run: (view: EditorView, selection: boolean) => boolean;
}

const registry = new WeakMap<EditorView, FormatActions>();

/** The format commands of a drawn editor, or null when it has no extension points. */
export function formatActionsOf(view: EditorView): FormatActions | null {
  return registry.get(view) ?? null;
}

/** The menu's items: Format document, and Format selection while text is selected; none in a read-only text. */
export function formatEntries(view: EditorView, mac = onMac()): MenuEntry[] {
  const actions = formatActionsOf(view);
  if (!actions || view.state.readOnly || !actions.offers()) return [];
  return [
    { id: "editor.format", label: t("menu.formatDocument"), keys: keyLabel("Shift+Alt+F", mac), run: () => { actions.run(view, false); } },
    ...(view.state.selection.main.empty ? [] : [{ id: "editor.format-selection", label: t("menu.formatSelection"), run: () => { actions.run(view, true); } }]),
  ];
}

/** How the file is indented in `view`: its tab size, and spaces unless the indent unit is a tab. */
export function indentationOf(view: EditorView): FormatOptions {
  return { tabSize: view.state.tabSize, insertSpaces: !view.state.facet(indentUnit).startsWith("\t") };
}

/** Format document and Format selection of one drawn editor: `client` asks, `emit` tells the view (`error`). */
export function codeFormat(client: PlaceClient, emit: Emit): Extension {
  const run = (view: EditorView, selection: boolean): boolean => {
    if (view.state.readOnly || !client.slotId("format")) return false;
    const doc = view.state.doc;
    const { from, to, head, empty } = view.state.selection.main;
    if (selection && empty) {
      note(view, head, t("format.noSelection"));
      return true;
    }
    void client.format(selection ? { from, to } : null, indentationOf(view)).then((answer) => {
      if (!answer || !isLive(view) || view.state.doc !== doc) return;
      if (answer.bad) {
        emit("error", { code: "bad-edits", message: t("format.bad") });
        return;
      }
      if (answer.formatters === 0) note(view, head, t("format.none"));
      else if (answer.edits.length === 0) note(view, head, t("format.nothing"));
      else view.dispatch({ changes: answer.edits, userEvent: "input.format", annotations: isolateHistory.of("full") });
    });
    return true;
  };
  const actions: FormatActions = { offers: () => client.slotId("format") !== null, run };
  const register = ViewPlugin.define((view) => {
    registry.set(view, actions);
    return { destroy: () => { registry.delete(view); } };
  });
  return [
    register,
    Prec.high(keymap.of([{ key: "Shift-Alt-f", run: (view) => run(view, false) }])),
    chordKeys([{ key: "Mod+F", run: (view) => run(view, true) }]),
  ];
}
