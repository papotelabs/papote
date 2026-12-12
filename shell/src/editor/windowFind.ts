// The find bar on a huge file (wiki: Code editor widget, "The find bar", window mode; Files
// plugin, "Find in one file"): it searches the whole file on disk, not the page, by asking
// `<source>.find` again and again with the backend's `cursor`, each answer a slice of the scan.
// The count reads "so far" until the scan is done; next and previous load the page that holds
// the match. A new query or option starts a new scan and the old one's answers are dropped;
// closing the bar stops asking. Replace is off: the window is read-only.

import { EditorSelection } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import type { EditorFindMatch, EditorFindResult, FindOptions } from "@papote/plugin";
import { createEffect, createMemo, on, onCleanup } from "solid-js";
import { createStore, produce } from "solid-js/store";
import { isRecord } from "../api/patch";
import type { EditorDocument } from "./document";
import { invalidRegexp, MAX_MATCHES, setFindMarks, thinned, type FindEngine, type FindModel } from "./find";
import { isLive } from "./liveView";
import { lineColOf, offsetOf } from "./reveal";
import { BadAnswer, errorOf, loadDocument } from "./session";
import { t } from "./strings";
import { throttle } from "./throttle";
import { withLines } from "./window";

/** How long typing settles before a scan starts (each scan costs the serial backend). */
const SCAN_DELAY_MS = 200;

export interface WindowFindProps {
  doc: EditorDocument;
  view: EditorView;
  model: FindModel;
  /** Rises when the selection moves. */
  selTick: () => number;
  onFind: (payload: { query: string; options: FindOptions; open: boolean; count?: number; done?: boolean }) => void;
}

interface Scan {
  matches: EditorFindMatch[];
  done: boolean;
  capped: boolean;
  /** File lines scanned so far. */
  scanned: number;
  failure: string | null;
  /** The backend could not compile the query (`bad-query`). */
  refused: boolean;
}

const IDLE: Scan = { matches: [], done: true, capped: false, scanned: 0, failure: null, refused: false };

/** A position as `[line, col]`, compared line first. */
function before(a: { line: number; col: number }, b: { line: number; col: number }): boolean {
  return a.line < b.line || (a.line === b.line && a.col < b.col);
}

/** The first match after `at` (strictly), or -1. Matches are in file order. */
export function nextMatch(matches: readonly EditorFindMatch[], at: { line: number; col: number }): number {
  let lo = 0;
  let hi = matches.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    const m = matches[mid];
    if (m && before(at, { line: m.line, col: m.from })) hi = mid;
    else lo = mid + 1;
  }
  return lo < matches.length ? lo : -1;
}

/** The last match before `at` (strictly), or -1. */
export function previousMatch(matches: readonly EditorFindMatch[], at: { line: number; col: number }): number {
  let lo = 0;
  let hi = matches.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    const m = matches[mid];
    if (m && before({ line: m.line, col: m.from }, at)) lo = mid + 1;
    else hi = mid;
  }
  return lo - 1;
}

/** The index of the match exactly from `a` to `b` (one line), -1 when none. */
export function matchAt(matches: readonly EditorFindMatch[], a: { line: number; col: number }, b: { line: number; col: number }): number {
  if (a.line !== b.line) return -1;
  const i = nextMatch(matches, { line: a.line, col: a.col - 1 });
  const m = i >= 0 ? matches[i] : undefined;
  return m?.line === a.line && m.from === a.col && m.to === b.col ? i : -1;
}

/** `.find`'s answer, checked. */
export function readFind(value: unknown): EditorFindResult {
  if (!isRecord(value)) throw new BadAnswer("find answered no object.");
  const { version, matches, done, cursor, scanned } = value;
  if (typeof version !== "string" || !Array.isArray(matches) || typeof done !== "boolean") {
    throw new BadAnswer("find's answer lacks version, matches or done.");
  }
  const count = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0;
  const list = matches.filter((m): m is EditorFindMatch => isRecord(m) && count(m.line) && m.line >= 1 && count(m.from) && count(m.to) && m.to >= m.from);
  const out: EditorFindResult = { version, matches: list, done, scanned: count(scanned) ? scanned : 0 };
  if (typeof cursor === "string") out.cursor = cursor;
  if (!done && out.cursor === undefined) throw new BadAnswer("find's answer is not done and has no cursor.");
  return out;
}

