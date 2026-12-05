// Reading history points (answers.ts `Point`) for charts and footers: the x span of the range
// shown, one column as values, and its average, peak and change. Pure, so tested in Node.

import { RANGE_SECONDS, T, type Point } from "./answers.ts";
import type { Snapshot } from "./poller.ts";

export interface Stats {
  /** The mean of the column; null without points. */
  avg: number | null;
  /** The largest value of `peakColumn` and its time; null without points. */
  peak: { value: number; time: number } | null;
  /** The last value minus the first; null with fewer than two points. */
  change: number | null;
  /** The last value; null without points. */
  last: number | null;
}

/** The span of the x axis: the range back from the last sample (else the last point, else `now`). */
export function span(s: Snapshot, now: number): { from: number; to: number } {
  const to = s.processes?.sampledAt ?? s.history?.total.at(-1)?.[T] ?? now;
  return { from: to - RANGE_SECONDS[s.range], to };
}

/** Column `column` of `points` (`CPU`, `RSS`, …). */
export function column(points: readonly Point[], col: number): number[] {
  return points.map((p) => p[col] ?? 0);
}

/** The times of `points`. */
export function times(points: readonly Point[]): number[] {
  return points.map((p) => p[T]);
}

/** Average, peak (of `peakCol`, the averaged points' own peaks), change and last of `col`. */
export function stats(points: readonly Point[], col: number, peakCol: number): Stats {
  if (points.length === 0) return { avg: null, peak: null, change: null, last: null };
  let sum = 0;
  let peak = { value: -Infinity, time: 0 };
  for (const p of points) {
    sum += p[col] ?? 0;
    const v = p[peakCol] ?? 0;
    if (v > peak.value) peak = { value: v, time: p[T] };
  }
  const first = points[0]?.[col] ?? 0;
  const last = points.at(-1)?.[col] ?? 0;
  return { avg: sum / points.length, peak, change: points.length > 1 ? last - first : null, last };
}
