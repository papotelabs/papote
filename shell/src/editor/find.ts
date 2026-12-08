// The find bar's logic (wiki: Code editor widget, "The find bar"; Files plugin, "Find in one
// file"): the query as CodeMirror's `SearchQuery`, the matches of the buffer (unsaved edits
// included, no round trip), and their marks in the text. The bar is the shell's own, not
// CodeMirror's panel: `search()` is installed only for its commands (next, previous, replace).

import { SearchQuery, setSearchQuery } from "@codemirror/search";
import { StateEffect, StateField, type EditorState, type Range } from "@codemirror/state";
import { Decoration, EditorView, type DecorationSet } from "@codemirror/view";
import type { FindOptions } from "@papote/plugin";
import { createStore, type SetStoreFunction } from "solid-js/store";

/** Matches counted and marked at most; past it the count reads "n+". */
export const MAX_MATCHES = 10_000;

/** The bar's state, kept with the document so it survives a tab switch. */
export interface FindModel {
  open: boolean;
  showReplace: boolean;
  query: string;
  replace: string;
  options: FindOptions;
}

export function createFindModel(): [FindModel, SetStoreFunction<FindModel>] {
  return createStore<FindModel>({ open: false, showReplace: false, query: "", replace: "", options: { caseSensitive: false, wholeWord: false, regexp: false } });
}

/**
 * A view's `find.open` options, its booleans only. A view never runs a regular expression:
 * CodeMirror's search runs on the UI thread, where a pattern that backtracks (`(a+)+$`) hangs the
 * window, and the watchdog watches only the view's worker. So `regexp` is left out, and a view that
 * sets the query sets it as literal text (`regexp: false`), even when the person had turned regular
 * expressions on. Only the person's own find bar turns them on (as terminal/find.ts and log/args.ts).
 */
export function viewFindOptionsOf(value: unknown, setsQuery: boolean): Partial<FindOptions> {
  const out: Partial<FindOptions> = {};
  if (typeof value === "object" && value !== null) {
    for (const key of ["caseSensitive", "wholeWord"] as const) {
      const v = (value as Record<string, unknown>)[key];
      if (typeof v === "boolean") out[key] = v;
    }
  }
  if (setsQuery) out.regexp = false;
  return out;
}

/** Opens the find bar from outside (a view's command `find.open`), with a query and options (viewFindOptionsOf). */
export function openFindFrom(setFind: SetStoreFunction<FindModel>, args: Record<string, unknown>): void {
  const query = typeof args.query === "string" ? args.query : undefined;
  if (query !== undefined) setFind("query", query);
  const options = viewFindOptionsOf(args.options, query !== undefined);
  for (const key of ["caseSensitive", "wholeWord", "regexp"] as const) {
    const v = options[key];
    if (v !== undefined) setFind("options", key, v);
  }
  setFind({ open: true, showReplace: args.replace === true });
}

/** The model as CodeMirror's query. */
export function queryOf(model: Pick<FindModel, "query" | "replace" | "options">): SearchQuery {
  return new SearchQuery({
    search: model.query,
    replace: model.replace,
    caseSensitive: model.options.caseSensitive,
    wholeWord: model.options.wholeWord,
    regexp: model.options.regexp,
  });
}

/** Whether the query is a regular expression that does not compile. */
export function invalidRegexp(model: Pick<FindModel, "query" | "options">): boolean {
  if (!model.options.regexp || model.query === "") return false;
  return !queryOf({ ...model, replace: "" }).valid;
}

export interface MatchList {
  ranges: { from: number; to: number }[];
  /** All matches, or {@link MAX_MATCHES} when `capped`. */
  total: number;
  capped: boolean;
}

const NONE: MatchList = { ranges: [], total: 0, capped: false };

/** How long one count of the buffer's matches may take on the UI thread before it stops (capped). */
export const SCAN_BUDGET_MS = 50;

/**
 * The matches of `query` in the buffer, in order, at most {@link MAX_MATCHES}, and those found in
 * `budgetMs`: past it the list is capped ("n+ found"), so a large buffer does not hold the input.
 */
