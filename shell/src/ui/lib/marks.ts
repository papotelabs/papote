// A row label's highlighted parts (`ui-list-item`'s `marks`): what a view sends, made safe to draw.
// A range is `[from, to]` in UTF-16 units over the label. Anything that is not two integers, is
// empty, falls outside the label or overlaps the range before it is skipped, one at a time; a
// range that would split a surrogate pair grows to hold the whole pair. At most MAX_ROW_MARKS are
// kept, and at most MAX_SCANNED entries are looked at, so a hostile list costs little.

import { MAX_ROW_MARKS } from "@papote/plugin";

/** A checked range: `from` < `to`, both within the label, never inside a surrogate pair. */
export type TextMark = readonly [from: number, to: number];

/** One piece of a marked label, in order: the pieces joined are the label. */
export interface TextPart {
  text: string;
  marked: boolean;
}

/** How many entries of `marks` are looked at, valid or not. */
const MAX_SCANNED = MAX_ROW_MARKS * 8;

const isHigh = (code: number) => code >= 0xd800 && code <= 0xdbff;
const isLow = (code: number) => code >= 0xdc00 && code <= 0xdfff;

/** Whether `at` falls between the two halves of a surrogate pair of `text`. */
function splitsPair(text: string, at: number): boolean {
  return at > 0 && at < text.length && isHigh(text.charCodeAt(at - 1)) && isLow(text.charCodeAt(at));
}

/** One entry as a range of `text`, widened off a surrogate pair; null when it is not one. */
function rangeOf(entry: unknown, text: string): TextMark | null {
  if (!Array.isArray(entry) || entry.length !== 2) return null;
  const pair: readonly unknown[] = entry;
  const [from, to] = pair;
  if (!Number.isInteger(from) || !Number.isInteger(to)) return null;
  const a = from as number;
  const b = to as number;
  if (a < 0 || b > text.length || a >= b) return null;
  return [splitsPair(text, a) ? a - 1 : a, splitsPair(text, b) ? b + 1 : b];
}

/** The ranges of `value` worth drawing over `text`, in order; none when there are none. */
export function marksOf(value: unknown, text: string): TextMark[] | undefined {
  if (!Array.isArray(value) || text === "") return undefined;
  const kept: TextMark[] = [];
  let end = 0;
  const scan = Math.min(value.length, MAX_SCANNED);
  for (let i = 0; i < scan && kept.length < MAX_ROW_MARKS; i++) {
    const range = rangeOf(value[i], text);
    if (range === null || range[0] < end) continue;
    kept.push(range);
    end = range[1];
  }
  return kept.length > 0 ? kept : undefined;
}

/** `text` cut into plain and marked pieces by checked `marks`; one plain piece without any. */
export function partsOf(text: string, marks: readonly TextMark[]): TextPart[] {
  const parts: TextPart[] = [];
  let at = 0;
  for (const [from, to] of marks) {
    if (from < at || to > text.length || from >= to) continue;
    if (from > at) parts.push({ text: text.slice(at, from), marked: false });
    parts.push({ text: text.slice(from, to), marked: true });
    at = to;
  }
  if (at < text.length) parts.push({ text: text.slice(at), marked: false });
  return parts;
}
