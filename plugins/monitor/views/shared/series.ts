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

/** The span of the x axis: the range back from the last sample (else the last point, else `now`); the tab's and the panel's. */
export function span(s: Pick<Snapshot, "range" | "processes" | "history">, now: number): { from: number; to: number } {
  const to = s.processes?.sampledAt ?? s.history?.total.at(-1)?.[T] ?? now;
  return { from: to - RANGE_SECONDS[s.range], to };
}

/** A pause is at least this many seconds and this many times the range's usual spacing of the points. */
const PAUSE_MIN_SECONDS = 30;
const PAUSE_SPACINGS = 3;

/**
 * Column `col` of `points` (`CPU`, `RSS`, …) with its times, ready for a chart's `values` and `x`.
 * A pause between two points (the computer slept, the server was down: more than three times the
 * usual spacing, at least 30 s) gets a `null` just after the point before it, so the chart breaks the
 * line there instead of drawing a slope across what was not measured.
 */
export function gapped(points: readonly Point[], col: number): { x: number[]; values: (number | null)[] } {
  const spacings = points.slice(1).map((p, i) => p[T] - (points[i]?.[T] ?? p[T])).sort((a, b) => a - b);
  const usual = Math.max(spacings[(spacings.length - 1) >> 1] ?? 1, 1);
  const pause = Math.max(PAUSE_SPACINGS * usual, PAUSE_MIN_SECONDS);
  const x: number[] = [];
  const values: (number | null)[] = [];
  points.forEach((p, i) => {
    const before = points[i - 1];
    if (before && p[T] - before[T] > pause) {
      x.push(before[T] + usual);
      values.push(null);
    }
    x.push(p[T]);
    values.push(p[col] ?? 0);
  });
  return { x, values };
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
