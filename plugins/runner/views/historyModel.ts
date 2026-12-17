// What History reads from the backend's `history` answer (wiki: Runner plugin, Logs and history;
// The Runner tab, "History"), checked before drawing, and the choices made from it: which run is
// opened when none is, and how a run's end reads. Pure, so it is tested without a shell.

import { asRun, isLive, type Run } from "./model.ts";

/** A run of a script's history: the core's record of it, its stored log, who started it. */
export interface PastRun extends Run {
  /** `kept`, or `removed` (aged out, over the size kept, or deleted): the row stays. */
  log: "kept" | "removed";
  /** The stored log's size in bytes. */
  logSize: number;
  /** It was lost when Papote restarted. */
  endedOnRestart: boolean;
}

type Obj = Record<string, unknown>;

function obj(v: unknown): Obj | null {
  return typeof v === "object" && v !== null && !Array.isArray(v) ? (v as Obj) : null;
}

function asPast(v: unknown): PastRun | null {
  const run = asRun(v);
  const o = obj(v);
  if (!run || !o) return null;
  const size = typeof o.logSize === "number" && Number.isFinite(o.logSize) ? o.logSize : 0;
  return { ...run, log: o.log === "removed" ? "removed" : "kept", logSize: size, endedOnRestart: o.endedOnRestart === true };
}

/** The backend's `history` answer, newest first; null when it is not shaped as one. */
export function asHistory(v: unknown): PastRun[] | null {
  const runs = obj(v)?.runs;
  if (!Array.isArray(runs)) return null;
  return runs.map(asPast).filter((r): r is PastRun => r !== null).sort((a, b) => b.startedAt - a.startedAt);
}

/** The run History opens: `chosen` while it is listed, else the newest ended one whose log is kept. */
export function openedRun(runs: readonly PastRun[], chosen: string | null): PastRun | null {
  const picked = chosen === null ? undefined : runs.find((r) => r.id === chosen);
  if (picked) return picked;
  return runs.find((r) => !isLive(r) && r.log === "kept") ?? null;
}

/** How a past run's end reads in its row. */
export type EndShown = { kind: "live" } | { kind: "restart" } | { kind: "worktree-end" } | { kind: "state"; state: Run["state"]; code: number | null };

export function endShown(r: PastRun): EndShown {
  if (isLive(r)) return { kind: "live" };
  if (r.endedOnRestart) return { kind: "restart" };
  if (r.stoppedBy === "worktree-end") return { kind: "worktree-end" };
  return { kind: "state", state: r.state, code: r.exitCode };
}