export function scanMatches(state: EditorState, query: SearchQuery, budgetMs = SCAN_BUDGET_MS, now: () => number = () => performance.now()): MatchList {
  if (!query.valid) return NONE;
  const ranges: { from: number; to: number }[] = [];
  const cursor = query.getCursor(state);
  const end = now() + budgetMs;
  for (let next = cursor.next(); !next.done; next = cursor.next()) {
    if (ranges.length >= MAX_MATCHES) return { ranges, total: MAX_MATCHES, capped: true };
    ranges.push({ from: next.value.from, to: next.value.to });
    if (ranges.length % 64 === 0 && now() > end) return { ranges, total: ranges.length, capped: true };
  }
  return { ranges, total: ranges.length, capped: false };
}

/** The index of the match the main selection covers exactly, -1 when it covers none. */
export function currentMatch(ranges: readonly { from: number; to: number }[], from: number, to: number): number {
  let lo = 0;
  let hi = ranges.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const r = ranges[mid];
    if (!r) break;
    if (r.from < from) lo = mid + 1;
    else if (r.from > from) hi = mid - 1;
    else return r.to === to ? mid : -1;
  }
  return -1;
}

/** Sets the marks: the matches, the current one stronger; an empty list clears them. */
export const setFindMarks = StateEffect.define<{ ranges: readonly { from: number; to: number }[]; current: number }>();

const matchMark = Decoration.mark({ class: "cm-find-match" });
const currentMark = Decoration.mark({ class: "cm-find-match cm-find-current" });

/** The marks of the find bar, mapped through edits until the bar sets them again. */
export const findMarks = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(marks, tr) {
    let next = marks.map(tr.changes);
    for (const effect of tr.effects) {
      if (!effect.is(setFindMarks)) continue;
      const list: Range<Decoration>[] = [];
      effect.value.ranges.forEach((r, i) => {
        if (r.to > r.from) list.push((i === effect.value.current ? currentMark : matchMark).range(r.from, r.to));
      });
      next = Decoration.set(list);
    }
    return next;
  },
  provide: (field) => EditorView.decorations.from(field),
});

/** Gives CodeMirror the query its commands (next, replace) use. */
export function useQuery(view: EditorView, query: SearchQuery): void {
  view.dispatch({ effects: setSearchQuery.of(query) });
}

/** What pre-fills the bar: the selection on one line, or the word at the cursor. */
export function seedOf(state: EditorState): string {
  const main = state.selection.main;
  if (!main.empty) {
    const text = state.sliceDoc(main.from, main.to);
    return text.includes("\n") ? "" : text;
  }
  const word = state.wordAt(main.head);
  return word ? state.sliceDoc(word.from, word.to) : "";
}

/**
 * What the find bar draws from and asks, whichever searches: the buffer in the shell
 * (bufferFind.ts) or the file on disk through `<source>.find` (windowFind.ts, window mode).
 * Made inside the bar's owner: its memos and effects end with the bar.
 */
export interface FindEngine {
  /** The query is an expression that does not compile. */
  invalid(): boolean;
  /** Matches found so far, at most {@link MAX_MATCHES}. */
  total(): number;
  /** More than {@link MAX_MATCHES}: the count reads "n+". */
  capped(): boolean;
  /** The index of the match the selection is on, -1 when none. */
  current(): number;
  /** While a scan of the file runs, the part scanned (0 to 1); null when none runs. */
  progress(): number | null;
  /** Why the search failed, or null. */
  failure(): string | null;
  /** The scroll bar's marks: each match's place in the file (0 to 1), the current one apart. */
  ruler(): { marks: number[]; current: number | null };
  /** The query or an option changed (the model already holds it). */
  changed(): void;
  /** Next or previous match, from the selection, wrapping. */
  go(forward: boolean): void;
  /** Replace is possible: a buffer, not read-only. */
  canReplace(): boolean;
  replaceNext(): void;
  replaceAll(): void;
}

/** Marks drawn on the scroll bar at most (one per pixel row is all the eye can tell apart). */
export const MAX_RULER_MARKS = 1000;

/** At most {@link MAX_RULER_MARKS} of `places`, evenly. */
export function thinned(places: readonly number[]): number[] {
  const step = Math.max(1, Math.ceil(places.length / MAX_RULER_MARKS));
  if (step === 1) return [...places];
  const out: number[] = [];
  for (let i = 0; i < places.length; i += step) out.push(places[i] ?? 0);
  return out;
}
