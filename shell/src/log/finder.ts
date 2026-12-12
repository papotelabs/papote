// Find in a log (wiki: Log widget, "Find and filter"): the matches of the find bar's query in the
// lines shown (the filter's, when one is set), counted in the shell with the editor's matcher
// (match.ts), at most 10,000 ("10,000+"). Kept as lines arrive: new lines are searched once, open
// lines again, matches on dropped lines leave from the front (the current one with them), and
// room freed under the cap is filled from where the scan stopped. Pure: no DOM, no Solid.

import type { LogMatchOptions } from "@papote/plugin";
import type { SearchQuery } from "@codemirror/search";
import { MAX_MATCHES } from "../editor/find";
import { shownText } from "./copy";
import { compile, isQuery, lowerBound, matchLines, NO_OPTIONS, type Compiled, type LineMatch, type LineSource } from "./match";

export interface FindState {
  open: boolean;
  query: string;
  options: LogMatchOptions;
}

export const FIND_CLOSED: FindState = Object.freeze({ open: false, query: "", options: NO_OPTIONS });

const byPlace = (m: LineMatch) => m.line;

export class LogFinder {
  private compiled: Compiled = null;
  private list: LineMatch[] = [];
  private head = 0;
  private scannedTo = 0;
  private epoch = -1;
  private openAt: number[] = [];
  private capped = false;
  private currentMatch: LineMatch | null = null;
  /** Rises each time the matches or the current one change, for the drawing. */
  version = 0;
  /** Set by {@link restart}: the next {@link update} answers a change, even for no query or an invalid one. */
  private pending = false;

  constructor(private readonly ansi: () => boolean = () => true, private readonly max = MAX_MATCHES) {}

  get invalid(): boolean { return this.compiled === "invalid"; }
  get active(): boolean { return isQuery(this.compiled); }
  /** Matches found, at most the cap. */
  get total(): number { return this.list.length - this.head; }
  /** More than the cap: "10,000+". */
  get overflow(): boolean { return this.capped; }
  get current(): LineMatch | null { return this.currentMatch; }
  /** The current match's index, -1 when none. */
  get currentIndex(): number {
    const c = this.currentMatch;
    if (!c) return -1;
    for (let i = lowerBound(this.list, c.line, byPlace, this.head); i < this.list.length; i += 1) {
      const m = this.list[i];
      if (m?.line !== c.line) break;
      if (m.from === c.from) return i - this.head;
    }
    return -1;
  }

  /** A new query or options: searched again from the oldest line at the next {@link update}. */
  set(query: string, options: LogMatchOptions): void {
    this.compiled = compile(query, options);
    this.restart();
  }

  /** The lines shown changed (the filter): searched again. */
  restart(): void {
    this.list = [];
    this.head = 0;
    this.openAt = [];
    this.scannedTo = 0;
    this.capped = false;
    this.currentMatch = null;
    this.epoch = -1;
    this.version += 1;
    this.pending = true;
  }

  /** The match at `i`. */
  at(i: number): LineMatch | undefined {
    return this.list[this.head + i];
  }

  /** The matches in line `n`. */
  inLine(n: number): LineMatch[] {
    const out: LineMatch[] = [];
    for (let i = lowerBound(this.list, n, byPlace, this.head); i < this.list.length; i += 1) {
      const m = this.list[i];
      if (m?.line !== n) break;
      out.push(m);
    }
    return out;
  }

  /**
   * Brings the matches up to `src`; `shown` says whether a line is shown (the filter). Answers
   * whether they changed.
   */
  update(src: LineSource, shown: (n: number) => boolean = () => true): boolean {
    const q = this.compiled;
    let changed = this.pending;
    this.pending = false;
    if (!isQuery(q)) return changed;
    if (this.restartIfStale(src)) changed = true;
    if (this.dropFront(src)) changed = true;
    const again = this.removeOpen(src);
    if (this.search(src, q, shown, again)) changed = true;
    if (this.head > 4096 && this.head * 2 > this.list.length) {
      this.list = this.list.slice(this.head);
      this.head = 0;
    }
    if (changed) this.version += 1;
    return changed;
  }

