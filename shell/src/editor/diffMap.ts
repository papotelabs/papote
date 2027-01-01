// The change map of `ui-diff` (DiffView.tsx): one mark per hunk along the diff's scroll bar, at the
// hunk's place in b's text (top = line 1, bottom = the last line). Pure: the hunks as line counts
// in, marks as fractions of the track out, so the drawing and the tests need no editor.

import type { Text } from "@codemirror/state";
import type { MapMark } from "./changeMap";

/** The part of a merge chunk the map needs: positions in a's and b's text, as `Chunk` has them. */
export interface ChunkSpan {
  fromA: number;
  toA: number;
  fromB: number;
  toB: number;
}

/** A hunk as lines: where it starts in b (1-based; for a pure removal, the line the removal sits above) and how many lines it covers on each side. */
export interface HunkLines {
  startB: number;
  linesA: number;
  linesB: number;
}

/** A mark of the map, with the hunk it stands for (its index in b's order). */
export interface DiffMark extends MapMark {
  index: number;
}

/**
 * How many lines of `doc` the range `from`..`to` covers (0 when it is empty). A doc with no text
 * has none: the library's chunk still spans its one empty line (a new file against "Nothing"),
 * which would make an addition a change.
 */
function linesIn(doc: Text, from: number, to: number): number {
  if (to <= from || doc.length === 0) return 0;
  return doc.lineAt(Math.min(to - 1, doc.length)).number - doc.lineAt(Math.min(from, doc.length)).number + 1;
}

/** Whether two lists of marks draw the same: a refresh with the same hunks redraws nothing. */
export function sameMarks(a: readonly DiffMark[], b: readonly DiffMark[]): boolean {
  return a.length === b.length && a.every((m, i) => {
    const n = b[i];
    return n !== undefined && m.index === n.index && m.kind === n.kind && m.at === n.at && m.size === n.size;
  });
}

/** The chunks of a diff of `a` and `b` as lines. */
export function hunkLines(chunks: readonly ChunkSpan[], a: Text, b: Text): HunkLines[] {
  return chunks.map((c) => ({
    startB: b.lineAt(Math.min(c.fromB, b.length)).number,
    linesA: linesIn(a, c.fromA, c.toA),
    linesB: linesIn(b, c.fromB, c.toB),
  }));
}

/**
 * One mark per hunk in a file of `totalLines` lines (b's): `added` when a has no line of it,
 * `removed` when b has none (a tick on the edge above `startB`, size 0), else `modified`. `at` and
 * `size` are fractions of the track, kept in 0..1; the drawing gives each a minimum height.
 */
export function diffMarks(hunks: readonly HunkLines[], totalLines: number): DiffMark[] {
  const total = Math.max(1, totalLines);
  return hunks.map((h, index): DiffMark => {
    const start = Math.min(Math.max(1, h.startB), total);
    if (h.linesB === 0) return { index, kind: "removed", at: (start - 1) / total, size: 0 };
    const lines = Math.min(h.linesB, total - start + 1);
    return { index, kind: h.linesA === 0 ? "added" : "modified", at: (start - 1) / total, size: lines / total };
  });
}
