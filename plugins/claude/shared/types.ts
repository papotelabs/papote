// What the backend's handlers answer (backend/src/plugin.rs) and how the views check it: the answer
// may come from another version of the backend, so nothing is drawn before it is checked.

import type { ClaudeCli, PlanUsage, PlanWindow } from "@papote/plugin";
import { isObject } from "@papote/plugin/view";

export type { ClaudeCli, PlanUsage, PlanWindow };

/** One of Claude's services on the status page. */
export interface Service {
  name: string;
  /** `operational`, `degraded_performance`, `partial_outage`, `major_outage`, `under_maintenance`. */
  status: string;
}

/** An incident still open on the status page. */
export interface Incident {
  name: string;
  status: string;
  impact: string;
  url: string | null;
  updatedAt: string | null;
  latestUpdate: string | null;
}

/** The status page's summary, as `status.read` answers it. */
export interface ServiceStatus {
  /** `none`, `minor`, `major`, `critical` or `maintenance`. */
  indicator: string;
  description: string;
  url: string;
  updatedAt: string | null;
  components: Service[];
  incidents: Incident[];
}

/** `status.read`: the summary and when the backend read it (ms). */
export interface StatusRead {
  status: ServiceStatus;
  readAt: number;
}

/** The event the backend sends when `statusRefreshMinutes` changes, and `settings.read`'s answer. */
export const SETTINGS_EVENT = "settings";

const isText = (v: unknown): v is string => typeof v === "string";
const isTextOrNull = (v: unknown): v is string | null => v === null || v === undefined || typeof v === "string";

/** A detection; `email` and `orgName` may be missing, from a core older than the account. */
export function isCli(v: unknown): v is ClaudeCli {
  return isObject(v) && typeof v.found === "boolean" && typeof v.signedIn === "boolean"
    && isTextOrNull(v.path) && isTextOrNull(v.version) && isTextOrNull(v.signInMethod)
    && isTextOrNull(v.subscription) && isTextOrNull(v.email) && isTextOrNull(v.orgName)
    && isTextOrNull(v.problem);
}

/** A checked detection, the account an older core leaves out made `null`; undefined when it is not one. */
export function cliOf(v: unknown): ClaudeCli | undefined {
  if (!isCli(v)) return undefined;
  return { ...v, email: v.email ?? null, orgName: v.orgName ?? null };
}

export function isWindow(v: unknown): v is PlanWindow {
  return isObject(v) && typeof v.utilization === "number" && Number.isFinite(v.utilization)
    && (v.resetsAt === null || v.resetsAt === undefined || typeof v.resetsAt === "number");
}

/** A plan report: its windows are checked one by one where they are drawn. */
export function isPlan(v: unknown): v is PlanUsage {
  return isObject(v) && (v.reportedAt === undefined || typeof v.reportedAt === "number");
}

function isService(v: unknown): v is Service {
  return isObject(v) && isText(v.name) && isText(v.status);
}

function isIncident(v: unknown): v is Incident {
  return isObject(v) && isText(v.name) && isText(v.status) && isText(v.impact)
    && isTextOrNull(v.url) && isTextOrNull(v.updatedAt) && isTextOrNull(v.latestUpdate);
}

export function isStatusRead(v: unknown): v is StatusRead {
  if (!isObject(v) || typeof v.readAt !== "number" || !isObject(v.status)) return false;
  const s = v.status;
  return isText(s.indicator) && isText(s.description) && isText(s.url) && isTextOrNull(s.updatedAt)
    && Array.isArray(s.components) && s.components.every(isService)
    && Array.isArray(s.incidents) && s.incidents.every(isIncident);
}

/** How often the views read again, in minutes, until the setting says otherwise. */
export const DEFAULT_REFRESH_MINUTES = 5;
/** The least and the most minutes `statusRefreshMinutes` may be. */
export const MIN_REFRESH_MINUTES = 1;
export const MAX_REFRESH_MINUTES = 60;

/** `refreshMinutes` of `settings.read` or the `settings` event, when it is one. */
export function refreshMinutesOf(v: unknown): number | null {
  if (!isObject(v)) return null;
  const m = v.refreshMinutes;
  return typeof m === "number" && Number.isInteger(m) && m >= MIN_REFRESH_MINUTES && m <= MAX_REFRESH_MINUTES ? m : null;
}
