// What provider views work out from the backend's answers without drawing: plain functions.

import type { Look } from "./draw.js";
import type { Service } from "./types.js";

/** The services a panel lists: those that are not operational, in the feed's order. */
export function troubled(services: readonly Service[]): Service[] {
  return services.filter((x) => x.status !== "operational");
}

/** An `https://` address, or null: only these become links. */
export function httpsOnly(url: string | null | undefined): string | null {
  return typeof url === "string" && url.startsWith("https://") ? url : null;
}

/** An ISO time of the feed in ms, or null. */
export function isoMs(iso: string | null): number | null {
  if (!iso) return null;
  const ms = Date.parse(iso);
  return Number.isFinite(ms) ? ms : null;
}

/** `columns` of the Dashboard's context, 1 to 4; `fallback` when it says none. */
export function columnsOf(context: unknown, fallback = 2): number {
  const c = typeof context === "object" && context !== null ? (context as Record<string, unknown>).columns : undefined;
  return typeof c === "number" && Number.isInteger(c) && c >= 1 && c <= 4 ? c : fallback;
}

/** A service's state on the shared vocabulary (`ui-status` gives it its tone and mark, words stay the view's); maintenance keeps its wrench. */
export function serviceLook(status: string): Look {
  switch (status) {
    case "operational": return { state: "succeeded" };
    case "degraded_performance": return { state: "warning" };
    case "under_maintenance": return { state: "idle", icon: "wrench" };
    default: return { state: "error" };
  }
}

/** The status page's overall indicator on the shared vocabulary. */
export function overallLook(indicator: string): Look {
  switch (indicator) {
    case "none": return { state: "succeeded" };
    case "minor": return { state: "warning" };
    case "maintenance": return { state: "idle", icon: "wrench" };
    default: return { state: "error" };
  }
}

/**
 * The overall line: `allOk` (the view's words) when nothing is wrong, else the page's own
 * description (in English: the status page has no other).
 */
export function overallText(indicator: string, description: string, allOk: string): string {
  if (indicator === "none") return allOk;
  return description === "" ? indicator : description;
}
