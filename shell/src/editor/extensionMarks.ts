// The extension points' marks drawn in the text (wiki: Code editor widget, "Extension points";
// mockup files/editor-extensions.html's `.squig`, `.diag`, `.codelens`): diagnostics underlined,
// stacked when several plugins mark one word, with the worst one's message at the end of its line;
// lens lines above their line, a button for each item with a link to follow.

import type { EditorState, Range } from "@codemirror/state";
import { Decoration, EditorView, WidgetType, type DecorationSet } from "@codemirror/view";
import type { DiagnosticSeverity } from "@papote/plugin";
import { actionElement } from "./extensionActions";
import { byLine, contributionsOf, extensionField } from "./extensionField";
import type { LensMark } from "./extensionItems";
import { t } from "./strings";

/** The note at a line's end: the worst diagnostic's first line, and how many more. */
class NoteWidget extends WidgetType {
  constructor(readonly severity: DiagnosticSeverity, readonly text: string, readonly more: number) {
    super();
  }
  override eq(o: NoteWidget): boolean {
    return o.severity === this.severity && o.text === this.text && o.more === this.more;
  }
  toDOM(): HTMLElement {
    const el = document.createElement("span");
    el.className = `cm-ext-note cm-ext-${this.severity}`;
    const first = this.text.split("\n", 1)[0] ?? "";
    el.textContent = this.more > 0 ? t("ext.noteMore", { message: first, more: this.more }) : first;
    return el;
  }
}

/** A line of lens actions above its line, each plugin's items followed by its name. */
class LensWidget extends WidgetType {
  constructor(readonly lenses: readonly { plugin: string; mark: LensMark }[]) {
    super();
  }
  override eq(o: LensWidget): boolean {
    return JSON.stringify(o.lenses) === JSON.stringify(this.lenses);
  }
  toDOM(): HTMLElement {
    const box = document.createElement("div");
    box.className = "cm-ext-lens";
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", t("ext.lens"));
    for (const { plugin, mark } of this.lenses) {
      for (const item of mark.items) {
        const el = box.appendChild(actionElement(item.action, "cm-ext-lens-item"));
        el.textContent = item.title;
        el.dataset.plugin = plugin;
      }
      const who = box.appendChild(document.createElement("span"));
      who.className = "cm-ext-who";
      who.textContent = plugin;
    }
    return box;
  }
  override ignoreEvent(): boolean {
    return true;
  }
}

function decorate(state: EditorState): DecorationSet {
  const marks = contributionsOf(state);
  if (!marks.length) return Decoration.none;
  const ranges: Range<Decoration>[] = [];
  const lenses = new Map<number, { plugin: string; mark: LensMark }[]>();
  for (const m of marks) {
    for (const d of m.diagnostics) {
      if (d.to > d.from) ranges.push(Decoration.mark({ class: `cm-ext-diag cm-ext-${d.severity}`, attributes: { "data-plugin": m.by.plugin } }).range(d.from, d.to));
    }
    for (const l of m.lens) lenses.set(l.pos, [...(lenses.get(l.pos) ?? []), { plugin: m.by.plugin, mark: l }]);
  }
  for (const n of byLine(marks, state.doc).values()) ranges.push(Decoration.widget({ widget: new NoteWidget(n.severity, n.message, n.count - 1), side: 1 }).range(n.end));
  for (const [pos, list] of lenses) ranges.push(Decoration.widget({ widget: new LensWidget(list), block: true, side: -1 }).range(pos));
  return Decoration.set(ranges, true);
}

/** The marks of the document's extension field, drawn. */
export const extensionMarks = EditorView.decorations.compute([extensionField], decorate);