export function createWindowFind(props: WindowFindProps): FindEngine {
  const [scan, setScan] = createStore<Scan>({ ...IDLE, matches: [] });
  let scanId = 0;
  /** Next was asked past the matches found so far: go when more come. */
  let waitingNext = false;
  const lines = () => props.doc.info.page?.lines ?? 1;
  const localInvalid = () => invalidRegexp(props.model);
  const invalid = () => localInvalid() || scan.refused;

  /** One page of the scan: its answer, or null when the scan stops (superseded, failed, or the document changed). */
  const page = async (id: number, version: string, query: string, options: FindOptions, cursor: string | undefined): Promise<EditorFindResult | null> => {
    const doc = props.doc;
    let answer: EditorFindResult;
    try {
      const args = { path: doc.path, version, query, options, ...(cursor === undefined ? {} : { cursor }) };
      answer = readFind(await doc.call(`${doc.source}.find`, args));
    } catch (error) {
      if (id !== scanId) return null;
      const { code, message } = errorOf(error);
      if (code === "changed") void loadDocument(doc);
      else setScan({ done: true, failure: code === "bad-query" ? null : message, refused: code === "bad-query" });
      return null;
    }
    if (id !== scanId) return null;
    if (answer.version !== version) {
      void loadDocument(doc);
      return null;
    }
    return answer;
  };
  /** The matches of a page, as many as the cap leaves room for. */
  const take = (answer: EditorFindResult) => {
    const room = MAX_MATCHES - scan.matches.length;
    const capped = answer.matches.length > room;
    setScan(produce((s) => {
      for (const m of answer.matches.slice(0, room)) s.matches.push(m);
      s.scanned = Math.max(s.scanned, answer.scanned);
      s.capped = capped;
      s.done = answer.done || capped;
    }));
  };
  const run = async (id: number, query: string, options: FindOptions) => {
    const version = props.doc.file?.version;
    if (version === undefined) return;
    let cursor: string | undefined;
    for (;;) {
      const answer = await page(id, version, query, options, cursor);
      if (!answer) return;
      take(answer);
      if (waitingNext) goNext();
      if (scan.done) return;
      if (answer.cursor === cursor) {
        // The backend answered the same place again: asking once more would never end.
        setScan({ done: true, failure: t("find.stuck") });
        return;
      }
      cursor = answer.cursor;
    }
  };

  // Called from the query's effect and the scan's own loop, not a tracking scope.
  /* eslint-disable solid/reactivity -- callbacks, as an onClick is */
  const start = throttle(({ query, options }: { query: string; options: FindOptions }) => {
    const id = ++scanId;
    void run(id, query, options);
  }, SCAN_DELAY_MS, false);

  // A new query or option: the old scan's answers are dropped; the first match after the cursor
  // is selected as soon as it is found, as typing in the buffer's bar does.
  createEffect(on(() => [props.model.query, props.model.options.caseSensitive, props.model.options.wholeWord, props.model.options.regexp] as const, ([query, caseSensitive, wholeWord, regexp]) => {
    scanId += 1;
    start.cancel();
    const searching = query !== "" && !localInvalid();
    setScan({ matches: [], done: !searching, capped: false, scanned: 0, failure: null, refused: false });
    waitingNext = searching;
    if (searching) start({ query, options: { caseSensitive, wholeWord, regexp } });
  }));
  onCleanup(() => {
    scanId += 1;
    start.cancel();
  });

  const selection = () => {
    props.selTick();
    const main = props.view.state.selection.main;
    return { from: lineColOf(props.view.state, main.from), to: lineColOf(props.view.state, main.to) };
  };
  const current = createMemo(() => {
    const s = selection();
    return matchAt(scan.matches, s.from, s.to);
  });

  /** The match a jump is loading the page for: the next go starts from it, not the old selection. */
  let aiming: EditorFindMatch | null = null;
  /** Where next and previous start: the match being jumped to, else the selection (on a match or not). */
  const origin = () => {
    if (aiming) return { at: { line: aiming.line, col: aiming.from }, onMatch: true };
    return { at: selection().from, onMatch: current() >= 0 };
  };
  const jump = (m: EditorFindMatch) => {
    aiming = m;
    void withLines(props.doc, m.line, m.line, () => {
      if (aiming === m) aiming = null;
      const v = props.view;
      if (!isLive(v)) return;
      const from = offsetOf(v.state, { line: m.line, col: m.from });
      const to = offsetOf(v.state, { line: m.line, col: m.to });
      v.dispatch({ selection: EditorSelection.single(from, to), effects: EditorView.scrollIntoView(from, { y: "center" }), userEvent: "select.search" });
    }).finally(() => { if (aiming === m) aiming = null; });
  };
  function goNext(): void {
    const { at, onMatch } = origin();
    const i = nextMatch(scan.matches, onMatch ? at : { line: at.line, col: at.col - 1 });
    const wrapped = scan.done ? scan.matches[0] : undefined;
    const hit = i >= 0 ? scan.matches[i] : wrapped;
    waitingNext = hit === undefined && !scan.done;
    if (hit) jump(hit);
  }
  /* eslint-enable solid/reactivity */
  const goPrevious = () => {
    waitingNext = false;
    const i = previousMatch(scan.matches, origin().at);
    const hit = scan.matches[i >= 0 ? i : scan.matches.length - 1];
    if (hit) jump(hit);
  };

  // The marks of the matches on the page, in the page's offsets.
  createEffect(() => {
    const page = props.doc.info.page;
    const cur = current();
    const v = props.view;
    if (!page) return;
    const ranges: { from: number; to: number }[] = [];
    let currentRange = -1;
    scan.matches.forEach((m, i) => {
      if (m.line < page.from || m.line > page.to) return;
      if (i === cur) currentRange = ranges.length;
      ranges.push({ from: offsetOf(v.state, { line: m.line, col: m.from }), to: offsetOf(v.state, { line: m.line, col: m.to }) });
    });
    v.dispatch({ effects: setFindMarks.of({ ranges, current: currentRange }) });
  });
  onCleanup(() => { props.view.dispatch({ effects: setFindMarks.of({ ranges: [], current: -1 }) }); });

  createEffect(() => {
    const payload = { query: props.model.query, options: { ...props.model.options }, open: true };
    props.onFind(invalid() || props.model.query === "" ? payload : { ...payload, count: scan.matches.length, done: scan.done });
  });

  const ruler = createMemo(() => {
    const total = Math.max(1, lines());
    const cur = scan.matches[current()];
    return { marks: thinned(scan.matches.map((m) => (m.line - 1) / total)), current: cur ? (cur.line - 1) / total : null };
  });

  return {
    invalid,
    total: () => scan.matches.length,
    capped: () => scan.capped,
    current,
    progress: () => (scan.done ? null : Math.min(1, scan.scanned / Math.max(1, lines()))),
    failure: () => scan.failure,
    ruler,
    changed: () => undefined,
    go(forward) {
      if (props.model.query === "" || invalid()) return;
      if (forward) goNext();
      else goPrevious();
    },
    canReplace: () => false,
    replaceNext: () => undefined,
    replaceAll: () => undefined,
  };
}
