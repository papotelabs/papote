// The tab's charts are the lib's `ui-chart` (wiki: UI lib gaps › Charts): the shell draws the
// areas, the bars, the threshold, the peak and the tooltip in the theme's colours, from the numbers
// and names set here. This file only builds the node and keeps its props live (a poll sends the ones
// that changed), and makes the props of the drive's meter.

import { el, setProp, type ChartColor, type ChartProps, type ElementNode, type MutationRecord } from "@papote/plugin/view";

export { niceMax } from "@papote/plugin/view";

/** A prop of the chart to set; `null` removes it. */
export type ChartUpdate = { [K in keyof ChartProps]?: ChartProps[K] | null };

/** A `ui-chart` whose props are sent only when they change (compared as JSON). */
export class LiveChart {
  readonly node: ElementNode<"ui-chart">;
  private readonly last = new Map<string, string>();

  constructor(props: ChartProps) {
    this.node = el("ui-chart", props);
    for (const [name, value] of Object.entries(props)) this.last.set(name, JSON.stringify(value));
  }

  /** The records for the props of `next` that differ from the last sent. */
  set(next: ChartUpdate): MutationRecord[] {
    const out: MutationRecord[] = [];
    for (const name of Object.keys(next) as (keyof ChartProps & string)[]) {
      const value = next[name] ?? null;
      const json = JSON.stringify(value);
      if ((this.last.get(name) ?? "null") === json) continue;
      this.last.set(name, json);
      out.push(setProp(this.node, name, value));
    }
    return out;
  }
}

/** A part of a meter: its name, its size and its colour. */
export interface MeterSegment {
  name: string;
  value: number;
  color: ChartColor;
}

/**
 * The props of a meter: `segments` one after another along the bar, out of `total`, with a tick at
 * `threshold` (an alert's bar) when there is one. `height` is in pixels.
 */
export function meterProps(label: string, total: number, segments: readonly MeterSegment[], height: number, threshold?: number): ChartProps {
  return {
    kind: "bar",
    label,
    horizontal: true,
    stacked: true,
    categories: [""],
    series: segments.map((s) => ({ name: s.name, values: [Math.max(0, s.value)], color: s.color })),
    max: Math.max(total, 1),
    min: 0,
    format: "bytes",
    height,
    ...(threshold !== undefined ? { threshold, thresholdTone: "warning" as const } : {}),
  };
}
