// Inlay hints as the drawn editor shows them (wiki: Code editor widget, "Extension points"): the
// `inlayHints` slot's small labels drawn inline in the text (a variable's type after its name, a
// parameter's name before an argument), muted and smaller, with the item's padding and tooltip. They
// are extensionField.ts's marks, so they follow the text through edits until a newer answer. The
// editor option `inlayHints` (Files' "Inlay hints") turns them off; holding Ctrl+Alt shows them
// meanwhile. They never change the text, a line's height or the line count.

import { Facet, StateEffect, StateField, type EditorState, type Extension } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";
import { contributionsOf, extensionField } from "./extensionField";
import type { HintMark } from "./extensionItems";

/** Whether the hints are drawn: the editor option `inlayHints`; on when nothing says otherwise. */
export const inlayHintsOn = Facet.define<boolean, boolean>({ combine: (all) => all[all.length - 1] ?? true });

const setPeek = StateEffect.define<boolean>();

/** Ctrl+Alt is held: the hints show even when they are off. */
const peekField = StateField.define<boolean>({
  create: () => false,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setPeek)) return e.value;
    return value;
  },
});

class HintWidget extends WidgetType {
  constructor(private readonly hint: HintMark) {
    super();
  }
  override eq(o: HintWidget): boolean {
    const a = this.hint;
    const b = o.hint;
    return a.label === b.label && a.kind === b.kind && a.paddingLeft === b.paddingLeft && a.paddingRight === b.paddingRight && a.tooltip === b.tooltip;
  }
  override toDOM(): HTMLElement {
    const h = this.hint;
    const el = document.createElement("span");
    el.className = `cm-inlay${h.kind ? ` cm-inlay-${h.kind}` : ""}${h.paddingLeft ? " cm-inlay-pl" : ""}${h.paddingRight ? " cm-inlay-pr" : ""}`;
    el.textContent = h.label;
    // The label is not the file's text: a screen reader reads the code, not the hints.
    el.setAttribute("aria-hidden", "true");
    if (h.tooltip) el.title = h.tooltip;
    return el;
  }
  override ignoreEvent(): boolean {
    return false;
  }
}

/** The hints of every contributor in the state, as widgets in text order (a hint past the text is left out). */
export function hintDecorations(state: EditorState): DecorationSet {
  const length = state.doc.length;
  const marks = contributionsOf(state).flatMap((m) => m.hints.filter((h) => h.pos <= length));
  return Decoration.set(
    marks.map((h) => Decoration.widget({ widget: new HintWidget(h), side: h.kind === "parameter" ? -1 : 1 }).range(h.pos)),
    true,
  );
}

const hints = EditorView.decorations.compute([extensionField, inlayHintsOn, peekField], (state) => (state.facet(inlayHintsOn) || state.field(peekField) ? hintDecorations(state) : Decoration.none));

/** Ctrl+Alt down shows the hints, up (or the editor losing focus) hides them again. */
const peek = EditorView.domEventHandlers({
  keydown(e, view) {
    if (e.ctrlKey && e.altKey && !view.state.field(peekField)) view.dispatch({ effects: setPeek.of(true) });
    return false;
  },
  keyup(e, view) {
    if (!(e.ctrlKey && e.altKey) && view.state.field(peekField)) view.dispatch({ effects: setPeek.of(false) });
    return false;
  },
  blur(_e, view) {
    if (view.state.field(peekField)) view.dispatch({ effects: setPeek.of(false) });
    return false;
  },
});

/** The inlay hints of one drawn editor. */
export function codeHints(): Extension {
  return [peekField, hints, peek, hintsLook];
}

/** The look of a hint: muted, smaller than the code, on a faint chip. */
const hintsLook = EditorView.theme({
  ".cm-inlay": {
    color: "var(--muted)", backgroundColor: "color-mix(in srgb, var(--surface-2) 70%, transparent)", fontSize: "0.85em",
    borderRadius: "var(--radius-sm)", paddingInline: "0.25em", userSelect: "none", cursor: "default",
  },
  ".cm-inlay-pl": { marginInlineStart: "0.3em" },
  ".cm-inlay-pr": { marginInlineEnd: "0.3em" },
});
