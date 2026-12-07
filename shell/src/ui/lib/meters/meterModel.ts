// How the meters and the status family read their nodes' props: a bar's fill, its segments and
// threshold mark as percentages, a gauge's ring, a state's words. Pure, so each is tested alone.

import { MAX_SEGMENTS, isStatusState, type StatusState, type Tone } from "@papote/plugin";
import { progressOf, textOf, toneOf } from "../../../plugins/components";

/** One drawn part of a bar: its width as a percentage of the bar, its tone and its tooltip. */
export interface BarSegment {
  percent: number;
  tone: Tone;
  label: string;
}

/** What a bar draws. */
export interface BarModel {
  /** The value and maximum, or `null` for an unknown progress. */
  progress: { value: number; max: number } | null;
  /** Parts instead of a single fill; `null` for a plain bar. */
  segments: BarSegment[] | null;
  /** The threshold mark's place, 0 to 100 percent; `null` when there is none or it lies outside the bar. */
  mark: number | null;
}

/** A finite number from a prop, else `null`. */
function finite(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

/** The parts of a bar in `max` units: finite positive values only, at most {@link MAX_SEGMENTS}, together within `max`. */
export function segmentsOf(value: unknown, max: number): BarSegment[] {
  if (!Array.isArray(value)) return [];
  const out: BarSegment[] = [];
  let used = 0;
  for (const item of value.slice(0, MAX_SEGMENTS)) {
    const r = typeof item === "object" && item !== null && !Array.isArray(item) ? (item as Record<string, unknown>) : {};
    const n = finite(r.value);
    if (n === null || n <= 0) continue;
    const part = Math.min(n, max - used);
    if (part <= 0) break;
    used += part;
    out.push({ percent: (part / max) * 100, tone: toneOf(r.tone), label: textOf(r.label) });
  }
  return out;
}

/** A bar's model from the props of a `ui-progress` or a `ui-meter`. */
export function barOf(fields: Record<string, unknown>): BarModel {
  const top = progressOf(0, fields.max)?.max ?? 100;
  const segments = segmentsOf(fields.segments, top);
  const used = segments.reduce((sum, s) => sum + (s.percent / 100) * top, 0);
  const progress = segments.length > 0 ? progressOf(used, top) : progressOf(fields.value, top);
  const threshold = finite(fields.threshold);
  const mark = threshold !== null && threshold >= 0 && threshold <= top ? (threshold / top) * 100 : null;
  return { progress, segments: segments.length > 0 ? segments : null, mark };
}

/** The fraction (0 to 1) a gauge's ring is filled to; 0 when the value is unknown. */
export function fractionOf(model: BarModel): number {
  return model.progress ? model.progress.value / model.progress.max : 0;
}

/** The `valueText` a bar says to assistive software: the prop, else the reading's own text. */
export function valueTextOf(fields: Record<string, unknown>): string | undefined {
  return textOf(fields.valueText) || textOf(fields.text) || undefined;
}

/** A state prop as a state, or `null` for anything else. */
export function stateOf(value: unknown): StatusState | null {
  return isStatusState(value) ? value : null;
}
