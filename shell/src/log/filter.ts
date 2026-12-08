// The filter of a log (wiki: Log widget, "Find and filter"): which held lines are shown, by text
// (the find bar's matcher: case-insensitive substring by default, match case, whole word, regular
// expression) and by level (a line without one counts as `info`; no level set shows them all).
// The index of shown lines is kept as lines arrive, not recomputed per append: new lines are
// tested once, the open lines (which may still grow) again, dropped lines leave from the front,
// and a `clear` starts it over. Line numbers stay the lines' own. Pure: no DOM, no Solid.

import type { LogLevel, LogMatchOptions } from "@papote/plugin";
import { shownText } from "./copy";
import { compile, isQuery, linesMatching, lowerBound, matchLines, NO_OPTIONS, type Compiled, type LineSource } from "./match";

export const LEVELS: readonly LogLevel[] = ["error", "warn", "info", "debug", "trace"];

export interface FilterState {
  text: string;
  options: LogMatchOptions;
  /** The levels shown; empty: every level. */
  levels: readonly LogLevel[];
}

export const NO_FILTER: FilterState = Object.freeze({ text: "", options: NO_OPTIONS, levels: [] });

const identity = (n: number) => n;

export class LogFilter {
  private state: FilterState = NO_FILTER;
  private query: Compiled = null;
  private levelSet = new Set<LogLevel>();
  private shownLines: number[] = [];
  private head = 0;
  private scannedTo = 0;
  private epoch = -1;
  /** Lines open when they were tested: tested again, since they may have grown. */
  private openAt: number[] = [];
  /** Rises each time the shown lines change, for the drawing. */
  version = 0;
  /** Set by {@link set}: the next {@link update} answers a change, even for no filter or an invalid one. */
  private pending = false;

  constructor(private readonly ansi: () => boolean = () => true) {}

  get filter(): FilterState { return this.state; }
  /** Whether a filter is set (a valid text or a level): else every held line shows. */
  get active(): boolean { return isQuery(this.query) || this.levelSet.size > 0; }
  /** The text is a regular expression that does not compile: only the levels apply. */
  get invalid(): boolean { return this.query === "invalid"; }
  /** Lines shown, when active. */
  get count(): number { return this.shownLines.length - this.head; }

  /** Sets the filter; the index is built again at the next {@link update}. */
  set(next: FilterState): void {
    this.state = { text: next.text, options: { ...next.options }, levels: [...next.levels] };
    this.query = compile(next.text, next.options);
    this.levelSet = new Set(next.levels);
    this.reset(0);
    this.epoch = -1;
    this.pending = true;
  }

  /** Brings the index up to `src`: answers whether the lines shown changed. */
  update(src: LineSource): boolean {
    let changed = this.pending;
    this.pending = false;
    if (!this.active) return changed;
    if (this.restartIfStale(src)) changed = true;
    if (this.dropFront(src)) changed = true;
    if (this.scan(src)) changed = true;
    if (this.head > 4096 && this.head * 2 > this.shownLines.length) {
      this.shownLines = this.shownLines.slice(this.head);
      this.head = 0;
    }
    if (changed) this.version += 1;
    return changed;
  }

  /** Starts the index over when the lines were cleared or shrank. */
  private restartIfStale(src: LineSource): boolean {
    if (src.epoch === this.epoch && src.total >= this.scannedTo) return false;
    this.reset(src.first - 1);
    this.epoch = src.epoch;
    return true;
  }

  /** Lets the shown lines the buffer dropped leave from the front. */
  private dropFront(src: LineSource): boolean {
    let dropped = false;
    while (this.head < this.shownLines.length && (this.shownLines[this.head] ?? 0) < src.first) {
      this.head += 1;
      dropped = true;
    }
    return dropped;
  }

  /** Tests the lines not yet tested and the open ones again; answers whether there was any. */
  private scan(src: LineSource): boolean {
    const again = this.openAt.filter((n) => n >= src.first && n <= this.scannedTo);
    for (const n of again) {
      const i = lowerBound(this.shownLines, n, identity, this.head);
      if (this.shownLines[i] === n) this.shownLines.splice(i, 1);
    }
    const from = Math.max(src.first, this.scannedTo + 1);
    const batch = [...again];
    for (let n = from; n <= src.total; n += 1) batch.push(n);
    if (batch.length === 0) return false;
    const hit = this.test(src, batch);
    this.openAt = [];
    for (const n of batch) {
      if (src.isOpen(n)) this.openAt.push(n);
      if (!hit.has(n)) continue;
      if (n <= this.scannedTo) this.shownLines.splice(lowerBound(this.shownLines, n, identity, this.head), 0, n);
      else this.shownLines.push(n);
    }
    this.scannedTo = src.total;
    return true;
  }

  /** The `i`th shown line's number. */
  lineAt(i: number): number | undefined {
    return this.shownLines[this.head + i];
  }

  /** The index of line `n` among those shown, or of the first shown after it. */
  indexOf(n: number): number {
    return lowerBound(this.shownLines, n, identity, this.head) - this.head;
  }

  /** Whether line `n` is shown. */
  has(n: number): boolean {
    return this.shownLines[this.head + this.indexOf(n)] === n;
  }

  /** Whether `line`'s text and level pass (for a single line, outside the index). */
  passes(level: LogLevel | undefined, text: string): boolean {
    if (this.levelSet.size > 0 && !this.levelSet.has(level ?? "info")) return false;
    return !(isQuery(this.query)) || linesMatching([text], [0], this.query).size > 0;
  }

  /** The lines of `batch` that pass. */
  private test(src: LineSource, batch: readonly number[]): Set<number> {
    const levelled = batch.filter((n) => {
      const line = src.line(n);
      return line !== undefined && (this.levelSet.size === 0 || this.levelSet.has(line.level ?? "info"));
    });
    if (!(isQuery(this.query))) return new Set(levelled);
    const texts = levelled.map((n) => {
      const line = src.line(n);
      return line ? shownText(line, this.ansi()) : "";
    });
    return linesMatching(texts, levelled, this.query);
  }

  private reset(scannedTo: number): void {
    this.shownLines = [];
    this.head = 0;
    this.openAt = [];
    this.scannedTo = scannedTo;
    this.version += 1;
  }
}

let compiledFor: { state: FilterState; query: Compiled } | null = null;

/** The filter's text matches in a line's shown text (highlighted when drawn), at most 200. */
export function filterRanges(filter: FilterState, text: string): { from: number; to: number }[] {
  if (compiledFor?.state !== filter) compiledFor = { state: filter, query: compile(filter.text, filter.options) };
  const q = compiledFor.query;
  if (!isQuery(q)) return [];
  return matchLines([text], [0], q, 200).map((m) => ({ from: m.from, to: m.to }));
}
