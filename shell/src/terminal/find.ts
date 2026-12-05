// Find in a terminal (wiki: Terminal widget, "Find"): the bar's state, the search run on what the
// widget holds with xterm's search add-on (through a `Searcher`, so this is tested with no DOM),
// the count it shows, the `find` event (throttled 250 ms) and the counts said in the polite
// region after the person's own steps. The options are the log's: case, whole word, regular
// expression, "Invalid regular expression". Not the core's ring: only the widget's scrollback.
//
// The add-on (0.16.0, *verified*): `findNext` / `findPrevious` select and scroll to a match, and
// with `decorations` set they mark every match (on the screen and on the scroll bar's overview
// ruler) and fire `onDidChangeResults { resultIndex, resultCount }`; it counts up to its
// `highlightLimit` and searches again 200 ms after output is parsed. It compiles a regular
// expression with `RegExp(query, "g" | "gi")` and would throw on a bad one, so the query is
// checked here first.

import type { TerminalMatchOptions } from "@papote/plugin";
import { createSignal, untrack, type Accessor } from "solid-js";
import { throttle } from "../editor/throttle";
import { t } from "./strings";

/** The most matches counted and marked; more reads "1,000+". */
export const FIND_LIMIT = 1000;

export const NO_MATCH_OPTIONS: TerminalMatchOptions = Object.freeze({ caseSensitive: false, wholeWord: false, regexp: false });

export interface FindState {
  open: boolean;
  query: string;
  options: TerminalMatchOptions;
}

/** What the add-on last counted: `index` -1 when no match is current (or past the limit). */
export interface FindResults {
  index: number;
  count: number;
}

/** The colours of the marks, `#RRGGBB` (the add-on's rule for backgrounds). */
export interface FindColours {
  match: string;
  current: string;
  ruler: string;
  currentRuler: string;
}

/** xterm's search add-on as find drives it. */
export interface Searcher {
  /** Steps to the next (or previous) match and marks them all; `incremental` keeps the current one when it still matches. */
  step(query: string, options: TerminalMatchOptions, forward: boolean, incremental: boolean): void;
  /** Drops the marks and the selection a match made. */
  clear(): void;
  /** Follows the counts; answers the unsubscribe. */
  onResults(fn: (r: FindResults) => void): () => void;
}

/** Whether `query` is a regular expression the add-on cannot compile. */
export function invalidQuery(query: string, options: TerminalMatchOptions): boolean {
  if (!options.regexp || query === "") return false;
  try {
    new RegExp(query, "g");
    return false;
  } catch {
    return true;
  }
}

/**
 * A view's `find.open` options, its booleans only; anything else is left as it is. A view never
 * runs a regular expression: xterm's search runs on the UI thread, where a pattern that backtracks
 * (`(a+)+$`) hangs the window, and the watchdog watches only the view's worker. So `regexp` is left
 * out, and a view that sets the query sets it as literal text (`regexp: false`), even when the person
 * had turned regular expressions on. Only the person's own find bar turns them on (log/args.ts).
 */
export function viewMatchOptionsOf(value: unknown, setsQuery: boolean): Partial<TerminalMatchOptions> | undefined {
  const out: Partial<TerminalMatchOptions> = {};
  if (typeof value === "object" && value !== null) {
    for (const key of ["caseSensitive", "wholeWord"] as const) {
      const v = (value as Record<string, unknown>)[key];
      if (typeof v === "boolean") out[key] = v;
    }
  }
  if (setsQuery) out.regexp = false;
  return Object.keys(out).length > 0 ? out : undefined;
}

/** What the count says: nothing for no query, the regex's fault, "No matches", "3 of 12", "12 found", "1,000+ found". */
export function findCountText(p: { query: string; invalid: boolean; results: FindResults | null }, locale?: string): string {
  if (p.query === "") return "";
  if (p.invalid) return t("term.find.invalid");
  const r = p.results;
  if (!r) return "";
  if (r.count === 0) return t("term.find.none");
  const fmt = new Intl.NumberFormat(locale);
  const total = r.count >= FIND_LIMIT ? t("term.find.many", { count: fmt.format(FIND_LIMIT) }) : fmt.format(r.count);
  if (r.index >= 0) return t("term.find.count", { current: fmt.format(r.index + 1), total });
  return t("term.find.found", { total });
}

