// The change map (wiki: Code editor widget, "Extension points", `files.editor.changes`): where the
// changed lines are in the whole file, for the strip along the scroll bar (ChangeStrip.tsx). It is
// made from the same marks as the change gutter's bars (extensionField.ts), by each range's ends:
// two line lookups a range, never a walk per line, so a whole-file change costs what one line does.
// Made again only when a contributor's change marks or the file's line count move.

import type { Text } from "@codemirror/state";
import type { ViewUpdate } from "@codemirror/view";
import { dropMarks, setMarks } from "./extensionField";
import type { ChangeMark, ContributionMarks } from "./extensionItems";
import { thinned } from "./find";

/**
 * A change as line numbers. `added` and `modified` cover the lines `first` to `last` (1-based,
 * inclusive). `removed` sits on an edge between lines: `first` (and `last`) is how many lines are
 * above it, 0 before the first line.
 */
export interface ChangeLines {
  kind: ChangeMark["kind"];
  first: number;
  last: number;
}

/** A mark of the map, as fractions of the track (0 to 1): where it starts and how much it covers (a `removed` tick: 0). */
export interface MapMark {
  kind: ChangeMark["kind"];
  at: number;
  size: number;
}

/** The order drawn, each over the last: as in the gutter, `modified` wins over `added`, and a wedge shows over a bar. */
const RANK: Record<ChangeMark["kind"], number> = { added: 0, modified: 1, removed: 2 };

const within = (n: number, low: number, high: number): number => Math.min(high, Math.max(low, n));

/**
 * The map of `ranges` in a file of `lines` lines: a mark at line / lines, by kind (added, modified,
 * removed) then down the file. Ranges of a kind that touch are one mark; at most as many marks as
 * the find bar draws (find.ts's `MAX_RULER_MARKS`) are kept, evenly.
 */
export function placeChanges(ranges: readonly ChangeLines[], lines: number): MapMark[] {
  const total = Math.max(1, lines);
  const sorted = ranges
    .map((r): ChangeLines => {
      const low = r.kind === "removed" ? 0 : 1;
      const first = within(r.first, low, total);
      return { kind: r.kind, first, last: r.kind === "removed" ? first : within(r.last, first, total) };
    })
    .sort((a, b) => RANK[a.kind] - RANK[b.kind] || a.first - b.first);
  const merged: ChangeLines[] = [];
  for (const r of sorted) {
    const last = merged[merged.length - 1];
    // Bars of neighbouring lines join; two wedges only on the same edge.
    if (last && last.kind === r.kind && r.first <= last.last + (r.kind === "removed" ? 0 : 1)) last.last = Math.max(last.last, r.last);
    else merged.push(r);
  }
  return thinned(merged).map((r) => (r.kind === "removed"
    ? { kind: r.kind, at: r.first / total, size: 0 }
    : { kind: r.kind, at: (r.first - 1) / total, size: (r.last - r.first + 1) / total }));
}

/** The map of the contributors' change marks in `doc`; empty when there are none. */
export function changeMapOf(marks: readonly ContributionMarks[], doc: Text): MapMark[] {
  const lineOf = (pos: number) => doc.lineAt(Math.min(pos, doc.length)).number;
  const ranges: ChangeLines[] = [];
  for (const m of marks) {
    for (const c of m.changes) {
      const first = lineOf(c.from);
      if (c.kind === "removed") {
        // The wedge is at its line's bottom edge (`below`), else at its top.
        const edge = c.below ? first : first - 1;
        ranges.push({ kind: c.kind, first: edge, last: edge });
      } else ranges.push({ kind: c.kind, first, last: Math.max(first, lineOf(c.to)) });
    }
  }
  return ranges.length > 0 ? placeChanges(ranges, doc.lines) : [];
}

/**
 * Whether an update moved the map: the file's line count changed, or a contributor's change marks
 * were put in or taken out. Typing inside a line moves neither (the marks follow the text, their
 * lines stay), nor does another slot's answer.
 */
export function changeMapMoved(u: ViewUpdate): boolean {
  if (u.startState.doc.lines !== u.state.doc.lines) return true;
  return u.transactions.some((tr) => tr.effects.some((e) => (
    (e.is(setMarks) && e.value.by.slot === "changes") || (e.is(dropMarks) && e.value.some((k) => k.startsWith("changes\u0000")))
  )));
}

/** Whether two maps draw the same: a newer answer with the same changes redraws nothing. */
export function sameMap(a: readonly MapMark[], b: readonly MapMark[]): boolean {
  return a === b || (a.length === b.length && a.every((m, i) => {
    const n = b[i];
    return n !== undefined && m.kind === n.kind && m.at === n.at && m.size === n.size;
  }));
}
