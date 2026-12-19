// The Dashboard panels' polling (health, cpu, memory, disk, alerts), slower than the tab's
// (shared/poller.ts): a panel may stay open on the Dashboard all day, so it reads what a glance
// needs and no more. Each panel runs its own poller in its own worker.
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
import { SourceStore } from "../../shared/store.ts";
import type { RowId } from "./model.ts";

export type PanelSource = "processes" | "history" | "disk" | "alerts";
export const PANEL_SOURCES: readonly PanelSource[] = ["processes", "history", "disk", "alerts"];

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
  const needed = (s: PanelSource): boolean => {
    if (s === "processes" || s === "history") return usage;
    return s === "disk" ? rows.includes("disk") : true;
  };
  return PANEL_SOURCES.filter(needed);
}

/** The alerts panel's sources: `alerts`, and `processes` for the footer's count of processes. */
export const ALERTS_PANEL_SOURCES: readonly PanelSource[] = ["processes", "alerts"];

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
  private readonly store: SourceStore<PanelSource>;
  /** The alerts that held at the last answer of `alerts`. */
  private alerting = "";

  constructor(deps: PollerDeps, range: Range, onChange: () => void) {
    this.state = { range, processes: null, history: null, disk: null, alerts: null, errors: {} };
    this.store = new SourceStore<PanelSource>(deps, this.state, {
      sources: PANEL_SOURCES,
      args: (s) => (s === "processes" || s === "history" ? { range: this.state.range, watch: false } : {}),
      check: (s, answer) => CHECKS[s](answer),
      everyMs: (s) => panelEvery(s, this.state),
      changed: (s) => {
        onChange();
        if (s === "alerts") this.alertsChanged();
      },
    });
  }

  /** Polls exactly `sources` from now on; the new ones are read at once. */
  want(sources: Iterable<PanelSource>): void {
    this.store.want(sources);
  }

  /** A new range (the panel was widened or narrowed): the usage is read again at once. */
  setRange(range: Range): void {
    if (range === this.state.range) return;
    this.state.range = range;
    this.state.history = null;
    for (const s of ["processes", "history"] as const) if (this.store.wants(s)) this.store.invalidate(s);
  }

  pause(): void {
    this.store.pause();
  }

  resume(): void {
    this.store.resume();
  }

  dispose(): void {
    this.store.dispose();
  }

  /** An alert started or cleared: the rows catch up with it now rather than within a minute. */
  private alertsChanged(): void {
    const now = alertKey(this.state);
    if (now === this.alerting) return;
    this.alerting = now;
    for (const u of ["processes", "history"] as const) if (this.store.wants(u)) this.store.refresh(u);
  }
}
