// What the tab and the panel draw, worked out from the backend's answers without drawing: the
// provider's state and the key's place as marks, the rate limits as meters, and the API's status.
// Plain functions, tested in test/model.test.ts.

import type { StatusState, Tone } from "@papote/plugin";
import type { ApiRead, ApiState, KeyFound, RateLimit, Service } from "../shared/types.ts";

/** At or below this share left a limit is drawn in danger. */
export const LOW = 0.1;
/** At or below this share left a limit is drawn in warning. */
export const SOME = 0.25;

/**
 * The provider's state on the shared vocabulary. Not configured is a warning, as the key-based
 * providers draw it (`stateLook` of `@papote/plugin-common/keyed`): the provider cannot answer.
 */
export function stateLook(state: ApiState): { state: StatusState; icon?: string } {
  switch (state) {
    case "configured": return { state: "succeeded" };
    case "rejected": return { state: "failed" };
    case "environment": return { state: "succeeded", icon: "terminal" };
    case "locked": return { state: "warning", icon: "lock" };
    default: return { state: "warning" };
  }
}

/** Where the provider finds the key, on the shared vocabulary. */
export function keyLook(found: KeyFound): { state: StatusState; icon?: string } {
  switch (found) {
    case "stored": return { state: "succeeded", icon: "key-round" };
    case "env": return { state: "succeeded", icon: "terminal" };
    case "locked": return { state: "warning", icon: "lock" };
    case "missing": return { state: "idle" };
    default: return { state: "warning" };
  }
}

/** One kind of rate limit, ready to draw. */
export interface LimitMeter {
  kind: string;
  /** The share left, 0 to 1; null when the limit or the remainder is not said. */
  left: number | null;
  remaining: number | null;
  limit: number | null;
  /** When it resets, ms; null when not said or not a time. */
  resetAt: number | null;
  tone: Tone;
}

/** The limits as meters, in the backend's order; a reset that is not a time is null. */
export function limitMeters(limits: readonly RateLimit[]): LimitMeter[] {
  return limits.map((l) => {
    const left = l.limit !== null && l.limit > 0 && l.remaining !== null ? Math.min(1, Math.max(0, l.remaining / l.limit)) : null;
    const at = l.reset === null ? Number.NaN : Date.parse(l.reset);
    return { kind: l.kind, left, remaining: l.remaining, limit: l.limit, resetAt: Number.isFinite(at) ? at : null, tone: toneOf(left) };
  });
}

function toneOf(left: number | null): Tone {
  if (left === null) return "neutral";
  if (left <= LOW) return "danger";
  return left <= SOME ? "warning" : "neutral";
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

/**
 * The API's own line: its service's state when the page lists one (the worst of them), else the
 * page's overall indicator mapped to a service state.
 */
export function apiStatus(api: readonly Service[], indicator: string): string {
  const order = ["operational", "under_maintenance", "degraded_performance", "partial_outage", "major_outage"];
  const rank = (s: string) => { const i = order.indexOf(s); return i < 0 ? order.length : i; };
  if (api.length > 0) return api.map((s) => s.status).reduce((a, b) => (rank(b) > rank(a) ? b : a), "operational");
  switch (indicator) {
    case "none": return "operational";
    case "minor": return "degraded_performance";
    case "maintenance": return "under_maintenance";
    case "major": return "partial_outage";
    default: return "major_outage";
  }
}

/** Whether the read has a key the API took (the models and the limits then mean something). */
export const keyAccepted = (read: ApiRead): boolean => read.state === "configured";

/** An `https://` address, or null: only these become links. */
export function httpsOnly(url: string | null | undefined): string | null {
  return typeof url === "string" && url.startsWith("https://") ? url : null;
}

/** An ISO time in ms, or null. */
export function isoMs(iso: string | null): number | null {
  if (!iso) return null;
  const ms = Date.parse(iso);
  return Number.isFinite(ms) ? ms : null;
}

/** `columns` of the Dashboard's context, 1 to 4; 1 when it says none. */
export function columnsOf(context: unknown): number {
  const c = typeof context === "object" && context !== null ? (context as Record<string, unknown>).columns : undefined;
  return typeof c === "number" && Number.isInteger(c) && c >= 1 && c <= 4 ? c : 1;
}
