// The file's symbols as data (wiki: Code editor widget, "Extension points"): the path at the
// cursor for the breadcrumbs, the flat list Go to symbol filters, and the nested items the
// `symbols` event gives the view. No DOM and no CodeMirror view here.

import type { EditorState } from "@codemirror/state";
import type { SymbolItem, SymbolKind } from "@papote/plugin";
import type { SymbolMark } from "./extensionItems";
import { lineColOf } from "./reveal";

/** The letter a symbol kind's badge shows (its colour is the theme's; the kind's name is the accessible one). */
export const KIND_BADGE: Record<SymbolKind, string> = {
  file: "F", module: "M", namespace: "N", package: "P", class: "C", method: "m", property: "p", field: "f", constructor: "c",
  enum: "E", interface: "I", function: "ƒ", variable: "v", constant: "K", string: "s", number: "#", boolean: "b", array: "[]",
  object: "{}", key: "k", null: "∅", enumMember: "e", struct: "S", event: "↯", operator: "±", typeParameter: "T",
};

/** The tone class of a kind's badge: callables, types, values and the rest are told apart by colour. */
export function kindTone(kind: SymbolKind): "call" | "type" | "value" | "scope" {
  switch (kind) {
    case "function": case "method": case "constructor": case "event": case "operator":
      return "call";
    case "class": case "interface": case "struct": case "enum": case "typeParameter":
      return "type";
    case "module": case "namespace": case "package": case "file":
      return "scope";
    default:
      return "value";
  }
}

/** One symbol of the flat list: how deep it is and the names above it. */
export interface FlatSymbol {
  mark: SymbolMark;
  depth: number;
  /** The names of its parents, outermost first. */
  parents: string[];
}

/** Every symbol in document order, children after their parent. */
export function flatten(symbols: readonly SymbolMark[], depth = 0, parents: string[] = []): FlatSymbol[] {
  return symbols.flatMap((mark) => [{ mark, depth, parents }, ...flatten(mark.children, depth + 1, [...parents, mark.name])]);
}

/** One crumb: the symbol the cursor is in at one depth, and the symbols beside it at that depth. */
export interface Crumb {
  mark: SymbolMark;
  siblings: readonly SymbolMark[];
}

/**
 * The symbols the position `pos` is inside, outermost first: at each depth, the narrowest sibling
 * whose extent holds `pos`. Empty when `pos` is in none.
 */
export function crumbsAt(symbols: readonly SymbolMark[], pos: number): Crumb[] {
  const out: Crumb[] = [];
  let level: readonly SymbolMark[] = symbols;
  for (;;) {
    let best: SymbolMark | null = null;
    for (const s of level) if (s.from <= pos && pos <= s.to && (best === null || s.to - s.from < best.to - best.from)) best = s;
    if (!best) return out;
    out.push({ mark: best, siblings: level });
    level = best.children;
  }
}

/** The innermost symbol holding `pos`, or null. */
export function symbolAt(symbols: readonly SymbolMark[], pos: number): SymbolMark | null {
  return crumbsAt(symbols, pos).at(-1)?.mark ?? null;
}

/**
 * How well `query` matches `text`: null when its letters do not all appear in order (case
 * apart), else a higher score for a prefix, a word start and letters close together.
 */
export function matchScore(text: string, query: string): number | null {
  const q = query.trim().toLowerCase();
  if (q === "") return 0;
  const s = text.toLowerCase();
  const whole = s.indexOf(q);
  if (whole === 0) return 1000 - s.length;
  if (whole > 0) return 500 - whole;
  let score = 0;
  let at = -1;
  for (const ch of q) {
    const next = s.indexOf(ch, at + 1);
    if (next < 0) return null;
    score += next === at + 1 ? 3 : 1;
    if (next === 0 || /[^a-z0-9]/.test(s[next - 1] ?? "")) score += 2;
    at = next;
  }
  return score;
}

/** The symbols `query` matches by name (all of them for an empty query, in document order); best match first otherwise. */
export function filterSymbols(all: readonly FlatSymbol[], query: string): FlatSymbol[] {
  if (query.trim() === "") return [...all];
  return all
    .flatMap((f, order) => { const score = matchScore(f.mark.name, query); return score === null ? [] : [{ f, score, order }]; })
    .sort((a, b) => b.score - a.score || a.order - b.order)
    .map((x) => x.f);
}

/** The symbols as the `symbols` event carries them: positions as line and column. */
export function itemsOf(state: EditorState, symbols: readonly SymbolMark[]): SymbolItem[] {
  const at = (pos: number) => lineColOf(state, Math.min(pos, state.doc.length));
  return symbols.map((s) => ({
    name: s.name,
    kind: s.kind,
    ...(s.detail === null ? {} : { detail: s.detail }),
    range: { from: at(s.from), to: at(s.to) },
    selection: { from: at(s.selFrom), to: at(s.selTo) },
    ...(s.children.length ? { children: itemsOf(state, s.children) } : {}),
  }));
}
