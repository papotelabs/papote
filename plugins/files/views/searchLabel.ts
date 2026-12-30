// The label of a Search side's line row and the marks of its matches over it (wiki: Files search
// redesign, "Line rows" and slice 2): "12: text", the text trimmed, and, when the first match
// would fall out of view at a narrow side, the text cut before it with "…". The backend's
// `ranges` are UTF-16 columns of the untrimmed text; the marks are columns of the label, as
// `ui-list-item`'s `marks` reads them. Rooms count UTF-16 units, not glyphs: a row's text box is
// 224 px at a 280 px side, which shows 31 to 37 characters of code, so 30 keeps a match in view
// whatever the glyphs. Pure: no worker.

import { MAX_ROW_MARKS } from "@papote/plugin";
import type { TextRange } from "../shared/types.ts";
import type { Strings } from "./strings.ts";

/**
 * Units a line row's whole label shows at a 280 px side, the line's number and its "136: " included.
 * The text's room is what the framing leaves of it: 26 after "97: ", 22 after "12,345: ".
 */
export const LABEL_ROOM = 30;

/** The text's room at least, however long the words around it are in a language. */
export const MIN_TEXT_ROOM = 12;

/**
 * Units kept before the first match when the text is cut before it, at most: a word or two, as the
 * design's mockup shows. Less when the match is long, so "…", the lead and the match fit the room.
 */
export const LEAD = 14;

const ELLIPSIS = "…";

/** A text and the marks over it. */
export interface Marked {
  text: string;
  marks: TextRange[];
}

const isCol = (v: unknown): v is number => Number.isInteger(v) && (v as number) >= 0;

/**
 * The `ranges` that are pairs of whole numbers within a text of `length` units, not empty, in order
 * and not overlapping the one before; any other is dropped (an answer is not trusted). At most
 * {@link MAX_ROW_MARKS}, the most the shell draws.
 */
export function cleanMarks(ranges: unknown, length: number): TextRange[] {
  if (!Array.isArray(ranges)) return [];
  const kept: TextRange[] = [];
  let end = 0;
  for (const r of ranges as unknown[]) {
    if (kept.length >= MAX_ROW_MARKS) break;
    if (!Array.isArray(r) || r.length !== 2) continue;
    const [from, to] = r as unknown[];
    if (!isCol(from) || !isCol(to) || from >= to || to > length || from < end) continue;
    kept.push([from, to]);
    end = to;
  }
  return kept;
}

/** Marks moved by `by` and kept within `[0, length)`, cut at its ends; one left empty is dropped. */
function shift(marks: readonly TextRange[], by: number, length: number): TextRange[] {
  const out: TextRange[] = [];
  for (const [from, to] of marks) {
    const f = Math.max(0, from + by);
    const t = Math.min(length, to + by);
    if (f < t) out.push([f, t]);
  }
  return out;
}

/** The text without its spaces at either end, its marks shifted with it. */
export function trimmed(text: string, marks: readonly TextRange[]): Marked {
  const body = text.trim();
  const lead = text.length - text.trimStart().length;
  return { text: body, marks: shift(marks, -lead, body.length) };
}

const isHigh = (c: number) => c >= 0xd800 && c <= 0xdbff;
const isLow = (c: number) => c >= 0xdc00 && c <= 0xdfff;

/** Whether `at` falls between the two units of a surrogate pair. */
const midPair = (text: string, at: number) => isLow(text.charCodeAt(at)) && isHigh(text.charCodeAt(at - 1));

/** The character that ends at `at`, a surrogate pair whole; "" at the start. */
function charBefore(text: string, at: number): string {
  if (at <= 0) return "";
  return text.slice(midPair(text, at - 1) ? at - 2 : at - 1, at);
}

const SPACE = /\s/u;
const WORD = /[\p{L}\p{N}_]/u;

/**
 * Where to cut `text`, from `low` up to the match at `from`: the first word's start, else the first
 * place after a character that is not a letter, a digit or `_`, else `low`; never inside a surrogate
 * pair.
 */
function cutAt(text: string, low: number, from: number): number {
  const places: number[] = [];
  for (let p = low; p <= from; p++) if (!midPair(text, p)) places.push(p);
  const word = places.find((p) => SPACE.test(charBefore(text, p)) && !SPACE.test(text.charAt(p)));
  if (word !== undefined) return word;
  const after = places.find((p) => p > 0 && !WORD.test(charBefore(text, p)));
  return after ?? places[0] ?? low - 1;
}

/**
 * The text cut before its first mark, with "…", when that mark ends past `room` units; else as it
 * is. At most {@link LEAD} units are kept before the mark, fewer when "…", the lead and the mark
 * would not fit the room, more when little text follows the mark, so the text fills the room. No
 * cut when it would drop less than two units: the "…" would add as much.
 */
export function cutBefore(text: string, marks: readonly TextRange[], room: number): Marked {
  const first = marks[0];
  if (!first || first[1] <= room) return { text, marks: [...marks] };
  const [from, to] = first;
  const lead = Math.max(0, Math.min(LEAD, room - ELLIPSIS.length - (to - from)));
  const low = Math.max(0, Math.min(from - lead, text.length - (room - ELLIPSIS.length)));
  const at = cutAt(text, low, from);
  if (at < 2) return { text, marks: [...marks] };
  const cut = `${ELLIPSIS}${text.slice(at)}`;
  return { text: cut, marks: shift(marks, ELLIPSIS.length - at, cut.length) };
}

/** Stands for the text in the row's words, to find where the text goes: a NUL is never in them. */
const PLACE = "\u0000";

/**
 * A line row's label, "12: text", and the marks of `ranges` (columns of the untrimmed `text`) over
 * it. The text's room is {@link LABEL_ROOM} less the framing's units, at least {@link MIN_TEXT_ROOM}.
 */
export function lineLabel(s: Strings, line: number, text: string, ranges: unknown): { label: string; marks: TextRange[] } {
  const framed = s.t("searchLine", { line, text: PLACE });
  const at = framed.indexOf(PLACE);
  if (at < 0) return { label: framed, marks: [] };
  const room = Math.max(MIN_TEXT_ROOM, LABEL_ROOM - (framed.length - PLACE.length));
  const trim = trimmed(text, cleanMarks(ranges, text.length));
  const shown = cutBefore(trim.text, trim.marks, room);
  const label = `${framed.slice(0, at)}${shown.text}${framed.slice(at + PLACE.length)}`;
  return { label, marks: shift(shown.marks, at, at + shown.text.length) };
}
