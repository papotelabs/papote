// The symbols of the file as the drawn editor shows them (wiki: Code editor widget, "Extension
// points"): the other uses of the symbol under the cursor (the `highlights` slot, asked when the
// cursor rests; here), a strip of breadcrumbs above the text (symbolCrumbs.ts), Go to symbol in
// file on Ctrl+Shift+O (symbolPicker.ts), and the `symbols` event the view's Outline reads (here).
// The symbols themselves (the `symbols` slot, pushed) are extensionField.ts's, in the document's
// state; symbolsModel.ts reads them. The strip, the list and the event are for a document's editor
// (`panels`): a diff side's two texts must keep their lines level, so it draws only the highlights.

import { Prec, StateEffect, StateField, type Extension } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, keymap, type DecorationSet, type PluginValue, type ViewUpdate } from "@codemirror/view";
import type { PlaceClient } from "./extensionClient";
import { extensionField, symbolsOf } from "./extensionField";
import type { HighlightMark } from "./extensionItems";
import { isLive } from "./liveView";
import { breadcrumbs } from "./symbolCrumbs";
import { openSymbolPicker, pickField } from "./symbolPicker";
import { itemsOf } from "./symbolsModel";

export { jumpToSymbol } from "./symbolParts";

type Emit = (name: string, payload: unknown) => void;

/** Pause after the cursor rests before the occurrences are asked, in milliseconds. */
export const HIGHLIGHT_MS = 250;
/** Pause after the symbols changed before the `symbols` event is sent, in milliseconds. */
export const SYMBOLS_EVENT_MS = 150;

/* ---------- Other uses of the symbol under the cursor ---------- */

const setHighlights = StateEffect.define<readonly HighlightMark[]>();

const looks = {
  text: Decoration.mark({ class: "cm-sym-use cm-sym-use-text" }),
  read: Decoration.mark({ class: "cm-sym-use cm-sym-use-read" }),
  write: Decoration.mark({ class: "cm-sym-use cm-sym-use-write" }),
};

/** The occurrences drawn: cleared by any edit, replaced by each answer. */
export const highlightField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, tr) {
    let next = tr.docChanged ? Decoration.none : value;
    for (const e of tr.effects) {
      if (!e.is(setHighlights)) continue;
      const length = tr.state.doc.length;
      next = Decoration.set(e.value.flatMap((m) => (m.from < m.to && m.to <= length ? [looks[m.kind].range(m.from, m.to)] : [])), true);
    }
    return next;
  },
  provide: (f) => EditorView.decorations.from(f),
});

/** Asks `highlights` when the cursor rests on a word, and draws the other occurrences. */
class HighlightAsker implements PluginValue {
  private seq = 0;
  private timer: ReturnType<typeof setTimeout> | null = null;

  constructor(private readonly view: EditorView, private readonly client: PlaceClient) {}

  private cancel(): void {
    this.seq++;
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = null;
  }

  private clear(): void {
    if (isLive(this.view) && this.view.state.field(highlightField).size > 0) this.view.dispatch({ effects: setHighlights.of([]) });
  }

  private ask(): void {
    const view = this.view;
    if (!isLive(view) || !this.client.slotId("highlights")) return;
    const { head, empty } = view.state.selection.main;
    if (!empty || !view.state.wordAt(head)) {
      this.clear();
      return;
    }
    const mine = ++this.seq;
    const doc = view.state.doc;
    void this.client.highlights(head).then((marks) => {
      if (marks === null || mine !== this.seq || !isLive(view) || view.state.doc !== doc || view.state.selection.main.head !== head) return;
      // The occurrence the cursor is in is the symbol itself: "other" uses only.
      const others = marks.filter((m) => !(m.from <= head && head <= m.to));
      if (others.length || view.state.field(highlightField).size > 0) view.dispatch({ effects: setHighlights.of(others) });
    });
  }

  update(u: ViewUpdate): void {
    if (!(u.docChanged || u.selectionSet)) return;
    this.cancel();
    this.timer = setTimeout(() => { this.timer = null; this.ask(); }, HIGHLIGHT_MS);
  }

  destroy(): void {
    this.cancel();
  }
}

/* ---------- The symbols event ---------- */

/** Tells the view the file's symbols whenever they change (nested, with lines and columns). */
class SymbolsEmitter implements PluginValue {
  private last: string | null = null;
  private timer: ReturnType<typeof setTimeout> | null = null;

  constructor(private readonly view: EditorView, private readonly emit: Emit) {
    this.schedule(0);
  }

  private schedule(ms: number): void {
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = setTimeout(() => { this.timer = null; this.send(); }, ms);
  }

  private send(): void {
    if (!isLive(this.view)) return;
    const items = itemsOf(this.view.state, symbolsOf(this.view.state));
    const text = JSON.stringify(items);
    if (text === this.last) return;
    this.last = text;
    this.emit("symbols", { items });
  }

  update(u: ViewUpdate): void {
    if (u.docChanged || u.state.field(extensionField, false) !== u.startState.field(extensionField, false)) this.schedule(SYMBOLS_EVENT_MS);
  }

  destroy(): void {
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = null;
  }
}

/* ---------- The extension ---------- */

/**
 * The symbols of one drawn editor: the occurrences always; with `panels` (a document's editor), the
 * breadcrumbs, Go to symbol in file and the `symbols` event too.
 */
