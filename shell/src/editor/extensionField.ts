// The extension points' marks in the document's own state (wiki: Code editor widget, "Extension
// points"): one entry per contributor, mapped through every edit, so marks already drawn follow
// the text until a newer answer replaces them, and outlive the widget's node as the buffer does.
// Data only: extensionMarks.ts draws the underlines, notes and lens lines, extensionView.tsx the
// gutter, the hover and the definition list.

import { StateEffect, StateField, type ChangeDesc, type EditorState, type Text } from "@codemirror/state";
import type { DiagnosticSeverity } from "@papote/plugin";
import type { ContributionMarks, DiagnosticMark, SymbolMark } from "./extensionItems";

export interface ExtensionState {
  byKey: ReadonlyMap<string, ContributionMarks>;
}

/** Puts one contributor's marks in, replacing its earlier ones. */
export const setMarks = StateEffect.define<ContributionMarks>();
/** Takes contributors out, by key. */
export const dropMarks = StateEffect.define<readonly string[]>();

function mapMarks(m: ContributionMarks, ch: ChangeDesc): ContributionMarks {
  return {
    by: m.by,
    gutter: m.gutter.map((g) => ({ ...g, pos: ch.mapPos(g.pos, -1) })),
    diagnostics: m.diagnostics.map((d) => {
      const from = ch.mapPos(d.from, 1);
      return { ...d, from, to: Math.max(from, ch.mapPos(d.to, -1)) };
    }),
    lens: m.lens.map((l) => ({ ...l, pos: ch.mapPos(l.pos, -1) })),
    changes: m.changes.map((c) => {
      const from = ch.mapPos(c.from, -1);
      return { ...c, from, to: Math.max(from, ch.mapPos(c.to, -1)) };
    }),
    symbols: m.symbols.map((s) => mapSymbol(s, ch)),
    hints: m.hints.map((h) => ({ ...h, pos: ch.mapPos(h.pos, h.kind === "parameter" ? -1 : 1) })),
    folds: m.folds.map((f) => {
      const from = ch.mapPos(f.from, -1);
      return { ...f, from, to: Math.max(from, ch.mapPos(f.to, -1)) };
    }),
  };
}

function mapSymbol(s: SymbolMark, ch: ChangeDesc): SymbolMark {
  const from = ch.mapPos(s.from, 1);
  const selFrom = Math.max(from, ch.mapPos(s.selFrom, 1));
  return {
    ...s,
    from,
    to: Math.max(from, ch.mapPos(s.to, -1)),
    selFrom,
    selTo: Math.max(selFrom, ch.mapPos(s.selTo, -1)),
    children: s.children.map((c) => mapSymbol(c, ch)),
  };
}

/** The file's symbols: the best contributor's that has any, in the order it gave them. */
export function symbolsOf(state: EditorState): readonly SymbolMark[] {
  for (const m of contributionsOf(state)) if (m.symbols.length) return m.symbols;
  return [];
}

export const extensionField = StateField.define<ExtensionState>({
  create: () => ({ byKey: new Map() }),
  update(value, tr) {
    let byKey = value.byKey;
    if (tr.docChanged && byKey.size > 0) byKey = new Map(Array.from(byKey, ([k, m]) => [k, mapMarks(m, tr.changes)]));
    for (const e of tr.effects) {
      if (e.is(setMarks)) byKey = new Map(byKey).set(e.value.by.key, e.value);
      else if (e.is(dropMarks) && e.value.some((k) => byKey.has(k))) {
        const next = new Map(byKey);
        for (const k of e.value) next.delete(k);
        byKey = next;
      }
    }
    return byKey === value.byKey ? value : { byKey };
  },
});

/** The contributors in the state, highest priority first (ties: the order they came in). */
export function contributionsOf(state: EditorState): ContributionMarks[] {
  const value = state.field(extensionField, false);
  return value ? Array.from(value.byKey.values()).sort((a, b) => b.by.priority - a.by.priority) : [];
}

export const RANK: Record<DiagnosticSeverity, number> = { error: 0, warning: 1, info: 2, hint: 3 };

