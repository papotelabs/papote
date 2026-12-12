// What the tab and the panel draw, worked out from the backend's answers without drawing: the
// quota's meters (percent, reset, tone), durations, the services that are not operational, and the
// state of Claude Code. Plain functions, tested in test/model.test.ts.

import type { StatusState, Tone } from "@papote/plugin";
import { isWindow, type ClaudeCli, type PlanUsage, type Service } from "../shared/types.ts";
import type { Strings } from "./strings.ts";

/** At or above this share a window is near its limit (said in words, and drawn in danger). */
export const NEAR = 0.9;
/** At or above this share a window is drawn in warning. */
export const HIGH = 0.75;

/** One window of the plan, ready to draw. */
export interface Meter {
  /** `fiveHour`, `sevenDay`, `sevenDayOverage` (seven days with paid extra usage), or `model:<Name>` for a model's week. */
  key: string;
  /** The share used, 0 to 1. */
  share: number;
  /** When it resets, ms; `null` when the report did not say. */
  resetsAt: number | null;
  /** `resetsAt` is past: the real use is unknown. */
  reset: boolean;
  near: boolean;
  tone: Tone;
}

function toneOf(reset: boolean, near: boolean, share: number): Tone {
  if (reset) return "neutral";
  if (near) return "danger";
  return share >= HIGH ? "warning" : "neutral";
}

function meter(key: string, w: { utilization: number; resetsAt: number | null }, now: number): Meter {
  const share = Math.min(1, Math.max(0, w.utilization));
  const resetsAt = typeof w.resetsAt === "number" ? w.resetsAt * 1000 : null;
  const reset = resetsAt !== null && resetsAt <= now;
  const near = !reset && share >= NEAR;
  return { key, share, resetsAt, reset, near, tone: toneOf(reset, near, share) };
}

/** The key under which older builds put the seven-day extra-usage window in `models`. */
const OLD_OVERAGE_KEY = "overage_included";

/**
 * The windows the report has, five hours first, then seven days, then seven days with paid extra
 * usage, then each model's week (the core's `models`, `fable` for the CLI's `seven_day_fable`), by
 * name. A window that is missing or not a window is left out. A report saved by an older build
 * holds the extra-usage window in `models` as `overage_included`: it is drawn as that window, never
 * as a model.
 */
export function meters(plan: PlanUsage, now: number): Meter[] {
  const out: Meter[] = [];
  if (isWindow(plan.fiveHour)) out.push(meter("fiveHour", plan.fiveHour, now));
  if (isWindow(plan.sevenDay)) out.push(meter("sevenDay", plan.sevenDay, now));
  const raw: unknown = plan.models;
  const models = typeof raw === "object" && raw !== null && !Array.isArray(raw) ? Object.entries(raw) : [];
  const legacyOverage = models.find(([name]) => name === OLD_OVERAGE_KEY)?.[1];
  const overage: unknown = plan.sevenDayOverage ?? legacyOverage;
  if (isWindow(overage)) out.push(meter("sevenDayOverage", overage, now));
  for (const [name, value] of models.toSorted(([a], [b]) => a.localeCompare(b))) {
    if (name !== OLD_OVERAGE_KEY && name.trim() !== "" && isWindow(value)) out.push(meter(`model:${modelName(name)}`, value, now));
  }
  return out;
}

/** The plan's own windows of `list`, five hours and seven days, without each model's week. */
export function planMeters(list: readonly Meter[]): Meter[] {
  return list.filter((m) => m.key === "fiveHour" || m.key === "sevenDay");
}

/** A model's name as written for a person: `fable` is `Fable`, `opus_4` is `Opus 4`. */
export function modelName(raw: string): string {
  const t = raw.trim().replace(/[_-]+/g, " ");
  return t.charAt(0).toLocaleUpperCase() + t.slice(1);
}

/** A meter's name. */
export function meterName(m: Meter, s: Strings, short = false): string {
  if (m.key === "fiveHour") return s.t("fiveHour");
  if (m.key === "sevenDay") return s.t(short ? "sevenDayShort" : "sevenDay");
  if (m.key === "sevenDayOverage") return s.t("sevenDayOverage");
  return s.t("modelWeek", { model: m.key.slice("model:".length) });
}

