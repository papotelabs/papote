// The extension points' marks in the document's own state (wiki: Code editor widget, "Extension
// points"): one entry per contributor, mapped through every edit, so marks already drawn follow
// the text until a newer answer replaces them, and outlive the widget's node as the buffer does.
// Data only: extensionMarks.ts draws the underlines, notes and lens lines, extensionView.tsx the
// gutter, the hover and the definition list.

import { StateEffect, StateField, type ChangeDesc, type EditorState, type Text } from "@codemirror/state";
import type { DiagnosticSeverity } from "@papote/plugin";
import type { ContributionMarks, DiagnosticMark } from "./extensionItems";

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
  };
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

/** Each line's diagnostics in `state` (the gutter's mark). */
export function diagnosticsByLine(state: EditorState): Map<number, LineDiagnostics> {
  return byLine(contributionsOf(state), state.doc);
}
