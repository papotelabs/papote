// The chart family (wiki: UI lib gaps › Charts): `ui-chart`, one drawing for a line, an area, bars,
// a sparkline, a donut and a heatmap, and `ui-legend`, colour swatches with names. The view sends
// numbers and names, never markup or colours: the shell draws the axes, the grid, the threshold, the
// peak and the tooltip, in the colours of the current theme. Their entries in `ComponentProps`,
// `ComponentEvents` and `COMPONENTS` are in components.ts. The scale and the palette are here too,
// as pure functions, so a view can round a maximum the way the shell does.

import type { Tone } from "./contract.js";

/** What a `ui-chart` draws. */
export type ChartKind = "line" | "area" | "bar" | "sparkline" | "donut" | "heatmap";

/** The kinds, in the order of the type. */
export const CHART_KINDS = ["line", "area", "bar", "sparkline", "donut", "heatmap"] as const satisfies readonly ChartKind[];

/** How many colours the categorical palette has; a series' colour index wraps past it. */
export const CHART_PALETTE_SIZE = 8;

/**
 * A series' colour: a palette index (0 to 7, the order of {@link CHART_PALETTE}; the last is a grey
 * for "other") or a tone (`danger` red, `warning` amber, `success` green, `primary` the accent,
 * `neutral` the muted text). Absent: the palette's colour at the series' own place.
 */
export type ChartColor = number | Tone;

/** One series of a chart; a slice of a donut is a series with one value. */
export interface ChartSeries {
  /** Its name in the legend and the tooltip. */
  name?: string;
  /**
   * One value per point (`x`), per category, or one for a donut slice. `null` is a missing sample,
   * not a zero: a line or an area breaks there (a lone sample between two gaps is a dot), a bar is
   * not drawn, a donut slice counts it as 0, and the tooltip says "no sample". A non-finite number
   * counts 0.
   */
  values: (number | null)[];
  color?: ChartColor;
}

/** How a value is written on the axis, in the tooltip and in the legend. */
export type ChartFormat = "number" | "percent" | "bytes";

/** The most series, points per series, categories and heatmap cells a chart takes; more is cut. */
export const CHART_LIMITS = { series: 12, points: 5000, categories: 500, cells: 40000 } as const;

/** The least and the most height of a chart in pixels, `height` clamped between them. */
export const CHART_HEIGHT = { min: 6, max: 480, line: 160, sparkline: 32, bar: 160, donut: 160, heatmap: 120 } as const;

/**
 * A chart drawn by the shell from numbers (wiki: UI lib gaps › Charts). `label` is its accessible
 * name; the shell adds its range and its peak. Without `legend` and `axis` nothing but the drawing
 * shows; moving the pointer over it (or the arrow keys, once it has the focus) shows a crosshair and
 * a tooltip with each series' value, unless `tooltip` is false. It takes the width of its box.
 *
 * - `line`, `area` (stacked unless `stacked` is false) and `sparkline` (an area with no axis, legend
 *   or tooltip, `height` 32 by default): `series` hold one value per entry of `x` (any ascending
 *   numbers; Unix seconds when `time`), or one per evenly spaced point when `x` is absent. `from` and
 *   `to` set the x range (the range of `x` when absent).
 * - `bar`: one group per entry of `categories`, one value per category in each series, side by side
 *   or `stacked`; `horizontal` lays the bars along the width (a meter: one category, `stacked`, `max`
 *   the total, `threshold` a tick, `axis` false).
 * - `donut`: each series is a slice, its value the first of `values`; `center` is the text in the hole.
 * - `heatmap`: `grid` is the rows of cells (a level or a count each), `rows` and `categories` label its
 *   rows and columns; each cell is one of `levels` shades of the accent, from 0 to `max` (the grid's
 *   largest when absent).
 *
 * The y range is `min` to `max` (a nice round scale of the data when absent: see {@link niceScale}).
 * `threshold` draws a dashed reference line at that value, in the `warning` tone unless
 * `thresholdTone` says another; `peak` marks the highest point (of the stack's top for an area).
 * `format` and `unit` write the values (`bytes` in binary units, `percent` appends %; `unit` is
 * appended to a `number`).
 */
export interface ChartProps {
  kind: ChartKind;
  label: string;
  series?: ChartSeries[];
  x?: number[];
  from?: number;
  to?: number;
  /** `x` is Unix seconds: the axis and the tooltip write times. */
  time?: boolean;
  categories?: string[];
  rows?: string[];
  grid?: number[][];
  levels?: number;
  min?: number;
  max?: number;
  stacked?: boolean;
  horizontal?: boolean;
  threshold?: number;
  thresholdTone?: Tone;
  peak?: boolean;
  axis?: boolean;
  legend?: boolean;
  tooltip?: boolean;
  format?: ChartFormat;
  unit?: string;
  center?: string;
  /** Pixels, {@link CHART_HEIGHT} `min` to `max`; each kind has its own default. */
  height?: number;
}

