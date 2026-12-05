// What find and the filter's text match in a log's lines (wiki: Log widget, "Find and filter"):
// the editor find bar's query (editor/find.ts `queryOf`, CodeMirror's `SearchQuery`: match case,
// whole word, regular expression), run over a batch of lines at once as one document, so the
// semantics are the editor's and there is no second matcher. Pure.

import type { SearchQuery } from "@codemirror/search";
import { EditorState, Text } from "@codemirror/state";
import type { LogMatchOptions } from "@papote/plugin";
import { invalidRegexp, queryOf } from "../editor/find";
import { shownText } from "./copy";
import type { HeldLine } from "./buffer";

export const NO_OPTIONS: LogMatchOptions = Object.freeze({ caseSensitive: false, wholeWord: false, regexp: false });

/** A match in a line: its number, and the range in the line's shown text. */
export interface LineMatch {
  line: number;
  from: number;
  to: number;
}

/** What a log's index reads of its buffer (LogBuffer is one). */
export interface LineSource {
  readonly first: number;
  readonly total: number;
  readonly epoch: number;
  line(n: number): HeldLine | undefined;
  isOpen(n: number): boolean;
}

/** A compiled query; null for an empty one, `"invalid"` for a regular expression that does not compile. */
export type Compiled = SearchQuery | null | "invalid";

export function isQuery(q: Compiled): q is SearchQuery {
  return typeof q === "object" && q !== null;
}

export function compile(query: string, options: LogMatchOptions): Compiled {
  if (query === "") return null;
  const model = { query, replace: "", options: { ...options } };
  if (invalidRegexp(model)) return "invalid";
  const q = queryOf(model);
  return q.valid ? q : "invalid";
}

/**
 * The matches of `query` in `texts` (one entry per line, numbered from `numbers`), in order, at
 * most `limit`. A match that runs past its line's end (a regular expression with `\n`) ends there.
 */
export function matchLines(texts: readonly string[], numbers: readonly number[], query: SearchQuery, limit = Infinity): LineMatch[] {
  if (texts.length === 0) return [];
  const state = EditorState.create({ doc: Text.of(texts.map((t) => t.replaceAll("\n", " "))) });
  const doc = state.doc;
  const out: LineMatch[] = [];
  const cursor = query.getCursor(state);
  for (let next = cursor.next(); !next.done; next = cursor.next()) {
    if (out.length >= limit) break;
    const { from, to } = next.value;
    const l = doc.lineAt(from);
    const n = numbers[l.number - 1];
    if (n === undefined) continue;
    out.push({ line: n, from: from - l.from, to: Math.min(to, l.to) - l.from });
  }
  return out;
}

/** The lines (by number) among `texts` with at least one match. */
export function linesMatching(texts: readonly string[], numbers: readonly number[], query: SearchQuery): Set<number> {
  const hit = new Set<number>();
  for (const m of matchLines(texts, numbers, query)) hit.add(m.line);
  return hit;
}

/** The text a line shows, for matching: a divider's label, else its text without escapes. */
export function textOf(line: HeldLine, ansi: boolean): string {
  return shownText(line, ansi);
}

/** The first index of `list` (sorted by `key`) whose key is at least `value`. */
export function lowerBound<T>(list: readonly T[], value: number, key: (item: T) => number, from = 0): number {
  let lo = from;
  let hi = list.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    const item = list[mid];
    if (item !== undefined && key(item) < value) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}