  /** Starts over when the lines were cleared or shrank. */
  private restartIfStale(src: LineSource): boolean {
    if (src.epoch === this.epoch && src.total >= this.scannedTo) return false;
    this.list = [];
    this.head = 0;
    this.openAt = [];
    this.capped = false;
    this.currentMatch = null;
    this.scannedTo = src.first - 1;
    this.epoch = src.epoch;
    return true;
  }

  /** Lets the matches on lines the buffer dropped leave from the front (the current one with them). */
  private dropFront(src: LineSource): boolean {
    let dropped = false;
    while (this.head < this.list.length && (this.list[this.head]?.line ?? 0) < src.first) {
      if (this.list[this.head] === this.currentMatch) this.currentMatch = null;
      this.head += 1;
      dropped = true;
    }
    return dropped;
  }

  /** Open lines may have grown: their matches go and they are searched again. Answers those lines. */
  private removeOpen(src: LineSource): number[] {
    const again = this.openAt.filter((n) => n >= src.first && n <= this.scannedTo);
    for (const n of again) {
      const i = lowerBound(this.list, n, byPlace, this.head);
      let j = i;
      while (this.list[j]?.line === n) j += 1;
      if (j > i) {
        if (this.currentMatch?.line === n) this.currentMatch = null;
        this.list.splice(i, j - i);
        this.capped = false;
      }
    }
    return again;
  }

  /** Searches the lines not yet searched, and `again`; answers whether the matches changed. */
  private search(src: LineSource, q: SearchQuery, shown: (n: number) => boolean, again: readonly number[]): boolean {
    const room = this.max - this.total;
    const from = Math.max(src.first, this.scannedTo + 1);
    // Open lines are kept whether shown or not: one hidden now may show once it has grown.
    const candidates = [...again];
    for (let n = from; n <= src.total; n += 1) candidates.push(n);
    const batch = candidates.filter((n) => shown(n));
    if (batch.length > 0 && room > 0) return this.searchBatch(src, q, candidates, batch, room, again.length > 0);
    if (room <= 0 && from <= src.total) {
      this.capped = true;
    } else if (batch.length === 0) {
      this.openAt = candidates.filter((n) => src.isOpen(n));
      this.scannedTo = Math.max(this.scannedTo, src.total);
      this.capped = false;
    }
    return false;
  }

  private searchBatch(src: LineSource, q: SearchQuery, candidates: readonly number[], batch: readonly number[], room: number, searchedAgain: boolean): boolean {
    const texts = batch.map((n) => { const l = src.line(n); return l ? shownText(l, this.ansi()) : ""; });
    const found = matchLines(texts, batch, q, room + 1);
    let keep = found;
    let scanned = src.total;
    this.capped = false;
    if (found.length > room) {
      // Full: the line the cap cut through is searched again once there is room.
      const cut = found[room]?.line ?? src.total;
      keep = found.filter((m) => m.line < cut);
      scanned = cut - 1;
      this.capped = true;
    }
    for (const m of keep) {
      if (m.line <= this.scannedTo) this.list.splice(lowerBound(this.list, m.line + 1, byPlace, this.head), 0, m);
      else this.list.push(m);
    }
    this.openAt = candidates.filter((n) => n <= scanned && src.isOpen(n));
    this.scannedTo = Math.max(this.scannedTo, scanned);
    return keep.length > 0 || searchedAgain;
  }

  /**
   * Moves to the next (or previous) match: after the current one, or from line `from` when there
   * is none (the first line on screen), wrapping. Answers the match, or null when there is none.
   */
  go(forward: boolean, from: number): LineMatch | null {
    const total = this.total;
    if (total === 0) return null;
    let i = this.currentIndex;
    if (i < 0) {
      const at = lowerBound(this.list, from, byPlace, this.head) - this.head;
      i = forward ? at : at - 1;
    } else i += forward ? 1 : -1;
    i = ((i % total) + total) % total;
    this.currentMatch = this.at(i) ?? null;
    this.version += 1;
    return this.currentMatch;
  }

  /** Forgets the current match (the bar closed). */
  unsetCurrent(): void {
    if (this.currentMatch === null) return;
    this.currentMatch = null;
    this.version += 1;
  }
}