/** The diagnostics touching `pos`, by priority, each with its plugin. */
export function diagnosticsAt(state: EditorState, pos: number): (DiagnosticMark & { plugin: string })[] {
  return contributionsOf(state).flatMap((m) => m.diagnostics.filter((d) => d.from <= pos && pos <= d.to).map((d) => ({ ...d, plugin: m.by.plugin })));
}

/** The diagnostics starting on one line: the worst one's severity and message, how many, the line's end. */
export interface LineDiagnostics {
  severity: DiagnosticSeverity;
  message: string;
  count: number;
  end: number;
}

/** Each line's diagnostics, by the line's start; the first of a severity (by priority) speaks for it. */
export function byLine(marks: readonly ContributionMarks[], doc: Text): Map<number, LineDiagnostics> {
  const out = new Map<number, LineDiagnostics>();
  for (const m of marks) {
    for (const d of m.diagnostics) {
      const line = doc.lineAt(d.from);
      const known = out.get(line.from);
      if (!known) out.set(line.from, { severity: d.severity, message: d.message, count: 1, end: line.to });
      else {
        known.count += 1;
        if (RANK[d.severity] < RANK[known.severity]) Object.assign(known, { severity: d.severity, message: d.message });
      }
    }
  }
  return out;
}

/** What one line shows in the change gutter: its bar, and wedges where lines were removed. */
export interface LineChange {
  bar: "added" | "modified" | null;
  removedBelow: boolean;
  removedAbove: boolean;
  title: string | null;
}

type ChangeMark = ContributionMarks["changes"][number];
type LineAt = (from: number) => LineChange;

/** The part of the text a gutter draws (its viewport); the whole text when none is given. */
export interface Within {
  from: number;
  to: number;
}

function markRemoved(at: LineAt, doc: Text, c: ChangeMark, within: Within): void {
  const start = doc.lineAt(Math.min(c.from, doc.length)).from;
  if (start < within.from || start > within.to) return;
  const line = at(start);
  if (c.below) line.removedBelow = true;
  else line.removedAbove = true;
  line.title ??= c.title;
}

function markBars(at: LineAt, doc: Text, c: ChangeMark, within: Within): void {
  // Only the lines in `within`: a whole-file bar is not walked line by line on every update.
  const last = doc.lineAt(Math.min(c.to, within.to, doc.length));
  for (let l = doc.lineAt(Math.min(Math.max(c.from, within.from), doc.length)); l.from <= last.from; l = doc.line(l.number + 1)) {
    const line = at(l.from);
    if (line.bar !== "modified") line.bar = c.kind as "added" | "modified";
    line.title ??= c.title;
    if (l.number >= doc.lines) break;
  }
}

/**
 * Each line's change marks, by the line's start, for the lines starting in `within` (all by
 * default); a `modified` bar wins over an `added` one on a shared line.
 */
export function changesByLine(marks: readonly ContributionMarks[], doc: Text, within?: Within): Map<number, LineChange> {
  const range = within ?? { from: 0, to: doc.length };
  const out = new Map<number, LineChange>();
  const at: LineAt = (from) => {
    const found = out.get(from);
    if (found) return found;
    const line: LineChange = { bar: null, removedBelow: false, removedAbove: false, title: null };
    out.set(from, line);
    return line;
  };
  for (const m of marks) {
    for (const c of m.changes) {
      if (c.kind === "removed") markRemoved(at, doc, c, range);
      else if (c.to >= range.from && c.from <= range.to) markBars(at, doc, c, range);
    }
  }
  return out;
}

/** Each line's change marks in `state` (the change gutter), for the lines starting in `within`. */
export function changesOfState(state: EditorState, within?: Within): Map<number, LineChange> {
  return changesByLine(contributionsOf(state), state.doc, within);
}

/** Each line's diagnostics in `state` (the gutter's mark). */
export function diagnosticsByLine(state: EditorState): Map<number, LineDiagnostics> {
  return byLine(contributionsOf(state), state.doc);
}
