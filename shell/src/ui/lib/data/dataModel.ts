// What the data-display components read from their nodes' props, as plain functions: a table's
// sort and the window of a virtual table, a findings list's groups, an item list's sort options.
// Props come from an untrusted view, so each reader checks its input and drops what is not the
// contract's. No DOM here: tested alone (test/dataDisplay.test.ts).

import type { Finding, FindingGroup, ItemSort, ItemSortOption, Severity, TableSort, Trend } from "@papote/plugin";
import { MAX_FINDINGS } from "@papote/plugin";
import { textOf } from "../../../plugins/components";

const record = (value: unknown): Record<string, unknown> | null =>
  typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;

/** A table's `sort` prop: a whole, non-negative `column` and `asc` or `desc`; null for anything else. */
export function tableSortOf(value: unknown): TableSort | null {
  const r = record(value);
  if (!r || typeof r.column !== "number" || !Number.isInteger(r.column) || r.column < 0) return null;
  return r.dir === "asc" || r.dir === "desc" ? { column: r.column, dir: r.dir } : null;
}

/** What a press on column `column`'s heading asks for: ascending first, then the other way round. */
export function nextSort(sort: TableSort | null, column: number): TableSort {
  return sort?.column === column && sort.dir === "asc" ? { column, dir: "desc" } : { column, dir: "asc" };
}

/** The `aria-sort` of column `column` under `sort`. */
export function ariaSortOf(sort: TableSort | null, column: number): "ascending" | "descending" | "none" {
  if (sort?.column !== column) return "none";
  return sort.dir === "asc" ? "ascending" : "descending";
}

/** The rows `[from, to)` a virtual table draws, with the heights above and below them that stand for the others. */
export interface RowWindow {
  from: number;
  to: number;
  before: number;
  after: number;
}

/**
 * The window of a virtual table of `count` rows of `rowHeight` pixels, in a box `height` tall
 * scrolled `top` pixels, with `overscan` rows more on each side. Inputs that are not finite are 0.
 */
export function rowWindow(count: number, top: number, height: number, rowHeight: number, overscan = 8): RowWindow {
  const n = Math.max(0, Math.floor(Number.isFinite(count) ? count : 0));
  const h = Number.isFinite(rowHeight) && rowHeight > 0 ? rowHeight : 32;
  const t = Number.isFinite(top) && top > 0 ? top : 0;
  const v = Number.isFinite(height) && height > 0 ? height : 0;
  const from = Math.min(n, Math.max(0, Math.floor(t / h) - overscan));
  const to = Math.min(n, Math.ceil((t + v) / h) + overscan);
  return { from, to, before: from * h, after: (n - to) * h };
}

/** A stat's `trend`, or none. */
export const trendOf = (value: unknown): Trend | undefined => (value === "up" || value === "down" || value === "flat" ? value : undefined);

const SEVERITIES: readonly Severity[] = ["error", "warning", "info", "hint"];

/** A severity's rank, 0 the worst (an unknown one would be -1, before any: `severityOf` never gives one). */
export const severityRank = (s: Severity): number => SEVERITIES.indexOf(s);

const severityOf = (value: unknown): Severity => (SEVERITIES as readonly unknown[]).includes(value) ? (value as Severity) : "info";

const wholeOrUndefined = (value: unknown): number | undefined => (typeof value === "number" && Number.isInteger(value) && value >= 1 ? value : undefined);

function findingOf(value: unknown): Finding | null {
  const r = record(value);
  if (!r) return null;
  const key = textOf(r.key);
  if (key === "") return null;
  const finding: Finding = { key, severity: severityOf(r.severity), message: textOf(r.message) };
  const source = textOf(r.source);
  if (source !== "") finding.source = source;
  const where = record(r.location);
  if (where && textOf(where.path) !== "") {
    const location: NonNullable<Finding["location"]> = { path: textOf(where.path) };
    const line = wholeOrUndefined(where.line);
    const column = wholeOrUndefined(where.column);
    if (line !== undefined) location.line = line;
    if (column !== undefined) location.column = column;
    finding.location = location;
  }
  return finding;
}

/**
 * A findings list's `groups`, with at most {@link MAX_FINDINGS} findings in all and as many groups,
 * the findings of a group worst first (ties keep the view's order). A group or finding without a
 * `key` is dropped, and so is a group whose key came before (the fold of a group follows its key).
 */
export function findingGroupsOf(value: unknown): FindingGroup[] {
  if (!Array.isArray(value)) return [];
  let room = MAX_FINDINGS;
  const out: FindingGroup[] = [];
  const seen = new Set<string>();
  for (const entry of value) {
    if (out.length >= MAX_FINDINGS) break;
    const r = record(entry);
    const key = r ? textOf(r.key) : "";
    if (!r || key === "" || seen.has(key)) continue;
    seen.add(key);
    const items = (Array.isArray(r.items) ? r.items : []).slice(0, room).map(findingOf).filter((f): f is Finding => f !== null);
    room -= items.length;
    out.push({ key, label: textOf(r.label), items: items.map((f, i) => ({ f, i })).sort((a, b) => severityRank(a.f.severity) - severityRank(b.f.severity) || a.i - b.i).map(({ f }) => f) });
  }
  return out;
}

/** How many findings of each severity `items` holds, only the severities present, the worst first. */
export function severityCounts(items: readonly Finding[]): { severity: Severity; count: number }[] {
  return SEVERITIES.map((severity) => ({ severity, count: items.filter((f) => f.severity === severity).length })).filter((c) => c.count > 0);
}

/** An item list's `sortOptions`: entries with a non-empty `id`, the first of each id. */
export function itemSortOptionsOf(value: unknown): ItemSortOption[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const out: ItemSortOption[] = [];
  for (const entry of value) {
    const r = record(entry);
    const id = r ? textOf(r.id) : "";
    if (!r || id === "" || seen.has(id)) continue;
    seen.add(id);
    out.push({ id, label: textOf(r.label) || id });
  }
  return out;
}

/** An item list's `sort` prop; null for anything else. */
export function itemSortOf(value: unknown): ItemSort | null {
  const r = record(value);
  if (!r || textOf(r.id) === "") return null;
  return r.dir === "asc" || r.dir === "desc" ? { id: textOf(r.id), dir: r.dir } : null;
}

/** A sort key: a finite number or text; anything else is none. */
export function sortKeyOf(value: unknown): SortKey | undefined {
  if (typeof value === "number" && Number.isFinite(value)) return value;
  return typeof value === "string" ? value : undefined;
}

export type SortKey = string | number;

/** Compares two sort keys: numbers by value, text by the locale, a missing key after any. */
export function compareSortKeys(a: SortKey | undefined, b: SortKey | undefined): number {
  if (a === undefined || b === undefined) {
    if (a === b) return 0;
    return a === undefined ? 1 : -1;
  }
  if (typeof a === "number" && typeof b === "number") return a - b;
  return COLLATOR.compare(String(a), String(b));
}

const COLLATOR = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
