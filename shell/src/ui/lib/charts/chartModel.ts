// What a `ui-chart` draws, read from a view's props, and what a pointer over it says (wiki: UI lib
// gaps › Charts). A view is untrusted: every prop is checked and cut here, so the drawing
// (Chart.tsx) and its geometry (chartGeometry.ts) only ever see numbers in range, short texts and
// at most the library's limits. Pure functions: nothing here reads the page.

/* eslint-disable solid/reactivity -- `chartOf` reads a props object once, as a plain function; it is no component. */

import { CHART_HEIGHT, CHART_KINDS, CHART_LIMITS, CHART_PALETTE_SIZE, TONES, niceScale, type ChartColor, type ChartFormat, type ChartKind, type Tone } from "@papote/plugin";
import { charts, listText } from "./chartStrings";

/** The most characters of a name, a category, a unit or a label kept. */
export const CHART_TEXT_MAX = 80;
/** The most rows of a heatmap and the most columns of one row. */
export const HEAT_MAX = 200;

/**
 * A series, checked: a name (maybe empty) and one value per point, finite or `null` for a sample
 * that is missing (a monitor asleep): a line breaks there, a bar is not drawn, a donut counts 0.
 */
export interface ModelSeries {
  name: string;
  values: (number | null)[];
  color: ChartColor;
}

/** A chart read from props: every field is in range. */
export interface ChartModel {
  kind: ChartKind;
  label: string;
  series: ModelSeries[];
  /** The x of each point (an index when the view gave none); `points` long. */
  x: number[];
  points: number;
  from: number;
  to: number;
  time: boolean;
  categories: string[];
  rows: string[];
  grid: number[][];
  levels: number;
  /** The value range of the main axis, and the ticks within it. */
  min: number;
  max: number;
  ticks: number[];
  stacked: boolean;
  horizontal: boolean;
  threshold: number | undefined;
  thresholdTone: Tone;
  peak: boolean;
  axis: boolean;
  legend: boolean;
  tooltip: boolean;
  format: ChartFormat;
  unit: string;
  center: string;
  height: number;
}

const finite = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);
const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const text = (v: unknown, max = CHART_TEXT_MAX): string => (typeof v === "string" ? v.replace(/\p{Cc}/gu, " ").slice(0, max) : "");

function numbers(v: unknown, max: number): number[] {
  return Array.isArray(v) ? v.slice(0, max).map((n) => finite(n) ?? 0) : [];
}

/** A series' values: `null` kept as a missing sample, anything else not finite read as 0. */
function samples(v: unknown, max: number): (number | null)[] {
  return Array.isArray(v) ? v.slice(0, max).map((n) => (n === null ? null : finite(n) ?? 0)) : [];
}

function strings(v: unknown, max: number): string[] {
  return Array.isArray(v) ? v.slice(0, max).map((s) => text(s)) : [];
}

/** A colour of the contract's type, or none: a tone, or a palette index (a whole number from 0). */
export function chartColorOf(v: unknown): ChartColor | undefined {
  if (typeof v === "string") return (TONES as readonly string[]).includes(v) ? (v as Tone) : undefined;
  const n = finite(v);
  return n === undefined ? undefined : Math.abs(Math.trunc(n));
}

function seriesOf(value: unknown, kind: ChartKind): ModelSeries[] {
  if (!Array.isArray(value)) return [];
  const out: ModelSeries[] = [];
  for (const item of value.slice(0, CHART_LIMITS.series)) {
    if (!isObject(item)) continue;
    const values = samples(item["values"], kind === "donut" ? 1 : CHART_LIMITS.points);
    out.push({ name: text(item["name"]), values, color: chartColorOf(item["color"]) ?? out.length % CHART_PALETTE_SIZE });
  }
  return out;
}

/** The format of values; `number` when unknown. */
function formatOf(v: unknown): ChartFormat {
  return v === "percent" || v === "bytes" ? v : "number";
}

function flag(v: unknown): boolean | undefined {
  return typeof v === "boolean" ? v : undefined;
}

function isStacked(kind: ChartKind, value: unknown): boolean {
  if (kind === "area" || kind === "sparkline") return flag(value) !== false;
  return kind === "bar" && flag(value) === true;
}

