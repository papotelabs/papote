// The panel's polling, slower than the tab's (shared/poller.ts): the panel may stay open on the
// Dashboard all day, so it reads what a glance needs and no more.
//
// - `alerts` every 10 s (`ALERTS_MS`): the alert line is the panel's news, and reading it costs the
//   backend nothing (it does not mark the sampler watched).
// - `processes` and `history` together every 60 s, with `watch: false`: the backend does not count
//   the call as a view watching (plugin.rs, `WATCHED_FOR`), so an open panel never keeps the
//   sampler fast. Both are read at once when the set of alerts that hold changes, so the rows
//   agree with the alert line.
// - Until the backend has sampled once (`sampledAt` null), the usage again after 3 s.
// - `disk` every 60 s, every 5 s until the first measurement; it does not mark the sampler.
// - Only the sources the shown rows need; nothing while the panel is hidden, all at once on return.
// - A failed read keeps the last good answer and says why in `errors`.

import { asAlerts, asDisk, asHistory, asProcesses, type Range } from "../../shared/answers.ts";
import { ALERTS_MS, type PollError, type PollerDeps, type Snapshot } from "../../shared/poller.ts";
import type { RowId } from "./model.ts";

export type PanelSource = "processes" | "history" | "disk" | "alerts";
const ALL: readonly PanelSource[] = ["processes", "history", "disk", "alerts"];

/** How often the panel reads the usage (`processes`, `history`). */
export const USAGE_MS = 60_000;
/** How often it reads `disk` once measured; until then, every 5 s. */
export const DISK_MS = 60_000;
const MEASURING_MS = 5_000;
/** How soon the usage is read again when the backend had not sampled yet (its first answers). */
export const FIRST_SAMPLE_MS = 3_000;

/** What the panel holds: the tab's `Snapshot` without `addresses`. */
export type PanelState = Omit<Snapshot, "addresses" | "errors"> & { errors: Partial<Record<PanelSource, PollError>> };

const CHECKS: { [K in PanelSource]: (v: unknown) => PanelState[K] | null } = {
  processes: asProcesses,
  history: asHistory,
  disk: asDisk,
  alerts: asAlerts,
};

/** The sources the shown rows need: usage for CPU and memory, the drive for disk; alerts always. */
export function sourcesFor(rows: readonly RowId[]): PanelSource[] {
  const usage = rows.includes("cpu") || rows.includes("memory");
  return ALL.filter((s) => (s === "processes" || s === "history" ? usage : s === "disk" ? rows.includes("disk") : true));
}

/** The wait before reading `source` again. */
export function panelEvery(source: PanelSource, s: PanelState): number {
  if (source === "alerts") return ALERTS_MS;
  if (source === "disk") return s.disk === null || s.disk.measuring === true ? MEASURING_MS : DISK_MS;
  return s.processes !== null && s.processes.sampledAt === null ? FIRST_SAMPLE_MS : USAGE_MS;
}

/** The ids of the alerts that hold, to see when they change. */
const alertKey = (s: PanelState): string => (s.alerts?.active ?? []).map((a) => a.id).join(",");

export class PanelPoller {
  readonly state: PanelState;
  private readonly timers = new Map<PanelSource, unknown>();
  private readonly busy = new Set<PanelSource>();
  private readonly generation = new Map<PanelSource, number>(ALL.map((s) => [s, 0]));
  private wanted = new Set<PanelSource>();
  private paused = false;
  private disposed = false;

  private readonly deps: PollerDeps;
  private readonly onChange: () => void;

  constructor(deps: PollerDeps, range: Range, onChange: () => void) {
    this.deps = deps;
    this.onChange = onChange;
    this.state = { range, processes: null, history: null, disk: null, alerts: null, errors: {} };
  }

  /** Polls exactly `sources` from now on; the new ones are read at once. */
  want(sources: Iterable<PanelSource>): void {
    const next = new Set(sources);
    for (const s of this.wanted) if (!next.has(s)) this.stop(s);
    const added = [...next].filter((s) => !this.wanted.has(s));
    this.wanted = next;
    for (const s of added) this.read(s);
  }

  /** A new range (the panel was widened or narrowed): the usage is read again at once. */
  setRange(range: Range): void {
    if (range === this.state.range) return;
    this.state.range = range;
    this.state.history = null;
    for (const s of ["processes", "history"] as const) {
      this.generation.set(s, (this.generation.get(s) ?? 0) + 1);
      this.busy.delete(s);
      if (this.wanted.has(s)) this.read(s);
    }
  }

  pause(): void {
    this.paused = true;
    for (const s of ALL) this.stop(s);
  }

  resume(): void {
    if (!this.paused) return;
    this.paused = false;
    for (const s of this.wanted) this.read(s);
  }

  dispose(): void {
    this.disposed = true;
    this.pause();
  }

  private stop(s: PanelSource): void {
    const t = this.timers.get(s);
    if (t !== undefined) this.deps.clearTimer(t);
    this.timers.delete(s);
  }

  private read(s: PanelSource): void {
    if (this.paused || this.disposed || this.busy.has(s)) return;
    this.stop(s);
    this.busy.add(s);
    const generation = this.generation.get(s) ?? 0;
    const args = s === "processes" || s === "history" ? { range: this.state.range, watch: false } : {};
    void this.deps.call(s, args).then(
      (answer) => { this.answered(s, generation, answer, null); },
      (e: unknown) => { this.answered(s, generation, null, e instanceof Error ? e.message : String(e)); },
    );
  }

  private answered(s: PanelSource, generation: number, answer: unknown, failure: string | null): void {
    if (this.disposed || generation !== this.generation.get(s)) return;
    this.busy.delete(s);
    const before = alertKey(this.state);
    if (failure !== null) {
      this.state.errors[s] = { message: failure };
    } else {
      const checked = CHECKS[s](answer);
      if (checked === null) this.state.errors[s] = { message: null };
      else {
        (this.state as unknown as Record<PanelSource, unknown>)[s] = checked;
        delete this.state.errors[s];
      }
    }
    this.onChange();
    if (this.paused || !this.wanted.has(s)) return;
    this.timers.set(s, this.deps.setTimer(() => { this.timers.delete(s); this.read(s); }, panelEvery(s, this.state)));
    // An alert started or cleared: the rows catch up with it now rather than within a minute (a
    // read already running is not doubled).
    if (s === "alerts" && alertKey(this.state) !== before) this.usageNow();
  }

  private usageNow(): void {
    for (const u of ["processes", "history"] as const) if (this.wanted.has(u)) this.read(u);
  }
}