/** One entry of a `ui-legend`: a swatch of `color`, the `label`, and a `value` after it (`2.1 GB`). */
export interface LegendItem {
  label: string;
  color?: ChartColor;
  value?: string;
}

/**
 * Colour swatches with names, in a wrapping row, or a column when `vertical`: the legend of a chart
 * the view drew with `legend: false`, or of a meter. Colours as a chart's (an item without `color`
 * takes the palette's colour at its place). `label` is its accessible name.
 */
export interface LegendProps {
  label: string;
  items: LegendItem[];
  vertical?: boolean;
}

/**
 * The categorical palette, by theme: eight colours that read on the page's ground and keep apart
 * for the usual colour-vision deficiencies as far as eight hues can; the last is a grey ("other",
 * "elsewhere"). The shell draws a series with the one of the current theme; this is the same
 * list, for a view that must pick a colour by hand (the `theme` tokens `chart1` to `chart8` carry it).
 */
export const CHART_PALETTE = {
  light: ["#5b4fd6", "#d9741a", "#1b8794", "#b5487a", "#2f9150", "#b8921a", "#4a78c9", "#8c8576"],
  dark: ["#8f86f0", "#f0a060", "#4cc0cc", "#e07fad", "#5ec47e", "#e3c24e", "#7fa6ec", "#a39d93"],
} as const;

/** The palette colour at `index` (wrapping, any whole number) for `mode`. */
export function chartColor(mode: "light" | "dark", index: number): string {
  const list = CHART_PALETTE[mode];
  const i = Number.isFinite(index) ? Math.trunc(index) : 0;
  return list[((i % list.length) + list.length) % list.length] ?? list[0];
}

/** A round top for a scale: the first of 1, 2, 2.5, 5, 10 × 10ⁿ at or above `value` (1 for 0 or less, or not a number). */
export function niceMax(value: number): number {
  // `value <= 0` is false for NaN, which `isFinite` then catches: the same branch as `!(value > 0)`.
  if (value <= 0 || !Number.isFinite(value)) return 1;
  const step = 10 ** Math.floor(Math.log10(value));
  for (const m of [1, 2, 2.5, 5, 10]) if (m * step >= value) return m * step;
  return 10 * step;
}

/** `min` and `max` as an ascending pair that is never empty (a range of nothing spans 0 to the value). */
function orderedRange(min: number, max: number): [number, number] {
  const first = Number.isFinite(min) ? min : 0;
  const second = Number.isFinite(max) ? max : first + 1;
  const lo = Math.min(first, second);
  const hi = Math.max(first, second);
  if (hi !== lo) return [lo, hi];
  if (lo === 0) return [0, 1];
  return lo > 0 ? [0, hi] : [lo, 0];
}

/** The 1, 2, 5 or 10 a step is a multiple of, for a raw step of `fraction` × 10ⁿ. */
function niceFraction(fraction: number): number {
  if (fraction <= 1.5) return 1;
  if (fraction <= 3) return 2;
  return fraction <= 7 ? 5 : 10;
}

/** A scale: its ends, the distance between ticks and the ticks, ascending. */
export interface NiceScale {
  min: number;
  max: number;
  step: number;
  ticks: number[];
}

/**
 * A "nice" scale over `min` to `max`: ends and a step of 1, 2 or 5 × 10ⁿ, with about `count` ticks
 * (4 by default), the ends included. A range of nothing (equal ends, or not numbers) is 0 to 1 around
 * the value. Never throws.
 */
export function niceScale(min: number, max: number, count = 4): NiceScale {
  const [lo, hi] = orderedRange(min, max);
  const wanted = Math.min(Math.max(Math.trunc(count), 1), 20);
  const raw = (hi - lo) / wanted;
  const power = 10 ** Math.floor(Math.log10(raw));
  const step = niceFraction(raw / power) * power;
  const start = Math.floor(lo / step + 1e-9) * step;
  const end = Math.ceil(hi / step - 1e-9) * step;
  const ticks: number[] = [];
  for (let i = 0, v = start; v <= end + step / 1e6 && i < 1000; i += 1, v = start + i * step) {
    // Rounded to the step's decimals so 0.1 + 0.2 does not show as 0.30000000000000004.
    ticks.push(Number(v.toFixed(Math.max(0, 1 - Math.floor(Math.log10(step))))));
  }
  // `+ 0` turns a -0 into 0.
  return { min: start + 0, max: end + 0, step, ticks: ticks.map((t) => t + 0) };
}