export interface TerminalFind {
  state: Accessor<FindState>;
  invalid: Accessor<boolean>;
  results: Accessor<FindResults | null>;
  countText: Accessor<string>;
  /** Opens the bar, with a query and options when given; `byPerson` (Ctrl Shift F), its count is said. */
  open(query?: string, options?: Partial<TerminalMatchOptions>, byPerson?: boolean): void;
  close(): void;
  setQuery(query: string): void;
  toggle(key: keyof TerminalMatchOptions): void;
  /** Enter, Shift Enter, the arrows (`byPerson`), `find.next` / `find.prev`: opens the bar when closed. */
  go(forward: boolean, byPerson?: boolean): void;
  /** The add-on is there (xterm opened): the open search is run again on it. */
  attach(searcher: Searcher): void;
  /** xterm went (out of sight): its add-on with it. */
  detach(): void;
  /** The marks drawn again (the theme switched). */
  redraw(): void;
  dispose(): void;
}

export interface FindDeps {
  emit: (name: string, payload: unknown) => void;
  /** Says a count in the widget's polite region (paced there). */
  say: (text: string) => void;
  locale?: () => string | undefined;
}

export function createTerminalFind(deps: FindDeps): TerminalFind {
  const [state, setState] = createSignal<FindState>({ open: false, query: "", options: NO_MATCH_OPTIONS });
  const [results, setResults] = createSignal<FindResults | null>(null);
  let searcher: Searcher | null = null;
  let unsubscribe: (() => void) | null = null;
  /** A step of the person's waits for its count, to say it. */
  let sayNext = false;

  const invalid = () => invalidQuery(state().query, state().options);
  const countText = () => findCountText({ query: state().query, invalid: invalid(), results: results() }, deps.locale?.());

  const sendFind = throttle(() => { untrack(() => {
    const f = state();
    const payload: Record<string, unknown> = { query: f.query, options: { ...f.options }, open: f.open };
    const r = results();
    if (f.open && f.query !== "" && !invalid() && r) payload.count = r.count;
    deps.emit("find", payload);
  }); }, 250, true);

  const speak = () => {
    if (!sayNext || !state().open) return;
    const text = countText();
    if (text === "") return;
    sayNext = false;
    deps.say(text);
  };

  /** Searches again for the bar's query; `forward` null keeps the current match where it can. */
  const search = (forward: boolean | null) => {
    const f = state();
    if (!searcher) return;
    if (!f.open || f.query === "" || invalidQuery(f.query, f.options)) {
      searcher.clear();
      setResults(f.query === "" || !f.open ? null : { index: -1, count: 0 });
      speak();
      return;
    }
    searcher.step(f.query, f.options, forward ?? true, forward === null);
  };

  const put = (next: FindState, forward: boolean | null, byPerson: boolean) => {
    const before = state();
    const same = before.open === next.open && before.query === next.query && sameOptions(before.options, next.options);
    setState(next);
    if (byPerson) sayNext = true;
    if (!same) { setResults(null); sendFind(undefined); }
    search(forward);
  };

  const onResults = (r: FindResults) => {
    const prev = results();
    setResults({ index: r.index, count: r.count });
    if (prev?.count !== r.count) sendFind(undefined);
    speak();
  };

  return {
    state,
    invalid,
    results,
    countText,
    open(query, options, byPerson = false) {
      const f = state();
      put({ open: true, query: query ?? f.query, options: { ...f.options, ...options } }, null, byPerson);
    },
    close() {
      if (!state().open) return;
      sayNext = false;
      setState({ ...state(), open: false });
      searcher?.clear();
      setResults(null);
      sendFind(undefined);
    },
    setQuery(query) { put({ ...state(), query }, null, true); },
    toggle(key) {
      const f = state();
      put({ ...f, options: { ...f.options, [key]: !f.options[key] } }, null, true);
    },
    go(forward, byPerson = false) {
      if (!state().open) { setState({ ...state(), open: true }); sendFind(undefined); }
      if (byPerson) sayNext = true;
      search(forward);
    },
    attach(s) {
      unsubscribe?.();
      searcher = s;
      unsubscribe = s.onResults(onResults);
      if (state().open) search(null);
    },
    detach() {
      unsubscribe?.();
      unsubscribe = null;
      searcher = null;
      setResults(null);
    },
    redraw() {
      if (!searcher || !state().open) return;
      searcher.clear();
      search(null);
    },
    dispose() {
      sendFind.cancel();
      unsubscribe?.();
      unsubscribe = null;
      searcher = null;
    },
  };
}

function sameOptions(a: TerminalMatchOptions, b: TerminalMatchOptions): boolean {
  return a.caseSensitive === b.caseSensitive && a.wholeWord === b.wholeWord && a.regexp === b.regexp;
}
