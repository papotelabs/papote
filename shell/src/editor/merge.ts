// The arithmetic of `rebase` (wiki: Code editor widget, "Changes on disk: rebase"): the person's
// edits since the base and the disk's changes both start from the base text; they "overlap" when
// they touch a common **line** (two edits on one line overlap, the wiki's proposed rule). Without
// overlap the disk's changes go in under the person's, as `@codemirror/collab` rebases. No DOM and
// no store here: document.ts applies what these answer.

import { diff } from "@codemirror/merge";
import { ChangeSet, type Text } from "@codemirror/state";
import type { TextChange } from "@papote/plugin";

/** Lines `[first, last]` (1-based, inclusive) of `doc`. */
export type LineSpan = readonly [number, number];

/** The lines of `doc` each change of `set` touches (`set` starts from `doc`), in order. */
export function touchedLines(set: ChangeSet, doc: Text): LineSpan[] {
  const spans: LineSpan[] = [];
  set.iterChangedRanges((fromA, toA) => {
    spans.push([doc.lineAt(fromA).number, doc.lineAt(toA).number]);
  });
  return spans;
}

/** Whether two sorted lists of spans share a line. */
export function spansMeet(a: readonly LineSpan[], b: readonly LineSpan[]): boolean {
  let i = 0;
  let j = 0;
  while (i < a.length && j < b.length) {
    const x = a[i];
    const y = b[j];
    if (!x || !y) return false;
    if (x[1] < y[0]) i += 1;
    else if (y[1] < x[0]) j += 1;
    else return true;
  }
  return false;
}

/** `changes` as a change set over a text of `length`; null when they do not fit it (out of range, overlapping). */
export function changeSetOf(changes: readonly TextChange[], length: number): ChangeSet | null {
  try {
    let end = 0;
    for (const c of changes) {
      // Whole numbers only: NaN passes every comparison, and a fraction is no offset.
      if (!Number.isInteger(c.from) || !Number.isInteger(c.to) || c.from < end || c.to < c.from || c.to > length) return null;
      end = c.to;
    }
    return ChangeSet.of(changes.map((c) => ({ from: c.from, to: c.to, insert: c.insert })), length);
  } catch {
    return null;
  }
}

/** The changes that turn `from` into `to`, by a line-friendly diff (`@codemirror/merge`'s). */
export function diffChanges(from: Text, to: Text): ChangeSet {
  const a = from.toString();
  const b = to.toString();
  const found = diff(a, b, { scanLimit: 2000, timeout: 2000 });
  return ChangeSet.of(found.map((c) => ({ from: c.fromA, to: c.toA, insert: b.slice(c.fromB, c.toB) })), a.length);
}

/** What a rebase does with a dirty buffer: merge without asking, or ask. */
export type RebasePlan =
  | { kind: "conflict" }
  | {
      kind: "merge";
      /** The disk's changes, for the buffer as it is now (they go in under the person's). */
      onBuffer: ChangeSet;
      /** The person's edits, now against the disk's text: the new edits since the base. */
      mine: ChangeSet;
    };

/**
 * `mine` and `disk` both start from `base`. They overlap when a line of `base` is touched by both;
 * otherwise the disk's changes are mapped over the person's, and the person's over the disk's
 * (the disk's first, as a save's `transform`).
 */
export function planRebase(base: Text, mine: ChangeSet, disk: ChangeSet): RebasePlan {
  // Changes that do not start from `base` cannot be merged with it (and CodeMirror throws): ask.
  if (mine.length !== base.length || disk.length !== base.length) return { kind: "conflict" };
  if (spansMeet(touchedLines(mine, base), touchedLines(disk, base))) return { kind: "conflict" };
  return { kind: "merge", onBuffer: disk.map(mine), mine: mine.map(disk, true) };
}

/**
 * The changes of `set` as the person counts them, by line: the first line of each, in the text
 * after it (`after`), a line counted once however many ranges change it. `count` is all of them,
 * `lines` at most `max`.
 */
export function changedLinesAfter(set: ChangeSet, after: Text, max = 100): { count: number; lines: number[] } {
  const lines: number[] = [];
  let count = 0;
  let last = 0;
  set.iterChangedRanges((_fromA, _toA, fromB, toB) => {
    const first = after.lineAt(fromB).number;
    const end = after.lineAt(toB).number;
    if (first > last) {
      count += 1;
      if (lines.length < max) lines.push(first);
    }
    last = Math.max(last, end);
  });
  return { count, lines };
}
