// What the Papote's health panel shows, as pure functions of the backend's answers, so it is tested
// without a shell: the rows its `config` keeps, the range of its sparklines, where each row leads,
// which row an alert marks, the alert line and the footer.

import { alertOf, culpritTarget, type ActiveAlert, type AlertId, type Alerts, type Proc, type Processes, type Range } from "../../shared/answers.ts";
import type { Formats } from "../../shared/format.ts";
import { pageLink, type PageId } from "../../shared/page.ts";
import type { HealthWords } from "./strings.ts";

export type RowId = "cpu" | "memory" | "disk";
export const ROW_IDS: readonly RowId[] = ["cpu", "memory", "disk"];

/** The panel's context as it reads it: `columns` and `config.rows`, both untrusted. */
export interface PanelContext {
  columns: number;
  /** The rows shown, always in the order of `ROW_IDS`; all three when `config.rows` is absent or unreadable. */
  rows: RowId[];
}

const isRow = (v: unknown): v is RowId => typeof v === "string" && (ROW_IDS as readonly string[]).includes(v);

/** Reads the dashboard's context: a bad `columns` reads 1, a bad or empty `rows` reads all three. */
export function readContext(context: Record<string, unknown>): PanelContext {
  const c = context.columns;
  const columns = typeof c === "number" && Number.isInteger(c) && c >= 1 && c <= 4 ? c : 1;
  const config = context.config;
  const raw = typeof config === "object" && config !== null && !Array.isArray(config) ? (config as Record<string, unknown>).rows : undefined;
  const picked = Array.isArray(raw) ? new Set(raw.filter(isRow)) : new Set<RowId>();
  const rows = ROW_IDS.filter((r) => picked.has(r));
  return { columns, rows: rows.length > 0 ? rows : [...ROW_IDS] };
}

/** From two columns the panel has room for the top consumer's name and an hour of history. */
export const isWide = (columns: number): boolean => columns >= 2;

/** The sparklines' range: 10 minutes in one column, an hour from two. */
export const rangeFor = (columns: number): Range => (isWide(columns) ? "1h" : "10m");

const ROW_PAGE: Record<RowId, PageId> = { cpu: "overview", memory: "memory", disk: "disk" };

/** The alert that marks a row: a memory or one-process alert the memory row, the others their own. */
const ROW_ALERTS: Record<RowId, readonly AlertId[]> = { cpu: ["cpu"], memory: ["memory", "process"], disk: ["disk"] };

/** The alert that holds on `row`, if any. */
export function rowAlert(alerts: Alerts | null, row: RowId): ActiveAlert | null {
  for (const id of ROW_ALERTS[row]) {
    const a = alertOf(alerts, id);
    if (a) return a;
  }
  return null;
}

/** Where an alert leads: its culprit on Processes, else the page of its row (the disk alert has none). */
export function alertHref(alert: ActiveAlert): string {
  const target = culpritTarget(alert);
  if (target) return pageLink(target.page, target.path, target.query);
  return pageLink(pageOfAlert(alert.id), [], {});
}

function pageOfAlert(id: ActiveAlert["id"]): PageId {
  if (id === "disk") return "disk";
  return id === "cpu" ? "overview" : "memory";
}

/** Where a row leads: its Monitor page, or the culprit of the alert that holds on it. */
export function rowHref(row: RowId, alerts: Alerts | null): string {
  const alert = rowAlert(alerts, row);
  return alert ? alertHref(alert) : pageLink(ROW_PAGE[row], [], {});
}

/** The link to the tab itself. */
export const monitorHref = (): string => pageLink("overview", [], {});

/** The alert line's three parts: what crossed (drawn strong), how long and who, and where "Show it" leads. */
export interface AlertLine {
  lead: string;
  rest: string;
  href: string;
}

/** The line for `alert`: "Memory over 25%" · "for 3 min · rust-analyzer 5.8 GB." */
export function alertLine(alert: ActiveAlert, alerts: Alerts, f: Formats, w: HealthWords, now: number): AlertLine {
  const s = alerts.settings;
  const c = alert.culprit;
  let lead: string;
  let who: string | null;
  switch (alert.id) {
    case "memory":
      lead = w.t("memoryOver", { percent: f.percent(s.memory.percent) });
      who = c ? w.t("culpritSize", { name: c.name, size: f.bytes(c.rssBytes) }) : null;
      break;
    case "process":
      lead = w.t("processOver", { size: f.bytes(alert.bar) });
      who = c ? w.t("culpritSize", { name: c.name, size: f.bytes(c.rssBytes) }) : null;
      break;
    case "cpu":
      lead = w.t("cpuOver", { percent: f.percent(alert.bar) });
      who = c ? w.t("culpritCpu", { name: c.name, percent: f.percent(c.cpuPercent) }) : null;
      break;
    case "disk":
      lead = w.t("diskUnder", { size: f.bytes(alert.bar) });
      who = w.t("diskNow", { size: f.bytes(alert.value) });
      break;
  }
  const duration = f.duration(Math.max(0, now - alert.overSince));
  const rest = who === null ? w.t("alertRestAlone", { duration }) : w.t("alertRest", { duration, who });
  return { lead, rest, href: alertHref(alert) };
}

/** The process holding the most memory (`cpu`: the busiest), counted kinds only; null when none. */
export function topConsumer(p: Processes | null, by: "memory" | "cpu"): Proc | null {
  let best: Proc | null = null;
  for (const proc of p?.processes ?? []) {
    if (!proc.counted || proc.context === true) continue;
    const b = best === null ? -1 : usageOf(best, by);
    if (usageOf(proc, by) > b) best = proc;
  }
  return best;
}

function usageOf(proc: Proc, by: "memory" | "cpu"): number {
  return by === "memory" ? proc.rssBytes : proc.cpuPercent;
}

/** The footer's words while no alert holds: "All normal · N processes" once the backend has sampled. */
export function footer(p: Processes | null, w: HealthWords): string {
  const all = w.t("allNormal");
  return p && p.sampledAt !== null ? w.t("normalWith", { normal: all, processes: w.plural("processes", p.totals.processes) }) : all;
}
