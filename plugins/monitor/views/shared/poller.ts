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
// - `setAll` makes `processes` carry `all: true` (the computer's other processes); the Dashboard's
//   own poller (panels/health/poll.ts) never does.
// - `alerts` (thresholds, the alerts that hold, the day's events) every 10 s, as often as the
//   backend samples when the tab is not watched.
// - A failed read keeps the last good answer and says why in `errors`, cleared by the next answer.

import { asAddresses, asAlerts, asDisk, asHistory, asProcesses, type Addresses, type Alerts, type Disk, type History, type Processes, type Range } from "./answers.ts";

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

/** A failed read: the call's error message, or null when the answer had another shape. */
export interface PollError {
  message: string | null;
}

export interface PollerDeps {
  call(handler: string, args: Record<string, unknown>): Promise<unknown>;
  setTimer(fn: () => void, ms: number): unknown;
  clearTimer(handle: unknown): void;
}

/** The longest wait between two reads of `processes` while shown: well under the backend's 30 s. */
export const MAX_PROCESSES_MS = 10_000;
const MIN_MS = 2_000;

/** How often `alerts` is read. */
export const ALERTS_MS = 10_000;

const RANGE_BOUND: ReadonlySet<Source> = new Set(["processes", "history"]);

/** How long to wait before reading `source` again, from what the store holds. */
export function every(source: Source, s: Snapshot): number {
  const sample = Math.min(Math.max((s.processes?.intervalSeconds ?? 2) * 1000, MIN_MS), MAX_PROCESSES_MS);
  switch (source) {
    case "processes":
      return sample;
    case "history":
      return s.range === "10m" ? sample : s.range === "1h" ? 10_000 : 60_000;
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

interface Slot {
  timer: unknown;
  busy: boolean;
  /** A read was asked while one was running: run another when it ends. */
  again: boolean;
  /** Bumped when the range changes, so an answer for the old one is dropped. */
  generation: number;
}

export class Poller {
  readonly state: Snapshot;
  private readonly slots = new Map<Source, Slot>(SOURCES.map((s) => [s, { timer: null, busy: false, again: false, generation: 0 }]));
  private wanted = new Set<Source>();
  private paused = false;
  private all = false;
  private disposed = false;
  private readonly deps: PollerDeps;
  private readonly onChange: (source: Source) => void;

  constructor(deps: PollerDeps, range: Range, onChange: (source: Source) => void) {
    this.deps = deps;
    this.onChange = onChange;
    this.state = { range, processes: null, history: null, disk: null, addresses: null, alerts: null, errors: {} };
  }

  /** Polls exactly `sources` from now on; the new ones are read at once. */
  want(sources: Iterable<Source>): void {
    const next = new Set(sources);
    for (const s of this.wanted) if (!next.has(s)) this.stop(s);
    const added = [...next].filter((s) => !this.wanted.has(s));
    this.wanted = next;
    for (const s of added) this.read(s);
  }

  /** Changes the range and reads `processes` and `history` again at once. */
  setRange(range: Range): void {
    if (range === this.state.range) return;
    this.state.range = range;
    for (const s of RANGE_BOUND) {
      const slot = this.slot(s);
      slot.generation += 1;
      slot.busy = false;
      slot.again = false;
      if (this.wanted.has(s)) this.read(s);
    }
  }

  /**
   * Whether `processes` is read with `all: true` (the Processes page's "All processes"). Off, the
   * call carries no `all` so the backend stops reading the rest of the computer, and the others
   * of the last answer are dropped. A change reads `processes` again at once.
   */
  setAll(on: boolean): void {
    if (on === this.all) return;
    this.all = on;
    const slot = this.slot("processes");
    slot.generation += 1;
    slot.busy = false;
    slot.again = false;
    if (!on && this.state.processes) {
      const { others: _others, othersTotal: _total, ...rest } = this.state.processes;
      this.state.processes = rest;
    }
    if (this.wanted.has("processes")) this.read("processes");
  }

  /** Stops every timer (the tab is hidden). */
  pause(): void {
    this.paused = true;
    for (const s of SOURCES) this.stop(s);
  }

  /** Starts again, reading every wanted source at once. */
  resume(): void {
    if (!this.paused) return;
    this.paused = false;
    for (const s of this.wanted) this.read(s);
  }

  /** Reads `source` now (every wanted one when left out). */
  refresh(source?: Source): void {
    for (const s of source ? [source] : [...this.wanted]) this.read(s);
  }

  dispose(): void {
    this.disposed = true;
    this.pause();
  }

  private slot(s: Source): Slot {
    const slot = this.slots.get(s);
    if (!slot) throw new Error(`no slot ${s}`);
    return slot;
  }

  private stop(s: Source): void {
    const slot = this.slot(s);
    if (slot.timer !== null) this.deps.clearTimer(slot.timer);
    slot.timer = null;
  }

  private schedule(s: Source): void {
    this.stop(s);
    if (this.paused || this.disposed || !this.wanted.has(s)) return;
    const slot = this.slot(s);
    slot.timer = this.deps.setTimer(() => {
      slot.timer = null;
      this.read(s);
    }, every(s, this.state));
  }

  private read(s: Source): void {
    if (this.paused || this.disposed) return;
    const slot = this.slot(s);
    this.stop(s);
    if (slot.busy) {
      slot.again = true;
      return;
    }
    slot.busy = true;
    const generation = slot.generation;
    const args: Record<string, unknown> = RANGE_BOUND.has(s) ? { range: this.state.range } : {};
    if (s === "processes" && this.all) args.all = true;
    void this.deps.call(s, args).then(
      (answer) => { this.answered(s, generation, answer, null); },
      (e: unknown) => { this.answered(s, generation, null, e instanceof Error ? e.message : String(e)); },
    );
  }

  private answered(s: Source, generation: number, answer: unknown, failure: string | null): void {
    const slot = this.slot(s);
    if (generation !== slot.generation || this.disposed) return;
    slot.busy = false;
    if (failure === null) {
      const checked = CHECKS[s](answer);
      if (checked === null) {
        this.state.errors[s] = { message: null };
      } else {
        (this.state as unknown as Record<Source, unknown>)[s] = checked;
        delete this.state.errors[s];
      }
    } else {
      this.state.errors[s] = { message: failure };
    }
    this.onChange(s);
    if (slot.again) {
      slot.again = false;
      this.read(s);
    } else {
      this.schedule(s);
    }
  }
}
