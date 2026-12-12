// The tab's polling store: reads the backend's handlers on timers and keeps their last answers.
//
// - The frame says which sources it wants (`want`): the header's (`processes`, `addresses`) plus
//   the page's own. A source newly wanted is read at once; one no longer wanted stops.
// - `processes` is read every `intervalSeconds` of its last answer, kept within 2 to 10 s: a call
//   to `processes` or `history` keeps the backend sampling fast for 30 s (plugin.rs,
//   `WATCHED_FOR`), so the views must call one at least that often while the tab is shown.
// - `pause()` while the tab is hidden stops every timer; `resume()` reads every wanted source at once.
// - `setRange` reads the range-bound sources (`processes`, `history`) again at once; an answer
//   for an older range is dropped.
// - `setAll` makes `processes` carry `all: true` (the computer's other processes) once every 10 s
//   (`OTHERS_MS`), the reads between keeping the last list; the Dashboard's own poller
//   (panels/health/poll.ts) never does.
// - `history` returns its whole window, so it is read every 10 s (60 s on 24 h), not at the
//   sample pace.
// - `alerts` (thresholds, the alerts that hold, the day's events) every 10 s, as often as the
//   backend samples when the tab is not watched.
// - A failed read keeps the last good answer and says why in `errors`, cleared by the next answer.

import { asAddresses, asAlerts, asDisk, asHistory, asProcesses, type Addresses, type Alerts, type Disk, type History, type Processes, type Range } from "./answers.ts";
import { SourceStore, type PollError, type PollerDeps } from "./store.ts";

export type { PollError, PollerDeps } from "./store.ts";

export type Source = "processes" | "history" | "disk" | "addresses" | "alerts";
export const SOURCES: readonly Source[] = ["processes", "history", "disk", "addresses", "alerts"];

export interface Snapshot {
  range: Range;
  processes: Processes | null;
  history: History | null;
  disk: Disk | null;
  addresses: Addresses | null;
  alerts: Alerts | null;
  /** Why the last read of a source failed; absent once one succeeds. */
  errors: Partial<Record<Source, PollError>>;
}

/** The longest wait between two reads of `processes` while shown: well under the backend's 30 s. */
export const MAX_PROCESSES_MS = 10_000;
const MIN_MS = 2_000;

/** How often `alerts` is read. */
export const ALERTS_MS = 10_000;

const RANGE_BOUND: ReadonlySet<Source> = new Set(["processes", "history"]);

/**
 * How often `processes` carries `all: true` ("All processes"): the other processes are hundreds of
 * rows and change slowly, so they come every 10 s and the reads between keep the last list. The
 * backend reads them about as often (`OTHERS_EVERY` in backend/src/plugin.rs).
 */
export const OTHERS_MS = 10_000;

/** `history` returns the whole window: every 10 s on 10 min and 1 h (not at the sample pace), every 60 s on 24 h. */
const historyEvery = (range: Snapshot["range"]): number => (range === "24h" ? 60_000 : 10_000);

/** How long to wait before reading `source` again, from what the store holds. */
export function every(source: Source, s: Snapshot): number {
  const sample = Math.min(Math.max((s.processes?.intervalSeconds ?? 2) * 1000, MIN_MS), MAX_PROCESSES_MS);
  switch (source) {
    case "processes":
      return sample;
    case "history":
      return historyEvery(s.range);
    case "disk":
      return s.disk === null || s.disk.measuring === true ? 5_000 : 60_000;
    case "addresses":
      return 60_000;
    case "alerts":
      return ALERTS_MS;
  }
}

const CHECKS: { [K in Source]: (v: unknown) => Snapshot[K] | null } = {
  processes: asProcesses,
  history: asHistory,
  disk: asDisk,
  addresses: asAddresses,
  alerts: asAlerts,
};

export class Poller {
  readonly state: Snapshot;
  private readonly store: SourceStore<Source>;
  private all = false;
  /** Reads of `processes` left before the next one carries `all: true`; 0: this one does. */
  private othersIn = 0;

  constructor(deps: PollerDeps, range: Range, onChange: (source: Source) => void) {
    this.state = { range, processes: null, history: null, disk: null, addresses: null, alerts: null, errors: {} };
    this.store = new SourceStore<Source>(deps, this.state, {
      sources: SOURCES,
      args: (s) => this.args(s),
      check: (s, answer) => this.check(s, answer),
      everyMs: (s) => every(s, this.state),
      changed: onChange,
    });
  }

  /** Polls exactly `sources` from now on; the new ones are read at once. */
  want(sources: Iterable<Source>): void {
    this.store.want(sources);
  }

  /** Changes the range and reads `processes` and `history` again at once. */
  setRange(range: Range): void {
    if (range === this.state.range) return;
    this.state.range = range;
    for (const s of RANGE_BOUND) this.store.invalidate(s);
  }

  /**
   * Whether `processes` is read with `all: true` (the Processes page's "All processes"). Off, the
   * call carries no `all` so the backend stops reading the rest of the computer, and the others
   * of the last answer are dropped. A change reads `processes` again at once.
   */
  setAll(on: boolean): void {
    if (on === this.all) return;
    this.all = on;
    this.othersIn = 0;
    if (!on && this.state.processes) {
      const { others: _others, othersTotal: _total, ...rest } = this.state.processes;
      this.state.processes = rest;
    }
    this.store.invalidate("processes");
  }

  /** Stops every timer (the tab is hidden). */
  pause(): void {
    this.store.pause();
  }

  /** Starts again, reading every wanted source at once. */
  resume(): void {
    this.store.resume();
  }

  /** Reads `source` now (every wanted one when left out). */
  refresh(source?: Source): void {
    this.store.refresh(source);
  }

  dispose(): void {
    this.store.dispose();
  }

  private args(s: Source): Record<string, unknown> {
    const args: Record<string, unknown> = RANGE_BOUND.has(s) ? { range: this.state.range } : {};
    if (s === "processes" && this.othersDue()) args.all = true;
    return args;
  }

  /** Whether this read of `processes` asks for the other processes: one read in every `OTHERS_MS`. */
  private othersDue(): boolean {
    if (!this.all) return false;
    const due = this.othersIn <= 0;
    this.othersIn = due ? Math.ceil(OTHERS_MS / every("processes", this.state)) - 1 : this.othersIn - 1;
    return due;
  }

  private check(s: Source, answer: unknown): unknown {
    const checked = CHECKS[s](answer);
    if (s === "processes" && this.all && checked !== null && (checked as Processes).others === undefined) {
      // A read between two of the others: keep the last list.
      const { others, othersTotal } = this.state.processes ?? {};
      if (others) Object.assign(checked, { others, othersTotal });
    }
    return checked;
  }
}
