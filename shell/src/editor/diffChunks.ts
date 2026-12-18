// The diff's hunks as plain data (no DOM, no editor chrome): which lines settle a hunk and which
// hunk holds a position. diffEditors.ts builds the views on them; the tests read them alone.

import type { Chunk } from "@codemirror/merge";
import type { ChangeSpec, Text } from "@codemirror/state";

export type DiffSideName = "a" | "b";

/**
 * What turns `dest`'s lines of each chunk into `src`'s (CodeMirror's own revert, for many chunks
 * at once): `srcIsA` true for a → b. Positions in `dest`.
 */
export function chunkEdits(chunks: readonly Chunk[], src: Text, dest: Text, srcIsA: boolean): ChangeSpec[] {
  return chunks.map((c) => {
    const [srcFrom, srcTo, destFrom, destTo] = srcIsA ? [c.fromA, c.toA, c.fromB, c.toB] : [c.fromB, c.toB, c.fromA, c.toA];
    let insert = src.sliceString(srcFrom, Math.max(srcFrom, srcTo - 1));
    if (srcFrom !== srcTo && destTo <= dest.length) insert += "\n";
    return { from: destFrom, to: Math.min(dest.length, destTo), insert };
  });
}

/** The index of the hunk of b (or of a, `side` "a") that holds `pos`; -1 when none does. */
export function hunkAt(chunks: readonly Chunk[], pos: number, side: DiffSideName = "b"): number {
  return chunks.findIndex((c) => (side === "b" ? pos >= c.fromB && pos <= c.endB : pos >= c.fromA && pos <= c.endA));
}