/** A meter's figure: `34% used`, `! 92% used`, or `Reset`. */
export function meterFigure(m: Meter, s: Strings): string {
  if (m.reset) return s.t("reset");
  const used = s.t("used", { percent: s.percent(m.share) });
  return m.near ? `! ${used}` : used;
}

/** Whether two times fall on the same calendar day, in the local time zone. */
function isSameCalendarDay(a: number, b: number): boolean {
  return new Date(a).toDateString() === new Date(b).toDateString();
}

/** A meter's line under the bar: when it resets, near the limit first when it is. */
export function meterReset(m: Meter, s: Strings, now: number, withTime: boolean): string {
  if (m.resetsAt === null) return m.near ? s.t("near") : "";
  if (m.reset) return s.t("resetText", { time: s.time(m.resetsAt) });
  const duration = untilText(m.resetsAt - now, s);
  const line = withTime
    ? s.t("resetsInAt", { duration, time: isSameCalendarDay(m.resetsAt, now) ? s.time(m.resetsAt) : s.dayTime(m.resetsAt) })
    : s.t("resetsIn", { duration });
  return m.near ? `${s.t("near")} · ${line}` : line;
}

/** A span to come, short: `2d 18h`, `2h 10m`, `48m`, `less than a minute`. */
export function untilText(ms: number, s: Strings): string {
  const minutes = Math.floor(Math.max(0, ms) / 60000);
  if (minutes < 1) return s.t("durLess");
  const d = Math.floor(minutes / 1440);
  const h = Math.floor((minutes % 1440) / 60);
  const m = minutes % 60;
  if (d > 0) return s.t("durDays", { d, h });
  if (h > 0) return s.t("durHours", { h, m });
  return s.t("durMinutes", { m });
}

/** The services the panel lists: those that are not operational, in the page's order. */
export function troubled(services: readonly Service[]): Service[] {
  return services.filter((x) => x.status !== "operational");
}

/** A service's state on the shared vocabulary (`ui-status` gives it its tone and mark, words stay the view's); maintenance keeps its wrench. */
export function serviceLook(status: string): { state: StatusState; icon?: string } {
  switch (status) {
    case "operational": return { state: "succeeded" };
    case "degraded_performance": return { state: "warning" };
    case "under_maintenance": return { state: "idle", icon: "wrench" };
    default: return { state: "error" };
  }
}

/** The status page's overall indicator on the shared vocabulary. */
export function overallLook(indicator: string): { state: StatusState; icon?: string } {
  switch (indicator) {
    case "none": return { state: "succeeded" };
    case "minor": return { state: "warning" };
    case "maintenance": return { state: "idle", icon: "wrench" };
    default: return { state: "error" };
  }
}

/**
 * The overall line: "All systems operational" in the view's words when nothing is wrong, else
 * the page's own description (in English: the status page has no other).
 */
export function overallText(indicator: string, description: string, s: Strings): string {
  if (indicator === "none") return s.t("allOk");
  return description === "" ? indicator : description;
}

/** Where Claude Code stands, for the words and the badges. */
export type CliState = "missing" | "signedOut" | "problem" | "ready";

export function cliState(cli: ClaudeCli): CliState {
  if (!cli.found) return "missing";
  if (!cli.signedIn) return "signedOut";
  if (cli.problem) return "problem";
  return "ready";
}

/** The plan's name as written for a person: `max` is `Max`. */
export function planName(subscription: string | null): string | null {
  const t = subscription?.trim();
  if (!t) return null;
  return t.charAt(0).toLocaleUpperCase() + t.slice(1);
}

/** An `https://` address, or null: only these become links. */
export function httpsOnly(url: string | null | undefined): string | null {
  return typeof url === "string" && url.startsWith("https://") ? url : null;
}

/** An ISO time of the status page in ms, or null. */
export function isoMs(iso: string | null): number | null {
  if (!iso) return null;
  const ms = Date.parse(iso);
  return Number.isFinite(ms) ? ms : null;
}

/** `columns` of the Dashboard's context, 1 to 4; 2 when it says none. */
export function columnsOf(context: unknown): number {
  const c = typeof context === "object" && context !== null ? (context as Record<string, unknown>).columns : undefined;
  return typeof c === "number" && Number.isInteger(c) && c >= 1 && c <= 4 ? c : 2;
}
