// What a `ui-chart` draws, read from a view's props, and what a pointer over it says (wiki: UI lib
// gaps › Charts). A view is untrusted: every prop is checked and cut here, so the drawing
// (Chart.tsx) and its geometry (chartGeometry.ts) only ever see numbers in range, short texts and
// at most the library's limits. Pure functions: nothing here reads the page.

/* eslint-disable solid/reactivity -- `chartOf` reads a props object once, as a plain function; it is no component. */

import { CHART_HEIGHT, CHART_KINDS, CHART_LIMITS, CHART_PALETTE_SIZE, TONES, niceScale, type ChartColor, type ChartFormat, type ChartKind, type Tone } from "@papote/plugin";

/** The most characters of a name, a category, a unit or a label kept. */
export const CHART_TEXT_MAX = 80;
/** The most rows of a heatmap and the most columns of one row. */
export const HEAT_MAX = 200;

/** A series, checked: a name (maybe empty) and one finite value per point. */
export interface ModelSeries {
  name: string;
  values: number[];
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
    const values = numbers(item["values"], kind === "donut" ? 1 : CHART_LIMITS.points);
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

/** The chart `props` of a `ui-chart` node describe, checked and cut to the library's limits. */
export function chartOf(props: Readonly<Record<string, unknown>>): ChartModel {
  const kind: ChartKind = (CHART_KINDS as readonly unknown[]).includes(props["kind"]) ? (props["kind"] as ChartKind) : "line";
  const sparkline = kind === "sparkline";
  const xy = kind === "line" || kind === "area" || sparkline;
  const series = kind === "heatmap" ? [] : seriesOf(props["series"], kind);
  const categories = strings(props["categories"], CHART_LIMITS.categories);
  const rows = strings(props["rows"], HEAT_MAX);
  const stacked = kind === "area" || sparkline ? flag(props["stacked"]) !== false : kind === "bar" ? flag(props["stacked"]) === true : false;
  const horizontal = kind === "bar" && flag(props["horizontal"]) === true;

  // The points: one per entry of `x`, else one per value of the longest series.
  const givenX = xy ? numbers(props["x"], CHART_LIMITS.points) : [];
  let points = 0;
  if (xy) points = givenX.length > 0 ? givenX.length : Math.max(0, ...series.map((s) => s.values.length));
  else if (kind === "bar") points = Math.max(categories.length, ...series.map((s) => s.values.length));
  points = Math.min(points, kind === "bar" ? CHART_LIMITS.categories : CHART_LIMITS.points);
  const x = xy ? Array.from({ length: points }, (_, i) => givenX[i] ?? i) : [];
  for (const s of series) {
    if (kind === "donut") continue;
    s.values = Array.from({ length: points }, (_, i) => s.values[i] ?? 0);
  }

  const grid: number[][] = [];
  if (kind === "heatmap" && Array.isArray(props["grid"])) {
    let cells = 0;
    for (const row of props["grid"].slice(0, HEAT_MAX)) {
      const r = numbers(row, HEAT_MAX);
      cells += r.length;
      if (cells > CHART_LIMITS.cells) break;
      grid.push(r);
    }
  }

  let from = finite(props["from"]) ?? x[0] ?? 0;
  let to = finite(props["to"]) ?? x[points - 1] ?? from + 1;
  if (!(to > from)) to = from + 1;
  if (!xy) from = 0;

  // The value range: from 0 (or the data's lowest, when negative) to a round top above the data.
  const threshold = finite(props["threshold"]);
  const toneProp = props["thresholdTone"];
  const thresholdTone: Tone = (TONES as readonly unknown[]).includes(toneProp) ? (toneProp as Tone) : "warning";
  let dataMax = 0;
  let dataMin = 0;
  if (kind === "donut") {
    dataMax = series.reduce((sum, s) => sum + Math.max(0, s.values[0] ?? 0), 0);
  } else if (kind === "heatmap") {
    dataMax = Math.max(0, ...grid.map((r) => Math.max(0, ...r)));
  } else if (stacked) {
    for (let i = 0; i < points; i += 1) dataMax = Math.max(dataMax, series.reduce((sum, s) => sum + Math.max(0, s.values[i] ?? 0), 0));
  } else {
    for (const s of series) for (const v of s.values) { dataMax = Math.max(dataMax, v); dataMin = Math.min(dataMin, v); }
  }
  if (threshold !== undefined) dataMax = Math.max(dataMax, threshold);
  let min = finite(props["min"]) ?? dataMin;
  let max = finite(props["max"]);
  const scale = niceScale(min, max ?? dataMax);
  if (max === undefined) max = scale.max;
  if (finite(props["min"]) === undefined) min = Math.min(min, scale.min);
  if (!(max > min)) max = min + 1;
  const ticks = niceScale(min, max).ticks.filter((t) => t >= min - 1e-9 && t <= max + 1e-9);

  const asked = finite(props["height"]);
  const height = Math.round(Math.min(CHART_HEIGHT.max, Math.max(CHART_HEIGHT.min, asked ?? (CHART_HEIGHT as Record<string, number>)[kind] ?? CHART_HEIGHT.line)));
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
    const places = i === 0 || n >= 100 ? 0 : n >= 10 ? 1 : 2;
    return `${v < 0 ? "-" : ""}${digits(n, places)} ${BYTE_UNITS[i] ?? "B"}`;
  }
  if (format === "percent") return `${digits(v, Math.abs(v) < 10 ? 1 : 0)}%`;
  const abs = Math.abs(v);
  const n = digits(v, abs >= 1000 ? 0 : abs >= 100 ? 1 : 2);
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
        const v = s.values[i] ?? 0;
        if (best === null || v > best.value) best = { index: i, value: v, series: k };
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
    const share = total > 0 ? ` (${new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 1 }).format(Math.max(0, v) / total)})` : "";
    return { title: "", rows: [{ name: s.name, value: `${fmt(v)}${share}`, color: s.color }] };
  }
  if (m.kind === "heatmap") {
    const cols = Math.max(0, ...m.grid.map((r) => r.length));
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
  const title = m.kind === "bar" ? m.categories[index] ?? "" : m.time ? formatTimeLong(at, span, locale) : new Intl.NumberFormat(locale, { maximumFractionDigits: 2 }).format(at);
  return { title, rows: m.series.map((s) => ({ name: s.name, value: fmt(s.values[index] ?? 0), color: s.color })) };
}

/** The chart in words for assistive software: its label, its size, and its peak when it has one. */
export function summaryOf(m: ChartModel, locale: string): string {
  const fmt = (v: number) => formatValue(v, m.format, m.unit, locale);
  const parts = [m.label];
  if (m.kind === "donut") {
    parts.push(m.series.map((s) => `${s.name}: ${fmt(s.values[0] ?? 0)}`).join(", "));
  } else if (m.kind === "heatmap") {
    parts.push(`${String(m.grid.length)} × ${String(Math.max(0, ...m.grid.map((r) => r.length)))}`);
  }
  return parts.filter((p) => p !== "").join(", ");
}