function pointCount(kind: ChartKind, xy: boolean, givenX: readonly number[], categories: readonly string[], series: readonly { values: readonly (number | null)[] }[]): number {
  const longest = Math.max(0, ...series.map((s) => s.values.length));
  if (xy) return givenX.length > 0 ? givenX.length : longest;
  return kind === "bar" ? Math.max(categories.length, longest) : 0;
}

function gridOf(value: unknown): number[][] {
  const grid: number[][] = [];
  if (!Array.isArray(value)) return grid;
  let cells = 0;
  for (const row of value.slice(0, HEAT_MAX)) {
    const r = numbers(row, HEAT_MAX);
    cells += r.length;
    if (cells > CHART_LIMITS.cells) break;
    grid.push(r);
  }
  return grid;
}

/** The highest and lowest value the data reaches (never past 0 on either side); a missing sample counts for neither. */
function dataExtent(kind: ChartKind, series: readonly { values: readonly (number | null)[] }[], grid: readonly (readonly number[])[], stacked: boolean, points: number): { min: number; max: number } {
  if (kind === "donut") return { min: 0, max: series.reduce((sum, s) => sum + Math.max(0, s.values[0] ?? 0), 0) };
  if (kind === "heatmap") return { min: 0, max: Math.max(0, ...grid.map((r) => Math.max(0, ...r))) };
  let max = 0;
  let min = 0;
  if (stacked) {
    for (let i = 0; i < points; i += 1) max = Math.max(max, series.reduce((sum, s) => sum + Math.max(0, s.values[i] ?? 0), 0));
    return { min, max };
  }
  for (const s of series) for (const v of s.values) { if (v !== null) { max = Math.max(max, v); min = Math.min(min, v); } }
  return { min, max };
}

function thresholdToneOf(value: unknown): Tone {
  return (TONES as readonly unknown[]).includes(value) ? (value as Tone) : "warning";
}

/** The main axis: the view's `min` and `max` when given, else from 0 (or the data's lowest) to a round top above the data and the threshold. */
function valueRange(props: Readonly<Record<string, unknown>>, extent: { min: number; max: number }, threshold: number | undefined): { min: number; max: number; ticks: number[] } {
  const dataMax = threshold === undefined ? extent.max : Math.max(extent.max, threshold);
  let min = finite(props["min"]) ?? extent.min;
  let max = finite(props["max"]);
  const scale = niceScale(min, max ?? dataMax);
  max ??= scale.max;
  if (finite(props["min"]) === undefined) min = Math.min(min, scale.min);
  if (!(max > min)) max = min + 1;
  const top = max;
  const bottom = min;
  const ticks = niceScale(bottom, top).ticks.filter((t) => t >= bottom - 1e-9 && t <= top + 1e-9);
  return { min, max, ticks };
}

function heightOf(asked: unknown, kind: ChartKind): number {
  return Math.round(Math.min(CHART_HEIGHT.max, Math.max(CHART_HEIGHT.min, finite(asked) ?? (CHART_HEIGHT as Record<string, number>)[kind] ?? CHART_HEIGHT.line)));
}

