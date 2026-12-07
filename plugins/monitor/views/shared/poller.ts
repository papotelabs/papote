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

import { createPoller, type Poller as SourcePoller } from "@papote/plugin/view";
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

export class Poller {
  readonly state: Snapshot;
  /** One SDK poller per source: it times the reads, never overlaps them and drops an overtaken answer. */
  private readonly polls: ReadonlyMap<Source, SourcePoller>;
  private wanted = new Set<Source>();
  private all = false;
  private paused = false;
  private readonly deps: PollerDeps;
  private readonly onChange: (source: Source) => void;

  constructor(deps: PollerDeps, range: Range, onChange: (source: Source) => void) {
    this.deps = deps;
    this.onChange = onChange;
    this.state = { range, processes: null, history: null, disk: null, addresses: null, alerts: null, errors: {} };
    this.polls = new Map(SOURCES.map((s) => [s, this.make(s)]));
  }

  /** Polls exactly `sources` from now on; the new ones are read at once. */
  want(sources: Iterable<Source>): void {
    const next = new Set(sources);
    for (const s of this.wanted) if (!next.has(s)) this.poll(s).stop();
    const added = [...next].filter((s) => !this.wanted.has(s));
    this.wanted = next;
    for (const s of added) this.poll(s).start();
  }

  /** Changes the range and reads `processes` and `history` again at once. */
  setRange(range: Range): void {
    if (range === this.state.range) return;
    this.state.range = range;
    for (const s of RANGE_BOUND) this.poll(s).invalidate();
  }

  /**
   * Whether `processes` is read with `all: true` (the Processes page's "All processes"). Off, the
   * call carries no `all` so the backend stops reading the rest of the computer, and the others
   * of the last answer are dropped. A change reads `processes` again at once.
   */
  setAll(on: boolean): void {
    if (on === this.all) return;
    this.all = on;
    if (!on && this.state.processes) {
      const { others: _others, othersTotal: _total, ...rest } = this.state.processes;
      this.state.processes = rest;
    }
    this.poll("processes").invalidate();
  }

  /** Stops every timer (the tab is hidden). */
  pause(): void {
    this.paused = true;
    for (const p of this.polls.values()) p.setVisible(false);
  }

  /** Starts again, reading every wanted source at once. */
  resume(): void {
    if (!this.paused) return;
    this.paused = false;
    for (const p of this.polls.values()) p.setVisible(true);
  }

  /** Reads `source` now (every wanted one when left out). */
  refresh(source?: Source): void {
    for (const s of source ? [source] : [...this.wanted]) this.poll(s).refresh();
  }

  dispose(): void {
    for (const p of this.polls.values()) p.stop();
  }

  private poll(s: Source): SourcePoller {
    const poll = this.polls.get(s);
    if (!poll) throw new Error(`no poller for ${s}`);
    return poll;
  }

  private make(s: Source): SourcePoller {
    return createPoller<unknown>({
      read: () => {
        const args: Record<string, unknown> = RANGE_BOUND.has(s) ? { range: this.state.range } : {};
        if (s === "processes" && this.all) args.all = true;
        return this.deps.call(s, args);
      },
      onAnswer: (answer) => { this.answered(s, answer, null); },
      onError: (e) => { this.answered(s, null, e instanceof Error ? e.message : String(e)); },
      everyMs: () => every(s, this.state),
      timers: { set: (fn, ms) => this.deps.setTimer(fn, ms), clear: (handle) => { this.deps.clearTimer(handle); } },
    });
  }

  private answered(s: Source, answer: unknown, failure: string | null): void {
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
  }
}
