// The Memory page's numbers, pure so they are tested in Node: the kinds stacked on one time axis,
// the peak of the stack, the time axis's ticks, the top consumers and their change over the range.

import { PEAK_RSS, RSS, T, type History, type Kind, type Point, type Proc, type Processes } from "../../shared/answers.ts";
import { niceMax } from "../../shared/chart.ts";

/** The stacking order, bottom to top: the steady kinds low, the ones that move on top (mockup). */
export const STACK_ORDER: readonly Kind[] = ["server", "plugin", "terminal", "other", "agent", "lsp"];

export interface Stack {
  /** Every time any shown kind has a point, ascending. */
  times: number[];
  /** One series per shown kind with points, bottom to top; a time a kind has no point counts 0. */
  series: { kind: Kind; values: number[] }[];
  /** The stack's height at each time. */
  totals: number[];
  /** The shown kinds' peaks summed at each time: above `totals` on 24 h, whose points are averages. */
  peaks: number[];
}

/** The kinds unticked in `kinds` (Settings): left out of the totals, so out of the chart too. */
export function uncountedKinds(processes: Processes | null): Set<Kind> {
  const byKind = processes?.totals.byKind ?? {};
  return new Set(STACK_ORDER.filter((k) => byKind[k]?.counted === false));
}

/** The kinds of `history` not in `hidden`, stacked on the union of their times. */
export function stackKinds(history: History | null, hidden: ReadonlySet<Kind>): Stack {
  const shown = STACK_ORDER.filter((k) => !hidden.has(k) && (history?.kinds[k]?.length ?? 0) > 0);
  const all = new Set<number>();
  for (const k of shown) for (const p of history?.kinds[k] ?? []) all.add(p[T]);
  const times = [...all].sort((a, b) => a - b);
  const index = new Map(times.map((t, i) => [t, i]));
  const totals = times.map(() => 0);
  const peaks = times.map(() => 0);
  const series = shown.map((kind) => {
    const values = times.map(() => 0);
    for (const p of history?.kinds[kind] ?? []) {
      const i = index.get(p[T]);
      if (i === undefined) continue;
      values[i] = Math.max(0, p[RSS]);
      peaks[i] = (peaks[i] ?? 0) + Math.max(0, p[PEAK_RSS], p[RSS]);
    }
    values.forEach((v, i) => { totals[i] = (totals[i] ?? 0) + v; });
    return { kind, values };
  });
  return { times, series, totals, peaks };
}

/** The highest of `values` and its time in `times` (the first when tied); null when empty. */
function highest(times: readonly number[], values: readonly number[]): { time: number; value: number } | null {
  let peak: { time: number; value: number } | null = null;
  values.forEach((v, i) => {
    const time = times[i];
    if (time !== undefined && (peak === null || v > peak.value)) peak = { time, value: v };
  });
  return peak;
}

/**
 * The stack's peak and its time; null when it is empty. With every counted kind shown it is the
 * total's peak column, as the Overview's tile reads it, so both pages give one figure; with a
 * kind hidden, the shown kinds' peaks summed (each bucket's peak, not its average).
 */
export function stackPeak(stack: Stack, total: readonly Point[] | null = null): { time: number; value: number } | null {
  if (total && total.length > 0) return highest(total.map((p) => p[T]), total.map((p) => Math.max(p[PEAK_RSS], p[RSS])));
  return highest(stack.times, stack.peaks);
}

/** `count` evenly spaced times from `from` to `to`, both included: the time axis's labels. */
export function ticks(from: number, to: number, count = 5): number[] {
  if (count < 2) return [to];
  return Array.from({ length: count }, (_, i) => from + ((to - from) * i) / (count - 1));
}

/** How many consumers are listed by name; the rest are summed in one row. */
export const TOP = 7;

export interface Consumers {
  /** The `TOP` largest processes, largest first. */
  top: Proc[];
  /** The others: how many, their memory together, and a round size each is under (`byteMax`). */
  rest: { count: number; bytes: number; under: number };
}

/** The processes by memory now: the largest `top` by name, the rest summed. A context-only parent is left out. */
export function consumers(processes: readonly Proc[], top = TOP): Consumers {
  const sorted = processes.filter((p) => !p.context).sort((a, b) => b.rssBytes - a.rssBytes || a.pid - b.pid);
  const restOf = sorted.slice(top);
  // The largest of the rest is restOf[0]; "under" a round figure above it (100 MB for 60 MB).
  const largest = restOf[0]?.rssBytes ?? 0;
  return { top: sorted.slice(0, top), rest: { count: restOf.length, bytes: restOf.reduce((sum, p) => sum + p.rssBytes, 0), under: byteMax(largest) } };
}

/** A consumer's change over the range: `new` when it started within it, else bytes, or null when unknown. */
export type Change = { kind: "new" } | { kind: "bytes"; bytes: number } | null;

/** The change of `p` from the first point of its history over a range starting at `from`. */
export function changeOf(p: Proc, points: readonly Point[] | undefined, from: number): Change {
  if (p.startedAt > from) return { kind: "new" };
  const first = points?.[0];
  return first ? { kind: "bytes", bytes: p.rssBytes - first[RSS] } : null;
}

/** Papote's share of the computer's memory, in percent; null when the total is not known. */
export function shareOf(rss: number, total: number): number | null {
  return total > 0 ? (rss / total) * 100 : null;
}

/** A round top for a chart of bytes: `niceMax` in the value's binary unit (2.5 GB, not 2.33 GB). */
export function byteMax(value: number): number {
  if (!Number.isFinite(value) || value <= 0) return 1;
  let unit = 1;
  while (value >= unit * 1024 && unit < 1024 ** 4) unit *= 1024;
  return niceMax(value / unit) * unit;
}

/**
 * The chart's top and the threshold to draw: Fit scales to the peak, To the alert to whichever of
 * the peak and the alert's bar is higher. The line is drawn whenever the bar is within the scale.
 */
export function chartScale(peak: number, bar: number | null, toAlert: boolean): { max: number; threshold: number | null } {
  const max = byteMax(Math.max(peak * 1.1, toAlert && bar !== null ? bar * 1.05 : 0));
  return { max, threshold: bar !== null && bar <= max ? bar : null };
}
