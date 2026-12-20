// What the symbol views share (codeSymbols.ts, symbolCrumbs.ts, symbolPicker.ts): a kind's badge, a
// symbol's accessible name, jumping to a symbol, and moving focus among buttons with the arrow keys.

import { EditorSelection } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import type { SymbolKind } from "@papote/plugin";
import type { SymbolMark } from "./extensionItems";
import { t } from "./strings";
import { KIND_BADGE, kindTone } from "./symbolsModel";

/** The kind's badge: a letter in a tone (the word is the accessible name, the letter is for the eye). */
export function badge(kind: SymbolKind): HTMLElement {
  const b = document.createElement("span");
  b.className = `cm-sym-badge cm-sym-${kindTone(kind)}`;
  b.textContent = KIND_BADGE[kind];
  b.setAttribute("aria-hidden", "true");
  return b;
}

/** A symbol's accessible name: "name, kind, in container". */
export function symbolName(name: string, kind: SymbolKind, parents: readonly string[]): string {
  const base = `${name}, ${t(`symbol.kind.${kind}`)}`;
  return parents.length ? `${base}, ${parents.join(" › ")}` : base;
}

/** Puts the cursor on a symbol's name and shows it. */
export function jumpToSymbol(view: EditorView, mark: SymbolMark): void {
  const pos = Math.min(mark.selFrom, view.state.doc.length);
  view.dispatch({ selection: EditorSelection.cursor(pos), effects: EditorView.scrollIntoView(pos, { y: "center" }), userEvent: "select.symbol" });
  view.focus();
}

/** Moves focus among `items` by an arrow key, Home or End; true when the key was one of those. */
export function arrowFocus(e: KeyboardEvent, items: readonly HTMLElement[], keys: { next: string; previous: string }): boolean {
  const at = items.indexOf(document.activeElement as HTMLElement);
  let to: number;
  if (e.key === keys.next) to = (at + 1) % items.length;
  else if (e.key === keys.previous) to = (at - 1 + items.length) % items.length;
  else if (e.key === "Home") to = 0;
  else if (e.key === "End") to = items.length - 1;
  else return false;
  e.preventDefault();
  items[to]?.focus();
  return true;
}
