// What the tab and the panel draw, worked out from the backend's answers without drawing: where the
// provider stands, where its key comes from, the services that are not operational, and the
// status page's looks. Plain functions, tested in test/model.test.ts.

import type { StatusState } from "@papote/plugin";
import type { KeySource, ProviderRead, Service } from "../shared/types.ts";

/**
 * Where the provider stands, for the words and the badge: `absent` when Papote lists no OpenAI
 * provider, `noKey` and `keyLocked` for a key that is missing or cannot be read, `problem` for any
 * other reason it cannot be used, `unsupported` for a row Papote lists but does not run.
 */
export type ProviderState = "absent" | "available" | "noKey" | "keyLocked" | "problem" | "unsupported";

export function providerState(read: ProviderRead): ProviderState {
  const row = read.provider;
  if (row === null) return "absent";
  if (row.state === "available") return "available";
  if (row.state === "not-supported-yet") return "unsupported";
  if (row.problem === "no-key") return "noKey";
  if (row.problem === "key-locked") return "keyLocked";
  return "problem";
}

/** The provider's badge on the shared vocabulary. */
export function providerLook(state: ProviderState): { state: StatusState; icon?: string } {
  switch (state) {
    case "available": return { state: "succeeded" };
    case "absent":
    case "unsupported": return { state: "idle" };
    case "keyLocked": return { state: "warning", icon: "lock" };
    default: return { state: "failed" };
  }
}

/** Where the key comes from: the variable first (it wins), then the secret store. */
export type KeyFrom = "variable" | "saved" | "locked" | "none";

export function keyFrom(key: KeySource): KeyFrom {
  if (key.variableSet) return "variable";
  if (key.saved === true) return "saved";
  if (key.saved === null) return "locked";
  return "none";
}

/** The services the panel lists: those that are not operational, in the page's order. */
export function troubled(services: readonly Service[]): Service[] {
  return services.filter((x) => x.status !== "operational");
}

/** A service's state on the shared vocabulary; maintenance keeps its wrench. */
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

/** "All systems operational" in the view's words when nothing is wrong, else the page's own words. */
export function overallText(indicator: string, description: string, allOk: string): string {
  if (indicator === "none") return allOk;
  return description === "" ? indicator : description;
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