export function codeSymbols(client: PlaceClient, emit: Emit, panels: boolean): Extension {
  return [
    highlightField,
    ViewPlugin.define((view) => new HighlightAsker(view, client)),
    panels
      ? [
          pickField,
          breadcrumbs(client.path),
          ViewPlugin.define((view) => new SymbolsEmitter(view, emit)),
          Prec.high(keymap.of([{ key: "Mod-Shift-o", run: (view) => client.slotId("symbols") !== null && openSymbolPicker(view, client.path) }])),
        ]
      : [],
    symbolsLook,
  ];
}

/** The look of the occurrences, the strip and the list (the cards are extensionLook's). */
const symbolsLook = EditorView.theme({
  ".cm-sym-use": { borderRadius: "2px" },
  ".cm-sym-use-text": { backgroundColor: "var(--surface-2)" },
  ".cm-sym-use-read": { backgroundColor: "var(--accent-soft)" },
  ".cm-sym-use-write": { backgroundColor: "var(--pending-bg)", borderBottom: "2px solid var(--pending-text)" },
  ".cm-sym-preview": { backgroundColor: "var(--accent-soft)" },
  ".cm-sym-badge": {
    display: "inline-grid", placeItems: "center", flex: "none", minInlineSize: "1.1rem", blockSize: "1.1rem", borderRadius: "3px",
    fontFamily: "var(--font-mono)", fontSize: "0.65rem", fontWeight: "700", lineHeight: "1", backgroundColor: "var(--surface-2)",
  },
  ".cm-sym-call": { color: "var(--accent-text)" },
  ".cm-sym-type": { color: "var(--plug)" },
  ".cm-sym-value": { color: "var(--muted)" },
  ".cm-sym-scope": { color: "var(--pending-text)" },
  ".cm-crumbs": {
    position: "relative", display: "flex", alignItems: "center", gap: "2px", padding: "2px var(--space-3)", overflow: "visible",
    fontFamily: "var(--font-sans)", fontSize: "0.75rem", color: "var(--muted)", backgroundColor: "var(--surface)",
    borderBlockEnd: "1px solid var(--border)", minBlockSize: "1.6rem", whiteSpace: "nowrap",
  },
  ".cm-crumb, .cm-crumb-option": {
    display: "inline-flex", alignItems: "center", gap: "var(--space-1)", border: "0", borderRadius: "var(--radius-sm)", background: "none",
    padding: "0.1rem 0.3rem", font: "inherit", color: "var(--text)", cursor: "pointer",
  },
  ".cm-crumb:hover, .cm-crumb[aria-expanded=true], .cm-crumb-option:hover": { backgroundColor: "var(--surface-2)" },
  ".cm-crumb:focus-visible, .cm-crumb-option:focus-visible": { outline: "2px solid var(--accent)", outlineOffset: "-2px" },
  ".cm-crumb-sep, .cm-crumb-file": { color: "var(--muted)" },
  ".cm-crumb-menu": {
    position: "absolute", insetBlockStart: "100%", zIndex: "10", listStyle: "none", margin: "0", padding: "var(--space-1)",
    minInlineSize: "12rem", maxBlockSize: "16rem", overflow: "auto", backgroundColor: "var(--surface)", color: "var(--text)",
    border: "1px solid var(--border-strong)", borderRadius: "var(--radius-md)", boxShadow: "var(--pop-shadow)",
  },
  ".cm-crumb-option": { inlineSize: "100%", textAlign: "start" },
  ".cm-crumb-option[aria-selected=true]": { fontWeight: "600" },
  ".cm-sympick": {
    position: "relative", display: "flex", alignItems: "center", gap: "var(--space-3)", padding: "var(--space-2) var(--space-3)",
    fontFamily: "var(--font-sans)", fontSize: "0.8rem", backgroundColor: "var(--surface)", borderBlockEnd: "1px solid var(--border)",
  },
  ".cm-sympick-input": {
    flex: "1", minInlineSize: "0", padding: "0.2rem 0.45rem", border: "1px solid var(--border-strong)", borderRadius: "var(--radius-sm)",
    background: "var(--surface-2)", color: "var(--text)", fontFamily: "var(--font-mono)", fontSize: "0.8rem",
  },
  ".cm-sympick-input:focus-visible": { outline: "2px solid var(--accent)", outlineOffset: "1px" },
  ".cm-sympick-hint": { fontSize: "0.68rem", color: "var(--muted)", whiteSpace: "nowrap" },
  ".cm-sympick-list": {
    position: "absolute", insetBlockStart: "100%", insetInline: "var(--space-3)", zIndex: "10", listStyle: "none", margin: "0",
    padding: "var(--space-1)", maxBlockSize: "18rem", overflow: "auto", backgroundColor: "var(--surface)", color: "var(--text)",
    border: "1px solid var(--border-strong)", borderRadius: "var(--radius-md)", boxShadow: "var(--pop-shadow)",
  },
  ".cm-sympick-row": { display: "flex", alignItems: "center", gap: "var(--space-2)", padding: "0.25rem var(--space-2)", borderRadius: "var(--radius-sm)", cursor: "pointer" },
  ".cm-sympick-row[aria-selected=true]": { backgroundColor: "var(--accent-soft)" },
  ".cm-sympick-name": { whiteSpace: "nowrap" },
  ".cm-sympick-detail": { color: "var(--muted)", fontSize: "0.7rem", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" },
  ".cm-sympick-none": { padding: "0.4rem var(--space-2)", color: "var(--muted)" },
});