/** The chart `props` of a `ui-chart` node describe, checked and cut to the library's limits. */
export function chartOf(props: Readonly<Record<string, unknown>>): ChartModel {
  const kind: ChartKind = (CHART_KINDS as readonly unknown[]).includes(props["kind"]) ? (props["kind"] as ChartKind) : "line";
  const sparkline = kind === "sparkline";
  const xy = kind === "line" || kind === "area" || sparkline;
  const series = kind === "heatmap" ? [] : seriesOf(props["series"], kind);
  const categories = strings(props["categories"], CHART_LIMITS.categories);
  const rows = strings(props["rows"], HEAT_MAX);
  const stacked = isStacked(kind, props["stacked"]);
  const horizontal = kind === "bar" && flag(props["horizontal"]) === true;

  // The points: one per entry of `x`, else one per value of the longest series.
  const givenX = xy ? numbers(props["x"], CHART_LIMITS.points) : [];
  const points = Math.min(pointCount(kind, xy, givenX, categories, series), kind === "bar" ? CHART_LIMITS.categories : CHART_LIMITS.points);
  const x = xy ? Array.from({ length: points }, (_, i) => givenX[i] ?? i) : [];
  // A series shorter than the points is padded with 0; a `null` it gives stays a missing sample.
  if (kind !== "donut") for (const s of series) s.values = Array.from({ length: points }, (_, i) => (i < s.values.length ? s.values[i] ?? null : 0));

  const grid = kind === "heatmap" ? gridOf(props["grid"]) : [];

  let from = finite(props["from"]) ?? x[0] ?? 0;
  let to = finite(props["to"]) ?? x[points - 1] ?? from + 1;
  if (!(to > from)) to = from + 1;
  if (!xy) from = 0;

  // The value range: from 0 (or the data's lowest, when negative) to a round top above the data.
  const threshold = finite(props["threshold"]);
  const thresholdTone = thresholdToneOf(props["thresholdTone"]);
  const { min, max, ticks } = valueRange(props, dataExtent(kind, series, grid, stacked, points), threshold);
  const height = heightOf(props["height"], kind);
  const levels = Math.min(10, Math.max(1, Math.trunc(finite(props["levels"]) ?? 5)));
  return {
    kind, label: text(props["label"], 200), series, x, points, from, to, time: flag(props["time"]) === true,
    categories, rows, grid, levels, min, max, ticks, stacked, horizontal, threshold, thresholdTone,
    peak: flag(props["peak"]) === true,
    axis: !sparkline && kind !== "donut" && flag(props["axis"]) === true,
    legend: !sparkline && kind !== "heatmap" && flag(props["legend"]) === true,
    tooltip: !sparkline && flag(props["tooltip"]) !== false,
    format: formatOf(props["format"]), unit: text(props["unit"], 12), center: text(props["center"], 24), height,
  };
}

/** One entry of a legend: its colour, its name and an optional value written after it. */
export interface LegendEntry {
  label: string;
  color: ChartColor;
  value?: string;
}

/** The entries of a `ui-legend`'s `items` prop: the objects with a label, cut to the library's limits; the palette's colours in order when none is given. */
export function legendEntriesOf(value: unknown): LegendEntry[] {
  if (!Array.isArray(value)) return [];
  const out: LegendEntry[] = [];
  for (const item of value.slice(0, CHART_LIMITS.series * 4)) {
    if (!isObject(item)) continue;
    const label = text(item["label"]);
    if (label === "") continue;
    const shown = text(item["value"]);
    out.push({ label, color: chartColorOf(item["color"]) ?? out.length % CHART_PALETTE_SIZE, ...(shown === "" ? {} : { value: shown }) });
  }
  return out;
}

/** 0 decimals from `zeroAt`, 1 from `oneAt`, else 2. */
function decimalsFor(n: number, zeroAt: number, oneAt: number): number {
  if (n >= zeroAt) return 0;
  return n >= oneAt ? 1 : 2;
}

const BYTE_UNITS = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"] as const;

/**
 * A value as the view's `format` and `unit` say, in `locale`: `bytes` in binary units to three
 * significant digits (`2.33 GiB`), `percent` with a % and at most one decimal, a `number` with
 * its unit after a space. Never throws; a value that is not finite is `0`.
 */
export function formatValue(value: number, format: ChartFormat, unit: string, locale: string): string {
  const v = Number.isFinite(value) ? value : 0;
  const digits = (n: number, max: number) => new Intl.NumberFormat(locale, { maximumFractionDigits: max }).format(n);
  if (format === "bytes") {
    let n = Math.abs(v);
    let i = 0;
    while (n >= 1024 && i < BYTE_UNITS.length - 1) { n /= 1024; i += 1; }
    const places = i === 0 ? 0 : decimalsFor(n, 100, 10);
    return `${v < 0 ? "-" : ""}${digits(n, places)} ${BYTE_UNITS[i] ?? "B"}`;
  }
  if (format === "percent") return new Intl.NumberFormat(locale, { style: "unit", unit: "percent", maximumFractionDigits: Math.abs(v) < 10 ? 1 : 0 }).format(v);
  const abs = Math.abs(v);
  const n = digits(v, decimalsFor(abs, 1000, 100));
  return unit === "" ? n : `${n} ${unit}`;
}

/** A time in Unix seconds as the axis writes it: the hour and minute, or the day when `span` (seconds) is over two days. */
export function formatTime(seconds: number, span: number, locale: string): string {
  const d = new Date(seconds * 1000);
  if (Number.isNaN(d.getTime())) return "";
  const options: Intl.DateTimeFormatOptions = span > 2 * 86400 ? { month: "short", day: "numeric" } : { hour: "2-digit", minute: "2-digit" };
  return new Intl.DateTimeFormat(locale, options).format(d);
}

/** A time as the tooltip writes it: date and time, with seconds when the chart spans under an hour. */
export function formatTimeLong(seconds: number, span: number, locale: string): string {
  const d = new Date(seconds * 1000);
  if (Number.isNaN(d.getTime())) return "";
  return new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: span < 3600 ? "medium" : "short" }).format(d);
}

/** One line of a tooltip: the series' name (maybe empty), its value written, and its colour. */
export interface TipRow {
  name: string;
  value: string;
  color: ChartColor | null;
}

/** What a tooltip says about one point, category, slice or cell. */
export interface Tip {
  title: string;
  rows: TipRow[];
}

/** The highest point of the chart (the stack's top when stacked), or none. */
export function peakOf(m: ChartModel): { index: number; value: number; series: number } | null {
  if (m.points === 0 || m.series.length === 0) return null;
  let best: { index: number; value: number; series: number } | null = null;
  for (let i = 0; i < m.points; i += 1) {
    if (m.stacked) {
      const total = m.series.reduce((sum, s) => sum + Math.max(0, s.values[i] ?? 0), 0);
      if (best === null || total > best.value) best = { index: i, value: total, series: m.series.length - 1 };
    } else {
      m.series.forEach((s, k) => {
        const v = s.values[i] ?? null;
        if (v !== null && (best === null || v > best.value)) best = { index: i, value: v, series: k };
      });
    }
  }
  return best;
}

/** What the tooltip of `index` says: a point of a line, a bar's category, a donut's slice or a heatmap's cell. */
export function tipOf(m: ChartModel, index: number, locale: string): Tip | null {
  const fmt = (v: number) => formatValue(v, m.format, m.unit, locale);
  if (m.kind === "donut") {
    const s = m.series[index];
    if (!s) return null;
    const total = m.series.reduce((sum, t) => sum + Math.max(0, t.values[0] ?? 0), 0);
    const v = s.values[0] ?? 0;
    const value = total > 0
      ? charts.t("tip.share", { value: fmt(v), share: new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 1 }).format(Math.max(0, v) / total) })
      : fmt(v);
    return { title: "", rows: [{ name: s.name, value, color: s.color }] };
  }
  if (m.kind === "heatmap") {
    const cols = heatWidth(m);
    if (cols === 0) return null;
    const r = Math.floor(index / cols);
    const c = index % cols;
    const v = m.grid[r]?.[c];
    if (v === undefined) return null;
    const title = [m.rows[r], m.categories[c]].filter((t) => t !== undefined && t !== "").join(" · ");
    return { title, rows: [{ name: "", value: fmt(v), color: null }] };
  }
  if (index < 0 || index >= m.points) return null;
  const span = m.to - m.from;
  const at = m.x[index] ?? index;
  let title: string;
  if (m.kind === "bar") title = m.categories[index] ?? "";
  else if (m.time) title = formatTimeLong(at, span, locale);
  else title = new Intl.NumberFormat(locale, { maximumFractionDigits: 2 }).format(at);
  return { title, rows: m.series.map((s) => { const v = s.values[index] ?? null; return { name: s.name, value: v === null ? charts.t("tip.missing") : fmt(v), color: s.color }; }) };
}

/** The cells of a heatmap's widest row: its rows are this many columns wide, a shorter row left with holes. */
export function heatWidth(m: ChartModel): number {
  return Math.max(0, ...m.grid.map((r) => r.length));
}

/**
 * The chart in words for assistive software: its label, then its size (a donut's slices with their
 * values, a heatmap's rows by columns, else its points) and the highest value when it has points.
 */
export function summaryOf(m: ChartModel, locale: string): string {
  const fmt = (v: number) => formatValue(v, m.format, m.unit, locale);
  const parts = [m.label];
  if (m.kind === "donut") {
    parts.push(...m.series.map((s) => charts.t("summary.slice", { name: s.name, value: fmt(s.values[0] ?? 0) })));
  } else if (m.kind === "heatmap") {
    parts.push(charts.t("summary.grid", { rows: m.grid.length, cols: heatWidth(m) }));
  } else if (m.points > 0) {
    parts.push(charts.count("summary.points", m.points));
    const peak = peakOf(m);
    if (peak !== null) parts.push(charts.t("summary.peak", { value: fmt(peak.value) }));
  }
  return listText(parts, locale);
}
